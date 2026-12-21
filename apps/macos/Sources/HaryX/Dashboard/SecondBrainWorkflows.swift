import AppKit
import HaryXCore
import SwiftUI

/// The Second brain page's Workflows group: the instructions in the vault's `_workflows/`, each
/// approved here before this Mac's AI agents follow it.
struct SecondBrainWorkflows: View {
    let brain: BrainModel
    let status: BrainStatus
    @State private var reviewing: BrainWorkflows.Workflow?
    @State private var deleting: BrainWorkflows.Workflow?
    @State private var creating = false
    @State private var scheduling: BrainWorkflows.Workflow?

    var body: some View {
        content
            // Reads when the page appears and after every sync (the time of the last one changes).
            .task(id: status.lastSyncAt) { await brain.loadWorkflows() }
            .sheet(isPresented: $creating) { BrainWorkflowCreateSheet(brain: brain, status: status) }
            .sheet(item: $reviewing) { w in BrainWorkflowSheet(brain: brain, workflow: w) }
            .sheet(item: $scheduling) { w in
                BrainWorkflowScheduleSheet(brain: brain, workflow: w, providers: brain.workflows?.providers ?? [])
            }
            .confirmationDialog(
                "Delete \(deleting?.name ?? "")?",
                isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                presenting: deleting
            ) { w in
                Button("Delete", role: .destructive) { Task { await brain.removeWorkflow(w.name, delete: true) } }
                Button("Cancel", role: .cancel) {}
            } message: { _ in
                Text("It is deleted from the vault and so from every machine. This cannot be undone.")
            }
    }

    @ViewBuilder private var content: some View {
        if let list = brain.workflows {
            let presets = list.presets.filter { !$0.added }
            if list.workflows.isEmpty {
                if let first = presets.first {
                    LabeledContent {
                        Button("Add \(first.title)") { Task { await brain.addPreset(first.name) } }
                            .buttonStyle(.glass).disabled(busy).help(busyHelp ?? first.description)
                    } label: {
                        Text("No workflows yet")
                        Text(BrainWorkflow.emptyCaption(first))
                    }
                } else {
                    Text("No workflows yet. Create one with AI, or write one in _workflows/ in your vault.")
                        .foregroundStyle(.secondary)
                }
            }
            ForEach(list.workflows) { row($0, providers: list.providers) }
            runNotes(list)
            if let error = brain.workflowActionError {
                Label(error, systemImage: "exclamationmark.triangle.fill")
                    .font(.caption).foregroundStyle(Brand.limit).textSelection(.enabled)
            }
            // The empty row already offers the first preset; the menu is for the rest.
            let menuPresets = list.workflows.isEmpty ? Array(presets.dropFirst()) : presets
            if list.providers.contains(where: \.ready) || !menuPresets.isEmpty {
                SettingActions {
                    if !menuPresets.isEmpty {
                        Menu("Add preset") {
                            ForEach(menuPresets) { p in
                                Button(p.title) { Task { await brain.addPreset(p.name) } }.help(p.description)
                            }
                        }
                        .fixedSize()
                        .disabled(busy).help(busyHelp ?? "Add a workflow HaryX ships")
                    }
                    if list.providers.contains(where: \.ready) {
                        Button("Create with AI…") { creating = true }
                            .buttonStyle(.glass).disabled(busy).help(busyHelp ?? "Draft a workflow from a description")
                    }
                }
            }
            if !list.providers.contains(where: \.ready) {
                Text("Create with AI needs Claude Code or Codex on this Mac.").font(.caption).foregroundStyle(.secondary)
            }
        } else if let error = brain.workflowsError {
            Label("Workflows could not be read: \(error)", systemImage: "exclamationmark.triangle")
                .foregroundStyle(.secondary)
        } else {
            // Never empty: the `.task` that loads the list runs only once something is on screen.
            Text("Loading workflows…").foregroundStyle(.secondary)
        }
    }

    private var busy: Bool { brain.running != nil }
    /// Why the controls are disabled, while they are.
    private var busyHelp: String? { busy ? "Wait for the current task to finish" : nil }

    /// Under the rows, once there is an applied workflow: what a run does, and when scheduled runs
    /// cannot happen.
    @ViewBuilder private func runNotes(_ list: BrainWorkflows) -> some View {
        if list.workflows.contains(where: { $0.state == "applied" }) {
            Text(BrainWorkflowSchedule.explanation).font(.caption).foregroundStyle(.secondary)
        }
        if list.workflows.contains(where: { $0.schedule != nil }) && !status.scheduleOn {
            Label(BrainWorkflowSchedule.needsBackgroundSync, systemImage: "exclamationmark.triangle")
                .font(.caption).foregroundStyle(Brand.warn)
        }
    }

