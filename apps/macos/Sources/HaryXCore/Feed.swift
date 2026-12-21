import Foundation

/// `haryx ai accounts --only … --json` (contract: `packages/contracts/haryx/accounts-all.json`): every
/// provider's accounts in one shape. Claude stays on `list --json`; the app reads the others from here.
/// Each account's `extras` is the provider's own account object, so a provider's store decodes its
/// own model from it (`Feed.Account.decodeExtras`).
public enum Feed {
    /// Provider order everywhere a provider is listed; one the app does not know comes after these.
    public static let order = ["claude", "gemini", "antigravity", "codex", "grok", "copilot", "zed", "kiro"]

    public struct Payload: Decodable, Sendable {
        public let providers: [Provider]
        public let accounts: [Account]

        public init(providers: [Provider], accounts: [Account]) {
            self.providers = providers; self.accounts = accounts
        }
    }

    public struct Supports: Decodable, Equatable, Sendable {
        public let `switch`, sessions, autoSwitch, wake, mappings, profiles: Bool
        /// CI secrets (`haryx ai ci`): Claude's token accounts only; the feed does not report it.
        public let ci: Bool

        public init(switch: Bool = false, sessions: Bool = false, autoSwitch: Bool = false, wake: Bool = false,
                    mappings: Bool = false, profiles: Bool = false, ci: Bool = false) {
            self.switch = `switch`; self.sessions = sessions; self.autoSwitch = autoSwitch
            self.wake = wake; self.mappings = mappings; self.profiles = profiles; self.ci = ci
        }

        enum CodingKeys: String, CodingKey { case `switch`, sessions, autoSwitch, wake, mappings, profiles, ci }

