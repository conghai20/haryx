import Foundation
import Testing
@testable import HaryXCore

private func fixture(_ name: String) throws -> Data {
    try Data(contentsOf: contractsDir.deletingLastPathComponent().appendingPathComponent("haryx/\(name)"))
}

private func decode<T: Decodable>(_ type: T.Type, _ json: String, status: Int32 = 0) -> Result<T, HaryXFailure> {
    HaryXFailure.decode(T.self, stdout: Data(json.utf8), status: status, stderr: "")
}

@Test func decodesTeamListFixture() throws {
    let list = try HaryXFailure.decode(TeamList.self, stdout: fixture("team-list.json"), status: 0, stderr: "").get()
    #expect(list.fingerprint == "cf7e 5682 3131 5068")
    #expect(list.teams.count == 1)
    let team = try #require(list.teams.first)
    #expect(team.name == "Studio")
    #expect(team.role == .admin)
    #expect(team.status == .active)
    #expect(team.epoch == 2)
    #expect(team.memberCount == 3)
    #expect(list.adminTeams.map(\.teamId) == [team.teamId])
    let invite = try #require(list.invites.first)
    #expect(invite.teamName == "Ops")
    #expect(invite.invitedBy == "Lan")
    #expect(invite.expiresAt == CSwapJSON.parseDate("2026-12-10T08:00:00Z"))
}

@Test func decodesTeamShowFixture() throws {
    let team = try HaryXFailure.decode(TeamDetail.self, stdout: fixture("team-show.json"), status: 0, stderr: "").get()
    #expect(team.name == "Studio")
    #expect(team.isAdmin)
    #expect(team.members.map(\.label) == ["Hai", "Minh"])
    #expect(team.members.map(\.status) == [.active, .pending])
    #expect(team.members.map(\.role) == [.admin, .member])
    #expect(team.members[1].hasKey == false)
    #expect(team.members[0].joinedAt == CSwapJSON.parseDate("2026-12-03T08:00:00Z"))
    #expect(team.activeMembers.map(\.label) == ["Hai"])
    #expect(team.myUserId == "3f0c6a52-6a3e-4d2b-9a57-0b7d1d6f9e21")
    #expect(team.me(fingerprint: nil)?.label == "Hai")
    #expect(team.isLastAdmin(team.members[0].userId), "Hai is the only active admin")
    #expect(!team.isLastAdmin(team.members[1].userId))
    #expect(team.members.map(\.fingerprint) == ["cf7e 5682 3131 5068", "6a80 4773 9828 40fa"])
    // Every fixture member's fingerprint is SHA-256 of its recipient, as this client recomputes it.
    for m in team.members {
        #expect(m.fingerprintMatches, "\(m.label)")
        #expect(m.fingerprint == m.recipient.map(TeamFingerprint.of))
    }
    let invite = try #require(team.invites.first)
    #expect(invite.email == "an@example.com")
    #expect(invite.maxUses == 1)
    #expect(invite.uses == 0)
    let share = try #require(team.shares.first)
    #expect(share.kind == .setupToken)
    #expect(share.scope == .all)
    #expect(team.holderNames(share) == "Everyone")
}

