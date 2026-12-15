import HaryXCore
import SwiftUI

struct SkillSheet: View {
    enum Mode: Identifiable {
        case install, adopt(AgentInventory.Item), remove(AgentInventory.Item)
        var id: String {
            switch self {
            case .install: "Install skill"
            case .adopt(let item): "Set source for " + item.name
            case .remove(let item): "Remove " + item.name + "?"
            }
        }
    }
    struct Comparison: Decodable, Sendable { let same: Bool }
    let mode: Mode
    let model: AgentInventoryModel
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var source = ""
    @State private var names = ""
    @State private var chosen = Set<String>()
    @State private var comparison: Comparison?
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(mode.id).font(.headline)
            switch mode {
            case .remove(let item):
                Text("This removes the skill from " + item.agents.map { model.inventory?.agentName($0.agent) ?? $0.agent }.joined(separator: ", ") + ".")
            case .install, .adopt:
                TextField("Source", text: $source, prompt: Text("owner/repo or HTTPS URL"))
                    .disabled(busy).onChange(of: source) { comparison = nil; error = nil }
                if case .install = mode {
                    TextField("Skill names (comma separated, blank for all)", text: $names)
                    ForEach(model.inventory?.agents ?? []) { agent in
                        Toggle(agent.name, isOn: Binding(get: { chosen.contains(agent.id) }, set: { on in
                            if on { chosen.insert(agent.id) } else { chosen.remove(agent.id) }
                        }))
                    }
                }
                if let comparison {
                    Text(comparison.same ? "The repo’s copy matches yours." : "The repo’s copy differs from yours. Adopting replaces your changes. The install window will show where HaryX saved your backup.")
                }
            }
            if let error { Text(error).foregroundStyle(.red).textSelection(.enabled) }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                switch mode {
                case .install:
                    Button("Install") {
                        run(.install(source, names.split { $0 == "," || $0.isWhitespace }.map(String.init), chosen.sorted()))
                    }.disabled(chosen.isEmpty || source.isEmpty)
                case .remove(let item):
                    Button("Remove", role: .destructive) { run(.remove(item.name)) }
                case .adopt(let item):
                    Button(busy ? "Checking…" : comparison == nil ? "Compare" : "Adopt") {
                        if comparison != nil { run(.adopt(item.name, source, preview: false)) }
                        else { Task { await compare(item.name) } }
                    }.disabled(busy || source.isEmpty)
                }
            }
        }
        .textFieldStyle(.roundedBorder).padding(24).frame(width: 460)
        .onAppear {
            chosen = Set(model.inventory?.agents.map(\.id) ?? [])
            if case .adopt(let item) = mode { source = item.sourceHint ?? "" }
        }
    }

    private func compare(_ name: String) async {
        busy = true
        error = nil
        defer { busy = false }
        do {
            guard let cli = store.cli else { throw CLIError.notFound }
            comparison = try await cli.json(Comparison.self, SkillAction.adopt(name, source, preview: true).arguments, decoder: ProfileJSON.decoder)
        } catch { self.error = error.localizedDescription }
    }

    private func run(_ action: SkillAction) {
        dismiss()
        store.install(.skill(action)) { await model.load(store.cli) }
    }
}