        /// A key a newer CLI drops reads as unsupported.
        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            func flag(_ k: CodingKeys) -> Bool { (try? c.decodeIfPresent(Bool.self, forKey: k)) ?? false }
            self.init(switch: flag(.switch), sessions: flag(.sessions), autoSwitch: flag(.autoSwitch),
                      wake: flag(.wake), mappings: flag(.mappings), profiles: flag(.profiles), ci: flag(.ci))
        }
    }

    public struct AutoSwitch: Decodable, Equatable, Sendable {
        public let on: Bool
        public let threshold: Double?

        public init(on: Bool, threshold: Double?) { self.on = on; self.threshold = threshold }
    }

    public struct Provider: Decodable, Equatable, Sendable, Identifiable {
        public let id: String
        public let name: String
        public let active: Int?
        public let autoSwitch: AutoSwitch?
        public let supports: Supports
        /// Why this provider could not be read; its accounts are then absent.
        public let error: String?
        public let extras: JSONValue?

        public init(id: String, name: String, active: Int? = nil, autoSwitch: AutoSwitch? = nil,
                    supports: Supports = Supports(), error: String? = nil, extras: JSONValue? = nil) {
            self.id = id; self.name = name; self.active = active; self.autoSwitch = autoSwitch
            self.supports = supports; self.error = error; self.extras = extras
        }

        enum CodingKeys: String, CodingKey { case id, name, active, autoSwitch, supports, error, extras }
        private struct Failure: Decodable { let message: String }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            id = try c.decode(String.self, forKey: .id)
            name = try c.decodeIfPresent(String.self, forKey: .name) ?? id.capitalized
            active = try? c.decodeIfPresent(Int.self, forKey: .active)
            autoSwitch = try? c.decodeIfPresent(AutoSwitch.self, forKey: .autoSwitch)
            supports = (try? c.decodeIfPresent(Supports.self, forKey: .supports)) ?? Supports()
            error = (try? c.decodeIfPresent(Failure.self, forKey: .error))?.message
            extras = try c.decodeIfPresent(JSONValue.self, forKey: .extras)
        }
    }

    /// One limit window: used percent (`pct`), `kind` `fiveHour`, `sevenDay` or `other`.
    public struct Window: Decodable, Equatable, Sendable {
        public let kind: String
        public let label: String
        public let pct: Double?
        public let resetsAt: Date?
        public let expectedPct: Double?
        public let projectedExhaustionAt: Date?
        public let willLastToReset: Bool?
        /// Antigravity's model group.
        public let group: String?
        public let stale: Bool

        public init(kind: String, label: String, pct: Double?, resetsAt: Date? = nil, expectedPct: Double? = nil,
                    projectedExhaustionAt: Date? = nil, willLastToReset: Bool? = nil, group: String? = nil,
                    stale: Bool = false) {
            self.kind = kind; self.label = label; self.pct = pct; self.resetsAt = resetsAt
            self.expectedPct = expectedPct; self.projectedExhaustionAt = projectedExhaustionAt
            self.willLastToReset = willLastToReset; self.group = group; self.stale = stale
        }

        enum CodingKeys: String, CodingKey {
            case kind, label, pct, resetsAt, expectedPct, projectedExhaustionAt, willLastToReset, group, stale
        }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            self.init(kind: try c.decodeIfPresent(String.self, forKey: .kind) ?? "other",
                      label: try c.decodeIfPresent(String.self, forKey: .label) ?? "",
                      pct: try c.decodeIfPresent(Double.self, forKey: .pct),
                      resetsAt: try? c.decodeIfPresent(Date.self, forKey: .resetsAt),
                      expectedPct: try c.decodeIfPresent(Double.self, forKey: .expectedPct),
                      projectedExhaustionAt: try? c.decodeIfPresent(Date.self, forKey: .projectedExhaustionAt),
                      willLastToReset: try c.decodeIfPresent(Bool.self, forKey: .willLastToReset),
                      group: try c.decodeIfPresent(String.self, forKey: .group),
                      stale: try c.decodeIfPresent(Bool.self, forKey: .stale) ?? false)
        }

        /// How long the window runs, for a linear pace when the CLI sends none; nil for `other`.
        public var seconds: TimeInterval? {
            switch kind {
            case "fiveHour": 5 * 3600
            case "sevenDay": 7 * 24 * 3600
            default: nil
            }
        }
    }

    public struct Account: Decodable, Equatable, Sendable, Identifiable {
        /// `provider:num`.
        public let id: String
        public let provider: String
        public let num: Int
        public let alias: String?
        public let email: String?
        /// Alias, email, `Key …hint` or `Account N`.
        public let label: String
        public let plan: String?
        public let credential: String?
        public let keyHint: String?
        public let active: Bool
        public let signedIn: Bool
        public let disabled: Bool
        public let usageError: String?
        public let windows: [Window]
        public let extras: JSONValue?

        enum CodingKeys: String, CodingKey {
            case id, provider, num, alias, email, label, plan, credential, keyHint, active, signedIn, disabled,
                 usageError, windows, extras
        }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            provider = try c.decode(String.self, forKey: .provider)
            num = try c.decode(Int.self, forKey: .num)
            id = try c.decodeIfPresent(String.self, forKey: .id) ?? "\(provider):\(num)"
            alias = try c.decodeIfPresent(String.self, forKey: .alias)
            email = try c.decodeIfPresent(String.self, forKey: .email)
            label = try c.decodeIfPresent(String.self, forKey: .label) ?? alias ?? email ?? "Account \(num)"
            plan = try c.decodeIfPresent(String.self, forKey: .plan)
            credential = try c.decodeIfPresent(String.self, forKey: .credential)
            keyHint = try c.decodeIfPresent(String.self, forKey: .keyHint)
            active = try c.decodeIfPresent(Bool.self, forKey: .active) ?? false
            signedIn = try c.decodeIfPresent(Bool.self, forKey: .signedIn) ?? true
            disabled = try c.decodeIfPresent(Bool.self, forKey: .disabled) ?? false
            usageError = try c.decodeIfPresent(String.self, forKey: .usageError)
            // Lenient, as the per-provider models are: a window HaryX cannot read hides the bar, never the account.
            windows = (try? c.decodeIfPresent([Window].self, forKey: .windows)) ?? []
            extras = try c.decodeIfPresent(JSONValue.self, forKey: .extras)
        }

        public var isAPIKey: Bool { credential == "api_key" }

        /// The window closest to its limit, which the one-figure readings use; nil with no reading.
        public var tightest: Window? { Feed.tightest(windows) }

        /// The provider's own account model, from `extras`.
        public func decodeExtras<T: Decodable>(_ type: T.Type, decoder: JSONDecoder = CSwapJSON.decoder) throws -> T {
            try (extras ?? .null).decode(T.self, decoder: decoder)
        }
    }

    /// The window with the most used; the first of a tie. Windows with no reading are skipped.
    public static func tightest(_ windows: [Window]) -> Window? {
        windows.reduce(nil) { best, w in
            guard let pct = w.pct else { return best }
            guard let b = best?.pct else { return w }
            return pct > b ? w : best
        }
    }

    /// Order index for a provider id: the known ones first, in `order`.
    public static func rank(_ id: String) -> Int { order.firstIndex(of: id) ?? order.count }

    public static func decode(_ data: Data) throws -> Payload {
        try CSwapJSON.decoder.decode(Payload.self, from: data)
    }

    /// What an older `haryx` says on a failed run of a subcommand it does not have (the Windows app
    /// matches the same words).
    public static let unknownCommandPhrases = ["unrecognized subcommand", "unexpected argument", "invalid subcommand",
                                               "unknown command"]

    /// An older `haryx` without `ai accounts`.
    /// Also clap's "invalid value 'grok' for '--only <ONLY>'": an older `haryx` without that provider.
    /// Any other invalid value is a real error and is shown.
    public static func isUnknownCommand(status: Int32, stderr: String) -> Bool {
        guard status != 0 else { return false }
        if unknownCommandPhrases.contains(where: { stderr.localizedCaseInsensitiveContains($0) }) { return true }
        return stderr.range(of: #"invalid value '[^']*' for '--only\b"#, options: [.regularExpression, .caseInsensitive]) != nil
    }

    /// The signed-in account with the most left by its tightest window, the first of a tie: the one
    /// `haryx ai run` starts as with no account named (Antigravity's auto mode). Nil with no reading.
    public static func mostLeft(_ accounts: [Account]) -> Account? {
        accounts.reduce(nil) { best, a in
            guard a.signedIn, let pct = a.tightest?.pct else { return best }
            guard let b = best?.tightest?.pct else { return a }
            return pct < b ? a : best
        }
    }
}

