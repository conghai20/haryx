import Foundation

/// `haryx brain status --json` (`packages/contracts/haryx/brain-status.json`); `brain init` and
/// `brain sync` print the same document. The open sets (`state`, `auth`, `obsidian`, an error's
/// `kind`) stay strings so a newer CLI's word never fails the whole read.
public struct BrainStatus: Decodable, Sendable, Equatable {
    public struct Skipped: Decodable, Sendable, Equatable {
        public let agent: String
        public let reason: String
    }

    public struct Failure: Decodable, Sendable, Equatable {
        /// `auth`, `lfs-quota`, `git-missing`, `lfs-missing`, `network` or `other`.
        public let kind: String
        public let message: String
    }

    public let configured: Bool
    public let path: String?
    /// The vault's remote: `owner/name` or a URL; set on a machine that is not set up yet when it
    /// arrived by sync from another machine.
    public let repo: String?
    public let branch: String?
    /// `synced`, `syncing`, `conflict`, `paused`, `error` or `not-configured`.
    public let state: String
    public let lastSyncAt: Date?
    public let ahead: Int
    public let behind: Int
    /// Vault-relative paths of notes with conflict markers.
    public let conflicts: [String]
    /// When the current conflict began; nil without one (or from a CLI older than the field).
    public let conflictSince: Date?
    /// `wecoap`, `gh`, `token` or `none`.
    public let auth: String
    /// `on` or `off`.
    public let schedule: String
    public let agentsLinked: [String]
    public let agentsSkipped: [Skipped]
    public let lfsBytes: Int64
    /// `registered`, `not-registered` or `not-installed`.
    public let obsidian: String
    public let failedSyncs: Int
    public let error: Failure?
    /// Notion and Excalidraw+ mirrored into the vault; nil from a CLI older than connections.
    public let connections: Connections?

    public struct Connections: Decodable, Sendable, Equatable {
        public let notion: Connection
        public let excalidraw: Connection
    }

    /// `connections.<service>` in the contract.
    public struct Connection: Decodable, Sendable, Equatable {
        public let connected: Bool
        /// The Notion root page's or the Excalidraw+ workspace's name.
        public let root: String?
        /// The machine that runs it.
        public let machine: String?
        public let runsHere: Bool
        public let hasToken: Bool
        /// `synced`, `importing`, `error`, `waiting` (runs on another machine) or `off`.
        public let state: String
        public let lastSyncAt: Date?
        public let pages: Int
        public let pullOnly: [String]
        public let error: String?
    }

    public var isSyncing: Bool { state == "syncing" }
    public var isPaused: Bool { state == "paused" }
    public var scheduleOn: Bool { schedule == "on" }
    public var agentsOn: Bool { !agentsLinked.isEmpty }
}

/// `brain open --json`: `{"ok":true,"opened":"vault"|"app"|"download"}`.
public struct BrainOpenReply: Decodable, Sendable {
    public let opened: String
}

/// The words and links the Second brain page, the panel row and the notifications share. The
/// Windows app uses the same strings.
public enum Brain {
    /// The state chip.
    public static func stateWord(_ state: String) -> String {
        switch state {
        case "synced": "Synced"
        case "syncing": "Syncing"
        case "conflict": "Conflict"
        case "paused": "Paused"
        case "error": "Error"
        default: "Not set up"
        }
    }

    /// The page header's reading beside the state chip: only the time, never the state again
    /// ("Last sync 2 min ago", "Not synced yet").
    public static func syncPhrase(_ s: BrainStatus, now: Date = Date()) -> String {
        s.lastSyncAt == nil ? "Not synced yet" : "Last sync \(lastSync(s.lastSyncAt, now: now))"
    }

