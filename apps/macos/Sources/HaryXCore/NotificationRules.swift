import Foundation

public struct Notice: Sendable, Hashable {
    public enum Category: String, Sendable, CaseIterable {
        case switched, usage, login, reset, session, autoSwitch, brain, update
    }

    /// Dedupe key: the same condition in the same reset window fires once.
    public let key: String
    public let category: Category
    public let title: String
    public let body: String

    public init(key: String, category: Category, title: String, body: String) {
        self.key = key; self.category = category; self.title = title; self.body = body
    }
}

/// Pure diffing of two `list --json` snapshots into user-facing notices.
public enum NotificationRules {
    public static let usageLevels: [Double] = [80, 95]
    public static let exhaustedPct: Double = 95
    public static let recoveredPct: Double = 50
    public static let expiryWarning: TimeInterval = 3 * 86_400

    /// Notices whose keys carry no time component; the notifier re-arms them once the condition clears.
    public static let rearmingPrefixes = ["relogin:", "plan:"]

    /// Minute precision: cswap's reset times jitter by sub-seconds between polls.
    static func windowKey(_ date: Date?) -> String {
        date.map { String(Int(($0.timeIntervalSince1970 / 60).rounded())) } ?? "-"
    }

    public static func evaluate(previous: [Account], current: [Account], now: Date = Date()) -> [Notice] {
        var notices: [Notice] = []
        let prevByID = Dictionary(previous.map { ($0.identityKey, $0) }, uniquingKeysWith: { a, _ in a })

        if let active = current.first(where: \.active),
           let before = previous.first(where: \.active), before.identityKey != active.identityKey {
            notices.append(Notice(key: "switch:\(active.identityKey):\(Int(now.timeIntervalSince1970))", category: .switched,
                                  title: "Switched to \(active.displayName)",
                                  body: "From \(before.displayName). \(usageLine(active))"))
        }

        for account in current {
            let name = account.displayName
            if account.active {
                notices += usageNotices(account)
            }
            if account.usageStatus == "relogin_required" {
                notices.append(Notice(key: "relogin:\(account.identityKey)", category: .login,
                                      title: "\(name) needs a re-login",
                                      body: "Log in with Claude Code as this account, then choose Add current login."))
            }
            if let exp = account.loginExpiresAt, exp.timeIntervalSince(now) < expiryWarning, exp > now {
                notices.append(Notice(key: "expiry:\(account.identityKey):\(exp.timeIntervalSince1970)", category: .login,
                                      title: "\(name) login expires soon",
                                      body: "Expires \(exp.formatted(.relative(presentation: .named))). Re-add it after logging in again."))
            }
            if account.plan?.expired == true {
                notices.append(Notice(key: "plan:\(account.identityKey)", category: .login,
                                      title: "\(name) plan expired", body: "Its subscription is no longer active."))
            }
            if let before = prevByID[account.identityKey] {
                notices += resetNotices(before: before, after: account)
            }
        }
        return notices
    }

    static func usageNotices(_ a: Account) -> [Notice] {
        var out: [Notice] = []
        for (label, window) in [("5-hour", a.usage?.fiveHour), ("weekly", a.usage?.sevenDay)] {
            guard let window, let pct = window.pct else { continue }
            let resetKey = windowKey(window.resetsAt)
            if let level = usageLevels.last(where: { pct >= $0 }) {
                let reset = window.countdown.map { " Resets in \($0)." } ?? ""
                out.append(Notice(key: "usage:\(a.identityKey):\(label):\(Int(level)):\(resetKey)", category: .usage,
                                  title: "\(a.displayName) at \(Int(pct))% of \(label) limit",
                                  body: "Crossed \(Int(level))%.\(reset)"))
            }
            if window.aheadOfPace == true, window.willLastToReset == false, let runOut = window.projectedExhaustionAt {
                out.append(Notice(key: "pace:\(a.identityKey):\(label):\(resetKey)", category: .usage,
                                  title: "\(a.displayName) may run out early",
                                  body: "At this pace the \(label) quota runs out \(runOut.formatted(date: .abbreviated, time: .shortened)), before it resets."))
            }
        }
        return out
    }

    static func resetNotices(before: Account, after: Account) -> [Notice] {
        var out: [Notice] = []
        for (label, old, new) in [("5-hour", before.usage?.fiveHour, after.usage?.fiveHour),
                                  ("weekly", before.usage?.sevenDay, after.usage?.sevenDay)] {
            guard let o = old?.pct, let n = new?.pct, o >= exhaustedPct, n < recoveredPct else { continue }
            let resetKey = windowKey(old?.resetsAt)
            out.append(Notice(key: "reset:\(after.identityKey):\(label):\(resetKey)", category: .reset,
                              title: "\(after.displayName) is ready again",
                              body: "Its \(label) quota has reset (\(Int(n))% used)."))
        }
        return out
    }

    public static func usageLine(_ a: Account) -> String {
        let parts = [("5h", a.usage?.fiveHour?.pct), ("7d", a.usage?.sevenDay?.pct)]
            .compactMap { label, pct in pct.map { "\(label) \(Int($0))%" } }
        return parts.isEmpty ? (a.statusNote ?? "") : parts.joined(separator: " · ")
    }

