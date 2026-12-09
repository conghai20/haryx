import Foundation
import Testing
@testable import HaryXCore

private func fixture() throws -> AgentInventory {
    let data = try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/agent-inventory.json"))
    return try ProfileJSON.decoder.decode(AgentInventory.self, from: data)
}

private typealias Item = AgentInventory.Item
private typealias Entry = AgentInventory.Entry

@Suite struct AgentInventoryTests {
    @Test func decodesTheContract() throws {
        let inv = try fixture()
        #expect(inv.schemaVersion == 1)
        #expect(inv.agents.map(\.id) == ["claude-code", "codex", "antigravity"])
        #expect(inv.agents[2].error?.contains("mcp_config.json") == true)
        #expect(inv.agents[0].error == nil)
        #expect(inv.notInstalled == ["gemini-cli", "opencode", "copilot", "cursor", "windsurf"])
        #expect(inv.items.count == 8)
        let github = try #require(inv.items.first { $0.name == "github" })
        #expect(github.kind == "mcp")
        #expect(github.agents[0].mcp?.envKeys == ["GITHUB_TOKEN"])
        #expect(github.agents[0].mcp?.host == nil)
        #expect(inv.items.first { $0.name == "review" }?.shadowed.first?.source == "~/.agents/skills/review")
        #expect(inv.items.first { $0.name == "swarm" }?.agents.first?.enabled == false)
        #expect(inv.against?.profile == "work")
        #expect(inv.against?.covers == ["claude-code"])
        #expect(inv.against?.items.count == 5)
    }

    @Test func agentsCommandAddsTheProfileOnlyWhenComparing() {
        #expect(ProfileArgs.agents() == ["ai", "profile", "agents", "--json"])
        #expect(ProfileArgs.agents(against: "work") == ["ai", "profile", "agents", "--json", "--against", "work"])
    }

    @Test func cellsFromTheFixture() throws {
        let inv = try fixture()
        let item = { (name: String) in try #require(inv.items.first { $0.name == name }) }
        #expect(AgentInventory.cell(try item("archify"), agent: "codex") == .uses)
        #expect(AgentInventory.cell(try item("archify"), agent: "antigravity") == .missing)
        #expect(AgentInventory.cell(try item("review"), agent: "claude-code") == .uses)
        #expect(AgentInventory.cell(try item("review"), agent: "codex") == .differs)
        #expect(AgentInventory.cell(try item("github"), agent: "claude-code") == .problem("secret"))
        #expect(AgentInventory.cell(try item("local-db"), agent: "claude-code") == .problem("broken"))
        #expect(AgentInventory.cell(try item("swarm"), agent: "antigravity") == .off)
        // Plugins have no hash, so two copies never count as different.
        #expect(AgentInventory.cell(try item("claude-mem"), agent: "codex") == .uses)
    }

    @Test func aProblemWinsOverOffAndOffOverADifferentCopy() {
        let item = Item(kind: "skill", name: "x", agents: [
            Entry(agent: "a", hash: "h1"),
            Entry(agent: "b", hash: "h2", enabled: false),
            Entry(agent: "c", hash: "h2", status: "needs-secret", enabled: false),
        ])
        #expect(AgentInventory.cell(item, agent: "b") == .off)
        #expect(AgentInventory.cell(item, agent: "c") == .problem("needs-secret"))
        #expect(AgentInventory.Cell.problem("needs-secret").words == "problem: needs a secret")
    }

    @Test func gapRule() throws {
        let inv = try fixture()
        let gaps = inv.items.filter { AgentInventory.isGap($0, agents: inv.agents) }.map(\.name)
        // Every skill and MCP server misses some listed agent (Antigravity has only swarm); plugins
        // are never gaps.
        #expect(gaps.count == inv.items.filter { $0.kind != "plugin" }.count)

        let two = Array(inv.agents.prefix(2))
        let same = Item(kind: "skill", name: "s", agents: [Entry(agent: "claude-code", hash: "h"), Entry(agent: "codex", hash: "h")])
        let differ = Item(kind: "skill", name: "d", agents: [Entry(agent: "claude-code", hash: "h"), Entry(agent: "codex", hash: "g")])
        let plugin = Item(kind: "plugin", name: "p", agents: [Entry(agent: "claude-code"), Entry(agent: "codex")])
        let missing = Item(kind: "skill", name: "m", agents: [Entry(agent: "claude-code", hash: "h")])
        #expect(!AgentInventory.isGap(same, agents: two))
        #expect(AgentInventory.isGap(differ, agents: two))
        #expect(!AgentInventory.isGap(plugin, agents: two))
        #expect(AgentInventory.isGap(missing, agents: two))

        // An unknown hash is never a different copy, whichever position it is in.
        let unknown = Item(kind: "skill", name: "u", agents: [Entry(agent: "claude-code"), Entry(agent: "codex", hash: "h")])
        #expect(!AgentInventory.isGap(unknown, agents: two))
        #expect(AgentInventory.cell(unknown, agent: "codex") == .uses)
    }

    @Test func rowsAddProfileOnlyItemsAndFilter() throws {
        let inv = try fixture()
        #expect(inv.rows(kind: "skill").map(\.name) == ["archify", "review", "skill-creator", "deploy"])
        let deploy = try #require(inv.rows(kind: "skill").last)
        #expect(deploy.agents.isEmpty)
        #expect(inv.rows(kind: "mcp").map(\.name) == ["github", "linear", "local-db"])
        #expect(inv.rows(kind: "skill", query: " REV ").map(\.name) == ["review"])
        #expect(inv.rows(kind: "plugin", query: "nothing").isEmpty)
    }

    @Test func compareStateLookup() throws {
        let inv = try fixture()
        #expect(inv.compareState(kind: "skill", name: "archify") == "same")
        #expect(inv.compareState(kind: "skill", name: "review") == "differs")
        #expect(inv.compareState(kind: "mcp", name: "local-db") == "only-here")
        #expect(inv.compareState(kind: "skill", name: "deploy") == "only-there")
        #expect(inv.compareState(kind: "mcp", name: "archify") == nil)
        #expect(inv.compareState(kind: "mcp", name: "linear") == nil)
        #expect(AgentInventory.compareText("only-here") == "only here")
        #expect(AgentInventory.compareText("only-there") == "only in profile")
        #expect(AgentInventory.compareText("same") == "same")
    }

    @Test func wordsForViaStatusAndNames() throws {
        let inv = try fixture()
        #expect(AgentInventory.viaText("builtin") == "built-in")
        #expect(AgentInventory.viaText("plugin:claude-mem") == "from plugin claude-mem")
        #expect(AgentInventory.viaText("shared") == "shared")
        #expect(AgentInventory.statusText("secret") == "holds a secret")
        #expect(AgentInventory.statusText("broken") == "broken")
        #expect(inv.agentName("codex") == "Codex")
        #expect(inv.agentName("copilot") == "GitHub Copilot")
        #expect(inv.agentName("new-agent") == "new-agent")
    }
}