    /// The menu bar row, which has no chip: "Synced 2 min ago", "Conflict in 1 note · pushes held",
    /// "Syncing", "Paused", "Sync failed", "Not synced yet".
    public static func panelLine(_ s: BrainStatus, now: Date = Date()) -> String {
        switch s.state {
        case "syncing": return "Syncing"
        case "conflict": return "Conflict in \(notes(s.conflicts.count)) · pushes held"
        case "paused": return "Paused"
        case "error": return "Sync failed"
        default: return s.lastSyncAt == nil ? "Not synced yet" : "Synced \(lastSync(s.lastSyncAt, now: now))"
        }
    }

    /// Seconds between background syncs (`brain schedule on`).
    public static let syncInterval: TimeInterval = 120

    /// When the next background sync comes: "Background sync off", "Nothing syncs while paused",
    /// "Next sync any moment", "Next sync in under a minute", "Next sync in about 2 min".
    public static func schedulePhrase(_ s: BrainStatus, now: Date = Date()) -> String {
        guard s.scheduleOn else { return "Background sync off" }
        if s.isPaused { return "Nothing syncs while paused" }
        // A failing machine has no last sync to count from: say what it does instead of guessing.
        if s.state == "error" { return "Retrying every 2 minutes" }
        guard let last = s.lastSyncAt else { return "Next sync any moment" }
        let remaining = last.addingTimeInterval(syncInterval).timeIntervalSince(now)
        if remaining <= 0 { return "Next sync any moment" }
        if remaining < 60 { return "Next sync in under a minute" }
        return "Next sync in about \(Int((remaining / 60).rounded())) min"
    }

    /// The header's second line: the schedule, then what waits to go either way, or "Up to date"
    /// when a synced vault has nothing waiting.
    public static func readingCaption(_ s: BrainStatus, now: Date = Date()) -> String {
        let schedule = schedulePhrase(s, now: now)
        if let counts = aheadBehind(ahead: s.ahead, behind: s.behind) { return "\(schedule) · \(counts)" }
        return s.state == "synced" ? "\(schedule) · Up to date" : schedule
    }

    /// "just now", "2 min ago", "3 hr ago", "1 day ago", or "never".
    public static func lastSync(_ date: Date?, now: Date = Date()) -> String {
        guard let date else { return "never" }
        let seconds = Int(now.timeIntervalSince(date))
        switch seconds {
        case ..<60: return "just now"
        case ..<3600: return "\(seconds / 60) min ago"
        case ..<86_400: return "\(seconds / 3600) hr ago"
        default:
            let days = seconds / 86_400
            return days == 1 ? "1 day ago" : "\(days) days ago"
        }
    }

    /// How long pushes have been held: "under a minute", "12 min", "3 hr", "1 day", "4 days".
    public static func heldFor(since: Date, now: Date = Date()) -> String {
        let seconds = Int(now.timeIntervalSince(since))
        switch seconds {
        case ..<60: return "under a minute"
        case ..<3600: return "\(seconds / 60) min"
        case ..<86_400: return "\(seconds / 3600) hr"
        default:
            let days = seconds / 86_400
            return days == 1 ? "1 day" : "\(days) days"
        }
    }

    /// The conflicts block's title: "Conflict in 2 notes · pushes held for 12 min".
    public static func conflictTitle(_ s: BrainStatus, now: Date = Date()) -> String {
        let title = "Conflict in \(notes(s.conflicts.count))"
        guard let since = s.conflictSince else { return title }
        return "\(title) · pushes held for \(heldFor(since: since, now: now))"
    }

    /// "2 to send · 0 to receive", or nil when both are zero.
    public static func aheadBehind(ahead: Int, behind: Int) -> String? {
        ahead == 0 && behind == 0 ? nil : "\(ahead) to send · \(behind) to receive"
    }

    /// The "Signed in through" value.
    public static func authLabel(_ auth: String) -> String {
        switch auth {
        case "wecoap": "WeCoAp GitHub link"
        case "gh": "GitHub CLI (gh)"
        case "token": "Token kept by HaryX"
        default: "Not signed in"
        }
    }

