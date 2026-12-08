import Foundation

/// The words a reading carries besides its colour, so near-limit, ahead-of-pace and at-limit read
/// without colour too (DESIGN.md Three-Step Fill Rule). The Windows app has the same rules in
/// `limit.ts` (`readingCue`, `atLimitUntil`). Past 100% the real figure stays; the cue "at limit"
/// beside it explains it.
public enum LimitCopy {
    /// From this % used a window is at its limit; from ``nearPct`` it is near it.
    public static let atPct: Double = 100
    public static let nearPct: Double = 85

    /// "at limit", "near limit", "ahead of pace", or nil on pace (the word beside a reading).
    public static func cue(pct: Double?, aheadOfPace: Bool) -> String? {
        guard let pct else { return nil }
        if pct >= atPct { return "at limit" }
        if pct >= nearPct { return "near limit" }
        return aheadOfPace ? "ahead of pace" : nil
    }

    /// "At limit until 21:00" (today), "At limit until Wed 21:00" (another day), or "At limit".
    public static func atLimitUntil(_ reset: Date?, now: Date = Date(), calendar: Calendar = .current) -> String {
        guard let reset, reset > now else { return "At limit" }
        let time = reset.formatted(date: .omitted, time: .shortened)
        if calendar.isDate(reset, inSameDayAs: now) { return "At limit until \(time)" }
        return "At limit until \(reset.formatted(.dateTime.weekday(.abbreviated))) \(time)"
    }
}

extension Account {
    /// When the latest window at its limit resets: the account works again from then.
    public var limitResetsAt: Date? {
        [usage?.fiveHour, usage?.sevenDay].compactMap { $0 }
            .filter { ($0.pct ?? 0) >= LimitCopy.atPct }
            .compactMap(\.resetsAt).max()
    }
}

extension Feed {
    /// At 100% of some window: nothing left until it resets.
    public static func atLimit(_ windows: [Window]) -> Bool { windows.contains { ($0.pct ?? 0) >= LimitCopy.atPct } }

    /// When the latest window at its limit resets.
    public static func limitResetsAt(_ windows: [Window]) -> Date? {
        windows.filter { ($0.pct ?? 0) >= LimitCopy.atPct }.compactMap(\.resetsAt).max()
    }
}

extension Feed.Account {
    public var isAtLimit: Bool { Feed.atLimit(windows) }
    public var limitResetsAt: Date? { Feed.limitResetsAt(windows) }
}

public extension LimitCopy {
    /// The 5-hour run-out row: "Ran out at 21:01" once the time has passed, else the clock it runs out at.
    static func runOut(_ end: Date, clock: String, now: Date = Date()) -> (label: String, value: String, isPast: Bool) {
        end <= now ? ("5-hour", "Ran out at \(clock)", true) : ("5-hour run-out", clock, false)
    }

    /// A usage reading is stale once it is older than three refresh intervals.
    static func isStale(ageSeconds: Double, refreshSeconds: Double) -> Bool {
        ageSeconds > 3 * max(refreshSeconds, 1)
    }
}
