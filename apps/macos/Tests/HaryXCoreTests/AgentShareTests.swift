import Foundation
import Testing
@testable import HaryXCore

private func plan() throws -> AgentSharePlan {
    let data = try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/agent-share-plan.json"))
    return try ProfileJSON.decoder.decode(AgentSharePlan.self, from: data)
}

@Suite struct AgentShareTests {
    @Test func decodesTheContract() throws {
        let p = try plan()
        #expect(p.schemaVersion == 1)
        #expect(p.to == "antigravity")
        #expect(p.dryRun)
        #expect(p.backupId == nil)
        #expect(p.failed == nil)
        #expect(p.actions.map(\.action) == ["link", "replace", "skip", "add", "skip"])
        let github = p.actions[3]
        #expect(github.kind == "mcp" && github.secret && github.from == "claude-code")
        #expect(p.actions[2].skipReason == "from-plugin")
        #expect(p.actions[4].snippet?.contains("${Authorization}") == true)
    }

    @Test func previewAndApplyArguments() {
        let base = ["ai", "profile", "agents", "share", "--to", "codex"]
        #expect(ProfileArgs.sharePreview(AgentShareRequest(to: "codex")) == base + ["--dry-run", "--json"])
        let one = AgentShareRequest(to: "codex", from: "claude-code", kind: "skill", names: ["review", "archify"], replace: true)
        #expect(ProfileArgs.sharePreview(one) == base + ["--from", "claude-code", "--kind", "skill",
                                                         "--name", "review", "--name", "archify", "--replace", "--dry-run", "--json"])
        #expect(ProfileArgs.shareApply(one) == base + ["--from", "claude-code", "--kind", "skill",
                                                       "--name", "review", "--name", "archify", "--replace", "--yes", "--json"])
        #expect(ProfileArgs.rollback("20261209-1") == ["ai", "profile", "rollback", "20261209-1"])
    }

    @Test func defaultTicksLeaveReplacementsAndSkipsOut() throws {
        let p = try plan()
        #expect(p.defaultTicks == ["skill/archify", "mcp/github"])
        #expect(p.actions.filter(\.isSelectable).map(\.name) == ["archify", "review", "github"])
    }

    @Test func applyTakesOnlyTheTickedNames() throws {
        let p = try plan()
        let whole = AgentShareRequest(to: "antigravity")
        let first = p.applyRequest(whole, ticked: p.defaultTicks)
        #expect(first == AgentShareRequest(to: "antigravity", names: ["archify", "github"]))
        // Ticking the replacement adds --replace; one kind ticked sends --kind.
        let replace = p.applyRequest(whole, ticked: ["skill/archify", "skill/review"])
        #expect(replace == AgentShareRequest(to: "antigravity", kind: "skill", names: ["archify", "review"], replace: true))
        // A skip cannot be applied even if its id is passed.
        #expect(p.applyRequest(whole, ticked: ["skill/mem-search"]).names.isEmpty)
        // The request's own kind and source are kept.
        let scoped = AgentShareRequest(to: "antigravity", from: "codex", kind: "mcp", names: ["github"])
        #expect(p.applyRequest(scoped, ticked: ["mcp/github"]) == AgentShareRequest(to: "antigravity", from: "codex", kind: "mcp", names: ["github"]))
    }

    @Test func wordsForEachAction() throws {
        let p = try plan()
        #expect(p.actions[0].words == "Link into ~/.gemini/config/skills")
        #expect(p.actions[1].words == "Replace the copy in ~/.gemini/config/skills")
        #expect(p.actions[2].words == "Skipped: it comes from a plugin")
        #expect(p.actions[3].words == "Add to ~/.gemini/config/mcp_config.json")
        #expect(p.actions[4].words.hasPrefix("Skipped: ~/.copilot/mcp-config.json has comments"))
        #expect(p.actions[3].secretText == "Holds a secret: written to ~/.gemini/config/mcp_config.json")
        // The note that repeats the secret line is not shown twice.
        #expect(p.actions[3].shownNotes.isEmpty)
        #expect(p.actions[1].shownNotes == ["the copy there moves into the backup"])
        #expect(p.actions[0].secretText == nil)
    }

    @Test func resultText() throws {
        let done = #"{"schemaVersion":1,"to":"codex","dryRun":false,"backupId":"b1","actions":[{"kind":"skill","name":"a","from":"claude-code","action":"link","target":"~/.codex/skills/a","secret":false,"notes":[],"skipReason":null,"snippet":null},{"kind":"skill","name":"b","from":"claude-code","action":"skip","target":"~/.codex/skills/b","secret":false,"notes":[],"skipReason":"builtin","snippet":null}],"failed":null}"#
        let ok = try ProfileJSON.decoder.decode(AgentSharePlan.self, from: Data(done.utf8))
        #expect(ok.resultText == "Shared 1 item")
        #expect(ok.backupId == "b1")
        let failed = done.replacingOccurrences(of: #""failed":null"#, with: #""failed":{"name":"a","message":"disk full"}"#)
        let bad = try ProfileJSON.decoder.decode(AgentSharePlan.self, from: Data(failed.utf8))
        #expect(bad.resultText == "Could not share a: disk full. The items before it were kept; Undo restores them.")
    }
}
