import HaryXCore
import SwiftUI

/// The side panel for one row of the This machine table: where each agent gets the item from, its
/// status and, for an MCP server, its shape (names only, never values), then the copies not used.
struct AgentItemInspector: View {
    let inventory: AgentInventory
    let item: AgentInventory.Item

    var body: some View {
        Form {
            Section {
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.name).font(.title3.weight(.semibold)).lineLimit(2).truncationMode(.middle)
                        .textSelection(.enabled)
                    Text(kindTitle).foregroundStyle(.secondary)
                }
                if let origin = item.origin { LabeledContent("From", value: origin) }
                if let against = inventory.against, let state = inventory.compareState(kind: item.kind, name: item.name) {
                    LabeledContent("Against \(against.profile)", value: AgentInventory.compareText(state))
                        .help("Compared for Claude Code only")
                }
            }
            if item.agents.isEmpty, let against = inventory.against {
                Section { Text("Only in the saved profile \(against.profile); no agent on this Mac has it.").foregroundStyle(.secondary) }
            }
            ForEach(item.agents, id: \.agent) { entry in
                Section(inventory.agentName(entry.agent)) { entryRows(entry) }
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

    private var kindTitle: String {
        switch item.kind {
        case "skill": "Skill"
        case "mcp": "MCP server"
        case "plugin": "Plugin"
        default: item.kind
        }
    }
}
