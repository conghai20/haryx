import Foundation
import Testing
@testable import HaryXCore

private let contracts = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent()
    .appendingPathComponent("../../../../packages/contracts/haryx")

private func contract<T: Decodable>(_ type: T.Type, _ name: String) throws -> T {
    try CSwapJSON.decoder.decode(T.self, from: Data(contentsOf: contracts.appendingPathComponent(name)))
}

@Test func decodesTheCiStatusContract() throws {
    let status = try contract(CiStatus.self, "ci-status.json")
    #expect(status.targets.count == 2)
    let app = status.targets[0]
    #expect(app.id == "acme/app:CLAUDE_CODE_OAUTH_TOKEN")
    #expect(app.environment == nil && app.account == nil && app.group == nil)
    #expect(app.pushedAccount == "b@example.com")
    #expect(app.pushedAt == CSwapJSON.parseDate("2026-12-22T03:10:00Z"))
    #expect(app.lastError == nil)
    #expect(app.followText == "Most quota left")
    #expect(app.whereText == "acme/app")
    let site = status.targets[1]
    #expect(site.whereText == "acme/site, environment prod")
    #expect(site.followText == "Pinned to api-key-3@token.local")
    #expect(site.pushedAccount == nil && site.pushedAt == nil)
    #expect(site.lastError == "HTTP 404: Not Found")

    #expect(status.accounts.map(\.number) == ["1", "2", "3"])
    #expect(status.groups == ["ci"])
    #expect(status.accounts[1].summary == "Setup token · 90% left")
    #expect(status.accounts[2].isApiKey && status.accounts[2].headroom == nil)
    #expect(status.accounts[2].summary == "API key")
}

@Test func decodesTheCiSyncContract() throws {
    let report = try contract(CiSyncReport.self, "ci-sync.json")
    #expect(report.added == nil)
    #expect(report.results.map(\.result) == ["pushed", "failed"])
    #expect(report.moved.map(\.target) == ["acme/app:CLAUDE_CODE_OAUTH_TOKEN"])
    #expect(report.failures.first?.error == "HTTP 404: Not Found")
    #expect(report.summary == "acme/site@prod:ANTHROPIC_API_KEY: HTTP 404: Not Found")
}

@Test func addReportCarriesTheNewId() throws {
    let json = #"{"added":"acme/app:CLAUDE_CODE_OAUTH_TOKEN","results":[{"target":"acme/app:CLAUDE_CODE_OAUTH_TOKEN","result":"pushed","account":"a@x.com","previous":null,"error":null}]}"#
    let report = try CSwapJSON.decoder.decode(CiSyncReport.self, from: Data(json.utf8))
    #expect(report.added == "acme/app:CLAUDE_CODE_OAUTH_TOKEN")
    #expect(report.moved.isEmpty) // a first push has no previous account
    #expect(report.summary == "1 pushed")
}

@Test func emptySyncReadsAsNothingToSync() throws {
    let report = try CSwapJSON.decoder.decode(CiSyncReport.self, from: Data(#"{"results":[]}"#.utf8))
    #expect(report.summary == "No CI secrets to sync")
}

@Test func movedNoticeNamesTheRepoAndNewAccount() throws {
    let report = try contract(CiSyncReport.self, "ci-sync.json")
    let notices = CiKeeping.notices(report, now: Date(timeIntervalSince1970: 100))
    #expect(notices.count == 1)
    #expect(notices[0].body == "CI secret acme/app now uses b@example.com")
    #expect(notices[0].category == .switched)
}

@Test func syncIsDueOnlyWithTargetsAndAfterFiveMinutes() throws {
    let status = try contract(CiStatus.self, "ci-status.json")
    let empty = CiStatus(targets: [], accounts: status.accounts)
    let now = Date(timeIntervalSince1970: 10_000)
    #expect(!CiKeeping.syncDue(status: nil, lastSync: nil, now: now))
    #expect(!CiKeeping.syncDue(status: empty, lastSync: nil, now: now))
    #expect(CiKeeping.syncDue(status: status, lastSync: nil, now: now))
    #expect(!CiKeeping.syncDue(status: status, lastSync: now.addingTimeInterval(-299), now: now))
    #expect(CiKeeping.syncDue(status: status, lastSync: now.addingTimeInterval(-300), now: now))
}

@Test func addArgsTrimAndSkipBlankOptionals() {
    #expect(CiArgs.add(repo: "  ", environment: "", secret: "", follow: .mostQuota) == nil)
    #expect(CiArgs.add(repo: " acme/app ", environment: "", secret: "", follow: .mostQuota)
        == ["ai", "ci", "add", "acme/app", "--json"])
    #expect(CiArgs.add(repo: "acme/app", environment: "prod", secret: "MY_KEY", follow: .group("ci"))
        == ["ai", "ci", "add", "acme/app", "--env", "prod", "--secret", "MY_KEY", "--group", "ci", "--json"])
    #expect(CiArgs.add(repo: "acme/app", environment: "", secret: "", follow: .account("2"))
        == ["ai", "ci", "add", "acme/app", "--account", "2", "--json"])
}

@Test func defaultSecretFollowsTheKeyKind() {
    #expect(CiArgs.defaultSecret(pinned: nil) == "CLAUDE_CODE_OAUTH_TOKEN")
    #expect(CiArgs.defaultSecret(pinned: CiAccount(number: "3", email: "k", credential: "api_key")) == "ANTHROPIC_API_KEY")
}

@Test func accountNumberDecodesFromAnInteger() throws {
    let json = #"{"number":4,"email":"a@x.com","credential":"setup_token","disabled":true,"groups":[],"headroom":12.4}"#
    let a = try JSONDecoder().decode(CiAccount.self, from: Data(json.utf8))
    #expect(a.number == "4")
    #expect(a.summary == "Setup token · 12% left · off")
}
