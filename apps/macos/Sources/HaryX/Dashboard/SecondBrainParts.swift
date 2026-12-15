import AppKit
import HaryXCore
import SwiftUI

/// The state as a chip: Synced in cyan (live), Conflict and Error in amber and red, the rest grey.
struct BrainStateChip: View {
    let state: String

    var body: some View {
        PlanBadge(text: Brain.stateWord(state), tint: tint)
            .font(.caption.weight(.semibold))
            .accessibilityLabel("State: \(Brain.stateWord(state))")
    }

    private var tint: Color {
        switch state {
        case "synced": Brand.cyanText
        case "conflict": Brand.warn
        case "error": Brand.limit
        default: .secondary
        }
    }
}

/// The three ways in to GitHub, in the order the CLI tries them: the WeCoAp link, `gh`, a token.
struct BrainSignInOptions: View {
    let brain: BrainModel
    @State private var pastingToken = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("git needs a way in to GitHub. Choose one:").font(.callout)
            HStack(spacing: 8) {
                if brain.running == .wecoap {
                    ProgressView().controlSize(.small)
                    Text("Waiting for the browser…").font(.callout).foregroundStyle(.secondary)
                } else {
                    Button("Use my WeCoAp GitHub") { Task { await brain.signInWithWeCoAp() } }
                        .help("Links GitHub to your WeCoAp sign-in in the browser, once for every machine")
                }
                Text("or run \(Text("gh auth login").monospaced())").font(.callout).foregroundStyle(.secondary)
                Button("Check again") { Task { await brain.reload() } }
                    .help("After signing in with gh in Terminal")
                Button("Paste a token…") { pastingToken = true }
            }
            .buttonStyle(.glass)
            .disabled(brain.running != nil)
        }
        .sheet(isPresented: $pastingToken) { BrainTokenSheet(brain: brain) }
    }
}

/// A fine-grained token, handed to `brain auth --token -` on stdin.
private struct BrainTokenSheet: View {
    let brain: BrainModel
    @Environment(\.dismiss) private var dismiss
    @State private var token = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Paste a GitHub token").font(.headline)
            SecureField("Token", text: $token).frame(width: 360)
            Text("Use a fine-grained token with Contents read and write on this repository only.")
                .font(.caption).foregroundStyle(.secondary)
            Link("Create a token on GitHub", destination: Brain.newTokenURL).font(.caption)
            if let error = brain.actionError {
                Text(error).font(.caption).foregroundStyle(Brand.limit)
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Use token") {
                    Task {
                        await brain.useToken(token.trimmingCharacters(in: .whitespacesAndNewlines))
                        if brain.actionError == nil { dismiss() }
                    }
                }
                .keyboardShortcut(.defaultAction)
                .buttonStyle(.glassProminent)
                .disabled(token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || brain.running != nil)
            }
        }
        .padding(20)
    }
}

/// Notes with conflict markers: how long pushes have been held, how to fix a note, and a way to
/// each note, in a warning tint.
struct BrainConflictsBlock: View {
    let vault: String
    let status: BrainStatus

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(Brain.conflictTitle(status), systemImage: "exclamationmark.triangle.fill")
                .font(.callout.weight(.semibold)).foregroundStyle(Brand.warn)
            Text("Each note keeps both versions between lines starting with \(Text("<<<<<<<").monospaced()) and \(Text(">>>>>>>").monospaced()). Keep what you want and delete the marker lines. Nothing is lost: your other edits wait here and go out with the fix.")
                .font(.callout).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 640, alignment: .leading)
            ForEach(status.conflicts, id: \.self) { note in
                HStack(spacing: 8) {
                    Text(note).font(.callout.monospaced()).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 8)
                    Button("Show in Finder") {
                        if let path = Brain.notePath(vault: vault, note: note) { NSWorkspace.shared.selectFile(path, inFileViewerRootedAtPath: "") }
                    }
                    // A note link only opens in a vault Obsidian already knows; otherwise Obsidian
                    // answers "file not found".
                    if status.obsidian == "registered" {
                        Button("Open in Obsidian") {
                            if let url = Brain.obsidianURL(vault: vault, note: note) { NSWorkspace.shared.open(url) }
                        }
                    }
                }
                .buttonStyle(.glass).controlSize(.small)
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Brand.warnFill.opacity(0.12), in: .rect(cornerRadius: 10))
    }
}

/// Files the sync left out: each with why, and Show in Finder for the ones on disk.
struct BrainSkippedBlock: View {
    let vault: String
    let files: [BrainStatus.SkippedFile]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label("Left out of the sync · everything else syncs", systemImage: "exclamationmark.triangle.fill")
                .font(.callout.weight(.semibold)).foregroundStyle(Brand.warn)
            ForEach(files, id: \.path) { file in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(Brain.skippedName(file)).font(.callout).textSelection(.enabled)
                        Text(Brain.skippedReason(file.reason)).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 8)
                    if file.reason != "notion-link", let full = Brain.notePath(vault: vault, note: file.path) {
                        Button("Show in Finder") {
                            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: full)])
                        }
                        .buttonStyle(.glass)
                    }
                }
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Brand.warnFill.opacity(0.12), in: .rect(cornerRadius: 10))
    }
}

/// The last sync's error and the one button that fixes it.
struct BrainErrorBlock: View {
    let brain: BrainModel
    let error: BrainStatus.Failure
    let failedSyncs: Int
    @State private var showDetails = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(Brain.errorHeadline(error.kind), systemImage: "xmark.octagon.fill")
                .font(.callout.weight(.semibold)).foregroundStyle(Brand.limit)
            if let streak = Brain.failedStreak(failedSyncs) {
                Text(streak).font(.caption).foregroundStyle(.secondary)
            }
            // git's own words, for whoever wants them.
            Fold("Details", isExpanded: $showDetails) {
                Text(error.message).font(.caption.monospaced()).textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .font(.caption)
            fix
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Brand.limitFill.opacity(0.10), in: .rect(cornerRadius: 10))
    }

    @ViewBuilder private var fix: some View {
        switch error.kind {
        case "auth":
            BrainSignInOptions(brain: brain)
        case "git-missing":
            Button("How to install") { NSWorkspace.shared.open(Brain.gitDownloadURL) }.buttonStyle(.glass)
        case "lfs-missing":
            HStack(spacing: 8) {
                Button("How to install") { NSWorkspace.shared.open(Brain.lfsURL) }.buttonStyle(.glass)
                Text("or run \(Text("brew install git-lfs").monospaced())").font(.callout).foregroundStyle(.secondary)
            }
        case "lfs-quota":
            Button("Manage storage") { NSWorkspace.shared.open(Brain.billingURL) }.buttonStyle(.glass)
        default:
            BrainSyncButton(brain: brain)
        }
    }
}

struct BrainSyncButton: View {
    let brain: BrainModel

    var body: some View {
        Button {
            Task { await brain.syncNow() }
        } label: {
            if brain.running == .sync {
                HStack(spacing: 6) { ProgressView().controlSize(.small); Text("Syncing…") }
            } else {
                Text("Sync now")
            }
        }
        .buttonStyle(.glass)
        .disabled(brain.running != nil || brain.status?.isSyncing == true)
    }
}
