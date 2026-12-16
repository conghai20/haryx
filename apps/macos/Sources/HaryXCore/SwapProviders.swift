import Foundation

/// Grok Build, GitHub Copilot CLI, Zed and Kiro: providers with no store of their own. The feed carries
/// their accounts, settings and usage; every action is `haryx ai --provider <id> …` (`FeedStore.run`).
/// The Windows app follows the same rules and words.
public enum SwapProviders {
    public static let ids = ["grok", "copilot", "zed", "kiro"]
    /// The ones with a background auto-switch policy (`auto [on|off] [--threshold N]`).
    public static let autoSwitchIds = ["grok", "copilot", "kiro"]
    /// The ones signed in through their own command in a terminal (`grok login`, `copilot login`).
    public static let terminalSignIn = ["grok", "copilot"]
    /// The ones that sign in inside their own app, which HaryX quits and reopens around a change.
    public static let appSignIn = ["zed", "kiro"]
    /// The CLI's default threshold when the feed has none yet.
    public static let defaultThreshold: Double = 95

    public static func contains(_ id: String) -> Bool { ids.contains(id) }

    /// Zed has no usage to read: its accounts show no reading at all, not "No reading yet".
    public static func readsUsage(_ id: String) -> Bool { id != "zed" }

    /// What a Zed account says where others show their reading, the same on both apps.
    public static func noUsageNote(_ id: String) -> String { "HaryX reads no usage for \(name(id) ?? id)." }

    /// The macOS app HaryX quits and reopens around a change (the CLI's `AppInfo.mac_bundle`).
    public static func bundleId(_ id: String) -> String? {
        switch id {
        case "zed": "dev.zed.Zed"
        case "kiro": "dev.kiro.desktop"
        default: nil
        }
    }

    /// The name before the feed has said it (the CLI's `Provider::label`).
    public static func name(_ id: String) -> String? {
        switch id {
        case "grok": "Grok"
        case "copilot": "GitHub Copilot"
        case "zed": "Zed"
        case "kiro": "Kiro"
        default: nil
        }
    }

    /// "Remove … ?" says this: removing forgets the account on this Mac only.
    public static let removeMessage =
        "HaryX forgets this account on this Mac. The sign-in the tool uses now is left alone, and copies synced to your other machines stay."

    /// Zed and Kiro sign in inside their app (`appSignIn`): before an Add, HaryX says so, then opens
    /// the app and waits for the sign-in.
    public static func appAddTitle(_ id: String) -> String { "Sign in in \(name(id) ?? id), then come back" }
    public static func appAddMessage(_ id: String) -> String {
        let app = name(id) ?? id
        return "HaryX opens \(app) and waits up to 10 minutes for the new sign-in. If \(app) is open, it quits and reopens first."
    }
    public static func appAddButton(_ id: String) -> String { "Open \(name(id) ?? id)" }

    /// The CLI's `appRunning` refusal (exit 3): the app holds the sign-in, so it must quit first.
    public struct AppRunning: Decodable, Equatable, Sendable {
        public let app: String
        public let pids: [Int]
        public let message: String

        private struct Envelope: Decodable { let error: Body }
        private struct Body: Decodable {
            let code: String?
            let app: String?
            let pids: [Int]?
            let message: String?
        }

        public init(app: String, pids: [Int] = [], message: String = "") {
            self.app = app; self.pids = pids; self.message = message
        }

        /// The refusal from a `--json` run's stdout; nil for any other outcome.
        public static func parse(_ stdout: Data) -> AppRunning? {
            guard let body = try? JSONDecoder().decode(Envelope.self, from: stdout).error,
                  body.code == "appRunning", let app = body.app else { return nil }
            return AppRunning(app: app, pids: body.pids ?? [], message: body.message ?? "")
        }

        /// The confirmation's title, the same on both apps.
        public var question: String { "Quit \(app) to switch?" }
        /// The confirmation's text.
        public var detail: String { "It reopens on the new account." }
        /// The confirmation's button.
        public static let quitButton = "Quit and Reopen"
    }

    /// `switch --json` on success: the CLI processes still on the old account.
    public struct Switched: Decodable, Equatable, Sendable {
        public let runningCli: [Int]
        public let reopened: String?

