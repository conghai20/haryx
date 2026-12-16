import Foundation

/// `haryx brain workflow list --json` (contract `packages/contracts/haryx/brain-workflows.json`).
public struct BrainWorkflows: Decodable, Sendable, Equatable {
    public struct Skipped: Decodable, Sendable, Equatable {
        public let agent: String
        public let reason: String
    }

    public struct Workflow: Decodable, Sendable, Equatable, Identifiable {
        public let name: String
        public let description: String?
        /// `not-applied`, `applied`, `changed` or `invalid`.
        public let state: String
        /// Of the vault's text; the guard Apply passes back. nil when invalid.
        public let sha256: String?
        public let agentsLinked: [String]
        public let agentsSkipped: [Skipped]
        public let problem: String?
        public var id: String { name }
    }

    public struct Preset: Decodable, Sendable, Equatable, Identifiable {
        public let name: String
        public let title: String
        public let description: String
        public let added: Bool
        public var id: String { name }
    }

    public struct Provider: Decodable, Sendable, Equatable, Identifiable {
        public let id: String
        public let title: String
        public let ready: Bool
        public let reason: String?
    }

    public let dir: String
    public let workflows: [Workflow]
    public let presets: [Preset]
    public let providers: [Provider]
}

/// `workflow apply --json`.
public struct BrainWorkflowApplied: Decodable, Sendable { public let workflow: BrainWorkflows.Workflow }
/// `workflow generate --json`: the draft, written to the vault and not applied.
public struct BrainWorkflowGenerated: Decodable, Sendable { public let name: String; public let path: String; public let workflow: BrainWorkflows.Workflow }
/// `workflow diff --json`: the whole text for a not-applied workflow, `git diff` for a changed one.
public struct BrainWorkflowDiff: Decodable, Sendable { public let diff: String }

public enum BrainWorkflow {
    public static let descriptionLimit = 4000

    /// Lowercase letters, digits and dashes, 1 to 64, not starting with a dash.
    public static func validName(_ name: String) -> Bool {
        guard (1...64).contains(name.count), name.first != "-" else { return false }
        return name.allSatisfy { ($0.isASCII && $0.isLowercase) || $0.isASCII && $0.isNumber || $0 == "-" }
    }

    public static func validDescription(_ text: String) -> Bool {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        return !t.isEmpty && t.count <= descriptionLimit
    }

    public static func privacyNotice(_ provider: String) -> String {
        "\(provider) reads your vault to learn how it is organised. Your notes are sent to \(provider)."
    }

    public static func stateWord(_ state: String) -> String {
        switch state {
        case "applied": "Applied"
        case "changed": "Changed"
        case "invalid": "Invalid"
        default: "Not applied"
        }
    }

    /// The vault-relative note Open in Obsidian goes to.
    public static func notePath(_ name: String) -> String { "_workflows/\(name)/SKILL.md" }

    public static func agentsLine(_ w: BrainWorkflows.Workflow) -> String {
        let n = w.agentsLinked.count
        return "\(n) agent\(n == 1 ? "" : "s")"
    }

    /// The sheet's title.
    public static func sheetTitle(changed: Bool) -> String {
        changed ? "Changes since it was applied on this Mac" : "Your AI agents on this Mac will follow these steps"
    }
}
