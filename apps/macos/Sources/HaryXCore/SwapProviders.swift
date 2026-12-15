import Foundation

/// Grok Build, GitHub Copilot CLI and Zed: providers with no store of their own. The feed carries
/// their accounts, settings and usage; every action is `haryx ai --provider <id> …` (`FeedStore.run`).
/// The Windows app follows the same rules and words.
public enum SwapProviders {
    public static let ids = ["grok", "copilot", "zed"]
    /// The ones with a background auto-switch policy (`auto [on|off] [--threshold N]`).
    public static let autoSwitchIds = ["grok", "copilot"]
    /// The ones signed in through their own command in a terminal (`grok login`, `copilot login`).
    public static let terminalSignIn = ["grok", "copilot"]
    /// The ones that sign in inside their own app, which HaryX quits and reopens around a change.
    public static let appSignIn = ["zed"]
    /// The CLI's default threshold when the feed has none yet.
    public static let defaultThreshold: Double = 95

    public static func contains(_ id: String) -> Bool { ids.contains(id) }

    /// Zed has no usage to read: its accounts show no reading at all, not "No reading yet".
    public static func readsUsage(_ id: String) -> Bool { id != "zed" }

    /// The macOS app HaryX quits and reopens around a change (the CLI's `AppInfo.mac_bundle`).
    public static func bundleId(_ id: String) -> String? { id == "zed" ? "dev.zed.Zed" : nil }

    /// The name before the feed has said it (the CLI's `Provider::label`).
    public static func name(_ id: String) -> String? {
        switch id {
        case "grok": "Grok"
        case "copilot": "GitHub Copilot"
        case "zed": "Zed"
        default: nil
        }
    }

    /// "Remove … ?" says this: removing forgets the account on this Mac only.
    public static let removeMessage =
        "HaryX forgets this account on this Mac. The sign-in the tool uses now is left alone, and synced copies on other machines stay."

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
        /// The same before an Add, where the app must quit so HaryX can watch its sign-in.
        public var addQuestion: String { "Quit \(app) to add an account?" }
        public var addDetail: String { "It reopens so you can sign in." }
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

    /// After a switch with `tool` sessions running: they keep the old account until restarted (Grok
    /// picks the change up by itself, so it says nothing).
    public static func runningSessionsNote(provider: String, name: String, running: Int) -> String? {
        guard running > 0, provider == "copilot" else { return nil }
        return "Running \(name) sessions keep the old account until you restart them."
    }

    /// Auto-switch's caption and footer, the same on both apps.
    public static func autoSwitchCaption(name: String) -> String {
        "Moves \(name) to the signed-in account with the most left when the one in use reaches the line."
    }
    /// The menu bar panel's Auto-switch tooltip.
    public static func autoSwitchHelp(name: String, threshold: Double) -> String {
        "Switch \(name) to the account with the most left when the one in use passes \(Int(threshold))%. Checks in the background, even with HaryX closed."
    }
    public static let autoSwitchFooter = "Checks in the background, even with HaryX closed."

    /// The sign-in window's line while the CLI waits.
    public static func signInSubtitle(_ id: String) -> String {
        switch id {
        case "grok": "Grok Build is signing you in. Your browser should open; sign in there with the account to add."
        case "copilot": "GitHub Copilot CLI is signing you in. Follow its steps here; your browser opens GitHub."
        case "zed": "Sign in in Zed, then come back. HaryX saves the account once Zed has it."
        default: "Signing in…"
        }
    }
}

// MARK: - Notices

extension NotificationRules {
    /// Grok's and Copilot's readings from the feed, through Codex's rules: the active account's 80/95%
    /// levels and run-out forecast for each window, a reset, and a signed-out account. Every key
    /// carries the feed id (`grok:1`), so its scope is that provider (`scope(of:)`).
    public static func feed(name: String, previous: [Feed.Account], current: [Feed.Account]) -> [Notice] {
        let before = Dictionary(previous.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        var notices: [Notice] = []
        for account in current where !account.disabled {
            if account.active { notices += feedUsageNotices(name: name, account) }
            if !account.signedIn {
                notices.append(Notice(key: "relogin:\(account.id)", category: .login,
                                      title: "\(name): \(account.label) was signed out",
                                      body: "Sign in again from Accounts to keep using this account."))
            }
            if let old = before[account.id] { notices += feedResetNotices(name: name, before: old, after: account) }
        }
        return notices
    }

    static func feedUsageNotices(name: String, _ a: Feed.Account) -> [Notice] {
        var out: [Notice] = []
        for window in a.windows {
            guard let pct = window.pct else { continue }
            let span = window.label.lowercased()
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
                          body: "Its \(new.label.lowercased()) limit has reset (\(Int(n))% used).")
        }
    }
}