        enum CodingKeys: String, CodingKey { case runningCli, reopened }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            runningCli = (try? c.decodeIfPresent([Int].self, forKey: .runningCli)) ?? []
            reopened = try? c.decodeIfPresent(String.self, forKey: .reopened)
        }
    }

    /// After a switch with Copilot sessions running: they keep the old account until restarted (Grok
    /// picks the change up by itself, so it says nothing). `account` is the account switched to.
    public static func runningSessionsNote(provider: String, account: String, running: Int) -> String? {
        guard running > 0, provider == "copilot" else { return nil }
        return "GitHub Copilot sessions already running stay on the old account. Restart them to use \(account)."
    }

    /// Auto-switch's caption and footer, the same on both apps.
    public static func autoSwitchCaption(name: String) -> String {
        "Moves \(name) to the signed-in account with the most left when the one in use reaches the line."
    }
    /// The menu bar panel's Auto-switch tooltip.
    public static func autoSwitchHelp(name: String, threshold: Double) -> String {
        "Switch \(name) to the account with the most left when the one in use passes \(Int(threshold))%. \(autoSwitchFooter)"
    }
    public static let autoSwitchFooter = "Checks every 5 minutes, even with HaryX closed."

    /// The line under a Zed card's name: its user id, which the feed carries as `email`.
    public static func detail(_ a: Feed.Account) -> String? {
        guard a.provider == "zed" else { return nil }
        guard let id = a.email, id != a.label else { return "User ID" }
        return "User ID \(id)"
    }

    /// The sign-in window's line while the CLI waits.
    public static func signInSubtitle(_ id: String) -> String {
        switch id {
        case "grok": "Grok Build is signing you in. Your browser should open; sign in there with the account to add."
        case "copilot": "GitHub Copilot CLI is signing you in. Follow its steps here; your browser opens GitHub."
        case "zed", "kiro": "\(appAddTitle(id)). HaryX waits up to 10 minutes for the new sign-in."
        default: "Signing in…"
        }
    }
}

// MARK: - Notices

extension NotificationRules {
    /// Grok's and Copilot's readings from the feed, through Codex's rules: a switch of the account in
    /// use, the active account's 80/95% levels and run-out forecast for each window, a reset, and a
    /// signed-out account. Every key carries the feed id (`grok:1`), so its scope is that provider
    /// (`scope(of:)`). The words match the Windows app's (`swap.rs`).
    public static func feed(name: String, previous: [Feed.Account], current: [Feed.Account], now: Date = Date()) -> [Notice] {
        let before = Dictionary(previous.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        var notices: [Notice] = []
        if let active = current.first(where: \.active), let old = previous.first(where: \.active), old.id != active.id {
            notices.append(Notice(key: "switch:\(active.id):\(Int(now.timeIntervalSince1970))", category: .switched,
                                  title: "\(name) switched to \(active.label)",
                                  body: "From \(old.label). New \(name) sessions use \(active.label)."))
        }
        for account in current where !account.disabled {
            if account.active { notices += feedUsageNotices(name: name, account) }
            if !account.signedIn {
                notices.append(Notice(key: "relogin:\(account.id)", category: .login,
                                      title: "\(name): \(account.label) is signed out",
                                      body: "Open HaryX and choose Sign in again on its \(name) card."))
            }
            if let old = before[account.id] { notices += feedResetNotices(name: name, before: old, after: account) }
        }
        return notices
    }

    static func feedUsageNotices(name: String, _ a: Feed.Account) -> [Notice] {
        var out: [Notice] = []
        for window in a.windows {
            guard let pct = window.pct else { continue }
            let span = feedSpan(window)
            let resetKey = windowKey(window.resetsAt)
            if let level = usageLevels.last(where: { pct >= $0 }) {
                let reset = window.resetsAt.map { " Resets \($0.formatted(.relative(presentation: .named)))." } ?? ""
                out.append(Notice(key: "usage:\(a.id):\(window.kind):\(Int(level)):\(resetKey)", category: .usage,
                                  title: "\(name): \(a.label) at \(Int(pct))% of \(span) limit",
                                  body: "Crossed \(Int(level))%.\(reset)"))
            }
            let ahead = window.expectedPct.map { pct > $0 } ?? false
            if ahead, window.willLastToReset == false, let runOut = window.projectedExhaustionAt {
                out.append(Notice(key: "pace:\(a.id):\(window.kind):\(resetKey)", category: .usage,
                                  title: "\(name): \(a.label) may run out early",
                                  body: "At this pace the \(span) limit runs out \(runOut.formatted(date: .abbreviated, time: .shortened)), before it resets."))
            }
        }
        return out
    }

    static func feedResetNotices(name: String, before: Feed.Account, after: Feed.Account) -> [Notice] {
        after.windows.compactMap { new in
            guard let old = before.windows.first(where: { $0.kind == new.kind }),
                  let o = old.pct, let n = new.pct, o >= exhaustedPct, n < recoveredPct else { return nil }
            return Notice(key: "reset:\(after.id):\(new.kind):\(windowKey(old.resetsAt))", category: .reset,
                          title: "\(name): \(after.label) is ready again",
                          body: "Its \(feedSpan(new)) limit has reset (\(Int(n))% used).")
        }
    }

    /// "monthly" for a `month` window, as the Windows app says it; else the feed's label.
    static func feedSpan(_ w: Feed.Window) -> String {
        switch w.kind {
        case "day": "daily"
        case "week": "weekly"
        case "month": "monthly"
        default: w.label.lowercased()
        }
    }
}
