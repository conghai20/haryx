import AppKit
import HaryXCore
import SwiftUI

/// Not set up on this Mac: a folder the user chooses (never suggested or pre-filled) and the
/// repository, or the repository another machine already uses.
struct SecondBrainSetup: View {
    let brain: BrainModel
    let status: BrainStatus
    @State private var folder = ""
    @State private var repo = ""

    /// The repository from another machine, when one arrived by sync.
    private var syncedRepo: String? { status.repo.flatMap { $0.isEmpty ? nil : $0 } }

    private var canSetUp: Bool {
        !folder.isEmpty && (syncedRepo != nil || !repo.trimmingCharacters(in: .whitespaces).isEmpty) && brain.running == nil
    }

    var body: some View {
        Section {
            Text("Keep an Obsidian vault in a private GitHub repository, synced on every machine.")
                .foregroundStyle(.secondary)
            if let syncedRepo {
                Text("Set up from \(Text(Brain.repoName(syncedRepo)).monospaced())").font(.headline)
            } else {
                SettingRow("Repository", width: 280) {
                    TextField("Repository", text: $repo, prompt: Text("owner/name"))
                }
            }
            LabeledContent("Folder") {
                HStack(spacing: 8) {
                    // Read-only, and empty until a folder is chosen: HaryX never suggests a path.
                    Text(folder)
                        .font(.callout.monospaced()).lineLimit(1).truncationMode(.middle)
                        .padding(.horizontal, 8).padding(.vertical, 4)
                        .frame(width: 280, alignment: .leading)
                        .background(.quaternary, in: .rect(cornerRadius: 6))
                        .help(folder)
                        .accessibilityLabel(folder.isEmpty ? "No folder chosen" : "Folder \(folder)")
                    Button("Choose folder…", action: chooseFolder).buttonStyle(.glass)
                }
            }
            VStack(alignment: .leading, spacing: 8) {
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
                .disabled(!canSetUp)
                if let error = brain.actionError {
                    Text(error).font(.callout).foregroundStyle(Brand.limit).textSelection(.enabled)
                }
            }
            if status.auth == "none" { BrainSignInOptions(brain: brain) }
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
