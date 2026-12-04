import Foundation

/// A command-line tool the app installs in its own install window (instead of a terminal):
/// what runs, and what the window says when it ends.
public enum ToolInstall: String, CaseIterable, Sendable {
    case claude, gemini, antigravity

    public var tool: String {
        switch self {
        case .claude: "Claude Code"
        case .gemini: "Gemini CLI"
        case .antigravity: "Antigravity CLI"
        }
    }

    public var title: String { "Install \(tool)" }

    /// The run: `haryx ai --provider <p> install` for the providers (the CLI picks npm, Homebrew or
    /// Google's script), and Anthropic's installer line (from `haryx ai doctor`) through `sh`.
    public func invocation(haryx: URL, claudeInstallCommand: String?) -> (executable: URL, arguments: [String])? {
        switch self {
        case .claude:
            guard let line = claudeInstallCommand, !line.isEmpty else { return nil }
            return (URL(fileURLWithPath: "/bin/sh"), ["-c", line])
        case .gemini, .antigravity:
            return (haryx, ["ai", "--provider", rawValue, "install"])
        }
    }

    public var succeeded: String { "\(tool) is installed." }

    public func failed(exitCode: Int32) -> String {
        "The installer stopped (exit code \(exitCode)). Its output above says why."
    }

    public var cancelled: String { "Install cancelled. Anything the installer already did is kept." }
}
