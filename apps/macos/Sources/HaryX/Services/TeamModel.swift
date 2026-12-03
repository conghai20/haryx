import Foundation
import HaryXCore
import Observation

/// Teams through the `haryx team …` commands: create and join teams, manage members and invites,
/// and share setup-token or API-key accounts. The app holds no keys; the CLI seals every share.
/// Errors come back as plain text (`TeamError`), shown where the action was taken.
@MainActor @Observable
final class TeamModel {
    /// nil until first read.
    private(set) var list: TeamList?
    /// Why the team list could not be read; nil after a good read.
    private(set) var loadError: String?
    /// The selected team in the Team pane, loaded with `team show`.
    private(set) var detail: TeamDetail?
    private(set) var detailError: String?
    private(set) var working = false
    var selectedTeamId: String?

    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }
    /// Runs after a change that alters the account list here (leaving a team drops its slots).
    @ObservationIgnored var onAccountsChanged: () -> Void = {}
    private var cli: CSwapCLI? { cliProvider().flatMap { $0.flavor == .haryx ? $0 : nil } }

    var fingerprint: String? { list?.fingerprint }
    var teams: [TeamSummary] { list?.teams ?? [] }
    var invites: [PendingInvite] { list?.invites ?? [] }
    var adminTeams: [TeamSummary] { list?.adminTeams ?? [] }
    var selectedTeam: TeamSummary? { teams.first { $0.teamId == selectedTeamId } }

    /// You, in the shown team: the member whose fingerprint is yours.
    var me: TeamMember? { detail?.me(fingerprint: fingerprint) }

    // MARK: reading

    func reload() async {
        guard let cli else { list = nil; return }
        switch await cli.reply(TeamList.self, ["team", "list", "--json"]) {
        case .success(let l):
            list = l
            loadError = nil
            if selectedTeamId == nil || !l.teams.contains(where: { $0.teamId == selectedTeamId }) {
                selectedTeamId = l.teams.first?.teamId
            }
        case .failure(let f):
            loadError = TeamError.message(f)
        }
        await loadDetail()
    }

    func loadDetail() async {
        guard let cli, let id = selectedTeamId, selectedTeam?.status == .active else {
            detail = nil
            detailError = nil
            return
        }
        switch await cli.reply(TeamDetail.self, ["team", "show", "--team", id, "--json"]) {
        case .success(let d): detail = d; detailError = nil
        case .failure(let f): detail = nil; detailError = TeamError.message(f)
        }
    }

    /// The members of a team, for the Share sheet; does not change the pane's selection.
    func members(of teamId: String) async -> Result<TeamDetail, HaryXFailure> {
        if let detail, detail.teamId == teamId { return .success(detail) }
        guard let cli else { return .failure(HaryXFailure(code: "unexpected", message: CLIError.notFound.localizedDescription)) }
        return await cli.reply(TeamDetail.self, ["team", "show", "--team", teamId, "--json"])
    }

    // MARK: joining

    func create(name: String, label: String) async -> String? {
        guard let cli else { return CLIError.notFound.localizedDescription }
        working = true
        defer { working = false }
        switch await cli.reply(TeamDetail.self, ["team", "create", name, "--label", label, "--json"]) {
        case .success(let team):
            selectedTeamId = team.teamId
            await reload()
            return nil
        case .failure(let f): return TeamError.message(f)
        }
    }

    /// Joins with a code, an invite link, or an email invite's id. The admin then approves you.
    func join(_ codeOrLink: String, label: String) async -> Result<JoinResult, TeamMessage> {
        guard let cli else { return .failure(TeamMessage(CLIError.notFound.localizedDescription)) }
        working = true
        defer { working = false }
        switch await cli.reply(JoinResult.self, ["team", "join", codeOrLink, "--label", label, "--json"]) {
        case .success(let r):
            selectedTeamId = r.teamId
            await reload()
            return .success(r)
        case .failure(let f): return .failure(TeamMessage(TeamError.message(f)))
        }
    }

    // MARK: the selected team

    func approve(_ m: TeamMember) async -> String? { await run(["approve", m.userId]) }
    func remove(_ m: TeamMember) async -> String? { await run(["remove", m.userId]) }
    func setRole(_ m: TeamMember, _ role: TeamRole) async -> String? { await run(["role", m.userId, role.rawValue]) }
    func rename(_ name: String) async -> String? { await run(["rename", name]) }

    func leave() async -> String? {
        let error = await run(["leave"], reloadsDetail: false)
        if error == nil { selectedTeamId = nil; await reload(); onAccountsChanged() }
        return error
    }

    func delete() async -> String? {
        let error = await run(["delete"], reloadsDetail: false)
        if error == nil { selectedTeamId = nil; await reload(); onAccountsChanged() }
        return error
    }

    /// A code-and-link invite, or an email invite when `email` is given.
    func invite(email: String?) async -> Result<InviteCreated, TeamMessage> {
        guard let cli, let id = selectedTeamId else { return .failure(TeamMessage(CLIError.notFound.localizedDescription)) }
        working = true
        defer { working = false }
        var args = ["team", "invite", "--team", id, "--json"]
        if let email { args += ["--email", email] }
        switch await cli.reply(InviteCreated.self, args) {
        case .success(let r): await loadDetail(); return .success(r)
        case .failure(let f): return .failure(TeamMessage(TeamError.message(f)))
        }
    }

    /// Not in the contract's command table yet: `haryx team revoke <inviteId>`.
    func revoke(_ invite: TeamInvite) async -> String? { await run(["revoke", invite.inviteId]) }

    // MARK: shares

    /// Shares an account with `members` (user ids), or with everyone when nil. Setup tokens need
    /// `acceptRisk`, which the Share sheet sets only after the terms warning is confirmed.
    func share(account: String, teamId: String, members: [String]?, acceptRisk: Bool) async -> String? {
        guard let cli else { return CLIError.notFound.localizedDescription }
        working = true
        defer { working = false }
        var args = ["team", "share", account, "--team", teamId]
        for m in members ?? [] { args += ["--to", m] }
        if acceptRisk { args.append("--accept-risk") }
        args.append("--json")
        switch await cli.reply(ShareResult.self, args) {
        case .success:
            if teamId == selectedTeamId { await loadDetail() }
            return nil
        case .failure(let f): return TeamError.message(f)
        }
    }

    func unshare(_ share: TeamShare) async -> String? { await run(["unshare", share.email]) }

    /// Re-seals the account's current token to every holder. Replace the token here first.
    func rotate(_ share: TeamShare) async -> String? {
        guard let cli, let id = selectedTeamId else { return CLIError.notFound.localizedDescription }
        working = true
        defer { working = false }
        switch await cli.reply(ShareResult.self, ["team", "rotate", share.email, "--team", id, "--json"]) {
        case .success: await loadDetail(); return nil
        case .failure(let f): return TeamError.message(f)
        }
    }

    /// `haryx team <verb> … --team <selected> --json` answering `{"ok":true}`.
    private func run(_ verb: [String], reloadsDetail: Bool = true) async -> String? {
        guard let cli, let id = selectedTeamId else { return CLIError.notFound.localizedDescription }
        working = true
        defer { working = false }
        switch await cli.reply(OKReply.self, ["team"] + verb + ["--team", id, "--json"]) {
        case .success:
            if reloadsDetail { await reload() }
            return nil
        case .failure(let f):
            return TeamError.message(f)
        }
    }
}

/// A team command's failure as the plain text the UI shows.
struct TeamMessage: Error {
    let text: String
    init(_ text: String) { self.text = text }
}
