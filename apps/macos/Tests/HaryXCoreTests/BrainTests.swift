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

private func configured(conflicts: [String] = [], failedSyncs: Int = 0, error: String = "null",
                        state: String = "synced", lastSyncAt: String = "null", schedule: String = "off",
                        ahead: Int = 0, behind: Int = 0, skipped: String = "[]") throws -> BrainStatus {
    try status("""
    {"configured":true,"path":"/v","repo":"o/n","branch":"main","state":"\(state)","lastSyncAt":\(lastSyncAt),"ahead":\(ahead),
     "behind":\(behind),"conflicts":\(String(decoding: try JSONEncoder().encode(conflicts), as: UTF8.self)),"auth":"gh",
     "schedule":"\(schedule)","agentsLinked":[],"agentsSkipped":[],"lfsBytes":0,"obsidian":"not-installed",
     "failedSyncs":\(failedSyncs),"error":\(error),"skippedFiles":\(skipped)}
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
    #expect(s.conflictSince == CSwapJSON.parseDate("2026-12-14T08:40:00Z"))
    #expect(s.scheduleOn && s.agentsOn)
    #expect(s.agentsSkipped == [.init(agent: "cursor", reason: "cannot write ~/.cursor/skills: permission denied")])
    #expect(s.lfsBytes == 52_428_800)
    #expect(s.error == nil)
    #expect(s.allSkippedFiles.map(\.reason) == ["too-large", "notion-link"])
    #expect(Brain.skippedName(s.allSkippedFiles[0]) == "raw/interview.bin (150.0 MB)")
    #expect(Brain.skippedName(s.allSkippedFiles[1]) == "attachments/notion/Recording.mp4")
    #expect(Brain.repoName(s.repo ?? "") == "conghai20/second-brain")
}

@Test func decodesNotConfiguredStatusAndFailureEnvelope() throws {
    let s = try status("""
    {"configured":false,"path":null,"repo":"conghai20/second-brain","branch":"main","state":"not-configured",
     "lastSyncAt":null,"ahead":0,"behind":0,"conflicts":[],"auth":"none","schedule":"off","agentsLinked":[],
     "agentsSkipped":[],"lfsBytes":0,"obsidian":"registered","failedSyncs":0,"error":null}
    """)
    #expect(!s.configured && s.repo == "conghai20/second-brain" && s.auth == "none")
    #expect(s.conflictSince == nil)  // absent from an older CLI
    #expect(s.allSkippedFiles.isEmpty)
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
    #expect(Brain.authLabel("none") == "Not signed in")
    #expect(Brain.authLabel("wecoap") == "WeCoAp GitHub link")
    #expect(Brain.authLabel("gh") == "GitHub CLI (gh)")
    #expect(Brain.stateWord("syncing") == "Syncing")
    #expect(Brain.stateWord("not-configured") == "Not set up")
    #expect(try Brain.syncPhrase(fixtureStatus(), now: fixtureStatus().lastSyncAt!.addingTimeInterval(120)) == "Last sync 2 min ago")
    #expect(try Brain.panelLine(fixtureStatus()) == "Conflict in 1 note · pushes held")
    #expect(try Brain.panelLine(configured()) == "Not synced yet")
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

@Test func skippedFilesNotifyOncePerFileAndUrgentErrorsAtOnce() throws {
    let big = #"[{"path":"big.bin","bytes":150000000,"reason":"too-large"}]"#
    var (notices, memory) = NotificationRules.brain(try configured(skipped: big), memory: BrainNoticeMemory())
    #expect(notices.map(\.title) == ["Second brain: big.bin (150.0 MB) left out"])
    (notices, memory) = NotificationRules.brain(try configured(skipped: big), memory: memory)
    #expect(notices.isEmpty)
    // Gone and back: notified again.
    (_, memory) = NotificationRules.brain(try configured(), memory: memory)
    (notices, memory) = NotificationRules.brain(try configured(skipped: big), memory: memory)
    #expect(notices.count == 1)

    // Many new files: one notice.
    let many = "[" + (1...5).map { #"{"path":"f\#($0)","bytes":0,"reason":"unreadable"}"# }.joined(separator: ",") + "]"
    (notices, _) = NotificationRules.brain(try configured(skipped: many), memory: BrainNoticeMemory())
    #expect(notices.map(\.title) == ["Second brain: 5 files left out of the sync"])

    // A full LFS quota notifies on the first failure, and the streak does not repeat it.
    let quota = #"{"kind":"lfs-quota","message":"LFS budget exceeded"}"#
    (notices, memory) = NotificationRules.brain(try configured(failedSyncs: 1, error: quota), memory: BrainNoticeMemory())
    #expect(notices.map(\.title) == ["Second brain: Git LFS storage is full"])
    (notices, memory) = NotificationRules.brain(try configured(failedSyncs: 3, error: quota), memory: memory)
    #expect(notices.isEmpty)
}

@Test func olderNoticeMemoryStillDecodes() throws {
    let old = Data(#"{"conflicts":["a.md"],"failingNotified":true,"authNotified":false}"#.utf8)
    let m = try JSONDecoder().decode(BrainNoticeMemory.self, from: old)
    #expect(m.conflicts == ["a.md"] && m.failingNotified && m.skippedFiles.isEmpty && m.urgentKind == nil)
}

@Test func brainNoticeMemoryRoundTrips() throws {
    var m = BrainNoticeMemory()
    m.conflicts = ["a.md"]
    m.failingNotified = true
    m.skippedFiles = ["big.bin"]
    m.urgentKind = "too-large"
    #expect(try JSONDecoder().decode(BrainNoticeMemory.self, from: JSONEncoder().encode(m)) == m)
}

@Test func sameCopyAsWindowsForSizeAndNoSync() {
    #expect(Brain.lfsText(52_428_800) == "52.4 MB in Git LFS")
    #expect(Brain.lfsText(0) == "None yet")
    #expect(Brain.lfsText(99_999) == "Under 0.1 MB in Git LFS")
    #expect(Brain.lfsText(100_000) == "0.1 MB in Git LFS")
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

@Test func scheduleAndReadingCaption() throws {
    let last = "\"2026-12-14T09:00:00Z\""
    let t0 = try #require(CSwapJSON.parseDate("2026-12-14T09:00:00Z"))
    #expect(Brain.schedulePhrase(try configured(lastSyncAt: last), now: t0) == "Background sync off")
    #expect(Brain.schedulePhrase(try configured(state: "paused", lastSyncAt: last, schedule: "on"), now: t0) == "Nothing syncs while paused")
    let on = try configured(lastSyncAt: last, schedule: "on")
    #expect(Brain.schedulePhrase(try configured(schedule: "on"), now: t0) == "Next sync any moment")
    #expect(Brain.schedulePhrase(on, now: t0) == "Next sync in about 2 min")
    #expect(Brain.schedulePhrase(on, now: t0.addingTimeInterval(45)) == "Next sync in about 1 min")
    #expect(Brain.schedulePhrase(on, now: t0.addingTimeInterval(61)) == "Next sync in under a minute")
    #expect(Brain.schedulePhrase(on, now: t0.addingTimeInterval(120)) == "Next sync any moment")
    #expect(Brain.readingCaption(on, now: t0.addingTimeInterval(200)) == "Next sync any moment · Up to date")
    let pending = try configured(lastSyncAt: last, schedule: "on", ahead: 2, behind: 1)
    #expect(Brain.readingCaption(pending, now: t0.addingTimeInterval(61)) == "Next sync in under a minute · 2 to send · 1 to receive")
    #expect(Brain.syncPhrase(on, now: t0.addingTimeInterval(125)) == "Last sync 2 min ago")
    #expect(Brain.panelLine(on, now: t0.addingTimeInterval(125)) == "Synced 2 min ago")
    #expect(Brain.schedulePhrase(try configured(state: "error", lastSyncAt: last, schedule: "on"), now: t0) == "Retrying every 2 minutes")
}

@Test func conflictTitleSaysHowLongPushesAreHeld() throws {
    let since = Date(timeIntervalSince1970: 1_000_000)
    #expect(Brain.heldFor(since: since, now: since.addingTimeInterval(30)) == "under a minute")
    #expect(Brain.heldFor(since: since, now: since.addingTimeInterval(12 * 60)) == "12 min")
    #expect(Brain.heldFor(since: since, now: since.addingTimeInterval(3 * 3600)) == "3 hr")
    #expect(Brain.heldFor(since: since, now: since.addingTimeInterval(86_400)) == "1 day")
    #expect(Brain.heldFor(since: since, now: since.addingTimeInterval(4 * 86_400)) == "4 days")
    let fixture = try fixtureStatus()
    let now = try #require(CSwapJSON.parseDate("2026-12-14T09:12:03Z"))
    #expect(Brain.conflictTitle(fixture, now: now) == "Conflict in 1 note · pushes held for 32 min")
    #expect(Brain.conflictTitle(try configured(conflicts: ["a.md", "b.md"])) == "Conflict in 2 notes")
}

@Test func errorHeadlinesAndStreak() {
    #expect(Brain.errorHeadline("auth") == "GitHub refused the sign-in")
    #expect(Brain.errorHeadline("lfs-quota") == "Git LFS storage is full")
    #expect(Brain.errorHeadline("git-missing") == "Git isn't installed")
    #expect(Brain.errorHeadline("lfs-missing") == "Git LFS isn't installed")
    #expect(Brain.errorHeadline("network") == "Couldn't reach GitHub")
    #expect(Brain.errorHeadline("something-new") == "The last sync failed")
    #expect(Brain.failedStreak(1) == nil)
    #expect(Brain.failedStreak(2) == "Failed 2 times in a row.")
}

@Test func agentCaptionUsesDisplayNames() throws {
    #expect(Brain.agentsCaption(["claude-code", "codex"]) == "Claude Code, Codex")
    #expect(Brain.agentsCaption(["claude-code", "codex", "gemini-cli"]) == "Claude Code, Codex, Gemini CLI")
    #expect(Brain.agentsCaption(["claude-code", "codex", "copilot", "cursor", "new-agent"])
        == "Claude Code, Codex, GitHub Copilot and 2 more")
    #expect(Brain.agentName("new-agent") == "new-agent")
    let skipped = try fixtureStatus().agentsSkipped[0]
    #expect(Brain.skippedLine(skipped) == "Cursor skipped: cannot write ~/.cursor/skills: permission denied")
}

@Test func setupNamesTheFirstMissingStep() {
    #expect(Brain.setupBlocker(signedIn: false, hasRepo: false, hasFolder: false) == "Sign in to GitHub first.")
    #expect(Brain.setupBlocker(signedIn: true, hasRepo: false, hasFolder: true) == "Enter the repository.")
    #expect(Brain.setupBlocker(signedIn: true, hasRepo: true, hasFolder: false) == "Choose a folder.")
    #expect(Brain.setupBlocker(signedIn: true, hasRepo: true, hasFolder: true) == nil)
}

@Test func repoLinksOnlyForGitHubURLs() {
    #expect(Brain.repoWebURL("https://github.com/conghai20/second-brain.git")?.absoluteString
        == "https://github.com/conghai20/second-brain")
    #expect(Brain.repoWebURL("git@github.com:o/n.git")?.absoluteString == "https://github.com/o/n")
    #expect(Brain.repoWebURL("o/n") == nil)
    #expect(Brain.repoWebURL("https://gitlab.com/o/n") == nil)
    #expect(Brain.repoWebURL("https://github.com/o/n/extra") == nil)
    #expect(Brain.repoWebURL("https://github.com/o/n?x=1") == nil)
    #expect(Brain.repoWebURL("https://github.com.evil.io/o/n") == nil)
}

@Test func repositoryShapeIsOwnerSlashNameOrAnURL() {
    #expect(Brain.repoShapeOK("you/second-brain"))
    #expect(Brain.repoShapeOK("https://github.com/you/second-brain.git"))
    #expect(!Brain.repoShapeOK("second-brain"))
    #expect(!Brain.repoShapeOK("a/b/c"))
    #expect(!Brain.repoShapeOK("a /b"))
    #expect(!Brain.repoShapeOK("https://"))
}

@Test func upToDateWhenNothingWaits() throws {
    let t0 = Date(timeIntervalSince1970: 1_800_000_000)
    let last = ISO8601DateFormatter().string(from: t0)
    let synced = try configured(lastSyncAt: "\"\(last)\"", schedule: "on")
    #expect(Brain.readingCaption(synced, now: t0.addingTimeInterval(80)) == "Next sync in under a minute · Up to date")
    let waiting = try configured(lastSyncAt: "\"\(last)\"", schedule: "on", ahead: 2)
    #expect(Brain.readingCaption(waiting, now: t0.addingTimeInterval(80)) == "Next sync in under a minute · 2 to send · 0 to receive")
    let paused = try configured(state: "paused", lastSyncAt: "\"\(last)\"", schedule: "on")
    #expect(Brain.readingCaption(paused, now: t0) == "Nothing syncs while paused")
}

private func fixture<T: Decodable>(_ type: T.Type, _ name: String) throws -> T {
    let data = try Data(contentsOf: contractsDir.deletingLastPathComponent().appendingPathComponent("haryx/\(name)"))
    return try HaryXFailure.decode(T.self, stdout: data, status: 0, stderr: "").get()
}

@Test func decodesSignInListFixture() throws {
    let list = try fixture(BrainSignIns.self, "brain-auth-list.json")
    #expect(list.chosen == "auto")
    #expect(list.ways.map(\.way) == ["wecoap", "gh", "token"])
    #expect(list.available.map(\.way) == ["gh", "token"])
    #expect(Brain.signInLabel(list.ways[1]) == "GitHub CLI (gh) · octocat")
    #expect(Brain.signInLabel(list.ways[2]) == "Token kept by HaryX")
    #expect(Brain.signInProblem(list, current: "token") == "GitHub refused this sign-in")
    #expect(Brain.signInProblem(list, current: "gh") == nil)
}

@Test func decodesReposFixture() throws {
    let r = try fixture(BrainRepos.self, "brain-repos.json")
    #expect(r.auth == "gh")
    #expect(r.repos.map(\.name) == ["octocat/second-brain", "octo-org/team-notes"])
    #expect(r.repos.allSatisfy { Brain.repoShapeOK($0.name) })
}

@Test func decodesConnectionsFromTheFixture() throws {
    let s = try fixtureStatus()
    let notion = try #require(BrainConnection.connection(s, .notion))
    #expect(notion.connected && notion.runsHere && notion.hasToken)
    #expect(notion.pages == 412)
    #expect(notion.pullOnly == ["Meetings/2026-12-01 Sprint.md"])
    let now = CSwapJSON.parseDate("2026-12-14T09:14:03Z")!
    #expect(BrainConnection.line(notion, service: .notion, now: now) == "Synced 2 min ago · 412 notes")
    #expect(BrainConnection.pullOnlyLine(notion) == "1 note is only copied from Notion (it holds content Markdown cannot).")
}

@Test func anOlderCLIWithoutConnectionsStillDecodes() throws {
    let s = try status(#"{"configured":false,"path":null,"repo":null,"branch":null,"state":"not-configured","lastSyncAt":null,"ahead":0,"behind":0,"conflicts":[],"auth":"none","schedule":"off","agentsLinked":[],"agentsSkipped":[],"lfsBytes":0,"obsidian":"not-installed","failedSyncs":0,"error":null}"#)
    #expect(s.connections == nil)
    #expect(BrainConnection.connection(s, .notion) == nil)
}

@Test func aRunnerElsewhereIsStaleAfterADay() throws {
    let s = try fixtureStatus()
    let n = try #require(s.connections?.notion)
    let json = #"{"connected":true,"root":"R","machine":"pc","runsHere":false,"hasToken":false,"state":"waiting","lastSyncAt":"2026-12-13T08:00:00Z","pages":3,"pullOnly":[],"error":null}"#
    let away = try CSwapJSON.decoder.decode(BrainStatus.Connection.self, from: Data(json.utf8))
    let now = CSwapJSON.parseDate("2026-12-14T09:00:00Z")!
    #expect(BrainConnection.runnerStale(away, now: now))
    #expect(!BrainConnection.runnerStale(n, now: now), "runs here")
    #expect(BrainConnection.line(away, service: .notion) == "Runs on pc · 3 notes")
}

@Test func disconnectSaysItStopsEverywhere() {
    #expect(BrainConnection.Service.notion.disconnectMessage.contains("all your machines"))
}

@Test func decodesWorkflowsFixture() throws {
    let list = try fixture(BrainWorkflows.self, "brain-workflows.json")
    #expect(list.dir == "_workflows")
    #expect(list.workflows.map(\.state) == ["changed", "applied", "invalid", "not-applied"])
    #expect(list.workflows[1].agentsLinked.count == 3)
    #expect(list.workflows[1].agentsSkipped == [.init(agent: "antigravity", reason: "it has no skill folder")])
    #expect(list.workflows[2].sha256 == nil && list.workflows[2].problem != nil)
    #expect(list.presets.map(\.added) == [true])
    #expect(list.providers.map(\.ready) == [true, false, false])
    #expect(BrainWorkflow.notePath("weekly") == "_workflows/weekly/SKILL.md")
    #expect(BrainWorkflow.agentsLine(list.workflows[0]) == "1 agent")
    #expect(BrainWorkflow.agentsLine(list.workflows[1]) == "3 agents · 1 skipped")
    #expect(BrainWorkflow.agentsHelp(list.workflows[1]).contains("Skipped: antigravity (it has no skill folder)"))
    #expect(BrainWorkflow.stateWord("invalid") == "Can't apply")
    #expect(BrainWorkflow.draftingLine("Codex", seconds: 75).hasPrefix("Codex is drafting… 1:15"))
}

@Test func decodesWorkflowSchedulesAndRuns() throws {
    let list = try fixture(BrainWorkflows.self, "brain-workflows.json")
    let utc = TimeZone(identifier: "UTC")!
    let hourly = list.workflows[0], weekly = list.workflows[1]
    #expect(hourly.schedule == .init(provider: "codex", repeat: "hours", time: nil, weekday: nil, hours: 6, since: "2026-12-20T09:00:00Z"))
    #expect(weekly.schedule?.weekday == "mon" && weekly.schedule?.time == "08:00")
    #expect(weekly.nextRun == "2026-12-28T01:00:00Z")
    #expect(weekly.lastRun?.note == "inbox/2026-12-21 reading-synthesis.md" && weekly.lastRun?.error == nil)
    #expect(hourly.lastRun?.note == nil && hourly.lastRun?.error != nil)
    #expect(list.workflows[2].schedule == nil && list.workflows[2].nextRun == nil && list.workflows[2].lastRun == nil)
    #expect(BrainWorkflowSchedule.scheduleLine(weekly, providerTitle: "Claude Code", timeZone: utc)
        == "Runs every Monday at 08:00 with Claude Code · next Mon 28 Dec 01:00")
    #expect(BrainWorkflowSchedule.scheduleLine(hourly, providerTitle: "Codex", timeZone: utc)
        == "Runs every 6 hours with Codex · next Tue 22 Dec 15:00")
    #expect(BrainWorkflowSchedule.lastRunLine(weekly, timeZone: utc)?.hasSuffix(": saved inbox/2026-12-21 reading-synthesis.md") == true)
    #expect(BrainWorkflowSchedule.lastRunLine(hourly, timeZone: utc) == "Last run Tue 22 Dec 09:00: failed: Codex gave no answer (exit 1): not signed in")
    #expect(BrainWorkflowSchedule.scheduleLine(list.workflows[2], providerTitle: "x") == nil)
}

@Test func buildsWorkflowScheduleArguments() throws {
    typealias S = BrainWorkflowSchedule
    #expect(S.args("w", .init(repeatEvery: .off, provider: "")) == ["schedule", "w", "--off"])
    #expect(S.args("w", .init(repeatEvery: .daily, provider: "claude", time: "07:30"))
        == ["schedule", "w", "--provider", "claude", "--repeat", "daily", "--at", "07:30"])
    #expect(S.args("w", .init(repeatEvery: .weekly, provider: "codex", time: "08:00", weekday: "fri"))
        == ["schedule", "w", "--provider", "codex", "--repeat", "weekly", "--day", "fri", "--at", "08:00"])
    #expect(S.args("w", .init(repeatEvery: .hours, provider: "claude", hours: 3))
        == ["schedule", "w", "--provider", "claude", "--repeat", "hours", "--hours", "3"])
    let list = try fixture(BrainWorkflows.self, "brain-workflows.json")
    #expect(S.Choice(list.workflows[1].schedule, provider: "codex") == .init(repeatEvery: .weekly, provider: "claude", time: "08:00", weekday: "mon", hours: 6))
    #expect(S.Choice(nil, provider: "codex").repeatEvery == .weekly)
    var cal = Calendar(identifier: .gregorian)
    cal.timeZone = TimeZone(identifier: "UTC")!
    #expect(S.time(from: S.date(fromTime: "09:05", calendar: cal), calendar: cal) == "09:05")
    #expect(S.runningLine("Claude Code", seconds: 61).hasPrefix("Claude Code is running it… 1:01"))
}

@Test func decodesWorkflowRunAndScheduleReplies() throws {
    let ran = try HaryXFailure.decode(BrainWorkflowRan.self, stdout: Data(#"{"ok":true,"name":"weekly","note":"inbox/2026-12-22 weekly.md"}"#.utf8), status: 0, stderr: "").get()
    #expect(BrainWorkflowSchedule.savedLine(ran.note) == "Saved inbox/2026-12-22 weekly.md")
    let off = try HaryXFailure.decode(BrainWorkflowScheduled.self, stdout: Data(#"{"ok":true,"name":"weekly","workflow":null}"#.utf8), status: 0, stderr: "").get()
    #expect(off.workflow == nil)
    let failure = HaryXFailure.decode(BrainWorkflowRan.self, stdout: Data(#"{"ok":false,"code":"failed","message":"Choose a provider to run it with."}"#.utf8), status: 1, stderr: "")
    #expect(throws: HaryXFailure(code: "failed", message: "Choose a provider to run it with.")) { try failure.get() }
}

@Test func decodesWorkflowReplies() throws {
    let applied = try HaryXFailure.decode(BrainWorkflowApplied.self, stdout: Data(#"{"ok":true,"workflow":{"name":"a","description":null,"state":"applied","sha256":"x","agentsLinked":[],"agentsSkipped":[],"problem":null}}"#.utf8), status: 0, stderr: "").get()
    #expect(applied.workflow.state == "applied")
    let diff = try HaryXFailure.decode(BrainWorkflowDiff.self, stdout: Data(#"{"ok":true,"name":"a","diff":"+x\n"}"#.utf8), status: 0, stderr: "").get()
    #expect(diff.diff == "+x\n")
    let failure = HaryXFailure.decode(BrainWorkflowDiff.self, stdout: Data(#"{"ok":false,"code":"changed","message":"It changed."}"#.utf8), status: 1, stderr: "")
    #expect(throws: HaryXFailure(code: "changed", message: "It changed.")) { try failure.get() }
}

@Test func decodesGeneratedWorkflowAndChecksNames() throws {
    let json = #"{"ok":true,"name":"a-1","path":"_workflows/a-1/SKILL.md","workflow":{"name":"a-1","description":"d","state":"not-applied","sha256":"x","agentsLinked":[],"agentsSkipped":[],"problem":null}}"#
    let g = try HaryXFailure.decode(BrainWorkflowGenerated.self, stdout: Data(json.utf8), status: 0, stderr: "").get()
    #expect(g.path == "_workflows/a-1/SKILL.md" && g.workflow.sha256 == "x")
    #expect(BrainWorkflow.validName("a-1") && BrainWorkflow.validName(String(repeating: "a", count: 64)))
    #expect(!BrainWorkflow.validName("") && !BrainWorkflow.validName("-a") && !BrainWorkflow.validName("A") && !BrainWorkflow.validName("a b"))
    #expect(!BrainWorkflow.validName(String(repeating: "a", count: 65)))
    #expect(BrainWorkflow.validDescription("x") && !BrainWorkflow.validDescription("  \n"))
    #expect(!BrainWorkflow.validDescription(String(repeating: "x", count: 4001)))
}

@Test func cancellingTheTaskEndsTheCLI() async throws {
    let cli = CSwapCLI(executable: URL(fileURLWithPath: "/bin/sleep"))
    let started = Date()
    let task = Task { try await cli.run(["30"], cancellable: true) }
    try await Task.sleep(for: .milliseconds(300))
    task.cancel()
    let r = try await task.value
    #expect(r.status != 0 && Date().timeIntervalSince(started) < 10)
}

@Test func anOrdinaryCommandRunsToTheEndWhenItsTaskIsCancelled() async throws {
    let cli = CSwapCLI(executable: URL(fileURLWithPath: "/bin/sleep"))
    let task = Task { try await cli.run(["1"]) }
    try await Task.sleep(for: .milliseconds(100))
    task.cancel()
    let r = try await task.value
    #expect(r.status == 0)
}
