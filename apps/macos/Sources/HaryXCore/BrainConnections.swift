import Foundation

/// The words of the Second brain page's Connections group. Same strings as Windows
/// (`apps/windows/src/lib/brainConnections.ts`).
public enum BrainConnection {
    public enum Service: String, CaseIterable, Sendable, Identifiable {
        case notion, excalidraw

        public var id: String { rawValue }

        public var label: String { self == .notion ? "Notion" : "Excalidraw+" }
        /// What the connection keeps in step with: "your vault", "excalidraw/".
        public var area: String { self == .notion ? "your vault" : "excalidraw/" }
        /// What connecting does to notes already on both sides.
        public var mergeHint: String {
            self == .notion
                ? "Your vault and the Notion page come together on the first sync: every note appears in both. A note with the same name on both sides keeps both copies. HaryX's own folders (attachments, drawings, excalidraw) and drawings stay in the vault only."
                : "The workspace and the vault's excalidraw/ folder come together on the first sync. A drawing with the same name on both sides keeps both copies."
        }
        /// Where the user creates the token or key.
        public var tokenURL: URL {
            URL(string: self == .notion ? "https://www.notion.so/profile/integrations" : "https://app.excalidraw.com")!
        }
        public var tokenName: String { self == .notion ? "Integration token" : "API key" }
        public var tokenHint: String {
            self == .notion
                ? "Create an internal integration with Read, Update and Insert content, then share the root page with it (••• → Connections)."
                : "Workspace settings › API keys in Excalidraw+ (a paid plan). A personal key also reaches your private collection."
        }
    }

    public static func connection(_ s: BrainStatus, _ service: Service) -> BrainStatus.Connection? {
        switch service {
        case .notion: s.connections?.notion
        case .excalidraw: s.connections?.excalidraw
        }
    }

    /// "Synced 2 min ago · 412 notes", "Importing · 120 notes so far", "Runs on mac-mini",
    /// "Not connected".
    public static func line(_ c: BrainStatus.Connection, service: Service, now: Date = Date()) -> String {
        guard c.connected else { return "Not connected" }
        let unit = service == .notion ? "note" : "drawing"
        let count = "\(c.pages) \(unit)\(c.pages == 1 ? "" : "s")"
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

    /// `https://excalidraw.com/#json=<id>,<key>`.
    public static func isShareLink(_ link: String) -> Bool {
        link.trimmingCharacters(in: .whitespacesAndNewlines)
            .range(of: #"^https://excalidraw\.com/#json=[A-Za-z0-9_-]+,[A-Za-z0-9_-]+$"#, options: .regularExpression) != nil
    }
}

/// `haryx brain import --json`.
public struct BrainImportReply: Decodable, Sendable {
    public let path: String
}