    /// Points the 5-hour usage must climb between two readings, with no Claude session on this Mac
    /// using the account, before "used elsewhere" fires. Same as Windows `ELSEWHERE_RISE_PCT`.
    public static let elsewhereRisePct = 10.0

    /// "Used elsewhere": accounts whose 5-hour usage rose by `elsewhereRisePct` or more in the same
    /// window while no session here ran on them (`local`: account numbers seen in sessions since the
    /// previous reading). claude.ai, another computer or a teammate on a shared account did that.
    public static func usageElsewhere(previous: [Account], current: [Account], local: Set<Int>) -> [Notice] {
        current.compactMap { a in
            guard !local.contains(a.number),
                  let before = previous.first(where: { $0.identityKey == a.identityKey }),
                  let old = before.usage?.fiveHour, let new = a.usage?.fiveHour,
                  let o = old.pct, let n = new.pct,
                  windowKey(old.resetsAt) == windowKey(new.resetsAt), n - o >= elsewhereRisePct else { return nil }
            return Notice(key: "elsewhere:\(a.identityKey):\(windowKey(new.resetsAt))", category: .usage,
                          title: "\(a.displayName) used elsewhere",
                          body: "5-hour usage rose from \(Int(o))% to \(Int(n))% with no Claude session on this Mac.")
        }
    }
}

// MARK: - Codex

extension NotificationRules {
    /// Which list a notice came from, so one list's snapshot never re-arms the other's notices.
    public enum Scope: Sendable, Hashable { case claude, codex, feed(String) }

    /// `<kind>:codex:<identity>…` is Codex's, `<kind>:grok:<num>…` Grok's (any `SwapProviders` id);
    /// every other key is Claude's.
    public static func scope(of key: String) -> Scope {
        let parts = key.split(separator: ":", maxSplits: 2, omittingEmptySubsequences: false)
        guard parts.count > 1 else { return .claude }
        if parts[1] == "codex" { return .codex }
        if SwapProviders.contains(String(parts[1])) { return .feed(String(parts[1])) }
        return .claude
    }

    /// Codex readings through the same rules as Claude's: the active account's 5-hour and weekly
    /// levels and run-out forecast, any account's reset, and a signed-out account. Every key carries
    /// `codex:<identity>` (`Codex.Account.identityKey`), so Claude and Codex never share a key.
    public static func codex(previous: [Codex.Account], current: [Codex.Account]) -> [Notice] {
        let prevByID = Dictionary(previous.map { ($0.identityKey, $0) }, uniquingKeysWith: { a, _ in a })
        var notices: [Notice] = []
        for account in current {
            if account.active { notices += codexUsageNotices(account) }
            if !account.signedIn {
                notices.append(Notice(key: "relogin:\(account.identityKey)", category: .login,
                                      title: "Codex: \(account.displayName) was signed out",
                                      body: "Sign in again from the Codex tab to keep using this account."))
            }
            if let before = prevByID[account.identityKey] {
                notices += codexResetNotices(before: before, after: account)
            }
        }
        return notices
    }

    static func codexWindows(_ a: Codex.Account) -> [(String, Codex.Window?)] {
        [("5-hour", a.usage?.fiveHour), ("weekly", a.usage?.sevenDay)]
    }

    static func codexUsageNotices(_ a: Codex.Account) -> [Notice] {
        var out: [Notice] = []
        for (label, window) in codexWindows(a) {
            guard let window, let pct = window.utilization else { continue }
            let resetKey = windowKey(window.resetsAt)
            if let level = usageLevels.last(where: { pct >= $0 }) {
                let reset = window.resetsAt.map { " Resets \($0.formatted(.relative(presentation: .named)))." } ?? ""
                out.append(Notice(key: "usage:\(a.identityKey):\(label):\(Int(level)):\(resetKey)", category: .usage,
                                  title: "Codex: \(a.displayName) at \(Int(pct))% of \(label) limit",
                                  body: "Crossed \(Int(level))%.\(reset)"))
            }
            if window.aheadOfPace, window.runsOutEarly, let runOut = window.projectedExhaustionAt {
                out.append(Notice(key: "pace:\(a.identityKey):\(label):\(resetKey)", category: .usage,
                                  title: "Codex: \(a.displayName) may run out early",
                                  body: "At this pace the \(label) limit runs out \(runOut.formatted(date: .abbreviated, time: .shortened)), before it resets."))
            }
        }
        return out
    }

    static func codexResetNotices(before: Codex.Account, after: Codex.Account) -> [Notice] {
        zip(codexWindows(before), codexWindows(after)).compactMap { old, new in
            guard let o = old.1?.utilization, let n = new.1?.utilization, o >= exhaustedPct, n < recoveredPct else { return nil }
            return Notice(key: "reset:\(after.identityKey):\(new.0):\(windowKey(old.1?.resetsAt))", category: .reset,
                          title: "Codex: \(after.displayName) is ready again",
                          body: "Its \(new.0) limit has reset (\(Int(n))% used).")
        }
    }
}
