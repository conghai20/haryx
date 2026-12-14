import Foundation
import Testing
@testable import HaryXCore

private func fixtureStatus() throws -> BrainStatus {
    let data = try Data(contentsOf: contractsDir.deletingLastPathComponent().appendingPathComponent("haryx/brain-status.json"))
    return try HaryXFailure.decode(BrainStatus.self, stdout: data, status: 0, stderr: "").get()
}

private func status(_ json: String) throws -> BrainStatus {
    try CSwapJSON.decoder.decode(BrainStatus.self, from: Data(json.utf8))
}

private func configured(conflicts: [String] = [], failedSyncs: Int = 0, error: String = "null") throws -> BrainStatus {
    try status("""
    {"configured":true,"path":"/v","repo":"o/n","branch":"main","state":"synced","lastSyncAt":null,"ahead":0,
     "behind":0,"conflicts":\(String(decoding: try JSONEncoder().encode(conflicts), as: UTF8.self)),"auth":"gh",
     "schedule":"off","agentsLinked":[],"agentsSkipped":[],"lfsBytes":0,"obsidian":"not-installed",
     "failedSyncs":\(failedSyncs),"error":\(error)}
    """)
}

@Test func decodesBrainStatusFixture() throws {
    let s = try fixtureStatus()
    #expect(s.configured)
    #expect(s.path == "/Users/me/Documents/Personal Vault")
    #expect(s.state == "conflict")
    #expect(s.lastSyncAt == CSwapJSON.parseDate("2026-12-14T09:12:03Z"))
    #expect(s.ahead == 2 && s.behind == 0)
    #expect(s.conflicts == ["inbox/2026-12-14 Standup.md"])
    #expect(s.scheduleOn && s.agentsOn)
    #expect(s.agentsSkipped == [.init(agent: "cursor", reason: "cannot write ~/.cursor/skills: permission denied")])
    #expect(s.lfsBytes == 52_428_800)
    #expect(s.error == nil)
    #expect(Brain.repoName(s.repo ?? "") == "conghai20/second-brain")
}

