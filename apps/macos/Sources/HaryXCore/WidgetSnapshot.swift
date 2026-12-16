import Foundation

/// What the desktop widget shows: each account's 5-hour and weekly usage. The app writes it after each
/// accounts fetch; the widget extension, sandboxed, may read only this one file.
public struct WidgetSnapshot: Codable, Sendable, Equatable {
    public struct Row: Codable, Sendable, Equatable, Identifiable {
        public let number: Int
        public let name: String
        public let isActive: Bool
        public let fivePct: Double?
        public let fiveResetsAt: Date?
        public let weekPct: Double?
        public let weekResetsAt: Date?
        /// A monthly allowance (Grok, Copilot): shown in place of the 5-hour and weekly bars.
        public let monthPct: Double?
        public let monthResetsAt: Date?
        /// nil for a Claude account; `"codex"` for the Codex fallback row; `"grok"`, `"copilot"`, `"kiro"`.
        public let provider: String?
        public var id: String { "\(provider ?? "claude")-\(number)" }

        private static func wholeSecond(_ d: Date) -> Date { Date(timeIntervalSince1970: d.timeIntervalSince1970.rounded(.down)) }

        public init(number: Int, name: String, isActive: Bool, fivePct: Double?, fiveResetsAt: Date?,
                    weekPct: Double?, weekResetsAt: Date?, monthPct: Double? = nil, monthResetsAt: Date? = nil,
                    provider: String? = nil) {
            self.number = number; self.name = name; self.isActive = isActive; self.provider = provider
            // Whole seconds: the file stores ISO 8601 without fractions.
            self.fivePct = fivePct; self.fiveResetsAt = fiveResetsAt.map(Self.wholeSecond)
            self.weekPct = weekPct; self.weekResetsAt = weekResetsAt.map(Self.wholeSecond)
            self.monthPct = monthPct; self.monthResetsAt = monthResetsAt.map(Self.wholeSecond)
        }

        /// Whether the row reads a monthly allowance rather than 5-hour and weekly windows.
        public var isMonthly: Bool { provider.map(SwapProviders.contains) ?? false }
    }

    public let rows: [Row]

    public init(rows: [Row]) { self.rows = rows }

    /// The active account first, then the rest by number; disabled accounts and API keys (no quota) left out.
    /// When no Claude account is active, the active Codex ChatGPT account (if any) leads instead. The
    /// account in use of Grok and of Copilot (`others`, feed rows) follow, each with its monthly reading.
    public init(accounts: [Account], codex: [Codex.Account] = [], others: [Feed.Account] = []) {
        let shown = accounts.filter { !$0.isDisabled && !$0.isAPIKey }
            .sorted { ($0.active ? 0 : 1, $0.number) < ($1.active ? 0 : 1, $1.number) }
        let claude = shown.map { a in
            Row(number: a.number, name: a.displayName, isActive: a.active,
                fivePct: a.usage?.fiveHour?.pct, fiveResetsAt: a.usage?.fiveHour?.resetsAt,
                weekPct: a.usage?.sevenDay?.pct, weekResetsAt: a.usage?.sevenDay?.resetsAt)
        }
        let extra = Self.otherRows(others)
        guard !accounts.contains(where: \.active), let c = codex.first(where: { $0.active && !$0.isAPIKey }) else {
            rows = claude + extra
            return
        }
        let lead = Row(number: c.num, name: "Codex · \(c.displayName)", isActive: true,
                       fivePct: c.usage?.fiveHour?.utilization, fiveResetsAt: c.usage?.fiveHour?.resetsAt,
                       weekPct: c.usage?.sevenDay?.utilization, weekResetsAt: c.usage?.sevenDay?.resetsAt,
                       provider: "codex")
        rows = [lead] + claude + extra
    }

    /// The providers with a widget row besides Claude and Codex, in this order.
    public static let otherProviders = ["grok", "copilot", "kiro"]

    /// One row per provider in `otherProviders`: its active, signed-in account with its month window.
    static func otherRows(_ accounts: [Feed.Account]) -> [Row] {
        otherProviders.compactMap { id in
            guard let a = accounts.first(where: { $0.provider == id && $0.active && $0.signedIn && !$0.disabled }) else {
                return nil
            }
            let month = a.windows.first { $0.kind == "month" } ?? a.tightest
            return Row(number: a.num, name: "\(SwapProviders.name(id) ?? id) · \(a.label)", isActive: true,
                       fivePct: nil, fiveResetsAt: nil, weekPct: nil, weekResetsAt: nil,
                       monthPct: month?.pct, monthResetsAt: month?.resetsAt, provider: id)
        }
    }

    /// `~/Library/Application Support/HaryX/widget.json`: fixed, so the widget's read-only sandbox
    /// exception names this file (a `HARYX_HOME` store elsewhere still publishes here).
    public static let homeRelativePath = "/Library/Application Support/HaryX/widget.json"

    public static func path(home: String) -> String { home + homeRelativePath }

    public func encoded() throws -> Data {
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        encoder.outputFormatting = .sortedKeys
        return try encoder.encode(self)
    }

    public static func decode(_ data: Data) -> WidgetSnapshot? {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return try? decoder.decode(WidgetSnapshot.self, from: data)
    }
}
