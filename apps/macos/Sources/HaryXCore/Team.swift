import CryptoKit
import Foundation

// Teams: an admin shares setup-token and API-key accounts with members, as the `haryx team …`
// commands report them (`packages/contracts/haryx/{team-list,team-show}.json`).

/// `haryx team list --json`: your fingerprint, your teams, and email invites waiting for you.
public struct TeamList: Decodable, Sendable, Equatable {
    public let fingerprint: String?
    public let teams: [TeamSummary]
    public let invites: [PendingInvite]

    public static let empty = TeamList(fingerprint: nil, teams: [], invites: [])

    public init(fingerprint: String?, teams: [TeamSummary], invites: [PendingInvite]) {
        self.fingerprint = fingerprint
        self.teams = teams
        self.invites = invites
    }

    /// Teams where you can share accounts: an active admin.
    public var adminTeams: [TeamSummary] { teams.filter(\.canShare) }
}

public struct TeamSummary: Decodable, Sendable, Equatable, Identifiable, Hashable {
    public let teamId: String
    public let name: String
    public let role: TeamRole
    public let status: MemberStatus
    public let epoch: Int?
    public let memberCount: Int?

    public var id: String { teamId }
    public var canShare: Bool { role == .admin && status == .active }
}

/// An open email invite addressed to you (`team list`).
public struct PendingInvite: Decodable, Sendable, Equatable, Identifiable, Hashable {
    public let inviteId: String
    public let teamId: String
    public let teamName: String
    public let invitedBy: String?
    public let expiresAt: Date?

    public var id: String { inviteId }
}

public enum TeamRole: String, Decodable, Sendable, Hashable {
    case admin, member

    public init(from decoder: Decoder) throws {
        self = TeamRole(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .member
    }

    public var label: String { self == .admin ? "Admin" : "Member" }
}

public enum MemberStatus: String, Decodable, Sendable, Hashable {
    case active, pending

    public init(from decoder: Decoder) throws {
        self = MemberStatus(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .pending
    }

    public var label: String { self == .active ? "Active" : "Waiting for approval" }
}

/// `haryx team show --json` (and the answer of `team create`): members, open invites (admins only)
/// and the accounts shared in the team.
public struct TeamDetail: Decodable, Sendable, Equatable, Identifiable {
    public let teamId: String
    public let name: String
    public let epoch: Int?
    public let role: TeamRole
    public let members: [TeamMember]
    public let invites: [TeamInvite]
    public let shares: [TeamShare]
    /// Your own user id in this team; absent from older CLIs.
    public let myUserId: String?

    public var id: String { teamId }
    public var isAdmin: Bool { role == .admin }
    public var activeMembers: [TeamMember] { members.filter { $0.status == .active } }

    public func member(_ userId: String) -> TeamMember? { members.first { $0.userId == userId } }

    /// Whether this member is the team's only active admin: the server refuses to let them leave.
    public func isLastAdmin(_ userId: String) -> Bool {
        let admins = members.filter { $0.role == .admin && $0.status == .active }
        return admins.count == 1 && admins.first?.userId == userId
    }

    /// You among the members: by `myUserId`, or, from a CLI without it, by your fingerprint.
    public func me(fingerprint: String?) -> TeamMember? {
        if let myUserId { return member(myUserId) }
        guard let fingerprint else { return nil }
        let mine = TeamFingerprint.normalized(fingerprint)
        return members.first { $0.fingerprint.map(TeamFingerprint.normalized) == mine }
    }

    /// "Hai, Minh" for a share's holders; unknown ids (members since removed) are left out.
    public func holderNames(_ share: TeamShare) -> String {
        if share.scope == .all { return "Everyone" }
        let names = share.members.compactMap { member($0)?.label }
        return names.isEmpty ? "No one" : names.joined(separator: ", ")
    }

    private enum CodingKeys: String, CodingKey { case teamId, name, epoch, role, members, invites, shares, myUserId }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        teamId = try c.decode(String.self, forKey: .teamId)
        name = try c.decode(String.self, forKey: .name)
        epoch = try c.decodeIfPresent(Int.self, forKey: .epoch)
        role = try c.decodeIfPresent(TeamRole.self, forKey: .role) ?? .member
        myUserId = try c.decodeIfPresent(String.self, forKey: .myUserId)
        members = try c.decodeIfPresent([TeamMember].self, forKey: .members) ?? []
        invites = try c.decodeIfPresent([TeamInvite].self, forKey: .invites) ?? []
        shares = try c.decodeIfPresent([TeamShare].self, forKey: .shares) ?? []
    }
}

public struct TeamMember: Decodable, Sendable, Equatable, Identifiable, Hashable {
    public let userId: String
    public let label: String
    public let role: TeamRole
    public let status: MemberStatus
    public let recipient: String?
    public let fingerprint: String?
    public let joinedAt: Date?
    public let hasKey: Bool?

