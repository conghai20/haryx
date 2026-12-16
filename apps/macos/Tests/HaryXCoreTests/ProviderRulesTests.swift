import Foundation
import Testing
@testable import HaryXCore

private func contract(_ name: String) throws -> Data {
    try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/\(name)"))
}

@Test func claudeAlwaysShowsAndOthersNeedAccountsOrAnError() {
    let none = ProviderRules.shown(hidden: [], accounts: ["claude": 0, "gemini": 0, "antigravity": 0, "codex": 0], failed: [])
    #expect(none == ["claude"])
    let some = ProviderRules.shown(hidden: [], accounts: ["claude": 0, "gemini": 0, "antigravity": 2, "codex": 1],
                                   failed: ["gemini"])
    #expect(some == ["claude", "gemini", "antigravity", "codex"])
    #expect(ProviderRules.shown(hidden: ["claude", "gemini"], accounts: ["claude": 3, "codex": 1], failed: ["gemini"]) == ["codex"])
    // Everything hidden still leaves the panel a row.
    #expect(ProviderRules.shown(hidden: ["claude"], accounts: ["claude": 3], failed: []) == ["claude"])
}

@Test func theAddMenuSkipsHiddenProviders() {
    #expect(ProviderRules.addMenu(hidden: []) == ["claude", "gemini", "antigravity", "codex", "grok", "copilot", "zed", "kiro"])
    #expect(ProviderRules.addMenu(hidden: ["gemini", "claude"]) == ["antigravity", "codex", "grok", "copilot", "zed", "kiro"])
}

@Test func aFoldedSummaryCountsAccountsAtAndNearTheirLimit() {
    #expect(ProviderRules.limitSummary([nil, 10, 89.9]) == nil)
    #expect(ProviderRules.limitSummary([100, 120, 95, 90, nil]) == "2 at limit · 2 near limit")
    #expect(ProviderRules.limitSummary([91]) == "1 near limit")
    #expect(ProviderRules.limitSummary([100]) == "1 at limit")
}

@Test func aCardLabelSumsUpItsReading() {
    #expect(ProviderRules.cardLabel(name: "work", provider: "Claude", pct: 42.7, span: "5-hour", inUse: true)
        == "work, Claude, 42% of 5-hour used, in use")
    #expect(ProviderRules.cardLabel(name: "Key …abcd", provider: "Codex", pct: nil, span: nil, inUse: false)
        == "Key …abcd, Codex, no reading")
}

@Test func theCodexThresholdStaysInFiftyToAHundredInStepsOfFive() {
    #expect(Codex.AutoSwitch.thresholdRange == 50...100 && Codex.AutoSwitch.thresholdStep == 5)
    #expect(Codex.AutoSwitch.clampedThreshold(30) == 50)
    #expect(Codex.AutoSwitch.clampedThreshold(120) == 100)
    #expect(Codex.AutoSwitch.clampedThreshold(83) == 85)
    #expect(Codex.AutoSwitch.clampedThreshold(90) == 90)
}

@Test func theUnknownCommandMatcherKnowsEveryWordingOfAnOlderCLI() {
    for text in ["error: unrecognized subcommand 'accounts'", "error: unexpected argument '--only' found",
                 "Invalid subcommand", "Unknown command: accounts"] {
        #expect(Feed.isUnknownCommand(status: 2, stderr: text), "\(text)")
    }
    #expect(!Feed.isUnknownCommand(status: 0, stderr: "unknown command"))
    #expect(!Feed.isUnknownCommand(status: 1, stderr: "Gemini CLI is not installed"))
}

@Test func theRunPicksTheSignedInAccountWithTheMostLeft() throws {
    let feed = try Feed.decode(contract("accounts-all.json"))
    let agy = feed.accounts.filter { $0.provider == "antigravity" }
    #expect(Feed.mostLeft(agy)?.id == "antigravity:1", "the signed-out account 2 is never next")
    let codex = feed.accounts.filter { $0.provider == "codex" }
    #expect(Feed.mostLeft(codex)?.id == "codex:1", "a key with no reading is skipped")
    #expect(Feed.mostLeft([]) == nil)
}

