import Foundation

/// The auto-switch rule every provider shows in the same words and controls (DESIGN.md "Auto-switch
/// rule"): "Switch away at" a percent, a stepper inside the provider's range, and a Tide Staff preview
/// with the line where it switches. Wake's weekly cap uses the same preview. The Windows app follows
/// the same values (threshold.ts).
public struct ThresholdRule: Equatable, Sendable {
    public let range: ClosedRange<Double>
    public let step: Double
    /// What the line is measured against, in "Switch away at"'s caption.
    public let windows: String

    public init(range: ClosedRange<Double>, step: Double, windows: String = "its 5-hour or weekly window") {
        self.range = range
        self.step = step
        self.windows = windows
    }

    /// Claude's `autoswitch.threshold`: the CLI takes 50 to 99.9.
    public static let claude = ThresholdRule(range: 50...99.9, step: 1)
    /// Codex's threshold: the CLI takes 50 to 100 in steps of 5.
    public static let codex = ThresholdRule(range: Codex.AutoSwitch.thresholdRange, step: Codex.AutoSwitch.thresholdStep)
    /// Wake's "skip at weekly use" cap, a whole percent.
    /// Grok's and Copilot's threshold: the CLI takes 50 to 100.
    public static let swap = ThresholdRule(range: 50...100, step: 5, windows: "its monthly allowance")
    public static let wakeCap = ThresholdRule(range: 50...100, step: 5)

    /// "50–99.9%": the range as the row's caption states it.
    public var rangeText: String { "\(Self.figure(range.lowerBound))–\(Self.figure(range.upperBound))%" }

    /// "90%", "99.9%".
    public static func figure(_ pct: Double) -> String {
        pct.rounded() == pct ? "\(Int(pct))" : String(format: "%.1f", pct)
    }

    /// `pct` kept inside the range.
    public func clamped(_ pct: Double) -> Double { min(max(pct, range.lowerBound), range.upperBound) }

    /// Where a line at `pct` sits along a 0–100% staff, 0 to 1.
    public static func fraction(_ pct: Double) -> Double { min(max(pct / 100, 0), 1) }

    /// The tier a reading draws in on the preview, by the Three-Step Fill Rule against the line: red at
    /// the limit, amber at or past the line (or past 85%), cyan below it.
    public enum Tier: Equatable, Sendable { case onPace, near, limit }

    public static func tier(pct: Double, line: Double) -> Tier {
        if pct >= 100 { return .limit }
        if pct >= line || pct >= 85 { return .near }
        return .onPace
    }

    /// What the preview says under the staff: "Now 42% on Work · switches at 90%", or the line alone
    /// with no reading. `verb` is "switches" or "skips".
    public static func caption(pct: Double?, account: String?, line: Double, verb: String) -> String {
        let at = "\(verb) at \(figure(line))%"
        guard let pct else { return "No reading yet · \(at)" }
        let now = "Now \(Int(pct.rounded()))%" + (account.map { " on \($0)" } ?? "")
        return "\(now) · \(at)"
    }
}
