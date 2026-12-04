import Foundation

/// The shell startup file HaryX adds one block to, so a folder comes first on the PATH of every new
/// terminal. The block is marked, replaced in place on a second install, and removed on uninstall;
/// every other line is kept as it was.
public struct ShellProfile: Equatable, Sendable {
    public let file: String
    /// The line that puts `$HOME/<dir>` first, in this shell's syntax.
    public let line: String

    static let begin = "# >>> haryx: puts HaryX's haryx command first on PATH (HaryX > Preferences > Command line) >>>"
    static let beginPrefix = "# >>> haryx"
    static let end = "# <<< haryx <<<"

    public enum EditError: LocalizedError, Equatable {
        case unterminated(String)
        public var errorDescription: String? {
            switch self {
            case .unterminated(let file): "\(file) has a HaryX begin line with no end line; fix it by hand, then try again."
            }
        }
    }

    /// The startup file for the login shell `shell` (its path), with `dir` relative to home. nil for a
    /// shell HaryX does not know.
    public static func forShell(_ shell: String, home: String, zdotdir: String?, dir: String) -> ShellProfile? {
        switch (shell as NSString).lastPathComponent {
        case "zsh":
            // .zshrc runs after .zprofile, where Homebrew puts itself first, so the block wins.
            ShellProfile(file: (zdotdir.flatMap { $0.isEmpty ? nil : $0 } ?? home) + "/.zshrc",
                         line: "export PATH=\"$HOME/\(dir):$PATH\"")
        case "bash":
            // Terminal windows on macOS run login shells, which read .bash_profile.
            ShellProfile(file: home + "/.bash_profile", line: "export PATH=\"$HOME/\(dir):$PATH\"")
        case "fish":
            ShellProfile(file: home + "/.config/fish/conf.d/haryx.fish", line: "fish_add_path --global --move --path $HOME/\(dir)")
        default:
            nil
        }
    }

    /// The login shell's profile for `~/.local/bin`.
    public static var current: ShellProfile? {
        let env = ProcessInfo.processInfo.environment
        return forShell(env["SHELL"].flatMap { $0.isEmpty ? nil : $0 } ?? "/bin/zsh",
                        home: CSwapCLI.home, zdotdir: env["ZDOTDIR"], dir: ".local/bin")
    }

    /// `text` with HaryX's block replaced by `line` (appended when there was none); nil `line`
    /// removes the block.
    static func edited(_ text: String, line: String?, file: String) throws -> String {
        var kept: [Substring] = []
        var inside = false
        for l in text.split(separator: "\n", omittingEmptySubsequences: false) {
            if l.hasPrefix(beginPrefix) {
                inside = true
            } else if inside, l.trimmingCharacters(in: .whitespaces) == end {
                inside = false
            } else if !inside {
                kept.append(l)
            }
        }
        if inside { throw EditError.unterminated(file) }
        while let last = kept.last, last.trimmingCharacters(in: .whitespaces).isEmpty { kept.removeLast() }
        var out = kept.joined(separator: "\n")
        if let line {
            out += (out.isEmpty ? "" : "\n\n") + [Self.begin, line, Self.end].joined(separator: "\n")
        }
        return out.isEmpty ? "" : out + "\n"
    }

    /// Add (`true`) or remove the block. Writes through a symlinked profile (dotfiles repos) rather
    /// than replacing the link. Removing from a file that is not there does nothing.
    public func apply(_ add: Bool) throws {
        let target = URL(fileURLWithPath: file).resolvingSymlinksInPath()
        let fm = FileManager.default
        guard add || fm.fileExists(atPath: target.path) else { return }
        let old = fm.fileExists(atPath: target.path) ? try String(contentsOf: target, encoding: .utf8) : ""
        let new = try Self.edited(old, line: add ? line : nil, file: file)
        guard new != old else { return }
        try fm.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
        try new.write(to: target, atomically: true, encoding: .utf8)
    }
}
