import Foundation

/// `haryx ai profile agents --json [--against NAME]` (contract `packages/contracts/haryx/agent-inventory.json`):
/// every skill, MCP server and plugin on this machine, and which coding agents use it.
public struct AgentInventory: Decodable, Sendable {
    public let schemaVersion: Int
    public let agents: [Agent]
    public let notInstalled: [String]
    public let items: [Item]
    public let against: Against?

    public struct Agent: Decodable, Sendable, Identifiable, Hashable {
        public let id: String
        public let name: String
        public let home: String
        /// Why this agent's files could not all be read; it keeps its column either way.
        public let error: String?
    }

    public struct Item: Decodable, Sendable, Identifiable, Hashable {
        /// `skill`, `mcp` or `plugin`.
        public let kind: String
        public let name: String
        public let origin: String?
        public let agents: [Entry]
        public let shadowed: [Shadowed]
        public var id: String { "\(kind)/\(name)" }

        public init(kind: String, name: String, origin: String? = nil, agents: [Entry] = [], shadowed: [Shadowed] = []) {
            self.kind = kind
            self.name = name
            self.origin = origin
            self.agents = agents
            self.shadowed = shadowed
        }
    }

    public struct Entry: Decodable, Sendable, Hashable {
        public let agent: String
        public let source: String
        /// `own`, `shared`, `builtin` or `plugin:<id>`.
        public let via: String
        public let hash: String?
        /// `ok`, `broken`, `secret`, `needs-secret` or `unknown`.
        public let status: String
        public let enabled: Bool?
        public let mcp: MCP?

        public init(agent: String, source: String = "", via: String = "own", hash: String? = nil, status: String = "ok",
                    enabled: Bool? = nil, mcp: MCP? = nil) {
            self.agent = agent
            self.source = source
            self.via = via
            self.hash = hash
            self.status = status
            self.enabled = enabled
            self.mcp = mcp
        }
    }

    /// An MCP server's shape. `envKeys` holds env var and header names; the CLI never sends values.
    public struct MCP: Decodable, Sendable, Hashable {
        public let transport: String
        public let command: String?
        public let host: String?
        public let envKeys: [String]
    }

    public struct Shadowed: Decodable, Sendable, Hashable {
        public let agent: String
        public let source: String
    }

    /// The live Claude Code setup against a saved profile.
    public struct Against: Decodable, Sendable {
        public let profile: String
        public let covers: [String]
        public let items: [AgainstItem]
    }

    public struct AgainstItem: Decodable, Sendable, Hashable {
        public let kind: String
        public let name: String
        /// `same`, `differs`, `only-here` or `only-there`.
        public let state: String
    }
}

extension AgentInventory {
    /// What one cell of the table shows: one agent and one item.
    public enum Cell: Equatable, Sendable {
        case uses, missing, differs, off
        case problem(String)

        public var words: String {
            switch self {
            case .uses: "uses it"
            case .missing: "does not have it"
            case .differs: "different copy"
            case .off: "off"
            case .problem(let status): "problem: \(AgentInventory.statusText(status))"
            }
        }
    }

    public static let kinds: [(id: String, title: String)] = [("skill", "Skills"), ("mcp", "MCP servers"), ("plugin", "Plugins")]

    /// Names for agents the CLI lists only by id (`notInstalled`).
    public static let knownNames = [
        "claude-code": "Claude Code", "codex": "Codex", "gemini-cli": "Gemini CLI", "antigravity": "Antigravity",
        "opencode": "OpenCode", "copilot": "GitHub Copilot", "cursor": "Cursor", "windsurf": "Windsurf",
    ]

    public func agentName(_ id: String) -> String {
        agents.first { $0.id == id }?.name ?? Self.knownNames[id] ?? id
    }

    /// A copy differs when its hash is known and is not the row's first known hash. An unknown hash
    /// never differs. Same rule as the CLI (`Item::differs`) and the Windows app.
    public static func differs(_ item: Item, _ entry: Entry) -> Bool {
        guard let hash = entry.hash, let reference = item.agents.lazy.compactMap(\.hash).first else { return false }
        return hash != reference
    }

    /// A problem wins over off, off over a different copy.
    public static func cell(_ item: Item, agent: String) -> Cell {
        guard let entry = item.agents.first(where: { $0.agent == agent }) else { return .missing }
        if entry.status != "ok" { return .problem(entry.status) }
        if entry.enabled == false { return .off }
        if differs(item, entry) { return .differs }
        return .uses
    }

    /// A gap: some listed agent has no entry for the item, or holds a different copy. Plugins are
    /// never gaps (they cannot move between agents). Same rule as the CLI and the Windows app.
    public static func isGap(_ item: Item, agents: [Agent]) -> Bool {
        if item.kind == "plugin" { return false }
        let has = Set(item.agents.map(\.agent))
        if agents.contains(where: { !has.contains($0.id) }) { return true }
        return item.agents.contains { differs(item, $0) }
    }

    /// The compare state of one row, when comparing with a profile.
    public func compareState(kind: String, name: String) -> String? {
        against?.items.first { $0.kind == kind && $0.name == name }?.state
    }

    /// The rows of one kind: this machine's items, then those only in the compared profile, filtered.
    public func rows(kind: String, onlyGaps: Bool = false, query: String = "") -> [Item] {
        let here = items.filter { $0.kind == kind }
        let names = Set(here.map(\.name))
        let there = (against?.items ?? [])
            .filter { $0.kind == kind && $0.state == "only-there" && !names.contains($0.name) }
            .map { Item(kind: kind, name: $0.name) }
        let q = query.trimmingCharacters(in: .whitespaces)
        return (here + there).filter { item in
            (!onlyGaps || Self.isGap(item, agents: agents)) && (q.isEmpty || item.name.localizedCaseInsensitiveContains(q))
        }
    }

    public static func statusText(_ status: String) -> String {
        switch status {
        case "secret": "holds a secret"
        case "needs-secret": "needs a secret"
        case "unknown": "could not be read"
        default: status
        }
    }

    public static func viaText(_ via: String) -> String {
        switch via {
        case "builtin": "built-in"
        case _ where via.hasPrefix("plugin:"): "from plugin \(via.dropFirst("plugin:".count))"
        default: via
        }
    }

    public static func compareText(_ state: String) -> String {
        switch state {
        case "only-here": "only here"
        case "only-there": "only in profile"
        default: state
        }
    }
}
