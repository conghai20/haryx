import Foundation
import Testing
@testable import HaryXCore

private func contract(_ name: String) throws -> Data {
    try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/\(name)"))
}

private func codexAccount(num: Int = 1, email: String? = "a@example.com", active: Bool = true, signedIn: Bool = true,
                          five: Codex.Window? = nil, week: Codex.Window? = nil) -> Codex.Account {
    Codex.Account(num: num, alias: nil, active: active, credential: "chatgpt", email: email, plan: "plus",
                  keyHint: nil, signedIn: signedIn, usage: Codex.Usage(fiveHour: five, sevenDay: week))
}

@Test func decodesTheCodexList() throws {
    let list = try Codex.decode(Codex.List.self, contract("accounts-codex.json"))
    #expect(list.active == 1)
    #expect(list.accounts.count == 2)
    let chatgpt = list.accounts[0], key = list.accounts[1]
    #expect(chatgpt.active && !key.active)
    #expect(chatgpt.displayName == "home")
    #expect(chatgpt.kind == "ChatGPT Plus")
    #expect(chatgpt.identityKey == "codex:alice@example.com")
    #expect(chatgpt.signedIn)
    let five = try #require(chatgpt.usage?.fiveHour)
    #expect(five.utilization == 40)
    #expect(five.percentLeft == 60)
    #expect(five.source == "log")
    #expect(five.expectedPct == 44.4)
    #expect(five.willLastToReset == true)
    #expect(five.resetsAt == ISO8601DateFormatter().date(from: "2026-11-29T06:13:20Z"))
    #expect(!five.aheadOfPace && !five.runsOutEarly)
    #expect(chatgpt.tightest?.label == "5-hour")
    #expect(key.isAPIKey)
    #expect(key.kind == "API key …abcd")
    #expect(key.displayName == "Account 2")
    #expect(key.usage == nil)
    #expect(key.identityKey == "codex:key-abcd")
}

@Test func anUnknownUsageShapeHidesTheBarsNotTheAccount() throws {
    let json = #"{"num":3,"alias":null,"active":false,"provider":"codex","credential":"chatgpt","email":"b@example.com","plan":null,"keyHint":null,"signedIn":false,"usage":{"fiveHour":"weird"}}"#
    let a = try Codex.decode(Codex.Account.self, Data(json.utf8))
    #expect(a.usage == nil)
    #expect(!a.signedIn)
    #expect(a.displayName == "b@example.com")
    #expect(a.kind == "ChatGPT")
}

@Test func decodesTheCodexUsageReport() throws {
    let report = try UsageHistory.decode(UsageHistory.Report.self, contract("usage-report-codex.json"))
    #expect(report.provider == "codex")
    #expect(report.estimate == true)
    #expect(report.by == "account")
    #expect(report.rows.count == 2)
    #expect(report.rows[0].cachedInput == 15_120_000)
    #expect(report.rows[0].reasoning == 241_000)
    #expect(report.rows[1].key == "unknown")
    #expect(report.rows[1].cost == nil)
    #expect(report.total.reasoning == 263_000)
}

