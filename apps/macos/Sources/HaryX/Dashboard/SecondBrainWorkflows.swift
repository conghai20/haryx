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

    var body: some View {
        content
            // Reads when the page appears and after every sync (the time of the last one changes).
            .task(id: status.lastSyncAt) { await brain.loadWorkflows() }
            .sheet(isPresented: $creating) { BrainWorkflowCreateSheet(brain: brain, status: status) }
            .sheet(item: $reviewing) { w in BrainWorkflowSheet(brain: brain, workflow: w) }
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
            if list.workflows.isEmpty {
                Text("No workflows yet. Add a preset, or write one in _workflows/ in your vault.")
                    .foregroundStyle(.secondary)
            }
            ForEach(list.workflows) { row($0) }
            let presets = list.presets.filter { !$0.added }
            if list.providers.contains(where: \.ready) || !presets.isEmpty {
                SettingActions {
                    if list.providers.contains(where: \.ready) {
                        Button("Create with AI…") { creating = true }.buttonStyle(.glass).disabled(brain.running != nil)
                    }
                    if !presets.isEmpty {
                        Menu("Add preset") {
                            ForEach(presets) { p in
                                Button(p.title) { Task { await brain.addPreset(p.name) } }.help(p.description)
                            }
                        }
                        .disabled(brain.running != nil)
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

    private func row(_ w: BrainWorkflows.Workflow) -> some View {
        LabeledContent {
            HStack(spacing: 8) {
                PlanBadge(text: BrainWorkflow.stateWord(w.state), tint: tint(w.state))
                    .font(.caption.weight(.semibold))
                if w.state != "invalid" {
                    Text(BrainWorkflow.agentsLine(w)).font(.caption).foregroundStyle(.secondary)
                }
                if w.state == "not-applied" { Button("Apply…") { reviewing = w }.buttonStyle(.glass).disabled(brain.running != nil) }
                if w.state == "changed" { Button("Review…") { reviewing = w }.buttonStyle(.glass).disabled(brain.running != nil) }
                menu(w)
            }
        } label: {
            Text(w.name)
            Text(w.state == "invalid" ? (w.problem ?? "") : (w.description ?? ""))
                .foregroundStyle(w.state == "invalid" ? AnyShapeStyle(Brand.limit) : AnyShapeStyle(.secondary))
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
            .disabled(brain.running != nil)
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
                BrainWorkflowText(text: text.isEmpty ? "No changes." : text)
            } else {
                ProgressView().frame(maxWidth: .infinity, minHeight: 320)
            }
            if let error = brain.actionError { Text(error).font(.caption).foregroundStyle(Brand.limit).textSelection(.enabled) }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Apply") {
                    guard let sha = workflow.sha256 else { return }
                    Task { if await brain.applyWorkflow(workflow.name, sha: sha) { dismiss() } }
                }
                .keyboardShortcut(.defaultAction)
                .buttonStyle(.glassProminent)
                .disabled(text == nil || workflow.sha256 == nil || brain.running != nil)
            }
        }
        .padding(20)
        .frame(width: 560)
        .task {
            brain.actionError = nil
            switch await brain.workflowDiff(workflow.name) {
            case .success(let t): text = t
            case .failure(let f): loadError = f.message
            }
        }
    }
}

/// The text a workflow sheet shows: scrollable, monospaced, selectable.
struct BrainWorkflowText: View {
    let text: String

    var body: some View {
        ScrollView {
            Text(text)
                .font(.callout.monospaced()).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading).padding(8)
        }
        .frame(height: 320)
        .background(.quaternary.opacity(0.4), in: .rect(cornerRadius: 6))
    }
}
