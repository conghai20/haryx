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
