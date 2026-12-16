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
        // Reads now and every 30 s while the page is on screen, and again whenever the app comes
        // forward (a sign-in done in Terminal shows at once).
        .task { await brain.poll() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await brain.reload() }
        }
    }
}

private struct SecondBrainConfigured: View {
    let brain: BrainModel
    let status: BrainStatus
    @State private var confirmingDisconnect = false

    var body: some View {
        Section { header }
        if !status.conflicts.isEmpty, let path = status.path {
            Section { BrainConflictsBlock(vault: path, status: status) }
        }
        if let error = status.error {
            Section { BrainErrorBlock(brain: brain, error: error, failedSyncs: status.failedSyncs) }
        }
        if !status.allSkippedFiles.isEmpty, let path = status.path {
            Section { BrainSkippedBlock(vault: path, files: status.allSkippedFiles) }
        }
        Section("Sync") { sync }
        Section("Connections") { SecondBrainConnections(brain: brain, status: status) }
        Section {
            SecondBrainWorkflows(brain: brain, status: status)
        } header: { Text("Workflows") } footer: { Text(BrainWorkflow.intro) }
        Section("Vault") { vault }
        Section("AI agents") { agents }
    }

    /// The state once, in the chip; beside it only times and counts. Open in Obsidian is the
    /// page's one prominent button.
    private var header: some View {
        HStack(alignment: .center, spacing: 12) {
            BrainStateChip(state: status.state)
            VStack(alignment: .leading, spacing: 2) {
                Text(Brain.syncPhrase(status))
                Text(Brain.readingCaption(status)).font(.caption).foregroundStyle(.secondary)
            }
            .help(status.lastSyncAt?.formatted(date: .abbreviated, time: .standard) ?? "No sync yet")
            Spacer(minLength: 8)
            // The hint sits under the button it is about, inside the header row.
            VStack(alignment: .trailing, spacing: 4) {
                Button(status.obsidian == "not-installed" ? "Get Obsidian" : "Open in Obsidian") { Task { await brain.open() } }
                    .buttonStyle(.glassProminent)
                    .disabled(brain.running != nil)
                if status.obsidian == "not-registered" {
                    Text("Obsidian doesn't know this vault yet: choose \(Text("Open folder as vault").bold()) and pick the folder.")
                        .font(.caption).foregroundStyle(.secondary)
                        .multilineTextAlignment(.trailing)
                        .frame(maxWidth: 320, alignment: .trailing)
                }
            }
        }
    }

    @ViewBuilder private var sync: some View {
        // Act only on a real change: these switches install a background job and link skills.
        Toggle(isOn: Binding(get: { status.scheduleOn }, set: { on in
            guard on != status.scheduleOn else { return }
            Task { await brain.setSchedule(on) }
        })) {
            Text("Background sync")
            Text("Every 2 minutes, also when the app is closed.")
        }
        .disabled(brain.running != nil)
        // Pausing is a CLI matter (`haryx brain pause`); the switch above is the everyday control.
        // A paused vault offers only the way back.
        SettingActions {
            if status.isPaused {
                Button("Resume") { Task { await brain.setPaused(false) } }
                    .buttonStyle(.glass)
                    .disabled(brain.running != nil)
            } else {
                BrainSyncButton(brain: brain)
            }
        }
        if let error = brain.actionError {
            Text(error).font(.callout).foregroundStyle(Brand.limit).textSelection(.enabled)
        }
    }

    @ViewBuilder private var vault: some View {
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
            let name = status.repo.map(Brain.repoName) ?? ""
            if let repo = status.repo, let url = Brain.repoWebURL(repo) {
                Link(name, destination: url).help(url.absoluteString)
            } else {
                Text(name).lineLimit(1).truncationMode(.middle).textSelection(.enabled).help(status.repo ?? "")
            }
        }
        LabeledContent("Signed in through") { Text(Brain.authLabel(status.auth)).foregroundStyle(.secondary) }
        // The error block already offers the ways in when sign-in is what failed.
        if status.auth == "none", status.error?.kind != "auth" { BrainSignInOptions(brain: brain) }
        LabeledContent("Attachments") { Text(Brain.lfsText(status.lfsBytes)).foregroundStyle(.secondary) }
        SettingActions {
            Button("Change folder…", action: chooseNewFolder).buttonStyle(.glass)
                .disabled(brain.running != nil)
            Text("An empty folder, or a copy of this vault.").font(.caption).foregroundStyle(.secondary)
        } destructive: {
            Button("Disconnect this Mac") { confirmingDisconnect = true }
                .buttonStyle(.destructive)
                .disabled(brain.running != nil)
        }
        .confirmationDialog("Disconnect this Mac from the second brain?", isPresented: $confirmingDisconnect) {
            Button("Disconnect", role: .destructive) { Task { await brain.disconnect() } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Background sync stops and your AI agents are unlinked. The notes stay in \(status.path ?? "their folder"); nothing changes on GitHub or on your other machines.")
        }
    }

    @ViewBuilder private var agents: some View {
        Toggle(isOn: Binding(get: { status.agentsOn }, set: { on in
            guard on != status.agentsOn else { return }
            Task { await brain.setAgents(on) }
        })) {
            Text("Link AI agents")
            Text(status.agentsOn ? Brain.agentsCaption(status.agentsLinked) : "Tells your AI agents where the vault is and how to write to it.")
                .help(status.agentsLinked.map(Brain.agentName).joined(separator: ", "))
        }
        .disabled(brain.running != nil)
        ForEach(status.agentsSkipped, id: \.agent) { skipped in
            Text(Brain.skippedLine(skipped)).font(.caption).foregroundStyle(.tertiary)
        }
    }

    private func chooseNewFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = "Use This Folder"
        panel.message = "Choose an empty folder, or a copy of the vault."
        NSApp.activate()
        guard panel.runModal() == .OK, let url = panel.url else { return }
        Task { await brain.move(to: url.path) }
    }
}
