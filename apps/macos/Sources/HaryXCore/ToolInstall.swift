import Foundation

/// A command-line tool the app installs in its own install window (instead of a terminal):
/// what runs, and what the window says when it ends.
public enum ToolInstall: Equatable, Sendable {
    case claude, gemini, antigravity
    case skill(SkillAction)

    public var tool: String {
        switch self {
        case .skill(let action): action.title
        case .claude: "Claude Code"
        case .gemini: "Gemini CLI"
        case .antigravity: "Antigravity CLI"
        }
    }

    public var title: String {
        if case .skill = self { return tool }
        return "Install \(tool)"
    }

    /// The run: `haryx ai --provider <p> install` for the providers (the CLI picks npm, Homebrew or
    /// Google's script), and Anthropic's installer line (from `haryx ai doctor`) through `sh`.
    public func invocation(haryx: URL, claudeInstallCommand: String?) -> (executable: URL, arguments: [String])? {
        switch self {
        case .claude:
            guard let line = claudeInstallCommand, !line.isEmpty else { return nil }
            return (URL(fileURLWithPath: "/bin/sh"), ["-c", line])
        case .skill(let action): return (haryx, action.arguments)
        case .gemini, .antigravity:
            return (haryx, ["ai", "--provider", self == .gemini ? "gemini" : "antigravity", "install"])
        }
    }

    public var succeeded: String {
        if case .skill = self { return "Skill operation completed." }
        return "\(tool) is installed."
    }

    public func failed(exitCode: Int32) -> String {
        "The installer stopped (exit code \(exitCode)). Its output below says why."
    }

    public var cancelled: String { "Install cancelled. Anything the installer already did is kept." }
}

public enum SkillAction: Equatable, Sendable {
    case install(String, [String], [String])
    case update(String)
    case remove(String)
    case adopt(String, String, preview: Bool)

    var title: String {
        switch self {
        case .install: "Install skills"
        case .update(let name): "Update " + name
        case .remove(let name): "Remove " + name
        case .adopt(let name, _, _): "Adopt " + name
        }
    }

    public var arguments: [String] {
        let prefix = ["ai", "profile", "agents"]
        switch self {
        case .install(let source, let names, let agents):
            return prefix + ["install", source] + names.flatMap { ["--skill", $0] } + agents.flatMap { ["--to", $0] }
        case .update(let name): return prefix + ["update", name]
        case .remove(let name): return prefix + ["remove", name, "--yes"]
        case .adopt(let name, let source, let preview):
            return prefix + ["adopt", name, source] + (preview ? ["--dry-run", "--json"] : ["--yes"])
        }
    }
}
