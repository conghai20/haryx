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
        /// When it runs by itself on this Mac (during the background sync); nil when it doesn't.
        /// These three are absent from an older CLI.
        public let schedule: Schedule?
        /// UTC ISO; may be in the past while it waits for the next background sync.
        public let nextRun: String?
        public let lastRun: LastRun?
        public var id: String { name }
    }

    public struct Schedule: Decodable, Sendable, Equatable {
        public let provider: String
        /// `daily`, `weekly` or `hours`.
        public let `repeat`: String
        /// Local `HH:MM` for daily and weekly.
        public let time: String?
        /// `mon` … `sun` for weekly.
        public let weekday: String?
        /// 1 to 24 for hours.
        public let hours: Int?
        public let since: String?
    }

    public struct LastRun: Decodable, Sendable, Equatable {
        public let at: String
        public let provider: String
        public let scheduled: Bool
        /// The vault-relative note it saved; nil when it failed.
        public let note: String?
        public let error: String?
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
/// `workflow run --json`: the note the agent's answer was saved as.
public struct BrainWorkflowRan: Decodable, Sendable { public let name: String; public let note: String }
/// `workflow schedule --json`.
public struct BrainWorkflowScheduled: Decodable, Sendable { public let name: String; public let workflow: BrainWorkflows.Workflow? }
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
        case "invalid": "Can't apply"
        default: "Not applied"
        }
    }

    /// The vault-relative note Open in Obsidian goes to.
    public static func notePath(_ name: String) -> String { "_workflows/\(name)/SKILL.md" }

    public static func agentsLine(_ w: BrainWorkflows.Workflow) -> String {
        let n = w.agentsLinked.count
        let skipped = w.agentsSkipped.count
        return "\(n) agent\(n == 1 ? "" : "s")" + (skipped > 0 ? " · \(skipped) skipped" : "")
    }

    /// The agents line's tooltip: which agents took it, and why any did not.
    public static func agentsHelp(_ w: BrainWorkflows.Workflow) -> String {
        var lines = [w.agentsLinked.isEmpty ? "No agent follows it on this Mac yet." : "Linked: " + w.agentsLinked.joined(separator: ", ")]
        lines += w.agentsSkipped.map { "Skipped: \($0.agent) (\($0.reason))" }
        return lines.joined(separator: "\n")
    }

    /// Under the section's heading: what a workflow is, and that each Mac approves its own.
    public static let intro = "Steps your AI agents follow in this vault. Each reaches this Mac's agents only after you apply it here."

    /// The empty list's row, offering the first preset not yet added.
    public static func emptyCaption(_ preset: BrainWorkflows.Preset) -> String {
        "Start with \(preset.title): \(preset.description)"
    }

    /// Above a draft: what Apply will do.
    public static let draftTitle = "Your AI agents on this Mac will follow these steps once you apply"

    /// While a provider drafts: who, and for how long so far.
    public static func draftingLine(_ provider: String, seconds: Int) -> String {
        "\(provider) is drafting… \(seconds / 60):\(String(format: "%02d", seconds % 60)) — this can take a few minutes"
    }

    /// The sheet's title.
    public static func sheetTitle(changed: Bool) -> String {
        changed ? "Changes since it was applied on this Mac" : "Your AI agents on this Mac will follow these steps"
    }
}
