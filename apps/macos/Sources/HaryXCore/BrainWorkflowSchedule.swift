import Foundation

/// Scheduled and on-demand runs of an applied workflow (`haryx brain workflow run|schedule`): the
/// agent runs the approved copy read-only and its answer is saved as a note in `inbox/`.
public enum BrainWorkflowSchedule {
    /// How often, as the schedule control offers it.
    public enum Repeat: String, CaseIterable, Sendable, Identifiable {
        case off, daily, weekly, hours
        public var id: String { rawValue }

        public var title: String {
            switch self {
            case .off: "Off"
            case .daily: "Every day"
            case .weekly: "Every week"
            case .hours: "Every few hours"
            }
        }
    }

    /// The contract's weekday ids, Monday first, with their names.
    public static let weekdays: [(id: String, name: String)] = [
        ("mon", "Monday"), ("tue", "Tuesday"), ("wed", "Wednesday"), ("thu", "Thursday"),
        ("fri", "Friday"), ("sat", "Saturday"), ("sun", "Sunday"),
    ]
    public static let hoursRange = 1...24

    /// What the user picked in the schedule control.
    public struct Choice: Equatable, Sendable {
        public var repeatEvery: Repeat
        public var provider: String
        /// `HH:MM`.
        public var time: String
        public var weekday: String
        public var hours: Int

        public init(repeatEvery: Repeat, provider: String, time: String = "08:00", weekday: String = "mon", hours: Int = 6) {
            self.repeatEvery = repeatEvery
            self.provider = provider
            self.time = time
            self.weekday = weekday
            self.hours = hours
        }

        /// The control's starting point: the workflow's schedule, else every week with `provider`.
        public init(_ s: BrainWorkflows.Schedule?, provider: String) {
            guard let s else { self.init(repeatEvery: .weekly, provider: provider); return }
            self.init(repeatEvery: Repeat(rawValue: s.repeat) ?? .weekly, provider: s.provider,
                      time: s.time ?? "08:00", weekday: s.weekday ?? "mon", hours: s.hours ?? 6)
        }
    }

    /// `brain workflow schedule <name> …` without `--json`.
    public static func args(_ name: String, _ c: Choice) -> [String] {
        let base = ["schedule", name]
        switch c.repeatEvery {
        case .off: return base + ["--off"]
        case .daily: return base + ["--provider", c.provider, "--repeat", "daily", "--at", c.time]
        case .weekly: return base + ["--provider", c.provider, "--repeat", "weekly", "--day", c.weekday, "--at", c.time]
        case .hours: return base + ["--provider", c.provider, "--repeat", "hours", "--hours", String(c.hours)]
        }
    }

    /// `HH:MM` to and from a date today, for the time picker.
    public static func date(fromTime time: String, calendar: Calendar = .current, now: Date = Date()) -> Date {
        let parts = time.split(separator: ":").compactMap { Int($0) }
        guard parts.count == 2 else { return now }
        return calendar.date(bySettingHour: parts[0], minute: parts[1], second: 0, of: now) ?? now
    }

    public static func time(from date: Date, calendar: Calendar = .current) -> String {
        let c = calendar.dateComponents([.hour, .minute], from: date)
        return String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }

    /// "Runs every Monday at 08:00 with Claude Code · next Mon 28 Dec 08:00".
    public static func scheduleLine(_ w: BrainWorkflows.Workflow, providerTitle: String, timeZone: TimeZone = .current) -> String? {
        guard let s = w.schedule else { return nil }
        let line = "Runs \(every(s)) with \(providerTitle)"
        guard let raw = w.nextRun, let next = CSwapJSON.parseDate(raw) else { return line }
        return "\(line) · next \(localTime(next, timeZone: timeZone))"
    }

    /// "Last run Mon 21 Dec 08:00: saved inbox/…" or "Last run …: failed: …".
    public static func lastRunLine(_ w: BrainWorkflows.Workflow, timeZone: TimeZone = .current) -> String? {
        guard let r = w.lastRun else { return nil }
        let when = CSwapJSON.parseDate(r.at).map { localTime($0, timeZone: timeZone) } ?? r.at
        if let note = r.note { return "Last run \(when): saved \(note)" }
        return "Last run \(when): failed: \(r.error ?? "no answer")"
    }

    static func every(_ s: BrainWorkflows.Schedule) -> String {
        switch s.repeat {
        case "daily": return "every day at \(s.time ?? "?")"
        case "weekly":
            let day = weekdays.first { $0.id == s.weekday }?.name ?? s.weekday ?? "?"
            return "every \(day) at \(s.time ?? "?")"
        default:
            let n = s.hours ?? 1
            return n == 1 ? "every hour" : "every \(n) hours"
        }
    }

    /// "Mon 28 Dec 08:00", on this Mac's clock.
    public static func localTime(_ date: Date, timeZone: TimeZone = .current) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_GB")
        f.timeZone = timeZone
        f.dateFormat = "EEE d MMM HH:mm"
        return f.string(from: date)
    }

    /// While the agent runs: who, and for how long so far.
    public static func runningLine(_ provider: String, seconds: Int) -> String {
        "\(provider) is running it… \(seconds / 60):\(String(format: "%02d", seconds % 60)) — this can take a few minutes"
    }

    public static func savedLine(_ note: String) -> String { "Saved \(note)" }

    /// Near the run and schedule controls.
    public static let explanation = "Runs are read-only: the agent reads your vault and its answer is saved as a note in inbox/. Your notes are sent to the provider."

    /// When a workflow has a schedule but `brain schedule` is off.
    public static let needsBackgroundSync = "Scheduled runs need Background sync on: turn it on under Sync."

    /// Run now without a schedule and no provider ready.
    public static let noProvider = "Running a workflow needs Claude Code or Codex on this Mac."
}
