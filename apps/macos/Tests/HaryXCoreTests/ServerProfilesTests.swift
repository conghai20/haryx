import Foundation
import Testing
@testable import HaryXCore

private func entry(_ name: String) -> ServerProfile {
    ServerProfile(name: name, bytes: 1024, pushedAt: 0)
}

@Suite struct ServerProfilesTests {
    @Test func decodesTheContractAsTheAppReadsIt() throws {
        let data = try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../../../packages/contracts/haryx/sync-profiles.json"))
        let result = HaryXFailure.decode(ServerProfileList.self, stdout: data, status: 0, stderr: "")
        let list = try result.get()
        #expect(list.profiles == [ServerProfile(name: "work", bytes: 48213, pushedAt: 1795600800)])
        #expect(list.profiles[0].pushedDate == Date(timeIntervalSince1970: 1795600800))
    }

    @Test func aFailureEnvelopeIsTheCLIMessage() {
        let data = Data(#"{"ok":false,"code":"locked","message":"Sync is locked"}"#.utf8)
        let result = HaryXFailure.decode(ServerProfileList.self, stdout: data, status: 1, stderr: "")
        #expect(throws: HaryXFailure(code: "locked", message: "Sync is locked")) { try result.get() }
    }

    @Test func arguments() {
        #expect(ServerProfiles.list() == ["sync", "profile", "list", "--json"])
        #expect(ServerProfiles.push("work") == ["sync", "profile", "push", "work"])
        #expect(ServerProfiles.pull("work", force: false) == ["sync", "profile", "pull", "work"])
        #expect(ServerProfiles.pull("work", force: true) == ["sync", "profile", "pull", "work", "--force"])
        #expect(ServerProfiles.remove("work") == ["sync", "profile", "remove", "work"])
    }

    @Test func aFullServerRefusesOnlyANewName() {
        let full = [entry("a"), entry("b"), entry("c")]
        #expect(ServerProfiles.uploadBlocked("d", server: full)
            == "The server keeps 3 profiles. Remove one under On the server to upload another.")
        #expect(ServerProfiles.uploadBlocked("b", server: full) == nil)
        #expect(ServerProfiles.uploadBlocked("d", server: [entry("a"), entry("b")]) == nil)
        #expect(ServerProfiles.uploadBlocked("d", server: []) == nil)
    }

    @Test func countText() {
        #expect(ServerProfiles.countText([]) == "0 of 3 kept.")
        #expect(ServerProfiles.countText([entry("a"), entry("b"), entry("c")])
            == "3 of 3 kept. Full: remove one to upload another.")
    }
}
