import Foundation
import Testing
@testable import HaryXCore

private func contract(_ name: String) throws -> Data {
    try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/\(name)"))
}

@Test func decodesTheAntigravityList() throws {
    let list = try Antigravity.decode(Antigravity.List.self, contract("antigravity-list.json"))
    #expect(list.accounts.count == 2)
    #expect(list.autoSwitch)
    // Before auto-switch, the CLI printed no autoSwitch: off.
    #expect(try !Antigravity.decode(Antigravity.List.self, Data(#"{"accounts":[]}"#.utf8)).autoSwitch)
    let signedIn = list.accounts[0], fresh = list.accounts[1]
    #expect(signedIn.displayName == "personal")
    #expect(signedIn.email == "someone@gmail.com")
    #expect(signedIn.signedIn)
    #expect(signedIn.profile == "/Users/someone/.gemini/haryx-agy-1")
    #expect(fresh.displayName == "Account 2")
    #expect(fresh.email == nil && !fresh.signedIn)
}

@Test func decodesTheAntigravityUsage() throws {
    let usage = try Antigravity.decode(Antigravity.Usage.self, contract("antigravity-usage.json"))
    #expect(usage.accounts.count == 2)
    #expect(usage.next == 1)
    let quota = try #require(usage.accounts[0].quota)
    #expect(quota.count == 2)
    #expect(quota[0].windowTitle == "Weekly" && quota[0].percentLeft == 91)
    #expect(quota[0].resetTime == CSwapJSON.parseDate("2026-12-08T06:15:37Z"))
    #expect(quota[1].windowTitle == "5-hour" && quota[1].percentLeft == 100 && quota[1].resetTime == nil)
    let groups = Antigravity.grouped(quota)
    #expect(groups.map(\.group) == ["Gemini Models"])
    #expect(groups[0].windows.map(\.window) == ["weekly", "5h"])
    #expect(usage.accounts[1].quota == nil)
    #expect(usage.accounts[1].error == "not signed in")
}

@Test func groupsQuotaInTheCLIsOrder() {
    let q = { (g: String, w: String) in Antigravity.Quota(group: g, window: w, remainingFraction: 0.5, resetTime: nil) }
    let groups = Antigravity.grouped([q("B", "weekly"), q("A", "weekly"), q("B", "5h")])
    #expect(groups.map(\.group) == ["B", "A"])
    #expect(groups[0].windows.map(\.window) == ["weekly", "5h"])
}

@Test func tightestIsTheWindowWithLeastLeft() {
    let q = { (w: String, f: Double) in Antigravity.Quota(group: "G", window: w, remainingFraction: f, resetTime: nil) }
    #expect(Antigravity.tightest([q("weekly", 0.9), q("5h", 0.3)])?.window == "5h")
    #expect(Antigravity.tightest([]) == nil)
}

@Test func decodesTheAntigravityOutcomeAndDoctor() throws {
    let outcome = #"{"ok":true,"account":{"num":3,"alias":"work","provider":"antigravity","credential":"google","keyHint":null,"vertex":null,"active":false,"email":null,"signedIn":false,"profile":"/p/haryx-agy-3","quota":null},"warnings":[]}"#
    let o = try Antigravity.decode(Antigravity.Outcome.self, Data(outcome.utf8))
    #expect(o.account?.num == 3 && o.account?.displayName == "work")

    let missing = #"{"provider":"antigravity","installed":false,"path":null,"version":null,"supported":false,"minVersion":"1.0.0","install":"curl -fsSL https://example.invalid | sh","accounts":0}"#
    #expect(try Antigravity.decode(Antigravity.Doctor.self, Data(missing.utf8)).problem == "Antigravity CLI is not installed.")
    let old = missing.replacingOccurrences(of: #""installed":false,"path":null,"version":null"#,
                                           with: #""installed":true,"path":"/x/agy","version":"0.9.0""#)
    #expect(try Antigravity.decode(Antigravity.Doctor.self, Data(old.utf8)).problem?.contains("0.9.0 is older than 1.0.0") == true)
    let ok = old.replacingOccurrences(of: #""supported":false"#, with: #""supported":true"#)
    #expect(try Antigravity.decode(Antigravity.Doctor.self, Data(ok.utf8)).problem == nil)
}