@Test func decodesTheCLIsSwitchRepairAndAutoOutput() throws {
    // Shapes printed by `haryx ai --provider codex … --json` (cli/crates/haryx/src/commands/codex.rs).
    let switched = try Codex.decode(Codex.SwitchResult.self, Data(#"{"schemaVersion":1,"provider":"codex","active":2,"savedNew":null,"warning":"Codex sessions already running stay on home until restarted."}"#.utf8))
    #expect(switched.active == 2)
    #expect(switched.warning?.hasPrefix("Codex sessions already running") == true)
    #expect(switched.helper == nil && !switched.restartHeldBack)
    let held = try Codex.decode(Codex.SwitchResult.self, Data(#"{"schemaVersion":1,"provider":"codex","active":2,"savedNew":null,"backup":null,"warning":"codex running: …","helper":"waiting","helperSessions":["codex","Codex app"]}"#.utf8))
    #expect(held.restartHeldBack && held.helperSessions == ["codex", "Codex app"])
    let restart = try Codex.decode(Codex.ServerRestart.self, Data(#"{"schemaVersion":1,"provider":"codex","restarted":true}"#.utf8))
    #expect(restart.restarted)

    func repair(_ body: String) throws -> Codex.Repair {
        try Codex.decode(Codex.RepairEnvelope.self, Data(#"{"schemaVersion":1,"provider":"codex","repair":\#(body)}"#.utf8)).repair
    }
    #expect(try repair(#"{"result":"clean"}"#) == .clean)
    #expect(try repair(#"{"result":"idle"}"#) == .idle)
    #expect(try repair(#"{"result":"adopted","active":1}"#) == .adopted(active: 1))
    #expect(try repair(#"{"result":"unknown","email":"x@y.z"}"#) == .unknown(email: "x@y.z"))
    #expect(try repair(#"{"result":"later"}"#) == .other("later"))

    let reinstalled = try repair(#"{"result":"reinstalled","intruder":2,"active":1}"#)
    #expect(reinstalled == .reinstalled(intruder: 2, active: 1))
    let accounts = [codexAccount(num: 1, email: "a@example.com"), codexAccount(num: 2, email: "b@example.com", active: false)]
    #expect(reinstalled.message(accounts: accounts)
        == "A running Codex session signed back in as b@example.com; HaryX switched it back to a@example.com. Restart that session to use a@example.com.")
    #expect(Codex.Repair.clean.message(accounts: accounts) == nil)

    let auto = try Codex.decode(Codex.AutoSwitch.self, Data(#"{"schemaVersion":1,"provider":"codex","autoSwitch":true,"threshold":95.0,"apiKeysAsOverflow":false}"#.utf8))
    #expect(auto.autoSwitch && auto.threshold == 95 && !auto.apiKeysAsOverflow)

    let saved = try Codex.decode(Codex.Saved.self, Data(#"{"schemaVersion":1,"account":{"num":1,"alias":"api","active":false,"provider":"codex","credential":"api_key","email":null,"plan":null,"keyHint":"1234","signedIn":true,"usage":null}}"#.utf8))
    #expect(saved.account.alias == "api")
    #expect(try Codex.decode(Codex.Removed.self, Data(#"{"schemaVersion":1,"removed":1,"provider":"codex"}"#.utf8)).removed == 1)
}

@Test func codexHomeFollowsCODEX_HOME() {
    #expect(Codex.home(environment: ["CODEX_HOME": "/tmp/cx"], userHome: "/Users/me") == "/tmp/cx")
    #expect(Codex.home(environment: [:], userHome: "/Users/me") == "/Users/me/.codex")
    #expect(Codex.home(environment: ["CODEX_HOME": ""], userHome: "/Users/me") == "/Users/me/.codex")
}

@Test func codexAlertsAreKeyedByIdentityAndFireOnLevelsAndForecast() {
    let reset = Date(timeIntervalSince1970: 1_800_000_000)
    let runOut = reset.addingTimeInterval(-3600)
    let hot = codexAccount(five: Codex.Window(utilization: 96, resetsAt: reset, expectedPct: 50,
                                              projectedExhaustionAt: runOut, willLastToReset: false))
    let notices = NotificationRules.codex(previous: [], current: [hot])
    let keys = notices.map(\.key)
    #expect(keys.contains("usage:codex:a@example.com:5-hour:95:\(NotificationRules.windowKey(reset))"))
    #expect(keys.contains("pace:codex:a@example.com:5-hour:\(NotificationRules.windowKey(reset))"))
    #expect(notices.allSatisfy { $0.title.hasPrefix("Codex: ") })
    #expect(keys.allSatisfy { NotificationRules.scope(of: $0) == .codex })

    // Only the active account's levels alert; an inactive one is quiet.
    let idle = codexAccount(active: false, five: Codex.Window(utilization: 99, resetsAt: reset))
    #expect(NotificationRules.codex(previous: [], current: [idle]).isEmpty)

    // A signed-out account asks to sign in again, under a re-arming key.
    let out = NotificationRules.codex(previous: [], current: [codexAccount(active: false, signedIn: false)])
    #expect(out.map(\.key) == ["relogin:codex:a@example.com"])

    // A spent window that resets says so.
    let spent = codexAccount(five: Codex.Window(utilization: 100, resetsAt: reset))
    let fresh = codexAccount(five: Codex.Window(utilization: 2, resetsAt: reset.addingTimeInterval(18_000)))
    #expect(NotificationRules.codex(previous: [spent], current: [fresh]).contains { $0.category == .reset })
}

@Test func noticeScopesKeepClaudeAndCodexApart() {
    #expect(NotificationRules.scope(of: "relogin:codex:a@example.com") == .codex)
    #expect(NotificationRules.scope(of: "relogin:me@example.com|org") == .claude)
    #expect(NotificationRules.scope(of: "switch:x:1") == .claude)
}

@Test func theWidgetShowsActiveCodexOnlyWhenNoClaudeAccountIsActive() throws {
    let codex = [codexAccount(five: Codex.Window(utilization: 40), week: Codex.Window(utilization: 10))]
    let none = WidgetSnapshot(accounts: [], codex: codex)
    #expect(none.rows.count == 1)
    let row = try #require(none.rows.first)
    #expect(row.provider == "codex" && row.isActive)
    #expect(row.name == "Codex · a@example.com")
    #expect(row.fivePct == 40 && row.weekPct == 10)

    // An API key has no limits to show, so it never fills in.
    let key = Codex.Account(num: 2, alias: nil, active: true, credential: "api_key", email: nil, plan: nil,
                            keyHint: "abcd", signedIn: true, usage: nil)
    #expect(WidgetSnapshot(accounts: [], codex: [key]).rows.isEmpty)

    let back = WidgetSnapshot.decode(try none.encoded())
    #expect(back == none)
}

@Test func decodesTheCodexSessions() throws {
    let list = try Codex.decode(Codex.Sessions.self, contract("sessions-codex.json"))
    #expect(list.sessions.count == 2)
    let stuck = list.sessions[0], other = list.sessions[1]
    #expect(stuck.limitReached)
    #expect(stuck.title == "app")
    #expect(stuck.ownerName == "home")
    #expect(stuck.account?.num == 1)
    #expect(stuck.model == "gpt-5.5-codex")
    #expect(stuck.limits?.fiveHour?.utilization == 100)
    #expect(stuck.updatedAt == ISO8601DateFormatter().date(from: "2026-12-05T10:00:05Z"))
    #expect(!other.limitReached)
    #expect(other.account == nil)
    #expect(other.ownerName == "Unknown account")
    #expect(other.limits == nil)
}

@Test func aSessionContinuesOnlyOnOtherSignedInAccounts() {
    let session = Codex.Session(id: "0199-a", account: .init(num: 1, alias: nil, email: "a@example.com"), limitReached: true)
    let accounts = [codexAccount(num: 1), codexAccount(num: 2, active: false),
                    codexAccount(num: 3, active: false, signedIn: false)]
    #expect(session.handoffTargets(accounts).map(\.num) == [2])
    #expect(Codex.Session(id: "x").handoffTargets(accounts).map(\.num) == [1, 2])
}

@Test func acceptsOnlySessionIds() {
    #expect(Codex.isSessionId(" 0199a1b2-0000-7000-8000-00000000cafe "))
    #expect(!Codex.isSessionId(""))
    #expect(!Codex.isSessionId("a b"))
    #expect(!Codex.isSessionId("x; rm -rf ~"))
    #expect(!Codex.isSessionId(String(repeating: "a", count: 81)))
    #expect(Codex.isSessionId("my_session-2"))
    #expect(!Codex.isSessionId("-c"))
    #expect(!Codex.isSessionId("--config=x"))
    #expect(!Codex.isSessionId("_x"))
}
