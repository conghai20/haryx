import Foundation
import HaryXCore
import Observation

/// Antigravity's actions: `haryx ai --provider antigravity …`. Its accounts and quota come from the
/// feed (`FeedStore` → `apply`), which calls Google once per account (up to ~30 s), so Antigravity is
/// read on open and Refresh only, never on the poll.
@MainActor @Observable
final class AntigravityStore {
    /// nil until the first feed read.
    private(set) var accounts: [Antigravity.Account]?
    private(set) var doctor: Antigravity.Doctor?
    /// The last failed command's message (the CLI's stderr), shown inline.
    private(set) var error: String?
    private(set) var busy = false
    /// A run without an account starts as `next`, the account with the most quota left.
    private(set) var autoSwitch = false
    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }
    /// Reads the accounts again (the feed's Antigravity read), after an action or a sign-in.
    @ObservationIgnored var reload: () async -> Void = {}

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

    /// The feed's read.
    func apply(_ list: [Antigravity.Account], autoSwitch: Bool) {
        if accounts != list { accounts = list }
        self.autoSwitch = autoSwitch
        error = nil
    }

    /// The feed could not read Antigravity; the last accounts stay.
    func apply(error message: String) {
        if accounts == nil { accounts = [] }
        error = message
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

    func setAutoSwitch(_ on: Bool) async {
        autoSwitch = on
        do {
            autoSwitch = try await call(Antigravity.AutoSwitch.self, ["auto", on ? "on" : "off"]).autoSwitch
        } catch {
            autoSwitch = !on
            self.error = error.localizedDescription
        }
    }

    /// An empty name clears the alias.
    func rename(_ account: Antigravity.Account, to name: String) async -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        return await mutate(["alias", String(account.num)] + (trimmed.isEmpty ? ["--unset"] : [trimmed])) != nil
    }

    func remove(_ account: Antigravity.Account, everywhere: Bool = false) async {
        await mutate(["remove", String(account.num)] + RemovalText.flags(everywhere: everywhere))
    }

    /// Runs one change, then re-reads the list.
    @discardableResult
    private func mutate(_ args: [String]) async -> Antigravity.Outcome? {
        busy = true
        defer { busy = false }
        do {
            let outcome = try await call(Antigravity.Outcome.self, args)
            await reload()
            return outcome
        } catch {
            self.error = error.localizedDescription
            return nil
        }
    }
}
