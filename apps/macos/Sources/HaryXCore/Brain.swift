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
        case "syncing": "Syncing…"
        case "conflict": "Conflict"
        case "paused": "Paused"
        case "error": "Error"
        default: "Not set up"
        }
    }

    /// The menu bar row: "Synced 2 min ago", "Conflict in 1 note", "Paused", "Sync failed".
    public static func panelLine(_ s: BrainStatus, now: Date = Date()) -> String {
        switch s.state {
        case "syncing": return "Syncing…"
        case "conflict": return "Conflict in \(notes(s.conflicts.count))"
        case "paused": return "Paused"
        case "error": return "Sync failed"
        default: return s.lastSyncAt == nil ? "Not synced yet" : "Synced \(lastSync(s.lastSyncAt, now: now))"
        }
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

    /// "2 to send · 0 to receive", or nil when both are zero.
    public static func aheadBehind(ahead: Int, behind: Int) -> String? {
        ahead == 0 && behind == 0 ? nil : "\(ahead) to send · \(behind) to receive"
    }

    /// The Sign-in row.
    public static func authLabel(_ auth: String) -> String {
        switch auth {
        case "wecoap": "WeCoAp GitHub"
        case "gh": "gh CLI"
        case "token": "Token kept by HaryX"
        default: "None"
        }
    }

    /// "52.4 MB in Git LFS": megabytes with one decimal, as the Windows app shows it.
    public static func lfsText(_ bytes: Int64) -> String {
        String(format: "%.1f MB in Git LFS", Double(bytes) / 1_000_000)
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
