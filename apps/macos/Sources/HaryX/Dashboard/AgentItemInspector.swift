import HaryXCore
import SwiftUI

/// The side panel for one row of the This machine table: where each agent gets the item from, its
/// status and, for an MCP server, its shape (names only, never values), then the copies not used.
/// An agent that lacks the item, or holds a different copy, gets a button that previews sharing it.
struct AgentItemInspector: View {
    let inventory: AgentInventory
    let item: AgentInventory.Item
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
                if let against = inventory.against, let summary = inventory.compareSummary(kind: item.kind, name: item.name) {
                    LabeledContent("Against \(against.profile)", value: summary)
                }
            }
            if item.agents.isEmpty, let against = inventory.against {
                Section { Text("Only in the saved profile \(against.profile); no agent on this Mac has it.").foregroundStyle(.secondary) }
            }
            ForEach(inventory.agents) { agent in
                agentSection(agent)
            }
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

    private func path(_ text: String) -> some View {
        Text(text).font(.callout.monospaced()).lineLimit(1).truncationMode(.middle)
            .textSelection(.enabled).help(text)
    }
}
