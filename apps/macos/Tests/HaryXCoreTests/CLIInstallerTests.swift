import Foundation
import Testing
@testable import HaryXCore

/// A temp folder with a fake bundled CLI inside `HaryX.app/Contents/Resources/bin`.
private struct Sandbox {
    let root: URL
    let bundled: String

    init() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("cli-installer-\(UUID().uuidString)")
        let bin = root.appendingPathComponent("HaryX.app/Contents/Resources/bin")
        try FileManager.default.createDirectory(at: bin, withIntermediateDirectories: true)
        bundled = bin.appendingPathComponent("haryx").path
        FileManager.default.createFile(atPath: bundled, contents: Data("#!/bin/sh\n".utf8), attributes: [.posixPermissions: 0o755])
    }

    func path(_ rel: String) -> String { root.appendingPathComponent(rel).path }

    func installer(bundled: String? = nil) -> CLIInstaller {
        CLIInstaller(bundled: bundled ?? self.bundled, link: path("user/bin/haryx"))
    }

    /// A plain executable `haryx` in `dir`, like a Homebrew install.
    func other(in dir: String) -> String {
        try? FileManager.default.createDirectory(atPath: path(dir), withIntermediateDirectories: true)
        FileManager.default.createFile(atPath: path(dir + "/haryx"), contents: Data("#!/bin/sh\n".utf8), attributes: [.posixPermissions: 0o755])
        return path(dir + "/haryx")
    }
}

@Test func notOnPathUntilLinked() throws {
    let s = try Sandbox()
    let installer = s.installer()
    let userBin = s.path("user/bin")
    #expect(installer.state(shellPath: userBin) == .inactive(runs: nil))
    #expect(CLIInstaller(bundled: nil, link: s.path("x/haryx")).state(shellPath: userBin) == .notBundled)
    try installer.installLink()
    #expect(installer.state(shellPath: "/nowhere:" + userBin) == .active(userBin + "/haryx"))
    try installer.installLink()  // reinstall over our own link is fine
    try installer.removeLink(at: userBin + "/haryx")
    #expect(installer.state(shellPath: userBin) == .inactive(runs: nil))
}

@Test func anotherHaryxEarlierOnPathWinsUntilOursGoesFirst() throws {
    let s = try Sandbox()
    let brew = s.other(in: "brew")
    let installer = s.installer()
    try installer.installLink()
    let userBin = s.path("user/bin")
    #expect(installer.state(shellPath: s.path("brew") + ":" + userBin) == .inactive(runs: brew))
    #expect(installer.state(shellPath: userBin + ":" + s.path("brew")) == .active(userBin + "/haryx"))
    #expect(FileManager.default.isExecutableFile(atPath: brew))  // left installed
}

@Test func aLinkElsewhereToTheBundledCLICounts() throws {
    let s = try Sandbox()
    try FileManager.default.createDirectory(atPath: s.path("system"), withIntermediateDirectories: true)
    try FileManager.default.createSymbolicLink(atPath: s.path("system/haryx"), withDestinationPath: s.bundled)
    #expect(s.installer().state(shellPath: s.path("system")) == .active(s.path("system/haryx")))
}

@Test func neverReplacesAFileAtTheLink() throws {
    let s = try Sandbox()
    let occupied = s.other(in: "user/bin")
    let installer = s.installer()
    #expect(throws: CLIInstaller.InstallError.occupied(occupied)) { try installer.installLink() }
    #expect(throws: CLIInstaller.InstallError.occupied(occupied)) { try installer.removeLink(at: occupied) }
}

@Test func replacesDanglingLinkFromMovedApp() throws {
    let s = try Sandbox()
    let link = s.path("user/bin/haryx")
    try FileManager.default.createDirectory(atPath: s.path("user/bin"), withIntermediateDirectories: true)
    try FileManager.default.createSymbolicLink(atPath: link, withDestinationPath: "/gone/HaryX.app/Contents/Resources/bin/haryx")
    try s.installer().installLink()
    #expect(s.installer().isOurs(link))
}

@Test func adminRemoveQuotesThePath() throws {
    let s = try Sandbox()
    try FileManager.default.createDirectory(atPath: s.path("it's"), withIntermediateDirectories: true)
    try FileManager.default.createSymbolicLink(atPath: s.path("it's/haryx"), withDestinationPath: s.bundled)
    #expect(try s.installer().adminRemoveCommand(at: s.path("it's/haryx")).hasSuffix("it'\\''s/haryx'"))
    #expect(CLIInstaller.quote("it's") == "'it'\\''s'")
}

@Test func shellProfilePerShell() {
    let zsh = ShellProfile.forShell("/bin/zsh", home: "/h", zdotdir: nil, dir: ".local/bin")
    #expect(zsh == ShellProfile(file: "/h/.zshrc", line: "export PATH=\"$HOME/.local/bin:$PATH\""))
    #expect(ShellProfile.forShell("/bin/zsh", home: "/h", zdotdir: "/z", dir: "b")?.file == "/z/.zshrc")
    #expect(ShellProfile.forShell("/bin/bash", home: "/h", zdotdir: nil, dir: "b")?.file == "/h/.bash_profile")
    #expect(ShellProfile.forShell("/opt/homebrew/bin/fish", home: "/h", zdotdir: nil, dir: "b")?.file == "/h/.config/fish/conf.d/haryx.fish")
    #expect(ShellProfile.forShell("/bin/tcsh", home: "/h", zdotdir: nil, dir: "b") == nil)
}

@Test func pathBlockIsAddedOnceAndRemovedCleanly() throws {
    let line = "export PATH=\"$HOME/.local/bin:$PATH\""
    let added = try ShellProfile.edited("eval \"$(brew shellenv)\"\n", line: line, file: "f")
    #expect(added.hasPrefix("eval \"$(brew shellenv)\"\n\n# >>> haryx"))
    #expect(added.hasSuffix(line + "\n# <<< haryx <<<\n"))
    let again = try ShellProfile.edited(added + "alias ll='ls -l'\n", line: line, file: "f")
    #expect(again.components(separatedBy: "# >>> haryx").count == 2)
    #expect(again.contains("alias ll='ls -l'"))
    #expect(try ShellProfile.edited(added, line: nil, file: "f") == "eval \"$(brew shellenv)\"\n")
    #expect(try ShellProfile.edited("", line: nil, file: "f") == "")
    #expect(throws: ShellProfile.EditError.unterminated("f")) {
        try ShellProfile.edited("# >>> haryx\nmine=1\n", line: nil, file: "f")
    }
}

@Test func applyWritesThroughASymlinkedProfile() throws {
    let s = try Sandbox()
    let real = s.path("dotfiles/zshrc")
    try FileManager.default.createDirectory(atPath: s.path("dotfiles"), withIntermediateDirectories: true)
    try "export A=1\n".write(toFile: real, atomically: true, encoding: .utf8)
    try FileManager.default.createSymbolicLink(atPath: s.path(".zshrc"), withDestinationPath: real)
    let profile = ShellProfile(file: s.path(".zshrc"), line: "export PATH=\"$HOME/x:$PATH\"")
    try profile.apply(true)
    #expect(try FileManager.default.destinationOfSymbolicLink(atPath: s.path(".zshrc")) == real)
    #expect(try String(contentsOfFile: real, encoding: .utf8).contains("# >>> haryx"))
    try profile.apply(false)
    #expect(try String(contentsOfFile: real, encoding: .utf8) == "export A=1\n")
    try ShellProfile(file: s.path("missing"), line: "x").apply(false)  // nothing to remove
    #expect(!FileManager.default.fileExists(atPath: s.path("missing")))
}
