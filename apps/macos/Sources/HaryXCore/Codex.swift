import Foundation

/// `haryx ai --provider codex … --json` (contracts: `packages/contracts/haryx/accounts-codex.json`,
/// `usage-report-codex.json` and `sessions-codex.json`). Codex CLI accounts are ChatGPT sign-ins and OpenAI API keys; the
/// JSON never carries a token or a key.
public enum Codex {
    public struct List: Decodable, Equatable, Sendable {
        public let active: Int?
        public let accounts: [Account]

        public init(active: Int?, accounts: [Account]) {
            self.active = active; self.accounts = accounts
        }
    }

    public struct Account: Decodable, Equatable, Sendable, Identifiable {
        public let num: Int
        public let alias: String?
        public let active: Bool
        /// `"chatgpt"` or `"api_key"`.
        public let credential: String
        public let email: String?
        /// `"plus"`, `"pro"`, `"business"`, … or nil.
        public let plan: String?
        public let keyHint: String?
        /// False once a refresh was revoked: the account needs "Sign in again" (`add --again N`).
        public let signedIn: Bool
        /// nil for API keys, and when the CLI's reading had a shape HaryX does not know.
        public let usage: Usage?

        public var id: Int { num }
        public var isAPIKey: Bool { credential == "api_key" }
        public var displayName: String { alias ?? email ?? "Account \(num)" }

        /// Who this account is, across renumbering: the ChatGPT email, else the key's ending.
        public var identity: String {
            if let email { return email }
            if let keyHint { return "key-\(keyHint)" }
            return "num-\(num)"
        }

        /// The key notifications and the dedupe set use: `codex:<identity>`.
        public var identityKey: String { "codex:\(identity)" }

        /// "ChatGPT Plus", "ChatGPT", "API key …abcd".
        public var kind: String {
            if isAPIKey { return keyHint.map { "API key …\($0)" } ?? "API key" }
            guard let plan, !plan.isEmpty else { return "ChatGPT" }
            return "ChatGPT \(plan.prefix(1).uppercased())\(plan.dropFirst())"
        }

        /// The window with the least left, for one-figure summaries.
        public var tightest: (label: String, window: Window)? {
            let windows = [("5-hour", usage?.fiveHour), ("Weekly", usage?.sevenDay)]
                .compactMap { label, w in w.flatMap { $0.utilization == nil ? nil : (label, $0) } }
            return windows.max { ($0.1.utilization ?? 0) < ($1.1.utilization ?? 0) }
        }

        public init(num: Int, alias: String?, active: Bool, credential: String, email: String?, plan: String?,
                    keyHint: String?, signedIn: Bool, usage: Usage?) {
            self.num = num; self.alias = alias; self.active = active; self.credential = credential
            self.email = email; self.plan = plan; self.keyHint = keyHint; self.signedIn = signedIn; self.usage = usage
        }

