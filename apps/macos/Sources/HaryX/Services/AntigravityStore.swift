import Foundation
import HaryXCore
import Observation

/// AI › Accounts and Usage while the sidebar's provider is Antigravity: `haryx ai --provider antigravity …`.
/// Usage calls Google once per account (up to ~30 s), so it runs after the list, on open and Refresh only.
@MainActor @Observable
final class AntigravityStore {
    /// nil until the first list read.
    private(set) var accounts: [Antigravity.Account]?
    private(set) var doctor: Antigravity.Doctor?
    /// The last failed command's message (the CLI's stderr), shown inline.
    private(set) var error: String?
    private(set) var busy = false

    /// Quota by account number; an account in `quotaErrors` instead failed its read.
    private(set) var quota: [Int: [Antigravity.Quota]] = [:]
    private(set) var quotaErrors: [Int: String] = [:]
    private(set) var usageError: String?
    private(set) var usageLoading = false

    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }

    private static let base = ["ai", "--provider", "antigravity"]

    /// Only haryx has Antigravity accounts; the legacy cswap backend has no `--provider`.
    private func haryx() throws -> CSwapCLI {
        guard let cli = cliProvider() else { throw CLIError.notFound }
        guard cli.flavor == .haryx else {
            throw CLIError.failed(command: "ai --provider antigravity", message: "Antigravity accounts need the haryx command.")
        }
        return cli
    }

    private func call<T: Decodable>(_ type: T.Type, _ args: [String]) async throws -> T {
        let cli = try haryx()
        let full = Self.base + args + ["--json"]
        let text = try await cli.checked(full)
        do {
            return try Antigravity.decode(T.self, Data(text.utf8))
        } catch {
            throw CLIError.decode(command: full.joined(separator: " "), message: "\(error)")
        }
    }

    // MARK: accounts

    /// Doctor alongside the list, then each account's quota once the list is in.
    func load() async {
        async let check: Void = checkInstall()
        await reloadList()
        await reloadUsage()
        await check
    }

    func reloadList() async {
        do {
            accounts = try await call(Antigravity.List.self, ["list"]).accounts
            error = nil
        } catch {
            if accounts == nil { accounts = [] }
            self.error = error.localizedDescription
        }
    }

    /// A failed doctor leaves no banner: the list's own error already says what is wrong.
    func checkInstall() async {
        doctor = try? await call(Antigravity.Doctor.self, ["doctor"])
    }

    /// Registers the account (fast; no sign-in yet) and returns it, so the caller can open `login N`.
    func add(alias: String) async -> Antigravity.Account? {
        let trimmed = alias.trimmingCharacters(in: .whitespaces)
        let outcome = await mutate(["add"] + (trimmed.isEmpty ? [] : ["--alias", trimmed]))
        return outcome?.account
    }

    /// An empty name clears the alias.
    func rename(_ account: Antigravity.Account, to name: String) async -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        return await mutate(["alias", String(account.num)] + (trimmed.isEmpty ? ["--unset"] : [trimmed])) != nil
    }

    func remove(_ account: Antigravity.Account) async {
        await mutate(["remove", String(account.num)])
    }

    /// Runs one change, then re-reads the list.
    @discardableResult
    private func mutate(_ args: [String]) async -> Antigravity.Outcome? {
        busy = true
        defer { busy = false }
        do {
            let outcome = try await call(Antigravity.Outcome.self, args)
            await reloadList()
            return outcome
        } catch {
            self.error = error.localizedDescription
            return nil
        }
    }

    // MARK: usage

    func reloadUsage() async {
        usageLoading = true
        defer { usageLoading = false }
        do {
            let usage = try await call(Antigravity.Usage.self, ["usage"])
            guard !Task.isCancelled else { return }
            quota = Dictionary(usage.accounts.compactMap { a in a.quota.map { (a.num, $0) } }, uniquingKeysWith: { $1 })
            quotaErrors = Dictionary(usage.accounts.compactMap { a in a.error.map { (a.num, $0) } }, uniquingKeysWith: { $1 })
            usageError = nil
        } catch is CancellationError {
        } catch {
            usageError = error.localizedDescription
        }
    }
}
