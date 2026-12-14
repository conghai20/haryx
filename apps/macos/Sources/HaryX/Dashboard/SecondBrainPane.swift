import AppKit
import HaryXCore
import SwiftUI

/// AI › Set up › Second brain: an Obsidian vault in a private GitHub repository, synced by
/// `haryx brain`. The setup form until this Mac has a vault, then its state, Open in Obsidian and
/// the rows. Same layout, order and words as the Windows page.
struct SecondBrainPane: View {
    @Environment(AppStore.self) private var store

    private var brain: BrainModel { store.brain }

    var body: some View {
        Form {
            if CSwapCLI.selectedFlavor != .haryx {
                Section { Text("Second brain needs the haryx CLI. The selected backend is cswap.").foregroundStyle(.secondary) }
            } else if let status = brain.status {
                if status.configured { SecondBrainConfigured(brain: brain, status: status) } else { SecondBrainSetup(brain: brain, status: status) }
            } else if let error = brain.loadError {
                Section {
                    Label("This haryx has no brain command, or it failed: \(error) Update it (haryx upgrade) to use Second brain.",
                          systemImage: "exclamationmark.triangle")
                }
            } else {
                Section { ProgressView("Loading the second brain…") }
            }
        }
        .paneFrame()
        // Reads now and every 30 s while the page is on screen.
        .task { await brain.poll() }
    }
}

private struct SecondBrainConfigured: View {
    let brain: BrainModel
    let status: BrainStatus

    var body: some View {
        Section { header }
        if !status.conflicts.isEmpty, let path = status.path {
            Section { BrainConflictsBlock(vault: path, conflicts: status.conflicts) }
        }
        if let error = status.error {
            Section { BrainErrorBlock(brain: brain, error: error) }
        }
        Section { rows }
        Section {
            SettingActions {
                BrainSyncButton(brain: brain)
                Button(status.isPaused ? "Resume" : "Pause") { Task { await brain.setPaused(!status.isPaused) } }
                    .buttonStyle(.glass)
                    .disabled(brain.running != nil)
            }
            if let error = brain.actionError {
                Text(error).font(.callout).foregroundStyle(Brand.limit).textSelection(.enabled)
            }
        }
    }

    /// The state, then Open in Obsidian as the page's primary button.
    private var header: some View {
        HStack(spacing: 12) {
            BrainStateChip(state: status.state)
            Spacer(minLength: 8)
            if status.obsidian == "not-registered" {
                Text("Obsidian doesn't know this vault yet: choose \(Text("Open folder as vault").bold()) and pick the folder.")
                    .font(.caption).foregroundStyle(.secondary)
                    .multilineTextAlignment(.trailing)
            }
            Button(status.obsidian == "not-installed" ? "Get Obsidian" : "Open in Obsidian") { Task { await brain.open() } }
                .buttonStyle(.glassProminent)
                .disabled(brain.running != nil)
        }
    }

    @ViewBuilder private var rows: some View {
        LabeledContent("Folder") {
            HStack(spacing: 8) {
                Text(status.path ?? "").font(.callout.monospaced()).lineLimit(1).truncationMode(.middle)
                    .help(status.path ?? "").textSelection(.enabled)
                Button("Show in Finder") {
                    if let path = status.path { NSWorkspace.shared.selectFile(path, inFileViewerRootedAtPath: "") }
                }
                .buttonStyle(.glass)
            }
        }
        LabeledContent("Repository") {
            Text(status.repo.map(Brain.repoName) ?? "").textSelection(.enabled).help(status.repo ?? "")
        }
        LabeledContent {
            Text(Brain.lastSync(status.lastSyncAt)).foregroundStyle(.secondary)
                .help(status.lastSyncAt?.formatted(date: .abbreviated, time: .standard) ?? "No sync yet")
        } label: {
            Text("Last sync")
            if let line = Brain.aheadBehind(ahead: status.ahead, behind: status.behind) { Text(line) }
        }
        LabeledContent("Sign-in") { Text(Brain.authLabel(status.auth)).foregroundStyle(.secondary) }
        // The error block already offers the ways in when sign-in is what failed.
        if status.auth == "none", status.error?.kind != "auth" { BrainSignInOptions(brain: brain) }
        LabeledContent("Attachments") { Text(Brain.lfsText(status.lfsBytes)).foregroundStyle(.secondary) }
        Toggle(isOn: Binding(get: { status.scheduleOn }, set: { on in Task { await brain.setSchedule(on) } })) {
            Text("Background sync")
            Text("Every 2 minutes, also when the app is closed.")
        }
        .disabled(brain.running != nil)
        Toggle(isOn: Binding(get: { status.agentsOn }, set: { on in Task { await brain.setAgents(on) } })) {
            Text("Link AI agents")
            Text(status.agentsOn ? status.agentsLinked.joined(separator: ", ") : "Tells your AI agents where the vault is and how to write to it.")
        }
        .disabled(brain.running != nil)
        ForEach(status.agentsSkipped, id: \.agent) { skipped in
            Text("\(skipped.agent): \(skipped.reason)").font(.caption).foregroundStyle(.tertiary)
        }
    }
}