@Test func anOlderCLIsPerProviderListsReadAsTheFeed() throws {
    let codexList = Data(#"""
    {"active":1,"accounts":[
      {"num":1,"alias":"home","active":true,"credential":"chatgpt","email":"a@x.com","plan":"plus","signedIn":true,
       "usage":{"fiveHour":{"utilization":40,"resetsAt":"2026-11-29T06:13:20Z","expectedPct":44.4},
                "sevenDay":{"utilization":null}}},
      {"num":2,"alias":null,"active":false,"credential":"api_key","keyHint":"abcd","signedIn":true,"usage":null}]}
    """#.utf8)
    let gemini = Data(#"{"active":2,"accounts":[{"num":2,"alias":null,"credential":"api_key","keyHint":"9f9f","vertex":null,"active":true}]}"#.utf8)
    let payload = try LegacyFeed.payload(.init(gemini: gemini, antigravity: contract("antigravity-list.json"),
                                               antigravityUsage: contract("antigravity-usage.json"), codex: codexList))
    #expect(payload.providers.map(\.id) == ["gemini", "antigravity", "codex"])
    let agyProvider = try #require(payload.providers.first { $0.id == "antigravity" })
    #expect(agyProvider.autoSwitch?.on == true && agyProvider.supports.autoSwitch && !agyProvider.supports.switch)
    #expect(payload.providers.first { $0.id == "codex" }?.supports == Feed.Supports(switch: true, sessions: true, autoSwitch: true))

    let home = try #require(payload.accounts.first { $0.id == "codex:1" })
    #expect(home.active && home.label == "home" && home.plan == "plus")
    #expect(home.windows.map(\.kind) == ["fiveHour"] && home.windows[0].pct == 40 && home.windows[0].expectedPct == 44.4)
    #expect(try home.decodeExtras(Codex.Account.self).usage?.fiveHour?.utilization == 40)
    let key = try #require(payload.accounts.first { $0.id == "codex:2" })
    #expect(key.isAPIKey && key.label == "Key …abcd" && key.windows.isEmpty)

    let g = try #require(payload.accounts.first { $0.id == "gemini:2" })
    #expect(g.active && g.label == "Key …9f9f")
    #expect(try g.decodeExtras(Gemini.Account.self).keyHint == "9f9f")

    let agy1 = try #require(payload.accounts.first { $0.id == "antigravity:1" })
    #expect(agy1.windows.map(\.label) == ["Gemini Models · Week", "Gemini Models · 5-hour"])
    #expect(agy1.windows.map(\.pct) == [9, 0] && agy1.tightest?.kind == "sevenDay")
    #expect(try agy1.decodeExtras(Antigravity.Account.self).profile == "/Users/someone/.gemini/haryx-agy-1")
    let agy2 = try #require(payload.accounts.first { $0.id == "antigravity:2" })
    #expect(!agy2.signedIn && agy2.usageError == "not signed in" && agy2.label == "Account 2")
}

@Test func aProviderAnOlderCLIDidNotReadIsLeftOut() throws {
    let payload = try LegacyFeed.payload(.init(antigravity: contract("antigravity-list.json")))
    #expect(payload.providers.map(\.id) == ["antigravity"])
    #expect(payload.accounts.allSatisfy { $0.windows.isEmpty })
}

@Test func aProviderWhoseOldListFailedComesBackWithItsError() throws {
    let payload = try LegacyFeed.payload(.init(antigravity: contract("antigravity-list.json"),
                                               failed: ["codex": "codex list failed", "gemini": "no gemini"]))
    #expect(payload.providers.map(\.id) == ["antigravity", "gemini", "codex"])
    let codex = try #require(payload.providers.first { $0.id == "codex" })
    #expect(codex.error == "codex list failed" && codex.name == "Codex")
    #expect(payload.providers.first { $0.id == "gemini" }?.error == "no gemini")
    #expect(!payload.accounts.contains { $0.provider != "antigravity" })
}
