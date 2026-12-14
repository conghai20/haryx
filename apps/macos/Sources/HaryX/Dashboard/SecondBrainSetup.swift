import AppKit
import HaryXCore
import SwiftUI

/// Not set up on this Mac: three steps in the order they are needed (GitHub sign-in, the
/// repository, the folder), then Set up. The folder is always the user's choice: never suggested
/// or pre-filled. Same steps and words as the Windows page.
struct SecondBrainSetup: View {
    let brain: BrainModel
    let status: BrainStatus
    @State private var folder = ""
    @State private var repo = ""

    /// The repository from another machine, when one arrived by sync.
    private var syncedRepo: String? { status.repo.flatMap { $0.isEmpty ? nil : $0 } }
    private var signedIn: Bool { status.auth != "none" }
    private var hasRepo: Bool { syncedRepo != nil || Brain.repoShapeOK(repo) }
    /// Typed, but not as owner/name or a URL.
    private var repoMisshaped: Bool { !repo.trimmingCharacters(in: .whitespaces).isEmpty && !Brain.repoShapeOK(repo) }
    private var blocker: String? { Brain.setupBlocker(signedIn: signedIn, hasRepo: hasRepo, hasFolder: !folder.isEmpty) }

    var body: some View {
        Section {
            HStack(spacing: 6) {
                Text("Keep an Obsidian vault in a private GitHub repository, synced on every machine.")
                    .foregroundStyle(.secondary)
                Link("How it works", destination: Brain.guideURL)
            }
        }
        Section {
            if signedIn {
                LabeledContent("Signed in through") { Text(Brain.authLabel(status.auth)).foregroundStyle(.secondary) }
            } else {
                BrainSignInOptions(brain: brain)
            }
        } header: { StepHeader(title: "GitHub sign-in", done: signedIn) }
        Section {
            if let syncedRepo {
                LabeledContent {
                    Text(Brain.repoName(syncedRepo)).monospaced().textSelection(.enabled)
                } label: {
                    Text("Repository")
                    Text("From your other machines.")
                }
            } else {
                SettingRow("Repository",
                           caption: repoMisshaped ? "Use owner/name, for example you/second-brain." : "A private repository, created empty on GitHub first.",
                           width: 240) {
                    HStack(spacing: 8) {
                        TextField("Repository", text: $repo, prompt: Text("owner/name")).labelsHidden()
                        Button("Create on GitHub") { NSWorkspace.shared.open(Brain.newRepoURL) }
                            .buttonStyle(.glass)
                    }
                }
            }
        } header: { StepHeader(title: "Repository", done: hasRepo) }
        Section {
            LabeledContent {
                HStack(spacing: 8) {
                    // Empty until a folder is chosen: HaryX never suggests a path.
                    Text(folder.isEmpty ? "No folder chosen" : folder)
                        .foregroundStyle(folder.isEmpty ? .tertiary : .primary)
                        .lineLimit(1).truncationMode(.middle)
                        .help(folder)
                    Button("Choose folder…", action: chooseFolder).buttonStyle(.glass)
                }
            } label: {
                Text("Folder")
                Text("A folder of notes is pushed as it is; an empty folder gets the repository's notes.")
            }
        } header: { StepHeader(title: "Folder", done: !folder.isEmpty) }
        Section {
            SettingActions {
                Button {
                    Task { await brain.setUp(folder: folder, repo: syncedRepo == nil ? repo.trimmingCharacters(in: .whitespaces) : nil) }
                } label: {
                    if brain.running == .setUp {
                        HStack(spacing: 6) { ProgressView().controlSize(.small); Text("Setting up…") }
                    } else {
                        Text("Set up")
                    }
                }
                .buttonStyle(.glassProminent)
                .disabled(blocker != nil || brain.running != nil)
                if let blocker, brain.running == nil {
                    Text(blocker).font(.caption).foregroundStyle(.secondary)
                }
            }
            if let error = brain.actionError {
                Text(error).font(.callout).foregroundStyle(Brand.limit).textSelection(.enabled)
            }
        }
    }

    private func chooseFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = "Choose"
        NSApp.activate()
        guard panel.runModal() == .OK, let url = panel.url else { return }
        folder = url.path
    }
}

/// A setup step's heading, with a quiet checkmark once the step is done (secondary, not cyan:
/// done is not live).
struct StepHeader: View {
    let title: String
    let done: Bool

    var body: some View {
        HStack(spacing: 6) {
            Text(title)
            if done {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(.secondary)
                    .accessibilityLabel("Done")
            }
        }
    }
}