/// The menu bar panel's open row, from the saved provider tab of the tabbed version (`aiProvider`).
public enum OpenRowMigration {
    /// `google` (0.3.12's Gemini + Antigravity tab) opens Antigravity when it has an account, else
    /// Gemini; 0.3.11's `gemini` and `antigravity` and every other id stay; nothing saved is Claude.
    public static func openRow(saved: String?, antigravityHasAccount: Bool) -> String {
        switch saved {
        case nil, "": "claude"
        case "google": antigravityHasAccount ? "antigravity" : "gemini"
        case let id?: id
        }
    }
}

/// Any JSON value, kept whole so it can be decoded into a model later.
public enum JSONValue: Codable, Equatable, Sendable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([JSONValue])
    case object([String: JSONValue])

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let b = try? c.decode(Bool.self) { self = .bool(b) }
        else if let n = try? c.decode(Double.self) { self = .number(n) }
        else if let s = try? c.decode(String.self) { self = .string(s) }
        else if let a = try? c.decode([JSONValue].self) { self = .array(a) }
        else { self = .object(try c.decode([String: JSONValue].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .null: try c.encodeNil()
        case .bool(let b): try c.encode(b)
        // Whole numbers go out as integers, so an `Int` field decodes from them.
        case .number(let n): if n.rounded() == n, abs(n) < 1e15 { try c.encode(Int64(n)) } else { try c.encode(n) }
        case .string(let s): try c.encode(s)
        case .array(let a): try c.encode(a)
        case .object(let o): try c.encode(o)
        }
    }

    public func decode<T: Decodable>(_ type: T.Type, decoder: JSONDecoder = CSwapJSON.decoder) throws -> T {
        try decoder.decode(T.self, from: JSONEncoder().encode(self))
    }

    public subscript(key: String) -> JSONValue? {
        if case .object(let o) = self { return o[key] }
        return nil
    }

    public var array: [JSONValue]? {
        if case .array(let a) = self { return a }
        return nil
    }

    public var string: String? {
        if case .string(let s) = self { return s }
        return nil
    }

    public var number: Double? {
        if case .number(let n) = self { return n }
        return nil
    }
}
