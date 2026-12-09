import AppKit
import HaryXCore
import SwiftUI

/// Previews `haryx ai profile agents share` (a dry run), lets the user tick lines, and applies the
/// ticked ones. Replacements start unticked; skips cannot be ticked and say why.
struct AgentShareSheet: View {
    @Environment(AppStore.self) private var store
    let request: AgentShareRequest
    let model: AgentInventoryModel
    let close: () -> Void
    @State private var plan: AgentSharePlan?
    @State private var error: String?
    @State private var ticked: Set<String> = []
    @State private var working = false

    private var agent: String { model.inventory?.agentName(request.to) ?? request.to }

    var body: some View {
        SheetFrame(title: "Share with \(agent)", working: working, primary: "Share \(ticked.count)",
                   canSubmit: plan != nil && error == nil && !ticked.isEmpty, close: close, submit: apply) {
            Form { content }.formStyle(.grouped)
        }
        .task { await load() }
    }

    @ViewBuilder private var content: some View {
        if let error {
            Section {
                Label(error, systemImage: "exclamationmark.triangle").foregroundStyle(Brand.limit)
                    .fixedSize(horizontal: false, vertical: true)
                Button("Retry") { Task { await load() } }.buttonStyle(.glass)
            }
        } else if let plan {
            if plan.actions.isEmpty {
                Section { Text("Nothing to share: \(agent) already has it all.").foregroundStyle(.secondary) }
            }
            group(plan, "To add", ["link", "copy", "add"])
            group(plan, "Replace (unticked until you choose)", ["replace"])
            group(plan, "Skipped", ["skip"])
            if !plan.actions.isEmpty {
                Section {
                    Text("A backup is made first; Undo restores it.").font(.caption).foregroundStyle(.secondary)
                }
            }
        } else {
            Section {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("Working out what \(agent) lacks…").foregroundStyle(.secondary)
                }
            }
        }
    }

    @ViewBuilder private func group(_ plan: AgentSharePlan, _ title: String, _ kinds: Set<String>) -> some View {
        let actions = plan.actions.filter { kinds.contains($0.action) }
        if !actions.isEmpty {
            Section("\(title) · \(actions.count)") {
                ForEach(actions) { action in
                    if action.isSelectable {
                        Toggle(isOn: tick(action.id)) { AgentShareActionText(action: action) }
                            .toggleStyle(.checkbox)
                    } else {
                        AgentShareActionText(action: action).padding(.leading, 20)
                    }
                }
            }
        }
    }

    private func tick(_ id: String) -> Binding<Bool> {
        Binding(get: { ticked.contains(id) },
                set: { ticked = $0 ? ticked.union([id]) : ticked.subtracting([id]) })
    }

    private func load() async {
        guard let cli = store.cli else { return }
        plan = nil
        error = nil
        do {
            let p = try await cli.json(AgentSharePlan.self, ProfileArgs.sharePreview(request), decoder: ProfileJSON.decoder)
            plan = p
            ticked = p.defaultTicks(for: request)
        } catch { self.error = error.localizedDescription }
    }

    private func apply() async {
        guard let cli = store.cli, let plan else { return }
        working = true
        defer { working = false }
        do {
            // A partial failure still answers with JSON (`failed`), so it lands in the notice, not here.
            let done = try await cli.json(AgentSharePlan.self, ProfileArgs.shareApply(plan.applyRequest(request, ticked: ticked)),
                                          decoder: ProfileJSON.decoder)
            model.shared = done
            close()
            await model.load(cli)
        } catch { self.error = error.localizedDescription }
    }
}

/// One line of the preview: name and kind, the action in words, the secret warning, notes, and for a
/// skip with a block to paste, the block with a Copy button.
private struct AgentShareActionText: View {
    let action: AgentSharePlan.Action

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Text(action.name).font(.body.monospaced()).lineLimit(1).truncationMode(.middle)
                Text(AgentInventory.kindName(action.kind)).font(.caption).foregroundStyle(.secondary)
            }
            Text(action.words).font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let secret = action.secretText {
                Label(secret, systemImage: "key.horizontal").font(.caption).foregroundStyle(Brand.warn)
            }
            ForEach(action.shownNotes, id: \.self) { note in
                Text(note).font(.caption).foregroundStyle(.secondary)
            }
            if let snippet = action.snippet { SnippetBlock(text: snippet) }
        }
        .padding(.vertical, 2)
    }
}

private struct SnippetBlock: View {
    let text: String

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            Text(text).font(.caption.monospaced()).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
                .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 6))
            Button("Copy") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            }
            .buttonStyle(.glass).controlSize(.small)
            .accessibilityLabel("Copy the block to paste")
        }
    }
}