        enum CodingKeys: String, CodingKey {
            case num, alias, active, credential, email, plan, keyHint, signedIn, usage
        }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            num = try c.decode(Int.self, forKey: .num)
            alias = try c.decodeIfPresent(String.self, forKey: .alias)
            active = try c.decodeIfPresent(Bool.self, forKey: .active) ?? false
            credential = try c.decodeIfPresent(String.self, forKey: .credential) ?? "chatgpt"
            email = try c.decodeIfPresent(String.self, forKey: .email)
            plan = try c.decodeIfPresent(String.self, forKey: .plan)
            keyHint = try c.decodeIfPresent(String.self, forKey: .keyHint)
            signedIn = try c.decodeIfPresent(Bool.self, forKey: .signedIn) ?? true
            // Lenient, as the CLI is: a reading HaryX cannot read hides the bars, never the account.
            usage = (try? c.decodeIfPresent(Usage.self, forKey: .usage)) ?? nil
        }
    }

    public struct Usage: Decodable, Equatable, Sendable {
        public let fiveHour: Window?
        public let sevenDay: Window?

        public init(fiveHour: Window?, sevenDay: Window?) {
            self.fiveHour = fiveHour; self.sevenDay = sevenDay
        }
    }

    /// One limit window, in the shape Claude's accounts use, plus the forecast from `pace.rs`.
    public struct Window: Decodable, Equatable, Sendable {
        /// Percent used, 0–100.
        public let utilization: Double?
        public let resetsAt: Date?
        /// `"api"` or `"log"`.
        public let source: String?
        public let readAt: Date?
        public let expectedPct: Double?
        public let projectedExhaustionAt: Date?
        public let willLastToReset: Bool?

        public init(utilization: Double?, resetsAt: Date? = nil, source: String? = nil, readAt: Date? = nil,
                    expectedPct: Double? = nil, projectedExhaustionAt: Date? = nil, willLastToReset: Bool? = nil) {
            self.utilization = utilization; self.resetsAt = resetsAt; self.source = source; self.readAt = readAt
            self.expectedPct = expectedPct; self.projectedExhaustionAt = projectedExhaustionAt
            self.willLastToReset = willLastToReset
        }

        public var percentLeft: Int { Int((100 - min(max(utilization ?? 0, 0), 100)).rounded()) }
        /// Ahead of the even pace through the window.
        public var aheadOfPace: Bool {
            guard let utilization, let expectedPct else { return false }
            return utilization > expectedPct
        }
        /// Will run out before it resets, by the forecast.
        public var runsOutEarly: Bool { willLastToReset == false && projectedExhaustionAt != nil }
    }

    /// `add`, `add-key`, `import` and `alias`: the account saved or changed.
    public struct Saved: Decodable, Equatable, Sendable {
        public let account: Account
    }

    /// `switch --json`.
    public struct SwitchResult: Decodable, Equatable, Sendable {
        public let active: Int
        /// The live sign-in was an account HaryX did not know; saved under this number first.
        public let savedNew: Int?
        /// "Codex sessions already running stay on <old account> until restarted."
        public let warning: String?
        /// Codex's shared background server after the switch: `restarted`, `waiting` (restarting it
        /// would stop the sessions in `helperSessions`), `failed`; nil when it needed nothing, and
        /// from CLIs older than 0.3.13.
        public let helper: String?
        public let helperSessions: [String]?

        /// New codex sessions stay on the old account until the background server restarts, and
        /// restarting it now would stop running sessions: the app asks.
        public var restartHeldBack: Bool { helper == "waiting" }
    }

    /// `restart-server --json`.
    public struct ServerRestart: Decodable, Equatable, Sendable {
        public let restarted: Bool
    }

    /// `remove --json`.
    public struct Removed: Decodable, Equatable, Sendable {
        public let removed: Int
    }

    /// `repair --json`: `{"repair": {"result": …}}`.
    public struct RepairEnvelope: Decodable, Equatable, Sendable {
        public let repair: Repair
    }

    public enum Repair: Decodable, Equatable, Sendable {
        /// The live sign-in is the active account's.
        case clean
        /// No live sign-in, or no accounts: nothing to compare.
        case idle
        /// The live sign-in is a known account and none was active: it is marked active.
        case adopted(active: Int)
        /// A running session signed back in as `intruder`; HaryX saved its tokens and put `active` back.
        case reinstalled(intruder: Int, active: Int)
        /// Codex is signed in as someone HaryX doesn't know; offer Import, never overwrite.
        case unknown(email: String?)
        /// A result this build does not know.
        case other(String)

        enum CodingKeys: String, CodingKey { case result, active, intruder, email }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            let result = try c.decode(String.self, forKey: .result)
            switch result {
            case "clean": self = .clean
            case "idle": self = .idle
            case "adopted": self = .adopted(active: try c.decode(Int.self, forKey: .active))
            case "reinstalled":
                self = .reinstalled(intruder: try c.decode(Int.self, forKey: .intruder),
                                    active: try c.decode(Int.self, forKey: .active))
            case "unknown": self = .unknown(email: try c.decodeIfPresent(String.self, forKey: .email))
            default: self = .other(result)
            }
        }

        /// The plan's message for a reinstall, with names from the account list:
        /// "A running Codex session signed back in as <B>; HaryX switched it back to <A>. Restart that
        /// session to use <A>."
        public func message(accounts: [Account]) -> String? {
            func name(_ num: Int) -> String {
                accounts.first { $0.num == num }.map(\.displayName) ?? "account \(num)"
            }
            switch self {
            case .reinstalled(let intruder, let active):
                let a = name(active)
                return "A running Codex session signed back in as \(name(intruder)); HaryX switched it back to \(a). Restart that session to use \(a)."
            case .unknown(let email):
                return "Codex is signed in as \(email ?? "an account") HaryX doesn't know. Save it to switch back to it later."
            case .clean, .idle, .adopted, .other:
                return nil
            }
        }
    }

    /// `auto --json`.
    public struct AutoSwitch: Decodable, Equatable, Sendable {
        public let autoSwitch: Bool
        public let threshold: Double
        public let apiKeysAsOverflow: Bool
    }

    /// `doctor --json`.
    public struct Doctor: Decodable, Equatable, Sendable {
        public let installed: Bool
        public let path: String?
        public let version: String?
        public let codexHome: String?
        /// `"file"`, `"keyring"`, `"auto"`, `"ephemeral"`.
        public let store: String?
        public let storeError: String?

        public var problem: String? {
            if !installed { return "Codex CLI is not installed." }
            if let storeError { return "HaryX can't read how Codex stores its sign-in: \(storeError)" }
            if store == "ephemeral" { return "Codex keeps its sign-in in memory only (ephemeral), so there is nothing to switch." }
            return nil
        }
    }

    /// `sessions --json`: recent Codex sessions, newest first.
    public struct Sessions: Decodable, Equatable, Sendable {
        public let sessions: [Session]

        public init(sessions: [Session]) { self.sessions = sessions }
    }

    /// One session from Codex's rollouts. `limitReached` marks one whose 5-hour or weekly window
    /// was at 100%: the pane offers "Continue on Another Account" (`handoff <id> <num>`).
    public struct Session: Decodable, Equatable, Sendable, Identifiable {
        /// Who ran it; nil when HaryX can't tell.
        public struct Owner: Decodable, Equatable, Sendable {
            public let num: Int
            public let alias: String?
            public let email: String?

            public init(num: Int, alias: String?, email: String?) {
                self.num = num; self.alias = alias; self.email = email
            }

            public var displayName: String { alias ?? email ?? "Account \(num)" }
        }

        public let id: String
        public let startedAt: Date?
        public let updatedAt: Date?
        public let cwd: String?
        public let project: String?
        public let account: Owner?
        public let model: String?
        public let limits: Usage?
        public let limitReached: Bool

        public init(id: String, startedAt: Date? = nil, updatedAt: Date? = nil, cwd: String? = nil, project: String? = nil,
                    account: Owner? = nil, model: String? = nil, limits: Usage? = nil, limitReached: Bool = false) {
            self.id = id; self.startedAt = startedAt; self.updatedAt = updatedAt; self.cwd = cwd
            self.project = project; self.account = account; self.model = model; self.limits = limits
            self.limitReached = limitReached
        }

        enum CodingKeys: String, CodingKey {
            case id, startedAt, updatedAt, cwd, project, account, model, limits, limitReached
        }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            id = try c.decode(String.self, forKey: .id)
            startedAt = try? c.decodeIfPresent(Date.self, forKey: .startedAt)
            updatedAt = try? c.decodeIfPresent(Date.self, forKey: .updatedAt)
            cwd = try c.decodeIfPresent(String.self, forKey: .cwd)
            project = try c.decodeIfPresent(String.self, forKey: .project)
            account = (try? c.decodeIfPresent(Owner.self, forKey: .account)) ?? nil
            model = try c.decodeIfPresent(String.self, forKey: .model)
            limits = (try? c.decodeIfPresent(Usage.self, forKey: .limits)) ?? nil
            limitReached = try c.decodeIfPresent(Bool.self, forKey: .limitReached) ?? false
        }

        /// The folder's last part, else the session id's start.
        public var title: String { project ?? String(id.prefix(13)) }
        public var ownerName: String { account?.displayName ?? "Unknown account" }

        /// The accounts it can be continued on: signed in, and not the one it ran on.
        public func handoffTargets(_ accounts: [Account]) -> [Account] {
            accounts.filter { $0.signedIn && $0.num != account?.num }
        }
    }

    /// A Codex session id or name as `codex resume` takes it: a letter or digit first (never a `-`,
    /// which would be read as an option), then letters, digits, `-` and `_`. Same rule as the CLI.
    public static func isSessionId(_ id: String) -> Bool {
        let t = id.trimmingCharacters(in: .whitespacesAndNewlines)
        let alnum: (Character) -> Bool = { $0.isASCII && ($0.isLetter || $0.isNumber) }
        guard let first = t.first, alnum(first), t.count <= 80 else { return false }
        return t.allSatisfy { alnum($0) || $0 == "-" || $0 == "_" }
    }

    /// `npm install -g @openai/codex`, as the CLI's doctor suggests.
    public static let installCommand = "npm install -g @openai/codex"

    /// `$CODEX_HOME`, else `~/.codex`, as Codex resolves it.
    public static func home(environment: [String: String] = ProcessInfo.processInfo.environment,
                            userHome: String = NSHomeDirectory()) -> String {
        if let set = environment["CODEX_HOME"], !set.isEmpty { return set }
        return (userHome as NSString).appendingPathComponent(".codex")
    }

    public static func decode<T: Decodable>(_ type: T.Type, _ data: Data) throws -> T {
        try CSwapJSON.decoder.decode(T.self, from: data)
    }
}
