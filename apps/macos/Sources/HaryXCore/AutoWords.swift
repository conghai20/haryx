import Foundation

/// Auto-switch decisions in plain words, the same as the CLI (`events.rs` `no_switch_words`) and the
/// Windows app (`autoswitch.rs`): "Stayed: week 38%, switches at 50%".
public enum AutoWords {
    /// `5h` is the 5-hour window, `7d` the week; a model window keeps its label.
    static func window(_ label: String) -> String {
        switch label {
        case "5h": "5-hour"
        case "7d": "week"
        default: label
        }
    }

    /// "7d 38% < 50%" (or "75% < 90%") as "week 38%, switches at 50%".
    public static func belowLine(_ detail: String) -> String? {
        guard let range = detail.range(of: " < ") else { return nil }
        let left = String(detail[..<range.lowerBound]), line = String(detail[range.upperBound...])
        if let space = left.lastIndex(of: " ") {
            return "\(window(String(left[..<space]))) \(left[left.index(after: space)...]), switches at \(line)"
        }
        return "usage \(left), switches at \(line)"
    }

    /// A no-switch in words; nil for a reason with no wording of its own.
    public static func noSwitch(reason: String, detail: String) -> String? {
        switch reason {
        case "below-threshold": belowLine(detail).map { "Stayed: \($0)" }
        case "cooldown": "Stayed: just switched, waiting out the cooldown"
        case "already-active": "Stayed: already on that account"
        case "active-api-key": "Stayed: the account in use is an API key, with no quota to watch"
        case "active-idle": "Stayed: \(detail)"
        default: nil
        }
    }

    /// A no-switch with nothing to act on.
    public static func isRoutine(reason: String) -> Bool {
        ["below-threshold", "cooldown", "already-active", "active-api-key", "active-idle"].contains(reason)
    }
}

/// One line of the auto-switch log: an event, or a run of routine checks folded into one.
public struct AutoLogLine: Identifiable, Sendable, Hashable {
    public let id: UUID
    public let event: AutoEvent
    /// How many routine checks the line stands for (1 for a single event).
    public let count: Int
    /// When the run of checks began.
    public let since: Date

    public init(id: UUID, event: AutoEvent, count: Int, since: Date) {
        self.id = id; self.event = event; self.count = count; self.since = since
    }

    /// One event on its own line.
    public init(_ event: AutoEvent) { self.init(id: event.id, event: event, count: 1, since: event.date) }

    /// "Checked 47 times since 21:00, no switch needed (week 38%, switches at 50%)".
    public func summary(clock: (Date) -> String) -> String {
        guard count > 1 else { return event.summary }
        let reading = event.reading.map { " (\($0))" } ?? ""
        return "Checked \(count) times since \(clock(since)), no switch needed\(reading)"
    }

    /// The log with each run of consecutive routine checks folded into one line, newest reading kept.
    /// `events` are in display order (newest first or oldest first, either works).
    public static func fold(_ events: [AutoEvent]) -> [AutoLogLine] {
        var lines: [AutoLogLine] = []
        var run: [AutoEvent] = []
        func flush() {
            guard !run.isEmpty else { return }
            // The line shows the latest decision (with its reading) and the run's first time.
            let decisions = run.filter { $0.kind != "poll" }
            let latest = (decisions.isEmpty ? run : decisions).max { $0.date < $1.date }!
            let first = run.min { $0.date < $1.date }!
            lines.append(AutoLogLine(id: latest.id, event: latest, count: decisions.isEmpty ? run.count : decisions.count, since: first.date))
            run = []
        }
        for e in events {
            if e.isRoutine { run.append(e) } else { flush(); lines.append(AutoLogLine(id: e.id, event: e, count: 1, since: e.date)) }
        }
        flush()
        return lines
    }
}
