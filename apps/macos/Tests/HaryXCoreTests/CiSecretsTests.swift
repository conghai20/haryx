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
    #expect(app.forge == .github)
    let site = status.targets[1]
    #expect(site.forge == .gitlab)
    #expect(site.id == "gitlab:acme/web/site@prod:ANTHROPIC_API_KEY")
    #expect(site.repo == "acme/web/site")
    #expect(site.whereText == "GitLab acme/web/site, environment scope prod")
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
    #expect(report.summary == "gitlab:acme/web/site@prod:ANTHROPIC_API_KEY: HTTP 404: Not Found")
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

@Test func targetWithoutForgeIsGitHub() throws {
    // An older CLI prints no `forge`.
    let json = #"{"id":"acme/app@prod:KEY","repo":"acme/app","environment":"prod","secret":"KEY"}"#
    let t = try CSwapJSON.decoder.decode(CiTarget.self, from: Data(json.utf8))
    #expect(t.forge == .github)
    #expect(t.whereText == "acme/app, environment prod")
}

@Test func gitlabTargetReadsAsGitLab() throws {
    let json = #"{"id":"gitlab:acme/backend/api@review/*:CLAUDE_CODE_OAUTH_TOKEN","forge":"gitlab","repo":"acme/backend/api","environment":"review/*","secret":"CLAUDE_CODE_OAUTH_TOKEN"}"#
    let t = try CSwapJSON.decoder.decode(CiTarget.self, from: Data(json.utf8))
    #expect(t.forge == .gitlab)
    #expect(t.whereText == "GitLab acme/backend/api, environment scope review/*")
    let bare = CiTarget(id: "gitlab:acme/api:KEY", forge: .gitlab, repo: "acme/api", secret: "KEY")
    #expect(bare.whereText == "GitLab acme/api")
}

@Test func repoTextStripsTheGitLabPrefix() {
    #expect(CiSyncResult(target: "acme/site@prod:KEY", result: "pushed").repoText == "acme/site@prod")
    #expect(CiSyncResult(target: "gitlab:acme/backend/api@review/*:CLAUDE_CODE_OAUTH_TOKEN", result: "pushed").repoText
        == "GitLab acme/backend/api@review/*")
    #expect(CiSyncResult(target: "gitlab:acme/web/site:Token", result: "pushed").repoText == "GitLab acme/web/site")
}

@Test func gitlabMoveNoticeSaysGitLab() {
    let report = CiSyncReport(results: [CiSyncResult(target: "gitlab:acme/backend/api:KEY", result: "pushed",
                                                     account: "b@x.com", previous: "a@x.com")])
    let notices = CiKeeping.notices(report, now: Date(timeIntervalSince1970: 100))
    #expect(notices.map(\.body) == ["CI secret GitLab acme/backend/api now uses b@x.com"])
}

@Test func gitlabAddArgsCarryTheFlag() {
    #expect(CiArgs.add(repo: " acme/backend/api ", environment: "review/*", secret: "Claude_Token",
                       follow: .mostQuota, gitlab: true)
        == ["ai", "ci", "add", "acme/backend/api", "--gitlab", "--env", "review/*", "--secret", "Claude_Token", "--json"])
    #expect(CiArgs.add(repo: "acme/app", environment: "", secret: "", follow: .mostQuota, gitlab: false)
        == ["ai", "ci", "add", "acme/app", "--json"])
}
