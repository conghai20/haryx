import Foundation

/// What the user asked to share: `haryx ai profile agents share --to AGENT [--from AGENT]
/// [--kind skill|mcp] [--name NAME]... [--replace]`. No names means everything `to` lacks.
public struct AgentShareRequest: Hashable, Sendable, Identifiable {
    public let to: String
    public let from: String?
    public let kind: String?
    public let names: [String]
    public let replace: Bool

    public init(to: String, from: String? = nil, kind: String? = nil, names: [String] = [], replace: Bool = false) {
        self.to = to
        self.from = from
        self.kind = kind
        self.names = names
        self.replace = replace
    }

    public var id: String { ([to, from ?? "", kind ?? "", replace ? "replace" : ""] + names).joined(separator: "|") }
}

/// `haryx ai profile agents share --json` (contract `packages/contracts/haryx/agent-share-plan.json`):
/// the preview of a share (`dryRun`), or what an apply did, with the backup to undo it.
public struct AgentSharePlan: Decodable, Sendable {
    public let schemaVersion: Int
    public let to: String
    public let dryRun: Bool
    public let backupId: String?
    /// Names written, in order (empty for a dry run; absent from an older CLI).
    public let done: [String]?
    public let actions: [Action]
    public let failed: Failure?

    public struct Action: Decodable, Sendable, Identifiable, Hashable {
        /// `skill` or `mcp`.
        public let kind: String
        public let name: String
        public let from: String
        /// `link`, `copy`, `add`, `replace` or `skip`.
        public let action: String
        public let target: String
        /// The write puts a secret value into `target`.
        public let secret: Bool
        public let notes: [String]
        /// `from-plugin`, `builtin`, `unsupported-transport`, `file-has-comments`, `exists` or `source-broken`.
        public let skipReason: String?
        /// For `file-has-comments`: the block to paste by hand, secrets as `${NAME}` placeholders.
        public let snippet: String?

        public var id: String { "\(kind)/\(name)" }
    }

    public struct Failure: Decodable, Sendable, Hashable {
        public let name: String
        public let message: String
    }
}

extension AgentSharePlan.Action {
    /// A skip cannot be ticked.
    public var isSelectable: Bool { action != "skip" }

    /// Link, copy and add start ticked; a replacement waits until the user ticks it.
    public var isTickedByDefault: Bool { ["link", "copy", "add"].contains(action) }

    /// Where the write lands: a skill's folder (the target's parent), or an MCP server's config file.
    public var place: String { kind == "skill" ? (target as NSString).deletingLastPathComponent : target }

    /// The action in words, as the preview sheet shows it.
    public var words: String {
        switch action {
        case "link": "Link into \(place)"
        case "copy": "Copy into \(place)"
        case "add": "Add to \(place)"
        case "replace": "Replace the copy in \(place)"
        default: Self.skipText(skipReason, target: target)
        }
    }

    public var secretText: String? { secret ? "Holds a secret: written to \(target)" : nil }

    /// The notes, without one that only repeats the secret line.
    public var shownNotes: [String] {
        notes.filter { note in secretText.map { note.caseInsensitiveCompare($0) != .orderedSame } ?? true }
    }

    public static func skipText(_ reason: String?, target: String) -> String {
        switch reason {
        case "from-plugin": "Skipped: it comes from a plugin"
        case "builtin": "Skipped: it is built in"
        case "unsupported-transport": "Skipped: the agent cannot use this server's transport"
        case "file-has-comments": "Skipped: \(target) has comments HaryX would lose. Paste this block by hand"
        case "exists": "Skipped: already there"
        case "source-broken": "Skipped: the source copy is broken"
        default: "Skipped"
        }
    }
}

extension AgentSharePlan {
    public var defaultTicks: Set<String> { Set(actions.filter(\.isTickedByDefault).map(\.id)) }

    /// The lines ticked when the sheet opens: links, copies and adds; a replacement only when the
    /// user asked for that very one by name ("Replace Codex's copy"). Same rule on Windows.
    public func defaultTicks(for request: AgentShareRequest) -> Set<String> {
        let named = actions.filter { $0.action == "replace" && request.names.contains($0.name) }
        return defaultTicks.union(named.map(\.id))
    }

    /// The apply for the ticked lines: their names, `--replace` when a replacement is ticked, and the
    /// kind when the ticked lines share one (so a skill and a server of the same name stay apart).
    /// ponytail: ticking one of a same-named skill and server, with both kinds in the plan, sends both
    /// names under no kind; the CLI has no per-(kind, name) flag to say otherwise.
    public func applyRequest(_ base: AgentShareRequest, ticked: Set<String>) -> AgentShareRequest {
        let chosen = actions.filter { $0.isSelectable && ticked.contains($0.id) }
        let kinds = Set(chosen.map(\.kind))
        var names: [String] = []
        for action in chosen where !names.contains(action.name) { names.append(action.name) }
        return AgentShareRequest(to: base.to, from: base.from, kind: base.kind ?? (kinds.count == 1 ? kinds.first : nil),
                                 names: names, replace: chosen.contains { $0.action == "replace" })
    }

    /// The notice after an apply.
    public var resultText: String {
        if let failed {
            let kept = backupId == nil ? "The items before it were kept." : "The items before it were kept; Undo restores them."
            return "Could not share \(failed.name): \(failed.message). \(kept)"
        }
        let count = done?.count ?? actions.filter(\.isSelectable).count
        return "Shared \(count) item\(count == 1 ? "" : "s")"
    }
}

extension ProfileArgs {
    private static func share(_ r: AgentShareRequest) -> [String] {
        ["ai", "profile", "agents", "share", "--to", r.to]
            + (r.from.map { ["--from", $0] } ?? []) + (r.kind.map { ["--kind", $0] } ?? [])
            + r.names.flatMap { ["--name", $0] } + (r.replace ? ["--replace"] : [])
    }

    /// The preview: writes nothing.
    public static func sharePreview(_ r: AgentShareRequest) -> [String] { share(r) + ["--dry-run", "--json"] }

    /// The app confirms in its own sheet, so the CLI gets `--yes`; `--json` brings back the backup id.
    public static func shareApply(_ r: AgentShareRequest) -> [String] { share(r) + ["--yes", "--json"] }

    /// Restores one backup (a share's), not only the last apply's.
    public static func rollback(_ backupId: String) -> [String] { ["ai", "profile", "rollback", backupId] }
}
