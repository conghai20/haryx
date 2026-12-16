import Foundation
import Testing
@testable import HaryXCore

private func contract(_ name: String) throws -> Data {
    try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/\(name)"))
}

@Test func decodesTheFeed() throws {
    let feed = try Feed.decode(contract("accounts-all.json"))
    #expect(feed.providers.map(\.id) == ["claude", "gemini", "antigravity", "codex", "grok", "copilot", "zed", "kiro"])
    let gemini = try #require(feed.providers.first { $0.id == "gemini" })
    #expect(gemini.error == "Gemini CLI is not installed")
    #expect(!gemini.supports.autoSwitch && gemini.supports.switch)
    let agy = try #require(feed.providers.first { $0.id == "antigravity" })
    #expect(agy.autoSwitch == Feed.AutoSwitch(on: true, threshold: nil))
    #expect(!agy.supports.switch && agy.error == nil)
    let claude = try #require(feed.providers.first { $0.id == "claude" })
    #expect(claude.supports.wake && claude.supports.mappings && claude.supports.profiles)
    #expect(claude.extras?["activeAccountNumber"] == .number(3))
    #expect(!feed.accounts.contains { $0.provider == "gemini" })

    let codex = try #require(feed.accounts.first { $0.id == "codex:1" })
    #expect(codex.active && codex.signedIn && codex.plan == "plus" && codex.label == "home")
    #expect(codex.windows.map(\.kind) == ["fiveHour", "sevenDay"])
    #expect(codex.tightest?.kind == "fiveHour" && codex.tightest?.pct == 40)
    #expect(codex.windows[0].expectedPct == 44.4)
    #expect(codex.windows[0].resetsAt == ISO8601DateFormatter().date(from: "2026-11-29T06:13:20Z"))

    let key = try #require(feed.accounts.first { $0.id == "codex:2" })
    #expect(key.isAPIKey && key.keyHint == "abcd" && key.label == "Key …abcd")
    #expect(key.windows.isEmpty && key.tightest == nil)

    let agy2 = try #require(feed.accounts.first { $0.id == "antigravity:2" })
    #expect(!agy2.signedIn && agy2.usageError == "not signed in")
    let agy1 = try #require(feed.accounts.first { $0.id == "antigravity:1" })
    #expect(agy1.windows.first?.group == "Gemini Models")
    #expect(agy1.tightest?.label == "Gemini Models · Week")

    let claude1 = try #require(feed.accounts.first { $0.id == "claude:1" })
    #expect(claude1.tightest?.kind == "sevenDay")
    #expect(claude1.windows[1].resetsAt != nil, "microsecond offsets parse")
    let claude4 = try #require(feed.accounts.first { $0.id == "claude:4" })
    #expect(claude4.disabled && !claude4.signedIn)
}

@Test func storesDecodeTheirOwnModelsFromExtras() throws {
    let feed = try Feed.decode(contract("accounts-all.json"))
    let codex = try #require(feed.accounts.first { $0.id == "codex:1" }).decodeExtras(Codex.Account.self)
    #expect(codex.num == 1 && codex.active && codex.displayName == "home")
    #expect(codex.usage?.fiveHour?.utilization == 40)
    #expect(codex.usage?.sevenDay?.readAt == ISO8601DateFormatter().date(from: "2026-11-29T03:26:40Z"))
    let agy = try #require(feed.accounts.first { $0.id == "antigravity:1" }).decodeExtras(Antigravity.Account.self)
    #expect(agy.num == 1 && agy.email == "someone@gmail.com" && agy.signedIn)
    #expect(agy.profile == "/Users/someone/.gemini/haryx-agy-1")
}

@Test func tightestSkipsWindowsWithoutAReadingAndKeepsTheFirstOfATie() {
    let a = Feed.Window(kind: "fiveHour", label: "5-hour", pct: 50)
    let b = Feed.Window(kind: "sevenDay", label: "Week", pct: 50)
    let none = Feed.Window(kind: "other", label: "x", pct: nil)
    #expect(Feed.tightest([none, a, b]) == a)
    #expect(Feed.tightest([none]) == nil)
    #expect(Feed.tightest([a, Feed.Window(kind: "other", label: "y", pct: 51)])?.label == "y")
    #expect(a.seconds == 5 * 3600 && none.seconds == nil)
}

@Test func providersRankInTheTableOrder() {
    #expect(["codex", "future", "claude", "antigravity", "gemini"].sorted { Feed.rank($0) < Feed.rank($1) }
        == ["claude", "gemini", "antigravity", "codex", "future"])
}

@Test func recognisesAnOlderCLIWithoutTheFeed() {
    #expect(Feed.isUnknownCommand(status: 2, stderr: "error: unrecognized subcommand 'accounts'\n\nUsage: haryx ai"))
    #expect(!Feed.isUnknownCommand(status: 0, stderr: "unrecognized subcommand"))
    #expect(!Feed.isUnknownCommand(status: 1, stderr: "Error: no accounts"))
    #expect(Feed.isUnknownCommand(status: 2, stderr: "error: invalid value 'grok' for '--only <ONLY>'"))
    #expect(!Feed.isUnknownCommand(status: 2, stderr: "error: invalid value '200' for '--threshold <N>'"))
}

@Test func savedProviderTabMapsToTheOpenRow() {
    #expect(OpenRowMigration.openRow(saved: nil, antigravityHasAccount: true) == "claude")
    #expect(OpenRowMigration.openRow(saved: "", antigravityHasAccount: false) == "claude")
    #expect(OpenRowMigration.openRow(saved: "claude", antigravityHasAccount: true) == "claude")
    #expect(OpenRowMigration.openRow(saved: "codex", antigravityHasAccount: true) == "codex")
    #expect(OpenRowMigration.openRow(saved: "google", antigravityHasAccount: true) == "antigravity")
    #expect(OpenRowMigration.openRow(saved: "google", antigravityHasAccount: false) == "gemini")
    // 0.3.11's own tabs, and the values this version writes, read back unchanged.
    #expect(OpenRowMigration.openRow(saved: "gemini", antigravityHasAccount: true) == "gemini")
    #expect(OpenRowMigration.openRow(saved: "antigravity", antigravityHasAccount: false) == "antigravity")
}

@Test func jsonValueRoundTripsWholeNumbersAsIntegers() throws {
    let value = try JSONDecoder().decode(JSONValue.self, from: Data(#"{"n":3,"f":1.5,"b":true,"s":"x","a":[null]}"#.utf8))
    struct Shape: Decodable { let n: Int; let f: Double; let b: Bool; let s: String }
    let shape = try value.decode(Shape.self)
    #expect(shape.n == 3 && shape.f == 1.5 && shape.b && shape.s == "x")
    #expect(value["a"] == .array([.null]))
}

@Test func hiddenProvidersSyncAsAList() {
    #expect(AppPrefsSync.export(["providersHidden": "gemini,codex"])["providers.hidden"] as? [String] == ["gemini", "codex"])
    #expect(AppPrefsSync.importValues(["providers.hidden": ["antigravity", 3, "bad,id"]])["providersHidden"] as? String == "antigravity")
    #expect(AppPrefsSync.importValues(["providers.hidden": "gemini"])["providersHidden"] == nil)
    #expect(AppPrefsSync.export(["providersHidden": ""])["providers.hidden"] as? [String] == [])
    let merged = AppPrefsSync.overlay(AppPrefsSync.export(["providersHidden": "codex"]), on: ["future.key": 1])
    #expect(merged["future.key"] as? Int == 1)
}