    /// The error block's headline, by the error's kind.
    public static func errorHeadline(_ kind: String) -> String {
        switch kind {
        case "auth": "GitHub refused the sign-in"
        case "lfs-quota": "Git LFS storage is full"
        case "git-missing": "Git isn't installed"
        case "lfs-missing": "Git LFS isn't installed"
        case "network": "Couldn't reach GitHub"
        default: "The last sync failed"
        }
    }

    /// "Failed 3 times in a row.", or nil under two failures.
    public static func failedStreak(_ failedSyncs: Int) -> String? {
        failedSyncs >= 2 ? "Failed \(failedSyncs) times in a row." : nil
    }

    /// "None yet", "Under 0.1 MB in Git LFS", or "52.4 MB in Git LFS" (one decimal, as Windows).
    public static func lfsText(_ bytes: Int64) -> String {
        if bytes == 0 { return "None yet" }
        if bytes < 100_000 { return "Under 0.1 MB in Git LFS" }
        return String(format: "%.1f MB in Git LFS", Double(bytes) / 1_000_000)
    }

    /// An agent id's display name, from the Setup profiles table's list; unknown ids as given.
    public static func agentName(_ id: String) -> String { AgentInventory.knownNames[id] ?? id }

    /// Linked agents: up to three names, then "and N more" ("Claude Code, Codex, Cursor and 2 more").
    public static func agentsCaption(_ linked: [String]) -> String {
        let names = linked.map(agentName)
        guard names.count > 3 else { return names.joined(separator: ", ") }
        return names.prefix(3).joined(separator: ", ") + " and \(names.count - 3) more"
    }

    /// "Cursor skipped: cannot write ~/.cursor/skills".
    public static func skippedLine(_ skipped: BrainStatus.Skipped) -> String {
        "\(agentName(skipped.agent)) skipped: \(skipped.reason)"
    }

    /// Why Set up is still disabled: the first step not done, or nil when all three are.
    public static func setupBlocker(signedIn: Bool, hasRepo: Bool, hasFolder: Bool) -> String? {
        if !signedIn { return "Sign in to GitHub first." }
        if !hasRepo { return "Enter the repository." }
        if !hasFolder { return "Choose a folder." }
        return nil
    }

    /// The repository's page, only for a github.com remote (`https://github.com/o/n[.git]` or
    /// `git@github.com:o/n[.git]`) whose owner and name are plain; anything else stays text.
    public static func repoWebURL(_ repo: String) -> URL? {
        guard repo.hasPrefix("https://github.com/") || repo.hasPrefix("git@github.com:") else { return nil }
        let parts = repoName(repo).split(separator: "/", omittingEmptySubsequences: false)
        let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_.-")
        guard parts.count == 2, parts.allSatisfy({ !$0.isEmpty && $0.unicodeScalars.allSatisfy(plain.contains) }) else { return nil }
        return URL(string: "https://github.com/\(parts[0])/\(parts[1])")
    }

    public static let newRepoURL = URL(string: "https://github.com/new")!
    public static let newTokenURL = URL(string: "https://github.com/settings/personal-access-tokens/new")!
    public static let guideURL = URL(string: "https://haryx.wecoap.com/docs/guide/#second-brain")!

    /// The repository field holds `owner/name` or an https:// URL (what `haryx brain init` takes).
    public static func repoShapeOK(_ repo: String) -> Bool {
        let r = repo.trimmingCharacters(in: .whitespaces)
        if r.hasPrefix("https://") { return r.count > "https://".count }
        let parts = r.split(separator: "/", omittingEmptySubsequences: false)
        let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_.-")
        return parts.count == 2 && parts.allSatisfy { !$0.isEmpty && $0.unicodeScalars.allSatisfy(plain.contains) }
    }

    /// A repository value safe to hand to `--repo`: non-empty, not a flag, no control characters.
    public static func validRepo(_ repo: String) -> Bool {
        let r = repo.trimmingCharacters(in: .whitespaces)
        return !r.isEmpty && !r.hasPrefix("-") && r.unicodeScalars.allSatisfy { !CharacterSet.controlCharacters.contains($0) }
    }