@Test func teamCreateAnswerWithoutSharesDecodes() throws {
    // `team create` answers with the team as `GET /teams/{team}`: no shares, no invites.
    let team = try decode(TeamDetail.self, #"""
    {"teamId":"t1","name":"New","epoch":1,"role":"admin","members":[]}
    """#).get()
    #expect(team.shares.isEmpty)
    #expect(team.invites.isEmpty)
}

@Test func holderNamesListsChosenMembers() throws {
    let team = try decode(TeamDetail.self, #"""
    {"teamId":"t1","name":"T","role":"admin",
     "members":[{"userId":"u1","label":"Hai","role":"admin","status":"active"},
                {"userId":"u2","label":"Minh","role":"member","status":"active"}],
     "shares":[{"shareId":"s1","email":"a@b.c","kind":"api-key","scope":"members","members":["u2","gone"]}]}
    """#).get()
    let share = try #require(team.shares.first)
    #expect(share.kind == .apiKey)
    #expect(team.holderNames(share) == "Minh")
}

@Test func fingerprintIsFirstSixteenHexOfSHA256InGroups() {
    // sha256("age1ql3z…cac8p") starts cf7e568231315068.
    let recipient = "age1ql3z7hjy54pw3hyww5ayyfg7zqgvc7w3j2elw8zmrj2kg5sfn9aqmcac8p"
    #expect(TeamFingerprint.of(recipient) == "cf7e 5682 3131 5068")
}

@Test func memberFingerprintMismatchIsFlagged() throws {
    let recipient = "age1ql3z7hjy54pw3hyww5ayyfg7zqgvc7w3j2elw8zmrj2kg5sfn9aqmcac8p"
    let good = try decode(TeamMember.self, """
    {"userId":"u","label":"A","role":"member","status":"pending","recipient":"\(recipient)","fingerprint":"CF7E 5682 3131 5068"}
    """).get()
    #expect(good.fingerprintMatches)
    let swapped = try decode(TeamMember.self, """
    {"userId":"u","label":"A","role":"member","status":"pending","recipient":"\(recipient)","fingerprint":"0000 0000 0000 0000"}
    """).get()
    #expect(!swapped.fingerprintMatches)
    #expect(swapped.shownFingerprint == "cf7e 5682 3131 5068")
}

@Test func inviteJoinAndShareAnswersDecode() throws {
    let invite = try decode(InviteCreated.self, #"""
    {"inviteId":"i1","code":"K7Q2-9XPA","link":"https://haryx.wecoap.com/platform/join/K7Q2-9XPA",
     "email":null,"expiresAt":"2026-12-10T08:00:00Z","maxUses":10,"uses":0,"emailed":false}
    """#).get()
    #expect(invite.link == "https://haryx.wecoap.com/platform/join/K7Q2-9XPA")
    #expect(invite.emailed == false)
    let join = try decode(JoinResult.self, #"{"teamId":"t1","name":"Studio","status":"pending"}"#).get()
    #expect(join.status == .pending)
    let share = try decode(ShareResult.self, #"{"shareId":"s1","members":["u1","u2"]}"#).get()
    #expect(share.members.count == 2)
}

@Test func teamErrorCodesMapToPlainMessages() {
    let failure = decode(OKReply.self, #"{"ok":false,"code":"sync_locked","message":"sync is locked"}"#, status: 1)
    guard case .failure(let f) = failure else { Issue.record("expected a failure"); return }
    #expect(TeamError.message(f) == "Unlock sync first")
    #expect(TeamError.message(code: "not_admin") == "Only a team admin can do that.")
    #expect(TeamError.message(code: "invite_invalid")?.hasPrefix("That invite isn't valid") == true)
    #expect(TeamError.message(HaryXFailure(code: "weird", message: "raw text")) == "raw text")
}

@Test func accountSharedFieldDecodes() throws {
    let shared = try CSwapJSON.decoder.decode(Account.self, from: Data(#"""
    {"number":4,"email":"team@example.com","active":false,"usageStatus":"ok","credential":"setup_token",
     "shared":{"teamId":"t1","teamName":"Studio","sharedBy":"Hai"}}
    """#.utf8))
    #expect(shared.isShared)
    #expect(!shared.isShareable)
    #expect(shared.shared?.badge == "Shared by Hai · Studio")

    let own = try CSwapJSON.decoder.decode(Account.self, from: Data(#"""
    {"number":5,"email":"me@example.com","active":false,"usageStatus":"ok","credential":"setup_token","shared":null}
    """#.utf8))
    #expect(!own.isShared)
    #expect(own.isShareable)
    #expect(own.isSetupToken)

    let browser = try CSwapJSON.decoder.decode(Account.self, from: Data(#"""
    {"number":6,"email":"web@example.com","active":true,"usageStatus":"ok"}
    """#.utf8))
    #expect(!browser.isShareable)
}

@Test func listFixtureStillDecodesWithoutShared() throws {
    let list = try decodeFixture()
    #expect(list.accounts.allSatisfy { !$0.isShared })
}

@Test func findsYouByFingerprintWhenMyUserIdIsAbsent() throws {
    let json = """
    {"teamId":"t","name":"T","role":"member","members":[
      {"userId":"a","label":"Hai","role":"admin","status":"active","fingerprint":"cf7e 5682 3131 5068"},
      {"userId":"b","label":"Minh","role":"member","status":"active","fingerprint":"6a80 4773 9828 40fa"}]}
    """
    let team = try CSwapJSON.decoder.decode(TeamDetail.self, from: Data(json.utf8))
    #expect(team.myUserId == nil)
    #expect(team.me(fingerprint: "6A80477398 2840FA")?.label == "Minh")
    #expect(team.me(fingerprint: nil) == nil)
}
