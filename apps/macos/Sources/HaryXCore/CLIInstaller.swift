import Foundation

/// Puts the `haryx` bundled in the app (the DMG build's `Contents/Resources/bin/haryx`) on the user's
/// PATH: a symlink in `~/.local/bin`, and that folder first on the shell's PATH when another `haryx`
/// (Homebrew, cargo, pipx, npm) or nothing would run instead. A link (not a copy) keeps the CLI in step
/// with the app: updating HaryX.app updates `haryx`. Another `haryx` is never replaced, only put behind.
public struct CLIInstaller: Sendable {
    /// Where older builds could put a system-wide link; still recognised, so it can be removed.
    public static let systemLink = "/usr/local/bin/haryx"
    /// Where the link goes; no password needed.
    public static var userLink: String { CSwapCLI.home + "/.local/bin/haryx" }

    public enum State: Equatable, Sendable {
        /// This build carries no CLI (a development build).
        case notBundled
        /// `haryx` in a new terminal runs the bundled CLI, through this link.
        case active(String)
        /// A new terminal runs another `haryx` (this path), or none (nil).
        case inactive(runs: String?)
    }

    public enum InstallError: LocalizedError, Equatable {
        case notBundled
        case occupied(String)

        public var errorDescription: String? {
            switch self {
            case .notBundled: "This build of HaryX does not include the haryx command."
            case .occupied(let path): "\(path) already exists and is not a HaryX link; it was left alone."
            }
        }
    }

    public let bundled: String?
    public let link: String

    public init(bundled: String?, link: String = Self.userLink) {
        self.bundled = bundled
        self.link = link
    }

    /// The CLI inside the running app, when it has one.
    public static var current: CLIInstaller {
        let path = Bundle.main.resourceURL?.appendingPathComponent("bin/haryx").path
        let exists = path.map { FileManager.default.isExecutableFile(atPath: $0) } ?? false
        return CLIInstaller(bundled: exists ? path : nil)
    }

    /// Whether `path` is, or links to, the bundled CLI.
    public func isOurs(_ path: String) -> Bool {
        guard let bundled else { return false }
        return Self.canonical(path) == Self.canonical(bundled)
    }

    private static func canonical(_ path: String) -> String {
        URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL.path
    }

    /// The `haryx` a shell with this PATH runs: the first executable one, as the shell looks it up.
    public static func runs(shellPath: String?) -> String? {
        (shellPath ?? "").split(separator: ":").lazy
            .map { String($0) + "/haryx" }
            .first(where: FileManager.default.isExecutableFile(atPath:))
    }

    public func state(shellPath: String?) -> State {
        guard bundled != nil else { return .notBundled }
        let runs = Self.runs(shellPath: shellPath)
        if let runs, isOurs(runs) { return .active(runs) }
        return .inactive(runs: runs)
    }

    /// Link at `link`. Replaces only a link of ours, or a dangling one left by a moved app.
    public func installLink() throws {
        guard let bundled else { throw InstallError.notBundled }
        let fm = FileManager.default
        if let dest = try? fm.destinationOfSymbolicLink(atPath: link) {
            let dangling = !fm.fileExists(atPath: link) && dest.contains("HaryX.app/")
            guard isOurs(link) || dangling else { throw InstallError.occupied(link) }
            try fm.removeItem(atPath: link)
        } else if fm.fileExists(atPath: link) {
            throw InstallError.occupied(link)
        }
        try fm.createDirectory(atPath: (link as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
        try fm.createSymbolicLink(atPath: link, withDestinationPath: bundled)
    }

    /// Remove a link of ours at `path`; anything else is left alone.
    public func removeLink(at path: String) throws {
        guard isLink(path) else { throw InstallError.occupied(path) }
        try FileManager.default.removeItem(atPath: path)
    }

    /// The shell command that removes a link at a root-owned path, for `do shell script … with
    /// administrator privileges`.
    public func adminRemoveCommand(at path: String) throws -> String {
        guard isLink(path) else { throw InstallError.occupied(path) }
        return "/bin/rm -f \(Self.quote(path))"
    }

    private func isLink(_ path: String) -> Bool {
        (try? FileManager.default.destinationOfSymbolicLink(atPath: path)) != nil && isOurs(path)
    }

    /// Single-quote for /bin/sh.
    public static func quote(_ s: String) -> String {
        "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }
}
