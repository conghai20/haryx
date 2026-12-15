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
        #expect(inv.items.first { $0.name == "archify" }?.install == "npx skills add tt-a1i/archify --skill archify -g -y")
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
        #expect(inv.against?.covers == ["claude-code", "codex"])
        #expect(inv.against?.items.count == 7)
        #expect(inv.against?.items.last?.agent == "codex")
    }

    @Test func aSkillCopyCarriesItsSizeAndDate() throws {
        let review = try #require(try fixture().items.first { $0.name == "review" })
        #expect(review.agents.map(\.bytes) == [3600, 4800])
        #expect(review.agents[1].modifiedDate == (try? Date("2026-12-04T09:00:00Z", strategy: .iso8601)))
    }

    @Test func theNewestCopyIsNamedOnlyWhenCopiesDiffer() throws {
        let inv = try fixture()
        let review = try #require(inv.items.first { $0.name == "review" })
        #expect(AgentInventory.newest(review) == "codex")
        let archify = try #require(inv.items.first { $0.name == "archify" })
        #expect(AgentInventory.newest(archify) == nil, "the same copy everywhere")
        let undated = Item(kind: "skill", name: "x", agents: [Entry(agent: "claude-code", hash: "a"), Entry(agent: "codex", hash: "b")])
        #expect(AgentInventory.newest(undated) == nil)
    }

    @Test func searchIgnoresCaseAndVietnameseAccents() {
        #expect(AgentInventory.matches("codegraph", query: "có"))
        #expect(AgentInventory.matches("codegraph", query: "CODE"))
        #expect(AgentInventory.matches("drawio", query: "đraw"))
        #expect(!AgentInventory.matches("drawio", query: "tét"))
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

    @Test func compareStateLookupPerAgent() throws {
        let inv = try fixture()
        #expect(inv.compareState(kind: "skill", name: "archify", agent: "claude-code") == "same")
        #expect(inv.compareState(kind: "skill", name: "archify", agent: "codex") == nil)
        #expect(inv.compareState(kind: "skill", name: "review", agent: "claude-code") == "differs")
        #expect(inv.compareState(kind: "mcp", name: "local-db", agent: "claude-code") == "only-here")
        #expect(inv.compareState(kind: "skill", name: "deploy", agent: "codex") == "only-there")
        #expect(inv.compareState(kind: "mcp", name: "github", agent: "codex") == "same")
        #expect(inv.compareState(kind: "mcp", name: "github", agent: "claude-code") == nil)
        #expect(inv.compareState(kind: "mcp", name: "archify", agent: "claude-code") == nil)
        #expect(AgentInventory.compareText("only-here") == "only here")
        #expect(AgentInventory.compareText("only-there") == "only in profile")
        #expect(AgentInventory.compareText("same") == "same")
    }

    @Test func compareSummaryPerRow() throws {
        let inv = try fixture()
        #expect(inv.compareSummary(kind: "skill", name: "archify") == "same")
        #expect(inv.compareSummary(kind: "mcp", name: "github") == "same")
        #expect(inv.compareSummary(kind: "skill", name: "review") == "differs: Claude Code")
        #expect(inv.compareSummary(kind: "skill", name: "deploy") == "only in profile: Claude Code, Codex")
        #expect(inv.compareSummary(kind: "mcp", name: "local-db") == "only here: Claude Code")
        #expect(inv.compareSummary(kind: "mcp", name: "linear") == nil)
    }

    @Test func compareSummaryJoinsStatesAndReadsOldLines() throws {
        let json = #"""
        {"schemaVersion":1,"agents":[],"notInstalled":[],"items":[],"against":{"profile":"p","covers":["claude-code","codex","cursor"],
         "items":[{"kind":"skill","name":"x","agent":"codex","state":"differs"},
                  {"kind":"skill","name":"x","agent":"claude-code","state":"same"},
                  {"kind":"skill","name":"x","agent":"cursor","state":"only-there"},
                  {"kind":"skill","name":"old","state":"differs"}]}}
        """#
        let inv = try ProfileJSON.decoder.decode(AgentInventory.self, from: Data(json.utf8))
        #expect(inv.compareSummary(kind: "skill", name: "x") == "differs: Codex · only in profile: Cursor")
        // A line without `agent` (an older CLI) is Claude Code's.
        #expect(inv.compareState(kind: "skill", name: "old", agent: "claude-code") == "differs")
    }

    @Test func shareOffers() throws {
        let inv = try fixture()
        let item = { (name: String) in try #require(inv.items.first { $0.name == name }) }
        #expect(AgentInventory.shareOffer(try item("archify"), agent: "antigravity") == .add)
        #expect(AgentInventory.shareOffer(try item("archify"), agent: "codex") == nil)
        #expect(AgentInventory.shareOffer(try item("review"), agent: "codex") == .replace)
        #expect(AgentInventory.shareOffer(try item("review"), agent: "claude-code") == nil)
        #expect(AgentInventory.shareOffer(try item("claude-mem"), agent: "antigravity") == nil)
        let deploy = try #require(inv.rows(kind: "skill").last)
        #expect(AgentInventory.shareOffer(deploy, agent: "codex") == nil)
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
