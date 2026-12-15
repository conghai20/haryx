import HaryXCore
import SwiftUI

/// The side panel for one row of the This machine table: where each agent gets the item from, its
/// status and, for an MCP server, its shape (names only, never values), then the copies not used.
/// An agent that lacks the item, or holds a different copy, gets a button that previews sharing it.
struct AgentItemInspector: View {
    let inventory: AgentInventory
    let item: AgentInventory.Item
    let model: AgentInventoryModel
    @Environment(AppStore.self) private var store
    let share: (AgentShareRequest) -> Void

    var body: some View {
        Form {
            Section {
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.name).font(.title3.weight(.semibold)).lineLimit(2).truncationMode(.middle)
                        .textSelection(.enabled)
                    Text(AgentInventory.kindName(item.kind)).foregroundStyle(.secondary)
                }
                if let origin = item.origin { LabeledContent("From", value: origin) }
                if item.kind == "skill", !item.agents.isEmpty,
                   item.agents.allSatisfy({ ["own", "shared"].contains($0.via) }) {
                    if let line = item.install {
                        Text("Install command").foregroundStyle(.secondary)
                        Text(line).font(.body.monospaced()).textSelection(.enabled)
                        HStack {
                            Button("Copy") {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(line, forType: .string)
                            }
                            Button("Update") {
                                store.install(.skill(.update(item.name))) { await model.load(store.cli) }
                            }
                            Button("Remove…", role: .destructive) { model.skillSheet = .remove(item) }
                        }
                    } else if item.origin == nil {
                        Text("No recorded source")
                        Button("Set source…") { model.skillSheet = .adopt(item) }
                    }
                }
                if let against = inventory.against, let summary = inventory.compareSummary(kind: item.kind, name: item.name) {
                    LabeledContent("Against \(against.profile)", value: summary)
                }
            }
            if item.agents.isEmpty, let against = inventory.against {
                Section { Text("Only in the saved profile \(against.profile); no agent on this Mac has it.").foregroundStyle(.secondary) }
            }
            ForEach(inventory.agents.filter { !lacking.contains($0) }) { agent in
                agentSection(agent)
            }
            if !lacking.isEmpty { lackingSection }
            if !item.shadowed.isEmpty {
                Section("Not used (an earlier copy wins)") {
                    ForEach(item.shadowed, id: \.self) { copy in
                        LabeledContent(inventory.agentName(copy.agent)) { path(copy.source) }
                    }
                }
            }
        }
        .formStyle(.grouped)
    }

    /// Agents with no copy and nothing to say against a compared profile: one line for all of them,
    /// rather than a "Does not have it" block each.
    private var lacking: [AgentInventory.Agent] {
        inventory.agents.filter { agent in
            !item.agents.contains { $0.agent == agent.id }
                && inventory.compareState(kind: item.kind, name: item.name, agent: agent.id) == nil
        }
    }

    @ViewBuilder private var lackingSection: some View {
        let addable = lacking.filter { AgentInventory.shareOffer(item, agent: $0.id) == .add }
        Section("Does not have it") {
            Text(ListFormatter.localizedString(byJoining: lacking.map(\.name))).foregroundStyle(.secondary)
            if !addable.isEmpty {
                Menu("Add to…") {
                    ForEach(addable) { agent in
                        Button("\(agent.name)…") {
                            share(AgentShareRequest(to: agent.id, kind: item.kind, names: [item.name]))
                        }
                    }
                }
                .fixedSize()
                .help("Preview giving one of these agents this \(AgentInventory.kindName(item.kind).lowercased())")
            }
        }
    }

    /// One agent's block: its copy (or that it has none), its compare state, and the share button.
    @ViewBuilder private func agentSection(_ agent: AgentInventory.Agent) -> some View {
        let entry = item.agents.first { $0.agent == agent.id }
        let offer = AgentInventory.shareOffer(item, agent: agent.id)
        let state = inventory.compareState(kind: item.kind, name: item.name, agent: agent.id)
        if entry != nil || offer != nil || state != nil {
            Section(agent.name) {
                if let entry { entryRows(entry) } else { Text("Does not have it").foregroundStyle(.secondary) }
                if let against = inventory.against, let state {
                    LabeledContent("Against \(against.profile)", value: AgentInventory.compareText(state))
                }
                if let offer {
                    let replace = offer == .replace
                    Button(replace ? "Replace \(agent.name)'s copy…" : "Add to \(agent.name)…") {
                        share(AgentShareRequest(to: agent.id, kind: item.kind, names: [item.name], replace: replace))
                    }
                    .buttonStyle(.glass)
                    .help(replace ? "Preview replacing \(agent.name)'s copy with this one; the old copy goes into a backup"
                                  : "Preview giving \(agent.name) this \(AgentInventory.kindName(item.kind).lowercased())")
                }
            }
        }
    }

    @ViewBuilder private func entryRows(_ entry: AgentInventory.Entry) -> some View {
        LabeledContent("Source") { path(entry.source) }
        LabeledContent("Via", value: AgentInventory.viaText(entry.via))
        if let changed = changedText(entry) {
            LabeledContent("Changed") {
                // The newest of copies that differ is the one to keep; say which.
                if AgentInventory.newest(item) == entry.agent {
                    Text("\(changed) · newest").fontWeight(.semibold)
                } else {
                    Text(changed)
                }
            }
        }
        LabeledContent("Status") {
            Text(AgentInventory.statusText(entry.status))
                .foregroundStyle(entry.status == "ok" ? .secondary : entry.status == "broken" ? Brand.limit : Brand.warn)
        }
        if let enabled = entry.enabled { LabeledContent("State", value: enabled ? "On" : "Off") }
        if let mcp = entry.mcp {
            LabeledContent("Transport", value: mcp.transport)
            if let command = mcp.command { LabeledContent("Command") { path(command) } }
            if let host = mcp.host { LabeledContent("Host") { path(host) } }
            LabeledContent(mcp.transport == "stdio" ? "Env vars" : "Env vars and headers",
                           value: mcp.envKeys.isEmpty ? "none" : mcp.envKeys.joined(separator: ", "))
        }
    }

    /// "9 Dec 2026 · 576 KB" for a skill folder; nil when the CLI sent neither.
    private func changedText(_ entry: AgentInventory.Entry) -> String? {
        let parts = [entry.modifiedDate?.formatted(date: .abbreviated, time: .omitted),
                     entry.bytes?.formatted(.byteCount(style: .file))].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    private func path(_ text: String) -> some View {
        Text(text).font(.callout.monospaced()).lineLimit(1).truncationMode(.middle)
            .textSelection(.enabled).help(text)
    }
}
