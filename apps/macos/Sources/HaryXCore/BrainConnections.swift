import Foundation

/// The words of the Second brain page's Connections group. Same strings as Windows
/// (`apps/windows/src/lib/brainConnections.ts`).
public enum BrainConnection {
    public enum Service: String, CaseIterable, Sendable, Identifiable {
        case notion

        public var id: String { rawValue }

        public var label: String { "Notion" }
        /// What the connection keeps in step with.
        public var area: String { "your vault" }
        /// What connecting does to notes already on both sides.
        public var mergeHint: String {
            "Your vault and the Notion page come together on the first sync: every note appears in both. A note with the same name on both sides keeps both copies. HaryX's own folders (attachments, drawings) and drawings stay in the vault only."
        }
        /// Where the user creates the token.
        public var tokenURL: URL { URL(string: "https://www.notion.so/profile/integrations")! }
        public var tokenName: String { "Integration token" }
        public var tokenHint: String {
            "Create an internal integration with Read, Update and Insert content, then share the root page with it (••• → Connections)."
        }
        /// What Disconnect does, for its confirmation.
        public var disconnectMessage: String {
            "Notion stops syncing on all your machines and its token is removed. Your notes stay in the vault and the pages stay in Notion."
        }
    }

    public static func connection(_ s: BrainStatus, _ service: Service) -> BrainStatus.Connection? {
        switch service {
        case .notion: s.connections?.notion
        }
    }

    /// "Synced 2 min ago · 412 notes", "Importing · 120 notes so far", "Runs on mac-mini",
    /// "Not connected".
    public static func line(_ c: BrainStatus.Connection, service: Service, now: Date = Date()) -> String {
        guard c.connected else { return "Not connected" }
        let count = "\(c.pages) note\(c.pages == 1 ? "" : "s")"
        switch c.state {
        case "waiting": return "Runs on \(c.machine ?? "another machine") · \(count)"
        case "importing": return "Importing · \(count) so far"
        case "error": return c.error ?? "Sync failed"
        default:
            guard let at = c.lastSyncAt else { return "Not synced yet · \(count)" }
            return "Synced \(Brain.lastSync(at, now: now)) · \(count)"
        }
    }

    /// The runner has not synced for a day: the other machines offer to take over.
    public static let staleRunner: TimeInterval = 24 * 3600

    public static func runnerStale(_ c: BrainStatus.Connection, now: Date = Date()) -> Bool {
        guard c.connected, !c.runsHere else { return false }
        guard let at = c.lastSyncAt else { return true }
        return now.timeIntervalSince(at) > staleRunner
    }

    /// "2 notes are only copied from Notion" for the pull-only list's header.
    public static func pullOnlyLine(_ c: BrainStatus.Connection) -> String? {
        guard !c.pullOnly.isEmpty else { return nil }
        let n = c.pullOnly.count
        return "\(n) note\(n == 1 ? " is" : "s are") only copied from Notion (it holds content Markdown cannot)."
    }
}
