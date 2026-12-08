import Foundation
import Testing
@testable import HaryXCore

@Test func widgetSnapshotPutsTheActiveAccountFirstAndRoundTrips() throws {
    let list = try decodeFixture()
    let snap = WidgetSnapshot(accounts: list.accounts)
    #expect(snap.rows.first?.isActive == true)
    #expect(snap.rows.count == list.accounts.filter { !$0.isDisabled && !$0.isAPIKey }.count)
    let back = WidgetSnapshot.decode(try snap.encoded())
    #expect(back == snap)
    #expect(WidgetSnapshot.decode(Data("{}".utf8)) == nil)
    #expect(WidgetSnapshot.path(home: "/Users/me") == "/Users/me/Library/Application Support/HaryX/widget.json")
}

@Test func widgetSnapshotKeepsClaudeFirstWhenAClaudeAccountIsActive() throws {
    let list = try decodeFixture()
    let codex = Codex.Account(num: 1, alias: "home", active: true, credential: "chatgpt", email: "a@example.com",
                              plan: "plus", keyHint: nil, signedIn: true, usage: nil)
    #expect(WidgetSnapshot(accounts: list.accounts, codex: [codex]) == WidgetSnapshot(accounts: list.accounts))
    // A snapshot written before Codex rows existed still decodes.
    let old = #"{"rows":[{"number":1,"name":"me","isActive":true,"fivePct":10,"weekPct":20}]}"#
    #expect(WidgetSnapshot.decode(Data(old.utf8))?.rows.first?.provider == nil)
}
