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
        public var id: Int { number }

        private static func wholeSecond(_ d: Date) -> Date { Date(timeIntervalSince1970: d.timeIntervalSince1970.rounded(.down)) }

        public init(number: Int, name: String, isActive: Bool, fivePct: Double?, fiveResetsAt: Date?,
                    weekPct: Double?, weekResetsAt: Date?) {
            self.number = number; self.name = name; self.isActive = isActive
            // Whole seconds: the file stores ISO 8601 without fractions.
            self.fivePct = fivePct; self.fiveResetsAt = fiveResetsAt.map(Self.wholeSecond)
            self.weekPct = weekPct; self.weekResetsAt = weekResetsAt.map(Self.wholeSecond)
        }
    }

    public let rows: [Row]

    public init(rows: [Row]) { self.rows = rows }

    /// The active account first, then the rest by number; disabled accounts and API keys (no quota) left out.
    public init(accounts: [Account]) {
        let shown = accounts.filter { !$0.isDisabled && !$0.isAPIKey }
            .sorted { ($0.active ? 0 : 1, $0.number) < ($1.active ? 0 : 1, $1.number) }
        rows = shown.map { a in
            Row(number: a.number, name: a.displayName, isActive: a.active,
                fivePct: a.usage?.fiveHour?.pct, fiveResetsAt: a.usage?.fiveHour?.resetsAt,
                weekPct: a.usage?.sevenDay?.pct, weekResetsAt: a.usage?.sevenDay?.resetsAt)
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
