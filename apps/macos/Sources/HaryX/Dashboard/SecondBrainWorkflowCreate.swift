import AppKit
import HaryXCore
import SwiftUI

/// Create with AI: a provider drafts `_workflows/<name>/SKILL.md` from a description. The draft is
/// not applied until the user presses Apply on the text shown here.
struct BrainWorkflowCreateSheet: View {
    let brain: BrainModel
    let status: BrainStatus
    @Environment(\.dismiss) private var dismiss
    @State private var providerID = ""
    @State private var name = ""
    @State private var description = ""
    @State private var replace = false
    @State private var generating: Task<Void, Never>?
    @State private var error: String?
    @State private var draft: Draft?

    private struct Draft { let generated: BrainWorkflowGenerated; let text: String }

    private var list: BrainWorkflows? { brain.workflows }
    private var ready: [BrainWorkflows.Provider] { list?.providers.filter(\.ready) ?? [] }
    private var provider: BrainWorkflows.Provider? { ready.first { $0.id == providerID } ?? ready.first }
    private var nameTaken: Bool { list?.workflows.contains { $0.name == name } ?? false }
    private var nameOK: Bool { BrainWorkflow.validName(name) }
    private var canGenerate: Bool {
        provider != nil && nameOK && BrainWorkflow.validDescription(description) && (!nameTaken || replace)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Create a workflow with AI").font(.headline)
            if let draft { draftView(draft) } else if generating != nil { progress } else { form }
            if let error { Text(error).font(.caption).foregroundStyle(Brand.limit).textSelection(.enabled) }
        }
        .padding(20)
        .frame(width: 560)
        .onAppear { brain.actionError = nil }
        // Closing the sheet mid-run must end the provider too.
        .onDisappear { generating?.cancel() }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 10) {
            Picker("Provider", selection: Binding(get: { provider?.id ?? "" }, set: { providerID = $0 })) {
                ForEach(ready) { Text($0.title).tag($0.id) }
            }
            TextField("Name", text: $name, prompt: Text("podcast-actions"))
                .font(.body.monospaced())
            if !name.isEmpty && !nameOK {
                Text("Use lowercase letters, digits and dashes, 1 to 64 characters, not starting with a dash.")
                    .font(.caption).foregroundStyle(Brand.limit)
            } else if nameTaken {
                Text("A workflow with this name exists").font(.caption).foregroundStyle(Brand.warn)
                Toggle("Replace it", isOn: $replace)
            }
            TextEditor(text: $description)
                .font(.body)
                .frame(height: 110)
                .overlay(alignment: .topLeading) {
                    if description.isEmpty {
                        Text("For each podcast I paste, list three actions and link the concepts they touch")
                            .foregroundStyle(.tertiary).padding(.top, 8).padding(.leading, 5).allowsHitTesting(false)
                    }
                }
                .background(.quaternary.opacity(0.4), in: .rect(cornerRadius: 6))
            if description.count > BrainWorkflow.descriptionLimit {
                Text("At most \(BrainWorkflow.descriptionLimit) characters.").font(.caption).foregroundStyle(Brand.limit)
            }
            Text(BrainWorkflow.privacyNotice(provider?.title ?? "The provider")).font(.caption).foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Generate", action: generate).buttonStyle(.glassProminent).disabled(!canGenerate)
            }
        }
    }

    private var progress: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Drafting… this can take a few minutes").foregroundStyle(.secondary)
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { generating?.cancel() }.keyboardShortcut(.cancelAction)
            }
        }
    }

    @ViewBuilder private func draftView(_ d: Draft) -> some View {
        Text(d.generated.name).font(.callout.monospaced()).foregroundStyle(.secondary)
        BrainWorkflowText(text: d.text)
        HStack {
            Button("Discard", role: .destructive) {
                Task { await brain.discardWorkflow(d.generated.name); dismiss() }
            }
            Spacer()
            if status.obsidian == "registered", let vault = status.path {
                Button("Edit in Obsidian") {
                    if let url = Brain.obsidianURL(vault: vault, note: BrainWorkflow.notePath(d.generated.name)) { NSWorkspace.shared.open(url) }
                }
            }
            Button("Apply") {
                guard let sha = d.generated.workflow.sha256 else { return }
                Task { if await brain.applyWorkflow(d.generated.name, sha: sha) { dismiss() } else { error = brain.actionError } }
            }
            .buttonStyle(.glassProminent)
            .disabled(d.generated.workflow.sha256 == nil || brain.running != nil)
        }
    }

    private func generate() {
        guard let provider else { return }
        error = nil
        let (name, text, replace) = (name, description.trimmingCharacters(in: .whitespacesAndNewlines), replace)
        generating = Task {
            let result = await brain.generateWorkflow(provider: provider.id, name: name, description: text, replace: replace)
            // Cancelled: back to the form with the inputs as they were.
            guard !Task.isCancelled else { generating = nil; return }
            switch result {
            case .failure(let f): error = f.message
            case .success(let g):
                switch await brain.workflowDiff(g.name) {
                case .success(let t): draft = Draft(generated: g, text: t)
                case .failure(let f): error = f.message
                }
            }
            generating = nil
        }
    }
}