    public var id: String { userId }

    /// The fingerprint this client computes from the member's recipient. The server stores the
    /// sender's value, so a swapped recipient shows up as a mismatch.
    public var computedFingerprint: String? { recipient.map(TeamFingerprint.of) }

    /// False when the stored fingerprint does not match the recipient it claims to describe.
    public var fingerprintMatches: Bool {
        guard let fingerprint, let computed = computedFingerprint else { return true }
        return TeamFingerprint.normalized(fingerprint) == TeamFingerprint.normalized(computed)
    }

    /// What to show: the computed fingerprint when there is a recipient, else the stored one.
    public var shownFingerprint: String? { computedFingerprint ?? fingerprint }
}

/// An open invite, as admins see it in `team show`.
public struct TeamInvite: Decodable, Sendable, Equatable, Identifiable, Hashable {
    public let inviteId: String
    public let email: String?
    public let expiresAt: Date?
    public let maxUses: Int?
    public let uses: Int?

    public var id: String { inviteId }
}

/// A shared account. `members` holds the user ids that have a copy.
public struct TeamShare: Decodable, Sendable, Equatable, Identifiable, Hashable {
    public let shareId: String
    public let email: String
    public let kind: ShareKind
    public let scope: ShareScope
    public let members: [String]

    public var id: String { shareId }
}

public enum ShareKind: String, Decodable, Sendable, Hashable {
    case setupToken = "setup-token", apiKey = "api-key"

    public var label: String { self == .apiKey ? "API key" : "Setup token" }
}

public enum ShareScope: String, Decodable, Sendable, Hashable {
    case all, members
}

/// `haryx team invite --json`. `code` and `link` are returned only here.
public struct InviteCreated: Decodable, Sendable, Equatable {
    public let inviteId: String
    public let code: String?
    public let link: String?
    public let email: String?
    public let expiresAt: Date?
    public let maxUses: Int?
    public let uses: Int?
    /// The server sent the invite mail; false means the link is for the admin to pass on.
    public let emailed: Bool?
}

/// `haryx team join --json`.
public struct JoinResult: Decodable, Sendable, Equatable {
    public let teamId: String
    public let name: String
    public let status: MemberStatus
}

/// `haryx team share|rotate --json`.
public struct ShareResult: Decodable, Sendable, Equatable {
    public let shareId: String
    public let members: [String]
}

/// On an account from `haryx list --json`: the slot came from a team.
public struct SharedFrom: Decodable, Sendable, Hashable {
    public let teamId: String
    public let teamName: String
    public let sharedBy: String

    public init(teamId: String, teamName: String, sharedBy: String) {
        self.teamId = teamId
        self.teamName = teamName
        self.sharedBy = sharedBy
    }

    /// The account card badge.
    public var badge: String { "Shared by \(sharedBy) · \(teamName)" }
}

public enum TeamFingerprint {
    /// First 16 hex chars of SHA-256 over the recipient string, in four groups of four.
    public static func of(_ recipient: String) -> String {
        let hex = SHA256.hash(data: Data(recipient.utf8)).map { String(format: "%02x", $0) }.joined()
        let head = Array(hex.prefix(16))
        return stride(from: 0, to: head.count, by: 4).map { String(head[$0..<min($0 + 4, head.count)]) }
            .joined(separator: " ")
    }

    static func normalized(_ s: String) -> String { s.lowercased().filter { !$0.isWhitespace } }
}

/// Plain messages for the team commands' error codes. Unknown codes keep the CLI's own message.
public enum TeamError {
    public static func message(_ failure: HaryXFailure) -> String {
        message(code: failure.code) ?? failure.message
    }

    public static func message(code: String) -> String? {
        switch code {
        case "not_in_team": "You're not in that team any more."
        case "team_ambiguous": "You're in more than one team. Pick one first."
        case "not_admin": "Only a team admin can do that."
        case "not_token_account": "Only setup-token and API-key accounts can be shared. Browser logins stay on this Mac."
        case "shared_read_only": "This account was shared with you, so its token and email can't be changed here."
        case "sync_locked", "no_recipient": "Unlock sync first"
        case "invite_invalid": "That invite isn't valid. It may have expired, been used up or revoked, or be for another email."
        case "already_member": "You're already in that team."
        case "last_admin": "A team needs at least one admin. Make someone else admin first."
        case "limit": "That would go over the team limit."
        case "consent_required": "Turn on sync for your HaryX account first."
        case "not_signed_in": "Sign in to HaryX first."
        default: nil
        }
    }
}