@Test func decodesNotConfiguredStatusAndFailureEnvelope() throws {
    let s = try status("""
    {"configured":false,"path":null,"repo":"conghai20/second-brain","branch":"main","state":"not-configured",
     "lastSyncAt":null,"ahead":0,"behind":0,"conflicts":[],"auth":"none","schedule":"off","agentsLinked":[],
     "agentsSkipped":[],"lfsBytes":0,"obsidian":"registered","failedSyncs":0,"error":null}
    """)
    #expect(!s.configured && s.repo == "conghai20/second-brain" && s.auth == "none")
    let failed = HaryXFailure.decode(BrainStatus.self, stdout: Data(#"{"ok":false,"code":"refused","message":"pick a folder"}"#.utf8),
                                     status: 1, stderr: "")
    #expect(failed == .failure(HaryXFailure(code: "refused", message: "pick a folder")))
}

@Test func brainWords() throws {
    let now = Date(timeIntervalSince1970: 1_000_000)
    #expect(Brain.lastSync(nil, now: now) == "never")
    #expect(Brain.lastSync(now.addingTimeInterval(-20), now: now) == "just now")
    #expect(Brain.lastSync(now.addingTimeInterval(-125), now: now) == "2 min ago")
    #expect(Brain.lastSync(now.addingTimeInterval(-3 * 3600), now: now) == "3 hr ago")
    #expect(Brain.lastSync(now.addingTimeInterval(-86_400), now: now) == "1 day ago")
    #expect(Brain.aheadBehind(ahead: 0, behind: 0) == nil)
    #expect(Brain.aheadBehind(ahead: 2, behind: 0) == "2 to send · 0 to receive")
    #expect(Brain.authLabel("token") == "Token kept by HaryX")
    #expect(Brain.authLabel("none") == "None")
    #expect(Brain.stateWord("syncing") == "Syncing…")
    #expect(try Brain.panelLine(fixtureStatus()) == "Conflict in 1 note")
    #expect(Brain.repoName("git@github.com:o/n.git") == "o/n")
    #expect(Brain.repoName("o/n") == "o/n")
}

@Test func obsidianURLEncodesTheWholePath() {
    let url = Brain.obsidianURL(vault: "/Users/me/Personal Vault", note: "inbox/a b&c.md")
    #expect(url?.absoluteString == "obsidian://open?path=%2FUsers%2Fme%2FPersonal%20Vault%2Finbox%2Fa%20b%26c.md")
}

@Test func lastLineSkipsTheBrowserEvent() {
    let out = Data("{\"event\":\"browser\",\"url\":\"https://x\"}\n{\"ok\":true,\"auth\":\"wecoap\"}\n".utf8)
    #expect(String(decoding: Brain.lastLine(out), as: UTF8.self) == #"{"ok":true,"auth":"wecoap"}"#)
}

@Test func brainNoticesFireOncePerNewCondition() throws {
    // A new conflict notifies; the same one on the next read does not; a second note does.
    var (notices, memory) = NotificationRules.brain(try configured(conflicts: ["a.md"]), memory: BrainNoticeMemory())
    #expect(notices.map(\.title) == ["Second brain: conflict in a.md"])
    #expect(notices.allSatisfy { $0.category == .brain && $0.key.hasPrefix("brain:") })
    (notices, memory) = NotificationRules.brain(try configured(conflicts: ["a.md"]), memory: memory)
    #expect(notices.isEmpty)
    (notices, memory) = NotificationRules.brain(try configured(conflicts: ["a.md", "b.md"]), memory: memory)
    #expect(notices.map(\.title) == ["Second brain: conflict in b.md"])

    // Failing syncs: nothing at 2, once at 3, not again at 4, again after the streak ends.
    let net = #"{"kind":"network","message":"could not reach github.com"}"#
    (notices, memory) = NotificationRules.brain(try configured(failedSyncs: 2, error: net), memory: memory)
    #expect(notices.isEmpty)
    (notices, memory) = NotificationRules.brain(try configured(failedSyncs: 3, error: net), memory: memory)
    #expect(notices.map(\.body) == ["could not reach github.com"])
    (notices, memory) = NotificationRules.brain(try configured(failedSyncs: 4, error: net), memory: memory)
    #expect(notices.isEmpty)
    (notices, memory) = NotificationRules.brain(try configured(), memory: memory)
    (notices, memory) = NotificationRules.brain(try configured(failedSyncs: 3, error: net), memory: memory)
    #expect(notices.count == 1)

    // A sign-in error notifies when it appears, once.
    let auth = #"{"kind":"auth","message":"GitHub refused the sign-in"}"#
    (notices, memory) = NotificationRules.brain(try configured(error: auth), memory: BrainNoticeMemory())
    #expect(notices.map(\.title) == ["Second brain: sign in to GitHub"])
    (notices, _) = NotificationRules.brain(try configured(error: auth), memory: memory)
    #expect(notices.isEmpty)
}

@Test func brainNoticeMemoryRoundTrips() throws {
    var m = BrainNoticeMemory()
    m.conflicts = ["a.md"]
    m.failingNotified = true
    #expect(try JSONDecoder().decode(BrainNoticeMemory.self, from: JSONEncoder().encode(m)) == m)
}

@Test func sameCopyAsWindowsForSizeAndNoSync() {
    #expect(Brain.lfsText(52_428_800) == "52.4 MB in Git LFS")
    #expect(Brain.lfsText(0) == "0.0 MB in Git LFS")
}

@Test func repoValuesThatAreFlagsAreRefused() {
    #expect(Brain.validRepo("conghai20/second-brain"))
    #expect(!Brain.validRepo("--upload-pack=x"))
    #expect(!Brain.validRepo("  "))
    #expect(!Brain.validRepo("a/b\n"))
}

@Test func notePathsStayInsideTheVault() {
    #expect(Brain.notePath(vault: "/v", note: "inbox/a.md") == "/v/inbox/a.md")
    #expect(Brain.notePath(vault: "/v", note: "../etc/passwd") == nil)
    #expect(Brain.notePath(vault: "/v", note: "/etc/passwd") == nil)
    #expect(Brain.obsidianURL(vault: "/v", note: "a/../../x.md") == nil)
}