    /// A conflicted note's path inside the vault, or nil when it would leave it.
    public static func notePath(vault: String, note: String) -> String? {
        let parts = note.split(separator: "/", omittingEmptySubsequences: false)
        guard !note.hasPrefix("/"), !parts.isEmpty,
              parts.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." }) else { return nil }
        return (vault as NSString).appendingPathComponent(note)
    }

    /// `https://github.com/owner/name.git` (or `git@github.com:owner/name`) as `owner/name`;
    /// anything else as given.
    public static func repoName(_ repo: String) -> String {
        var name = repo
        for prefix in ["https://github.com/", "http://github.com/", "git@github.com:"] where name.hasPrefix(prefix) {
            name.removeFirst(prefix.count)
        }
        if name.hasSuffix(".git") { name.removeLast(4) }
        return name
    }

    /// `obsidian://open?path=<absolute note path>`, the path percent-encoded in full ("/" too).
    public static func obsidianURL(vault: String, note: String) -> URL? {
        guard let full = notePath(vault: vault, note: note) else { return nil }
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        guard let encoded = full.addingPercentEncoding(withAllowedCharacters: allowed) else { return nil }
        return URL(string: "obsidian://open?path=\(encoded)")
    }

    public static let gitDownloadURL = URL(string: "https://git-scm.com/downloads")!
    public static let lfsURL = URL(string: "https://git-lfs.com")!
    public static let billingURL = URL(string: "https://github.com/settings/billing")!

    static func notes(_ n: Int) -> String { n == 1 ? "1 note" : "\(n) notes" }

    /// The last line of a reply that streams events first (`brain auth --wecoap` prints a
    /// `{"event":"browser"}` line, then its answer).
    public static func lastLine(_ data: Data) -> Data {
        let lines = String(decoding: data, as: UTF8.self).split(whereSeparator: \.isNewline)
        return lines.last.map { Data($0.utf8) } ?? data
    }
}

// MARK: - Notifications

/// What the app last notified about, kept across launches so a relaunch does not repeat it.
public struct BrainNoticeMemory: Codable, Sendable, Equatable {
    public var conflicts: [String] = []
    /// A notice went out for the current streak of three or more failed syncs.
    public var failingNotified = false
    /// A notice went out for the current sign-in error.
    public var authNotified = false

    public init() {}
}

extension NotificationRules {
    /// Failed syncs in a row before "sync keeps failing" fires, once per streak.
    public static let brainFailingStreak = 3

    /// Diffs a status against what was last notified: a conflict in a note not seen before, the
    /// third failed sync in a row, a sign-in error that just appeared. Returns the notices and the
    /// memory to keep.
    public static func brain(_ s: BrainStatus, memory: BrainNoticeMemory) -> ([Notice], BrainNoticeMemory) {
        var notices: [Notice] = []
        var next = BrainNoticeMemory()
        guard s.configured else { return ([], next) }
        let seen = Set(memory.conflicts)
        for note in s.conflicts where !seen.contains(note) {
            notices.append(Notice(key: "brain:conflict:\(note)", category: .brain,
                                  title: "Second brain: conflict in \(note)",
                                  body: "Remove the conflict markers; pushes are held until then."))
        }
        next.conflicts = s.conflicts
        next.failingNotified = s.failedSyncs >= brainFailingStreak
        if next.failingNotified, !memory.failingNotified {
            notices.append(Notice(key: "brain:failing", category: .brain, title: "Second brain: sync keeps failing",
                                  body: s.error?.message ?? "The last \(s.failedSyncs) syncs failed."))
        }
        next.authNotified = s.error?.kind == "auth"
        if next.authNotified, !memory.authNotified {
            notices.append(Notice(key: "brain:auth", category: .brain, title: "Second brain: sign in to GitHub",
                                  body: "Open Second brain to choose a way in."))
        }
        return (notices, next)
    }
}
