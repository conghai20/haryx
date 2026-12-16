import Foundation
import Testing
@testable import HaryXCore

private func contract(_ name: String) throws -> Data {
    try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/\(name)"))
}

private func feed() throws -> Feed.Payload { try Feed.decode(contract("accounts-all.json")) }

/// The fixture with one account's fields replaced, for before/after notices.
private func feed(editing id: String, _ edit: (inout [String: Any]) -> Void) throws -> Feed.Payload {
    var json = try JSONSerialization.jsonObject(with: contract("accounts-all.json")) as! [String: Any]
    var accounts = json["accounts"] as! [[String: Any]]
    let i = accounts.firstIndex { $0["id"] as? String == id }!
    edit(&accounts[i])
    json["accounts"] = accounts
    return try Feed.decode(JSONSerialization.data(withJSONObject: json))
}

@Test func decodesGrokCopilotAndZedFromTheFeed() throws {
    let payload = try feed()
    let grok = try #require(payload.providers.first { $0.id == "grok" })
    let copilot = try #require(payload.providers.first { $0.id == "copilot" })
    let zed = try #require(payload.providers.first { $0.id == "zed" })
    #expect(grok.autoSwitch == Feed.AutoSwitch(on: true, threshold: 95) && grok.supports.autoSwitch && grok.supports.switch)
    #expect(copilot.name == "GitHub Copilot" && copilot.autoSwitch?.on == false && copilot.supports.autoSwitch)
    #expect(zed.autoSwitch == nil && !zed.supports.autoSwitch && zed.supports.switch)

    let grok1 = try #require(payload.accounts.first { $0.id == "grok:1" })
    #expect(grok1.windows.map(\.kind) == ["month"] && grok1.windows[0].pct == 42 && grok1.windows[0].willLastToReset == true)
    let copilot2 = try #require(payload.accounts.first { $0.id == "copilot:2" })
    #expect(!copilot2.signedIn && copilot2.windows.isEmpty && copilot2.usageError == "GitHub refused the sign-in (401)")
    #expect(payload.accounts.filter { $0.provider == "zed" }.allSatisfy { $0.windows.isEmpty && $0.usageError == nil })

    let kiro = try #require(payload.providers.first { $0.id == "kiro" })
    #expect(kiro.name == "Kiro" && kiro.autoSwitch?.on == false && kiro.supports.autoSwitch && kiro.supports.switch)
    let kiro1 = try #require(payload.accounts.first { $0.id == "kiro:1" })
    #expect(kiro1.label == "work" && kiro1.plan == "KIRO PRO" && kiro1.windows.map(\.kind) == ["month"] && kiro1.windows[0].pct == 61)
}

@Test func newProvidersComeAfterCodexInEveryList() {
    #expect(Feed.order.suffix(4) == ["grok", "copilot", "zed", "kiro"])
    #expect(SwapProviders.autoSwitchIds == ["grok", "copilot", "kiro"])
    #expect(SwapProviders.name("copilot") == "GitHub Copilot" && SwapProviders.name("codex") == nil)
    #expect(SwapProviders.readsUsage("grok") && !SwapProviders.readsUsage("zed"))
    #expect(SwapProviders.bundleId("zed") == "dev.zed.Zed" && SwapProviders.bundleId("grok") == nil)
    #expect(SwapProviders.bundleId("kiro") == "dev.kiro.desktop" && SwapProviders.readsUsage("kiro"))
    #expect(SwapProviders.autoSwitchIds.contains("kiro") && SwapProviders.appSignIn.contains("kiro"))
}

@Test func readsTheAppRunningRefusal() {
    let out = #"{"error":{"type":"AppRunningError","message":"Zed is running","code":"appRunning","app":"Zed","pids":[4242]}}"#
    let refusal = SwapProviders.AppRunning.parse(Data(out.utf8))
    #expect(refusal == SwapProviders.AppRunning(app: "Zed", pids: [4242], message: "Zed is running"))
    #expect(refusal?.question == "Quit Zed to switch?" && refusal?.detail == "It reopens on the new account.")
    let other = #"{"error":{"type":"ValidationError","message":"no such account"}}"#
    #expect(SwapProviders.AppRunning.parse(Data(other.utf8)) == nil)
    #expect(SwapProviders.AppRunning.parse(Data("not json".utf8)) == nil)
}

