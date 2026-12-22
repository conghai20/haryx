import Foundation

// MARK: - `haryx ai ci status --json` (contract: `packages/contracts/haryx/ci-status.json`)

/// The GitHub Actions secrets and GitLab CI/CD variables `haryx ai ci` keeps filled, and the token
/// accounts it can put in them.
/// Never carries a token.
public struct CiStatus: Decodable, Sendable, Hashable {
    public let targets: [CiTarget]
    public let accounts: [CiAccount]

    public init(targets: [CiTarget], accounts: [CiAccount]) {
        self.targets = targets; self.accounts = accounts
    }

    /// Every group a token account is in, sorted, once each: the follow picker's groups.
    public var groups: [String] { Array(Set(accounts.flatMap(\.groups))).sorted() }

    /// The token accounts a target can follow: not switched off.
    public var usableAccounts: [CiAccount] { accounts.filter { !$0.disabled } }
}

/// Where a CI secret lives: a GitHub Actions secret or a GitLab CI/CD variable.
public enum CiForge: String, Sendable, Hashable, CaseIterable {
    case github
    case gitlab

    /// "GitHub" or "GitLab".
    public var name: String { self == .gitlab ? "GitLab" : "GitHub" }
}

/// One secret kept filled: a repository's (or an environment's) secret and what it follows.
/// On GitLab, the repository is a project path (groups may nest) and the environment is a scope.
public struct CiTarget: Decodable, Sendable, Hashable, Identifiable {
    /// `owner/repo[@env]:SECRET` on GitHub, `gitlab:group/project[@scope]:VAR` on GitLab: what
    /// `remove` and `sync` take.
    public let id: String
    /// `github` when the CLI is older and prints no `forge`.
    public let forge: CiForge
    public let repo: String
    public let environment: String?
    public let secret: String
    /// The pinned account's email; nil when it follows the most quota left.
    public let account: String?
    /// Follows the most quota left inside this group only.
    public let group: String?
    public let added: Date?
    /// The account whose token the secret holds now; nil before the first push.
    public let pushedAccount: String?
    public let pushedAt: Date?
    public let lastError: String?

    public init(id: String, forge: CiForge = .github, repo: String, environment: String? = nil, secret: String,
                account: String? = nil, group: String? = nil, added: Date? = nil, pushedAccount: String? = nil,
                pushedAt: Date? = nil, lastError: String? = nil) {
        self.id = id; self.forge = forge; self.repo = repo; self.environment = environment; self.secret = secret
        self.account = account; self.group = group; self.added = added
        self.pushedAccount = pushedAccount; self.pushedAt = pushedAt; self.lastError = lastError
    }

    private enum CodingKeys: String, CodingKey {
        case id, forge, repo, environment, secret, account, group, added, pushedAccount, pushedAt, lastError
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        forge = try c.decodeIfPresent(String.self, forKey: .forge).flatMap(CiForge.init(rawValue:)) ?? .github
        repo = try c.decode(String.self, forKey: .repo)
        environment = try c.decodeIfPresent(String.self, forKey: .environment)
        secret = try c.decode(String.self, forKey: .secret)
        account = try c.decodeIfPresent(String.self, forKey: .account)
        group = try c.decodeIfPresent(String.self, forKey: .group)
        added = try c.decodeIfPresent(Date.self, forKey: .added)
        pushedAccount = try c.decodeIfPresent(String.self, forKey: .pushedAccount)
        pushedAt = try c.decodeIfPresent(Date.self, forKey: .pushedAt)
        lastError = try c.decodeIfPresent(String.self, forKey: .lastError)
    }

    /// What picks the account: "Most quota left", "Most quota left in group ci", "Pinned to a@x.com".
    public var followText: String {
        if let account { return "Pinned to \(account)" }
        if let group { return "Most quota left in group \(group)" }
        return "Most quota left"
    }

    /// "acme/app", "acme/app, environment prod", or on GitLab
    /// "GitLab acme/backend/api, environment scope review/*".
    public var whereText: String {
        switch forge {
        case .github:
            return environment.map { "\(repo), environment \($0)" } ?? repo
        case .gitlab:
            let project = "GitLab \(repo)"
            return environment.map { "\(project), environment scope \($0)" } ?? project
        }
    }
}

/// A setup-token or API-key account a secret can carry.
public struct CiAccount: Decodable, Sendable, Hashable, Identifiable {
    /// The account's number, as the CLI prints it.
    public let number: String
    public let email: String
    /// `setup_token` or `api_key`.
    public let credential: String
    public let disabled: Bool
    public let groups: [String]
    /// Percent left in the tightest window; nil when unknown (an API key has no windows).
    public let headroom: Double?

    public var id: String { number }
    public var isApiKey: Bool { credential == "api_key" }

    public init(number: String, email: String, credential: String, disabled: Bool = false,
                groups: [String] = [], headroom: Double? = nil) {
        self.number = number; self.email = email; self.credential = credential
        self.disabled = disabled; self.groups = groups; self.headroom = headroom
    }

    enum CodingKeys: String, CodingKey { case number, email, credential, disabled, groups, headroom }

    /// `number` is a string today; a number reads the same.
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let text = try? c.decode(String.self, forKey: .number) {
            number = text
        } else {
            number = String(try c.decode(Int.self, forKey: .number))
        }
        email = try c.decode(String.self, forKey: .email)
        credential = try c.decodeIfPresent(String.self, forKey: .credential) ?? "setup_token"
        disabled = try c.decodeIfPresent(Bool.self, forKey: .disabled) ?? false
        groups = try c.decodeIfPresent([String].self, forKey: .groups) ?? []
        headroom = try c.decodeIfPresent(Double.self, forKey: .headroom)
    }

    /// "Setup token · 90% left", "API key".
    public var summary: String {
        let kind = isApiKey ? "API key" : "Setup token"
        let left = headroom.map { " · \(Int($0.rounded()))% left" } ?? ""
        return kind + left + (disabled ? " · off" : "")
    }
}