    private func row(_ w: BrainWorkflows.Workflow, providers: [BrainWorkflows.Provider]) -> some View {
        LabeledContent {
            HStack(spacing: 8) {
                PlanBadge(text: BrainWorkflow.stateWord(w.state), tint: tint(w.state))
                    .font(.caption.weight(.semibold))
                if w.state != "invalid" && w.state != "not-applied" {
                    Text(BrainWorkflow.agentsLine(w)).font(.caption).foregroundStyle(.secondary)
                        .help(BrainWorkflow.agentsHelp(w))
                }
                if w.state == "not-applied" { Button("Apply…") { reviewing = w }.buttonStyle(.glass).disabled(busy).help(busyHelp ?? "Read it, then give it to this Mac's agents") }
                if w.state == "changed" { Button("Review…") { reviewing = w }.buttonStyle(.glass).disabled(busy).help(busyHelp ?? "See what changed, then apply it") }
                if w.state == "applied" {
                    BrainWorkflowRunButton(brain: brain, workflow: w, providers: providers)
                    Button("Schedule…") { scheduling = w }.buttonStyle(.glass).disabled(busy)
                        .help(busyHelp ?? "Run it by itself on this Mac, during the background sync")
                }
                menu(w)
            }
        } label: {
            Text(w.name)
            // The pill carries the warning; the problem reads as an ordinary caption.
            Text(w.state == "invalid" ? (w.problem ?? "") : (w.description ?? ""))
            if w.state == "applied" { BrainWorkflowRunStatus(brain: brain, workflow: w, providers: providers) }
        }
    }

    private func menu(_ w: BrainWorkflows.Workflow) -> some View {
        Menu {
            // A note link only opens in a vault Obsidian already knows.
            if status.obsidian == "registered", let vault = status.path {
                Button("Open in Obsidian") {
                    if let url = Brain.obsidianURL(vault: vault, note: BrainWorkflow.notePath(w.name)) { NSWorkspace.shared.open(url) }
                }
            }
            if w.state == "applied" || w.state == "changed" {
                Button("Remove from this Mac's agents") { Task { await brain.removeWorkflow(w.name, delete: false) } }
            }
            Button("Delete…", role: .destructive) { deleting = w }
        } label: { Image(systemName: "ellipsis") }
            .menuStyle(.borderlessButton)
            .fixedSize()
            .disabled(busy)
            .accessibilityLabel("More for \(w.name)")
            .help(busyHelp ?? "More for \(w.name)")
    }

    private func tint(_ state: String) -> Color {
        switch state {
        case "applied": Brand.cyanText
        case "changed": Brand.warn
        case "invalid": Brand.limit
        default: .secondary
        }
    }
}

/// What the user is about to approve, in full, and Apply with the hash of exactly that text.
private struct BrainWorkflowSheet: View {
    let brain: BrainModel
    let workflow: BrainWorkflows.Workflow
    @Environment(\.dismiss) private var dismiss
    @State private var text: String?
    @State private var loadError: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(BrainWorkflow.sheetTitle(changed: workflow.state == "changed")).font(.headline)
            Text(workflow.name).font(.callout.monospaced()).foregroundStyle(.secondary)
            if let loadError {
                Text(loadError).foregroundStyle(Brand.limit).textSelection(.enabled)
            } else if let text {
                if text.isEmpty {
                    Text("No changes since it was applied here.").foregroundStyle(.secondary)
                } else {
                    BrainWorkflowText(text: text, isDiff: workflow.state == "changed")
                }
            } else {
                ProgressView().frame(maxWidth: .infinity, minHeight: 320)
            }
            if let error = brain.workflowActionError { Text(error).font(.caption).foregroundStyle(Brand.limit).textSelection(.enabled) }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Apply") {
                    guard let sha = workflow.sha256 else { return }
                    Task { if await brain.applyWorkflow(workflow.name, sha: sha) { dismiss() } }
                }
                .keyboardShortcut(.defaultAction)
                .buttonStyle(.glassProminent)
                .disabled(text?.isEmpty ?? true || workflow.sha256 == nil || brain.running != nil)
            }
        }
        .padding(20)
        .frame(width: 560)
        .task {
            brain.workflowActionError = nil
            switch await brain.workflowDiff(workflow.name) {
            case .success(let t): text = t
            case .failure(let f): loadError = f.message
            }
        }
    }
}

/// The text a workflow sheet shows: scrollable, monospaced, selectable. As a diff, removed lines
/// are struck through in secondary and added lines are semibold, so the change reads without colour.
struct BrainWorkflowText: View {
    let text: String
    var isDiff = false

    var body: some View {
        ScrollView {
            styled
                .font(.callout.monospaced()).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading).padding(8)
        }
        .frame(height: 320)
        .background(.quaternary.opacity(0.4), in: .rect(cornerRadius: 6))
    }

    private var styled: Text {
        guard isDiff else { return Text(text) }
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        return lines.enumerated().reduce(Text("")) { joined, item in
            let (i, line) = item
            let piece: Text = if line.hasPrefix("-") {
                Text(line).strikethrough().foregroundStyle(.secondary)
            } else if line.hasPrefix("+") {
                Text(line).fontWeight(.semibold)
            } else {
                Text(line).foregroundStyle(.secondary)
            }
            return i == 0 ? piece : joined + Text("\n") + piece
        }
    }
}