@Test func onlyCopilotWarnsAboutRunningSessions() throws {
    let done = try CSwapJSON.decoder.decode(SwapProviders.Switched.self, from: Data(#"{"runningCli":[1,2],"reopened":null}"#.utf8))
    #expect(done.runningCli == [1, 2] && done.reopened == nil)
    #expect(SwapProviders.runningSessionsNote(provider: "copilot", account: "work", running: 2)
        == "GitHub Copilot sessions already running stay on the old account. Restart them to use work.")
    #expect(SwapProviders.runningSessionsNote(provider: "copilot", account: "work", running: 0) == nil)
    #expect(SwapProviders.runningSessionsNote(provider: "grok", account: "work", running: 3) == nil)
}

@Test func feedNoticesCoverLevelsPaceSignOutAndReset() throws {
    let hot = try feed(editing: "grok:1") { a in
        a["windows"] = [["kind": "month", "label": "Month", "pct": 96.0, "resetsAt": "2027-01-01T00:00:00Z",
                         "expectedPct": 50.0, "projectedExhaustionAt": "2026-12-20T00:00:00Z", "willLastToReset": false]]
    }
    let grok = hot.accounts.filter { $0.provider == "grok" }
    let keys = NotificationRules.feed(name: "Grok", previous: [], current: grok).map(\.key)
    #expect(keys.contains { $0.hasPrefix("usage:grok:1:month:95:") })
    #expect(keys.contains { $0.hasPrefix("pace:grok:1:month:") })
    let titles = NotificationRules.feed(name: "Grok", previous: [], current: grok).map(\.title)
    #expect(titles.contains { $0.hasSuffix("at 96% of monthly limit") })
    #expect(keys.allSatisfy { NotificationRules.scope(of: $0) == .feed("grok") })

    let copilot = try feed().accounts.filter { $0.provider == "copilot" }
    let signedOut = NotificationRules.feed(name: "GitHub Copilot", previous: [], current: copilot)
    #expect(signedOut.map(\.key) == ["relogin:copilot:2"])
    #expect(signedOut.first?.title == "GitHub Copilot: hubot is signed out")

    let reset = try feed().accounts.filter { $0.provider == "grok" }
    let resetKeys = NotificationRules.feed(name: "Grok", previous: grok, current: reset).map(\.key)
    #expect(resetKeys.contains { $0.hasPrefix("reset:grok:1:month:") })
}

@Test func sharesItsWordsWithTheWindowsApp() {
    #expect(SwapProviders.removeMessage == "HaryX forgets this account on this Mac. The sign-in the tool uses now is left alone, and copies synced to your other machines stay.")
    #expect(SwapProviders.autoSwitchCaption(name: "Grok") == "Moves Grok to the signed-in account with the most left when the one in use reaches the line.")
    #expect(SwapProviders.autoSwitchFooter == "Checks every 5 minutes, even with HaryX closed.")
    #expect(SwapProviders.appAddTitle("zed") == "Sign in in Zed, then come back")
    #expect(SwapProviders.appAddMessage("kiro") == "HaryX opens Kiro and waits up to 10 minutes for the new sign-in. If Kiro is open, it quits and reopens first.")
    #expect(SwapProviders.appAddButton("kiro") == "Open Kiro")
    #expect(SwapProviders.AppRunning.quitButton == "Quit and Reopen")
}

@Test func zedHasNoUsageNotices() throws {
    let zed = try feed().accounts.filter { $0.provider == "zed" }
    #expect(NotificationRules.feed(name: "Zed", previous: zed, current: zed).isEmpty)
}

@Test func swapThresholdTakesFiftyToHundredAndSaysMonthly() {
    #expect(ThresholdRule.swap.clamped(30) == 50 && ThresholdRule.swap.clamped(120) == 100)
    #expect(ThresholdRule.swap.rangeText == "50–100%" && ThresholdRule.swap.windows == "its monthly allowance")
}

@Test func doctorWarningsBelongToTheirProvider() throws {
    let json = #"{"ready":true,"claude":"/usr/local/bin/claude","signedIn":true,"installCommand":"x","problems":[],"warnings":[{"provider":"copilot","message":"GH_TOKEN is set: Copilot uses it, not the saved sign-in."}]}"#
    let setup = try CSwapJSON.decoder.decode(ClaudeSetup.self, from: Data(json.utf8))
    #expect(setup.warnings(for: "copilot") == ["GH_TOKEN is set: Copilot uses it, not the saved sign-in."])
    #expect(setup.warnings(for: "grok").isEmpty)
}

@Test func theWidgetAddsGrokCopilotAndKiroMonthRows() throws {
    let payload = try feed()
    let snap = WidgetSnapshot(accounts: [], others: payload.accounts)
    #expect(snap.rows.map(\.provider) == ["grok", "copilot", "kiro"])
    #expect(snap.rows[2].name == "Kiro · work" && snap.rows[2].monthPct == 61)
    let grok = try #require(snap.rows.first)
    #expect(grok.isMonthly && grok.monthPct == 42 && grok.name == "Grok · home" && grok.fivePct == nil)
    #expect(snap.rows[1].name == "GitHub Copilot · octocat" && snap.rows[1].monthPct == 12.5)
    let round = try #require(WidgetSnapshot.decode(snap.encoded()))
    #expect(round == snap)
}
