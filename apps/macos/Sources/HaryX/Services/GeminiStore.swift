import Foundation
import HaryXCore
import Observation

/// Gemini's actions and usage: `haryx ai --provider gemini …`; its accounts come from the feed
/// (`FeedStore` → `apply`). Kept apart from `AppStore` so no Claude call has to carry a provider. Keys go in on stdin only.
@MainActor @Observable
final class GeminiStore: TokenUsageSource {
    /// nil until the first feed read.
    private(set) var accounts: [Gemini.Account]?
    private(set) var doctor: Gemini.Doctor?
    /// The last failed command's message (the CLI's stderr), shown inline.
    private(set) var error: String?
    /// What the last switch warned about (a project `.env` or shell export that overrides it).
    private(set) var warnings: [String] = []
    private(set) var busy = false

    var grouping: UsageGrouping = .account
    var range: UsageRange = .week
    private(set) var report: UsageHistory.Report?
    private(set) var usageError: String?
    private(set) var usageLoading = false

    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }
    /// Reads the accounts again (the feed's Gemini read), after an action.
    @ObservationIgnored var reload: () async -> Void = {}

    private static let base = ["ai", "--provider", "gemini"]

    /// Only haryx has Gemini accounts; the legacy cswap backend has no `--provider`.
    private func haryx() throws -> CSwapCLI {
        guard let cli = cliProvider() else { throw CLIError.notFound }
        guard cli.flavor == .haryx else {
            throw CLIError.failed(command: "ai --provider gemini", message: "Gemini accounts need the haryx command.")
        }
        return cli
    }

    private func call<T: Decodable>(_ type: T.Type, _ args: [String], stdin: String? = nil) async throws -> T {
        let cli = try haryx()
        let full = Self.base + args + ["--json"]
        let text = try await cli.checked(full, stdin: stdin)
        do {
            return try Gemini.decode(T.self, Data(text.utf8))
        } catch {
            throw CLIError.decode(command: full.joined(separator: " "), message: "\(error)")
        }
    }

    // MARK: accounts

    /// The feed's read.
    func apply(_ list: [Gemini.Account]) {
        if accounts != list { accounts = list }
        error = nil
    }

    /// The feed could not read Gemini; the last accounts stay.
    func apply(error message: String) {
        if accounts == nil { accounts = [] }
        error = message
    }

    /// A failed doctor leaves no banner: the list's own error already says what is wrong.
    func checkInstall() async {
        doctor = try? await call(Gemini.Doctor.self, ["doctor"])
    }

    func addKey(_ key: String, alias: String) async -> Bool {
        await mutate(["add-key", "-"] + Self.aliasArgs(alias), stdin: key + "\n")
    }

    func addVertex(project: String, location: String, key: String, alias: String) async -> Bool {
        var args = ["add-vertex", "--project", project, "--location", location] + Self.aliasArgs(alias)
        let trimmedKey = key.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmedKey.isEmpty { args += ["--key", "-"] }
        return await mutate(args, stdin: trimmedKey.isEmpty ? nil : trimmedKey + "\n")
    }

    func makeDefault(_ account: Gemini.Account) async {
        await mutate(["switch", String(account.num)], keepWarnings: true)
    }

    /// An empty name clears the alias.
    func rename(_ account: Gemini.Account, to name: String) async -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        return await mutate(["alias", String(account.num)] + (trimmed.isEmpty ? ["--unset"] : [trimmed]))
    }

    func remove(_ account: Gemini.Account, everywhere: Bool = false) async {
        await mutate(["remove", String(account.num)] + RemovalText.flags(everywhere: everywhere))
    }

    private static func aliasArgs(_ alias: String) -> [String] {
        let trimmed = alias.trimmingCharacters(in: .whitespaces)
        return trimmed.isEmpty ? [] : ["--alias", trimmed]
    }

    /// Runs one change, then re-reads the list (the source of truth for which account is default).
    @discardableResult
    private func mutate(_ args: [String], stdin: String? = nil, keepWarnings: Bool = false) async -> Bool {
        busy = true
        defer { busy = false }
        do {
            let outcome = try await call(Gemini.Outcome.self, args, stdin: stdin)
            warnings = keepWarnings ? outcome.warnings : []
            await reload()
            return true
        } catch {
            warnings = []
            self.error = error.localizedDescription
            return false
        }
    }

    // MARK: usage

    func reloadUsage() async {
        usageLoading = true
        defer { usageLoading = false }
        do {
            let r = try await call(UsageHistory.Report.self, ["usage", "--by", grouping.rawValue, "--since", range.rawValue])
            // A newer picker choice cancelled this load: its result belongs to the old grouping.
            guard !Task.isCancelled else { return }
            report = r
            usageError = nil
        } catch is CancellationError {
        } catch {
            usageError = error.localizedDescription
        }
    }

    /// "1. work" for an account number; nil when the account is gone.
    func name(_ num: Int) -> String? {
        accounts?.first { $0.num == num }.map { "\($0.num). \($0.displayName)" }
    }
}