// MARK: - `haryx ai ci sync|add --json` (contract: `packages/contracts/haryx/ci-sync.json`)

/// A sync's results; `add` prints the same with the new target's id in `added`.
public struct CiSyncReport: Decodable, Sendable, Hashable {
    public let results: [CiSyncResult]
    public let added: String?

    public init(results: [CiSyncResult], added: String? = nil) {
        self.results = results; self.added = added
    }

    public var failures: [CiSyncResult] { results.filter(\.failed) }

    /// Secrets that moved to another account: what a notification tells.
    public var moved: [CiSyncResult] { results.filter(\.moved) }

    /// One line for the banner: "2 pushed, 1 unchanged", or the first failure.
    public var summary: String {
        if let failure = failures.first {
            return "\(failure.target): \(failure.error ?? "push failed")"
        }
        if results.isEmpty { return "No CI secrets to sync" }
        let counts = Dictionary(grouping: results, by: \.result).mapValues(\.count)
        let order = [("pushed", "pushed"), ("unchanged", "unchanged"), ("would-push", "would push")]
        return order.compactMap { key, word in counts[key].map { "\($0) \(word)" } }.joined(separator: ", ")
    }
}

public struct CiSyncResult: Decodable, Sendable, Hashable {
    public let target: String
    /// `pushed`, `unchanged`, `would-push` or `failed`.
    public let result: String
    public let account: String?
    /// The account the secret held before this push, when it changed.
    public let previous: String?
    public let error: String?

    public init(target: String, result: String, account: String? = nil, previous: String? = nil, error: String? = nil) {
        self.target = target; self.result = result; self.account = account; self.previous = previous; self.error = error
    }

    public var failed: Bool { result == "failed" }

    /// Pushed over a different account's token.
    public var moved: Bool {
        guard result == "pushed", let previous, let account else { return false }
        return previous != account
    }

    /// The repository part of the target id: `acme/site@prod:KEY` reads `acme/site@prod`, and
    /// `gitlab:acme/web/site@prod:KEY` reads `GitLab acme/web/site@prod`.
    public var repoText: String {
        let gitlabPrefix = "gitlab:"
        let isGitlab = target.hasPrefix(gitlabPrefix)
        let rest = isGitlab ? String(target.dropFirst(gitlabPrefix.count)) : target
        // The secret name never holds a colon, so the last one ends the repository part.
        let repo = rest.lastIndex(of: ":").map { String(rest[..<$0]) } ?? rest
        return isGitlab ? "GitLab \(repo)" : repo
    }
}

// MARK: - `haryx ai ci remove --json`

public struct CiRemoveResult: Decodable, Sendable, Hashable {
    public let removed: String
    public let secretDeleted: Bool
}

// MARK: - The add form, as CLI arguments

/// What a new target follows.
public enum CiFollow: Hashable, Sendable {
    case mostQuota
    case group(String)
    /// A token account, by number (what `--account` takes).
    case account(String)
}

public enum CiArgs {
    /// `ai ci add REPO [--gitlab] [--env E] [--secret S] [--group G | --account A] --json`, from the
    /// form's fields, trimmed; blank optionals are left out. nil when the repository is blank. On
    /// GitLab, REPO is `group/project` (groups may nest) and the environment is a scope.
    public static func add(repo: String, environment: String, secret: String, follow: CiFollow,
                           gitlab: Bool = false) -> [String]? {
        let repo = repo.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !repo.isEmpty else { return nil }
        var args = ["ai", "ci", "add", repo]
        if gitlab { args.append("--gitlab") }
        let env = environment.trimmingCharacters(in: .whitespacesAndNewlines)
        if !env.isEmpty { args += ["--env", env] }
        let name = secret.trimmingCharacters(in: .whitespacesAndNewlines)
        if !name.isEmpty { args += ["--secret", name] }
        switch follow {
        case .mostQuota: break
        case .group(let g): args += ["--group", g]
        case .account(let a): args += ["--account", a]
        }
        return args + ["--json"]
    }

    /// The secret name `add` uses when none is given: the key's kind decides.
    public static func defaultSecret(pinned: CiAccount?) -> String {
        pinned?.isApiKey == true ? "ANTHROPIC_API_KEY" : "CLAUDE_CODE_OAUTH_TOKEN"
    }
}

// MARK: - Automatic keeping

public enum CiKeeping {
    /// The app's own refresh runs `ai ci sync` at most this often.
    public static let syncInterval: TimeInterval = 5 * 60

    /// Sync when there are targets and the last sync is older than `syncInterval`.
    public static func syncDue(status: CiStatus?, lastSync: Date?, now: Date = Date()) -> Bool {
        guard let status, !status.targets.isEmpty else { return false }
        guard let lastSync else { return true }
        return now.timeIntervalSince(lastSync) >= syncInterval
    }

    /// "CI secret acme/app now uses b@example.com", one per secret that moved.
    public static func notices(_ report: CiSyncReport, now: Date = Date()) -> [Notice] {
        report.moved.map { r in
            Notice(key: "ci:\(r.target):\(r.account ?? ""):\(Int(now.timeIntervalSince1970))", category: .switched,
                   title: "CI secret moved",
                   body: "CI secret \(r.repoText) now uses \(r.account ?? "another account")")
        }
    }
}
