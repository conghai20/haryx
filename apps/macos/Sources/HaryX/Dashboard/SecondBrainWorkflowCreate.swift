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
    @State private var startedAt = Date()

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
        .onAppear { brain.workflowActionError = nil }
        // Closing the sheet mid-run must end the provider too.
        .onDisappear { generating?.cancel() }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 10) {
            // Labels in the leading column, as a macOS form lays them out.
            Form {
                Picker("Provider", selection: Binding(get: { provider?.id ?? "" }, set: { providerID = $0 })) {
                    ForEach(ready) { Text($0.title).tag($0.id) }
                }
                .fixedSize()
                // The name is a folder name, so the field is monospaced; its label is not.
                TextField(text: $name, prompt: Text("podcast-actions").font(.body.monospaced())) {
                    Text("Name").font(.body)
                }
                .font(.body.monospaced())
                if !name.isEmpty && !nameOK {
                    LabeledContent("") {
                        Text("Use lowercase letters, digits and dashes, 1 to 64 characters, not starting with a dash.")
                            .font(.caption).foregroundStyle(Brand.limit)
                    }
                } else if nameTaken {
                    LabeledContent("") {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("A workflow with this name exists").font(.caption).foregroundStyle(Brand.warn)
                            Toggle("Replace it", isOn: $replace)
                        }
                    }
                }
                LabeledContent("Description") {
                    // Framed like the Name field above it: same edge, fill and border.
                    TextEditor(text: $description)
                        .font(.body)
                        .scrollContentBackground(.hidden)
                        .scrollIndicators(description.isEmpty ? .hidden : .automatic)
                        .padding(.horizontal, 2)
                        .padding(.vertical, 5)
                        .frame(height: 110)
                        .background(Color(nsColor: .textBackgroundColor), in: .rect(cornerRadius: 6))
                        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(.separator))
                        .overlay(alignment: .topLeading) {
                            if description.isEmpty {
                                Text("For each podcast I paste, list three actions and link the concepts they touch")
                                    .foregroundStyle(.tertiary).padding(.top, 5).padding(.leading, 7).allowsHitTesting(false)
                            }
                        }
                        // The label sits on the editor's first line, as it does beside a field.
                        .alignmentGuide(.firstTextBaseline) { _ in 18 }
                        .accessibilityLabel("Description")
                }
                if description.count > BrainWorkflow.descriptionLimit {
                    LabeledContent("") {
                        Text("At most \(BrainWorkflow.descriptionLimit) characters.").font(.caption).foregroundStyle(Brand.limit)
                    }
                }
            }
            .formStyle(.columns)
            Text(BrainWorkflow.privacyNotice(provider?.title ?? "The provider")).font(.caption).foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                // Return in the Name field generates; Return in the description is a new line.
                Button("Generate", action: generate)
                    .buttonStyle(.glassProminent).keyboardShortcut(.defaultAction).disabled(!canGenerate)
            }
        }
    }

    private var progress: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                TimelineView(.periodic(from: startedAt, by: 1)) { context in
                    Text(BrainWorkflow.draftingLine(provider?.title ?? "The provider",
                                                    seconds: Int(context.date.timeIntervalSince(startedAt))))
                        .monospacedDigit().foregroundStyle(.secondary)
                }
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { generating?.cancel() }.keyboardShortcut(.cancelAction)
            }
        }
    }

    @ViewBuilder private func draftView(_ d: Draft) -> some View {
        Text(BrainWorkflow.draftTitle).font(.subheadline.weight(.semibold))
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
                Task { if await brain.applyWorkflow(d.generated.name, sha: sha) { dismiss() } else { error = brain.workflowActionError } }
            }
            .buttonStyle(.glassProminent)
            .disabled(d.generated.workflow.sha256 == nil || brain.running != nil)
        }
    }

    private func generate() {
        guard let provider else { return }
        error = nil
        startedAt = Date()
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
