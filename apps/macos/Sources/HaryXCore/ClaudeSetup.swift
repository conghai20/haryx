import Foundation

/// `haryx ai doctor --json`: whether Claude Code is installed and signed in, and how to fix it.
public struct ClaudeSetup: Decodable, Sendable, Equatable {
    public struct Problem: Decodable, Sendable, Equatable {
        public enum Kind: Sendable, Equatable { case claudeMissing, notSignedIn, other }

        public let code: String
        public let message: String
        public let fix: String

        public var kind: Kind {
            switch code {
            case "claude_missing": .claudeMissing
            case "not_signed_in": .notSignedIn
            default: .other
            }
        }
    }

    public let ready: Bool
    public let claude: String?
    public let email: String?
    /// The `.claude.json` read for the sign-in; absent from older CLIs.
    public let configPath: String?
    public let installCommand: String
    /// Claude Desktop, where installed; never a problem on its own. Absent from older CLIs.
    public let desktop: String?
    /// Anthropic's Claude Desktop download page; nil from CLIs that do not check Desktop.
    public let desktopDownload: String?
    public let problems: [Problem]
    /// Other providers' warnings (Copilot: a token in the environment wins over the saved sign-in);
    /// absent from older CLIs.
    public let warnings: [Warning]?

    /// One provider's warning: `provider` is the feed id.
    public struct Warning: Decodable, Sendable, Equatable, Hashable {
        public let provider: String
        public let message: String

        public init(provider: String, message: String) { self.provider = provider; self.message = message }
    }

    /// `provider`'s warnings, for its section.
    public func warnings(for provider: String) -> [String] {
        (warnings ?? []).filter { $0.provider == provider }.map(\.message)
    }

    /// The problem to fix first (signing in needs Claude Code installed).
    public var next: Problem? { problems.first }
}
