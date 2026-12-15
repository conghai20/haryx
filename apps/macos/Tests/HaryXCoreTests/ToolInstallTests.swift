import Foundation
import Testing
@testable import HaryXCore

private let haryx = URL(fileURLWithPath: "/Applications/HaryX.app/Contents/Resources/bin/haryx")

@Test func providerInstallsRunTheHaryxInstallCommand() throws {
    let gemini = try #require(ToolInstall.gemini.invocation(haryx: haryx, claudeInstallCommand: nil))
    #expect(gemini.executable == haryx)
    #expect(gemini.arguments == ["ai", "--provider", "gemini", "install"])
    let agy = try #require(ToolInstall.antigravity.invocation(haryx: haryx, claudeInstallCommand: nil))
    #expect(agy.arguments == ["ai", "--provider", "antigravity", "install"])
}

@Test func claudeInstallRunsTheDoctorLineThroughSh() throws {
    let line = "curl -fsSL https://claude.ai/install.sh | bash"
    let run = try #require(ToolInstall.claude.invocation(haryx: haryx, claudeInstallCommand: line))
    #expect(run.executable.path == "/bin/sh")
    #expect(run.arguments == ["-c", line])
    #expect(ToolInstall.claude.invocation(haryx: haryx, claudeInstallCommand: nil) == nil)
    #expect(ToolInstall.claude.invocation(haryx: haryx, claudeInstallCommand: "") == nil)
}

@Test func installOutcomesNameTheTool() {
    #expect(ToolInstall.gemini.title == "Install Gemini CLI")
    #expect(ToolInstall.antigravity.succeeded == "Antigravity CLI is installed.")
    #expect(ToolInstall.claude.failed(exitCode: 2) == "The installer stopped (exit code 2). Its output below says why.")
}

@Test func skillCommands() throws {
    let cases: [(SkillAction, [String])] = [
        (.install("a/b", ["one", "two"], ["codex"]), ["install", "a/b", "--skill", "one", "--skill", "two", "--to", "codex"]),
        (.update("one"), ["update", "one"]),
        (.remove("one"), ["remove", "one", "--yes"]),
        (.adopt("one", "a/b", preview: true), ["adopt", "one", "a/b", "--dry-run", "--json"]),
        (.adopt("one", "a/b", preview: false), ["adopt", "one", "a/b", "--yes"])
    ]
    for (action, suffix) in cases {
        let run = try #require(ToolInstall.skill(action).invocation(haryx: haryx, claudeInstallCommand: nil))
        #expect(run.executable == haryx)
        #expect(run.arguments == ["ai", "profile", "agents"] + suffix)
    }
}
