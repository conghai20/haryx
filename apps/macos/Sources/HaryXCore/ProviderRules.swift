import Foundation

/// Rules every AI page shares across providers. The Windows app follows the same ones (feed.ts), so
/// both apps show the same sections, menus and summaries.
public enum ProviderRules {
    /// The providers the AI pages and the menu bar panel show, in provider order: Claude unless it is
    /// hidden (its own empty state takes a first run), any other with accounts or a failed read, so an
    /// error is never invisible. Claude when nothing else is left, so the panel always has a row.
    public static func shown(hidden: Set<String>, accounts: [String: Int], failed: Set<String>) -> [String] {
        let candidates = Set(accounts.keys).union(failed).union(["claude"])
        let ids = candidates
            .filter { !hidden.contains($0) && ($0 == "claude" || (accounts[$0] ?? 0) > 0 || failed.contains($0)) }
            .sorted { (Feed.rank($0), $0) < (Feed.rank($1), $1) }
        return ids.isEmpty ? ["claude"] : ids
    }

    /// The providers the Add Account menu lists, a section each: every known one not hidden.
    public static func addMenu(hidden: Set<String>) -> [String] {
        Feed.order.filter { !hidden.contains($0) }
    }

    /// At or past this % used, an account is at its limit.
    public static let atLimit: Double = 100
    /// From this % used (and under ``atLimit``), an account is near its limit.
    public static let nearLimit: Double = 90

    /// A folded provider's summary from each account's tightest window (% used, nil for none): "2 at
    /// limit · 1 near limit"; nil when both are zero.
    public static func limitSummary(_ used: [Double?]) -> String? {
        let at = used.filter { ($0 ?? 0) >= atLimit }.count
        let near = used.filter { ($0 ?? 0) >= nearLimit && ($0 ?? 0) < atLimit }.count
        let parts = [at > 0 ? "\(at) at limit" : nil, near > 0 ? "\(near) near limit" : nil].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// What VoiceOver reads for an account card: "work, Claude, 42% of 5-hour used, in use".
    public static func cardLabel(name: String, provider: String, pct: Double?, span: String?, inUse: Bool) -> String {
        let reading = pct.map { "\(Int($0))% of \(span ?? "its limit") used" } ?? "no reading"
        return [name, provider, reading, inUse ? "in use" : nil].compactMap { $0 }.joined(separator: ", ")
    }
}

extension Codex.AutoSwitch {
    /// The percents auto-switch may move on at; the CLI refuses any other.
    public static let thresholdRange: ClosedRange<Double> = 50...100
    public static let thresholdStep: Double = 5

    /// `pct` rounded to a step and kept inside ``thresholdRange``.
    public static func clampedThreshold(_ pct: Double) -> Double {
        let stepped = (pct / thresholdStep).rounded() * thresholdStep
        return min(max(stepped, thresholdRange.lowerBound), thresholdRange.upperBound)
    }
}
