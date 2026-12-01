import Foundation

/// `haryx ai statusline status|install|uninstall --json`: whether Claude Code's statusline feeds
/// HaryX live usage for the account a session runs on. The Windows app reads the same shape.
public struct StatuslineStatus: Decodable, Equatable, Sendable {
    public let installed: Bool
    /// The Claude Code `settings.json` the statusline lives in.
    public let settings: String
    /// The statusline command there now.
    public let command: String?
    /// The user's own statusline, which the bridge still shows.
    public let previous: String?

    public init(installed: Bool, settings: String, command: String?, previous: String?) {
        self.installed = installed
        self.settings = settings
        self.command = command
        self.previous = previous
    }
}
