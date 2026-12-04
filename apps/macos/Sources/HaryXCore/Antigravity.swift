import Foundation

/// `haryx ai --provider antigravity … --json` (contracts: `packages/contracts/haryx/antigravity-*.json`).
/// Antigravity CLI accounts are personal Google sign-ins, one agy profile each; HaryX never reads the sign-in.
public enum Antigravity {
    public struct Account: Decodable, Equatable, Sendable, Identifiable {
        public let num: Int
        public let alias: String?
        /// From agy's own log; nil until the account has signed in.
        public let email: String?
        public let signedIn: Bool
        /// The account's agy profile folder.
        public let profile: String
        public var id: Int { num }

        public var displayName: String { alias ?? "Account \(num)" }
    }

    public struct List: Decodable, Equatable, Sendable {
        public let accounts: [Account]
        /// A run without an account picks the one with the most quota left (`auto on`).
        public let autoSwitch: Bool

        enum CodingKeys: String, CodingKey { case accounts, autoSwitch }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            accounts = try c.decode([Account].self, forKey: .accounts)
            autoSwitch = try c.decodeIfPresent(Bool.self, forKey: .autoSwitch) ?? false
        }
    }

    /// `auto [on|off] --json`.
    public struct AutoSwitch: Decodable, Equatable, Sendable {
        public let autoSwitch: Bool
    }

    /// The envelope every mutating command prints.
    public struct Outcome: Decodable, Equatable, Sendable {
        public let ok: Bool
        public let account: Account?
        public let warnings: [String]
    }

    public struct Quota: Decodable, Equatable, Sendable {
        public let group: String
        /// "weekly" or "5h".
        public let window: String
        /// 0…1 of the window's quota still left.
        public let remainingFraction: Double
        public let resetTime: Date?

        public var windowTitle: String { window == "5h" ? "5-hour" : window.capitalized }
        public var percentLeft: Int { Int((min(max(remainingFraction, 0), 1) * 100).rounded()) }
    }

    public struct AccountUsage: Decodable, Equatable, Sendable {
        public let num: Int
        public let quota: [Quota]?
        public let error: String?
    }

    public struct Usage: Decodable, Equatable, Sendable {
        /// The account with the most quota left: the one a run without an account starts as.
        public let next: Int?
        public let accounts: [AccountUsage]
    }

    /// The window with the least left: the one that stops the account first.
    public static func tightest(_ quota: [Quota]) -> Quota? {
        quota.min { $0.remainingFraction < $1.remainingFraction }
    }

    public struct Doctor: Decodable, Equatable, Sendable {
        public let installed: Bool
        public let path: String?
        public let version: String?
        public let supported: Bool
        public let minVersion: String
        public let install: String
        public let accounts: Int

        /// What is wrong with the installed Antigravity CLI, or nil when it is ready.
        public var problem: String? {
            if !installed { return "Antigravity CLI is not installed." }
            if !supported { return "Antigravity CLI \(version ?? "") is older than \(minVersion), the oldest HaryX supports." }
            return nil
        }
    }

    /// Quota rows grouped by model group, in the CLI's order (weekly before 5h within a group).
    public static func grouped(_ quota: [Quota]) -> [(group: String, windows: [Quota])] {
        var order: [String] = []
        var byGroup: [String: [Quota]] = [:]
        for q in quota {
            if byGroup[q.group] == nil { order.append(q.group) }
            byGroup[q.group, default: []].append(q)
        }
        return order.map { ($0, byGroup[$0] ?? []) }
    }

    /// Dates are ISO 8601, with or without a fraction.
    public static func decode<T: Decodable>(_ type: T.Type, _ data: Data) throws -> T {
        try CSwapJSON.decoder.decode(T.self, from: data)
    }
}
