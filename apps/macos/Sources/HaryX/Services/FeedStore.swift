import Foundation
import HaryXCore
import Observation

/// Every provider but Claude, from one CLI feed: `haryx ai accounts --only <ids> --json`. Claude keeps
/// its own `list --json` on `AppStore`. Each read hands the Codex, Gemini and Antigravity stores their
/// accounts (`onRead`), decoded from `extras` with each store's own model; the stores keep the actions.
@MainActor @Observable
final class FeedStore {
    /// The providers this build reads from the feed, in provider order.
    static let ids = Feed.order.filter { $0 != "claude" }

    /// Each provider's last read; absent until its first.
    private(set) var providers: [String: Feed.Provider] = [:]
    /// Accounts by provider, the one in use first and then by number. A failed read keeps the last ones.
    private(set) var accounts: [String: [Feed.Account]] = [:]
    /// Reads in flight, by provider, for the spinners.
    private(set) var inFlight: [String: Int] = [:]
    /// The located haryx has no `ai accounts` and there is no bundled one to read it with instead: the
    /// providers are read through their old per-provider commands (`legacy`).
    private(set) var outdated = false
    /// Preferences › Providers, switched off (display only).
    private(set) var hidden = FeedStore.savedHidden()

    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }
    /// Runs before a read of these providers (Codex's repair, so the app can report it).
    @ObservationIgnored var beforeRead: (_ ids: [String]) async -> Void = { _ in }
    /// A provider was read: its accounts, or nil when its read failed (`provider.error`).
    @ObservationIgnored var onRead: (_ provider: Feed.Provider, _ accounts: [Feed.Account]?) -> Void = { _, _ in }
    @ObservationIgnored private var generation: [String: Int] = [:]
    /// The app's own haryx, used once the located one turned out too old for the feed.
    @ObservationIgnored private var bundled: CSwapCLI?

    static let outdatedNotice = "This haryx is older than the app: update it to see Gemini, Antigravity, Codex, Grok, GitHub Copilot, Zed and Kiro accounts here."

    func isLoading(_ id: String) -> Bool { (inFlight[id] ?? 0) > 0 }
    var isLoading: Bool { inFlight.values.contains { $0 > 0 } }

    /// The non-Claude providers shown, in provider order.
    var shownIds: [String] { Self.ids.filter { !hidden.contains($0) } }

    func list(_ id: String) -> [Feed.Account] { accounts[id] ?? [] }

    /// The account in use: the active one, else (Antigravity has none) the signed-in one with the
    /// most left, which a run without an account starts as.
    func inUse(_ id: String) -> Feed.Account? {
        let list = list(id)
        return list.first(where: \.active) ?? Feed.mostLeft(list) ?? list.first(where: \.signedIn) ?? list.first
    }

    func account(id: String) -> Feed.Account? {
        accounts.values.lazy.flatMap { $0 }.first { $0.id == id }
    }

    // MARK: hidden providers

    private static func savedHidden() -> Set<String> {
        Set(AppPrefsSync.idList(Prefs.d.string(forKey: Prefs.providersHidden) ?? ""))
    }

    func setShown(_ id: String, _ shown: Bool) {
        var next = hidden
        if shown { next.remove(id) } else { next.insert(id) }
        Prefs.d.set(next.sorted().joined(separator: ","), forKey: Prefs.providersHidden)
        hidden = next
    }

    /// After a sync pull wrote the preference.
    func reloadHidden() { hidden = Self.savedHidden() }

    /// A new CLI path, or a manual Refresh (haryx may have been upgraded in place): try the feed on
    /// the located haryx again before the old commands. The timer's polls keep the old commands.
    func retryFeed() {
        bundled = nil
        outdated = false
    }

    // MARK: reading

    /// Reads these providers (all shown ones when nil). The newest read of a provider wins, so a slow
    /// poll never overwrites what an action's refresh just read.
    func refresh(_ ids: [String]? = nil) async {
        let ids = ids ?? shownIds
        guard !ids.isEmpty, let cli = cliProvider(), cli.flavor == .haryx else { return }
        for id in ids {
            generation[id, default: 0] += 1
            inFlight[id, default: 0] += 1
        }
        let started = generation
        defer { for id in ids { inFlight[id, default: 1] -= 1 } }
        await beforeRead(ids)
        do {
            let payload = try await read(ids, cli)
            for p in payload.providers where started[p.id] == generation[p.id] {
                apply(p, payload.accounts.filter { $0.provider == p.id })
            }
        } catch {
            // The whole read failed (not one provider): say so on each, keeping their accounts.
            for id in ids where started[id] == generation[id] {
                let last = providers[id]
                let failed = Feed.Provider(id: id, name: last?.name ?? ProviderNames.name(id), active: last?.active,
                                           autoSwitch: last?.autoSwitch, supports: last?.supports ?? Feed.Supports(),
                                           error: error.localizedDescription)
                providers[id] = failed
                onRead(failed, nil)
            }
        }
    }

    private func apply(_ provider: Feed.Provider, _ list: [Feed.Account]) {
        providers[provider.id] = provider
        guard provider.error == nil else { return onRead(provider, nil) }
        let sorted = list.sorted { ($0.active ? 0 : 1, $0.num) < ($1.active ? 0 : 1, $1.num) }
        if accounts[provider.id] != sorted { accounts[provider.id] = sorted }
        onRead(provider, sorted)
    }

    /// A read that runs longer than this is stopped, so a stuck provider cannot spin its header forever.
    static let readTimeout: Duration = .seconds(90)

    private func read(_ ids: [String], _ located: CSwapCLI) async throws -> Feed.Payload {
        if outdated { return try await legacy(ids, located) }
        let args = ["ai", "accounts", "--only", ids.joined(separator: ","), "--json"]
        var cli = bundled ?? located
        var result = try await cli.run(args, timeout: Self.readTimeout)
        if Feed.isUnknownCommand(status: result.status, stderr: result.stderr), bundled == nil,
           let app = Self.bundledCLI(besides: located) {
            bundled = app
            cli = app
            result = try await cli.run(args, timeout: Self.readTimeout)
        }
        if Feed.isUnknownCommand(status: result.status, stderr: result.stderr) {
            outdated = true
            return try await legacy(ids, located)
        }
        outdated = false
        guard result.status == 0 else {
            throw CLIError.failed(command: args.joined(separator: " "), message: CSwapCLI.errorMessage(result))
        }
        do {
            return try Feed.decode(result.stdout)
        } catch {
            throw CLIError.decode(command: args.joined(separator: " "), message: "\(error)")
        }
    }

    /// A haryx without the feed: each provider's own `list --json` (and Antigravity's `usage --json`),
    /// in the feed's shape. A provider whose list fails comes back with that error and no accounts, so
    /// its header says why and its last accounts stay.
    private func legacy(_ ids: [String], _ cli: CSwapCLI) async throws -> Feed.Payload {
        func out(_ id: String, _ command: String) async -> Result<Data, CLIError>? {
            guard ids.contains(id) else { return nil }
            let args = ["ai", "--provider", id, command, "--json"]
            do {
                let result = try await cli.run(args)
                guard result.status == 0 else {
                    return .failure(.failed(command: args.joined(separator: " "), message: CSwapCLI.errorMessage(result)))
                }
                return .success(result.stdout)
            } catch {
                return .failure(.failed(command: args.joined(separator: " "), message: error.localizedDescription))
            }
        }
        async let gemini = out("gemini", "list")
        async let codex = out("codex", "list")
        let antigravity = await out("antigravity", "list")
        // Google's quota, one call per account: only once there is an account to read it for.
        let agyList = try? antigravity?.get()
        let hasAccounts = agyList.flatMap { try? JSONDecoder().decode(JSONValue.self, from: $0) }?["accounts"]?.array?.isEmpty == false
        let usage = hasAccounts ? try? await out("antigravity", "usage")?.get() : nil
        let lists = ["gemini": await gemini, "antigravity": antigravity, "codex": await codex]
        var failed: [String: String] = [:]
        for (id, result) in lists {
            if case .failure(let error) = result { failed[id] = error.localizedDescription }
        }
        let parts = LegacyFeed.Parts(gemini: try? lists["gemini"]??.get(), antigravity: agyList, antigravityUsage: usage,
                                     codex: try? lists["codex"]??.get(), failed: failed)
        do {
            let payload = try LegacyFeed.payload(parts)
            // A failed list says nothing of what the provider supports: keep the last reading's.
            let kept = payload.providers.map { p -> Feed.Provider in
                guard p.error != nil, let last = providers[p.id] else { return p }
                return Feed.Provider(id: p.id, name: last.name, active: last.active, autoSwitch: last.autoSwitch,
                                     supports: last.supports, error: p.error)
            }
            return Feed.Payload(providers: kept, accounts: payload.accounts)
        } catch {
            throw CLIError.decode(command: "ai --provider … list --json", message: "\(error)")
        }
    }

    /// `Contents/Resources/bin/haryx`, when it is a different file from the located one.
    private static func bundledCLI(besides located: CSwapCLI) -> CSwapCLI? {
        guard let url = Bundle.main.resourceURL?.appendingPathComponent("bin/haryx"),
              FileManager.default.isExecutableFile(atPath: url.path),
              url.resolvingSymlinksInPath().path != located.executable.resolvingSymlinksInPath().path
        else { return nil }
        return CSwapCLI(executable: url)
    }

    // MARK: actions for a provider with no store

    /// `haryx ai --provider <id> switch|alias|remove N --json`, then that provider's refresh. Returns
    /// the CLI's error, or nil.
    /// `haryx ai --provider <id> … --json` without the refresh or the error check: the caller reads
    /// the outcome (a switch's `appRunning` refusal, its running sessions), then refreshes.
    func runRaw(_ id: String, _ args: [String], stdin: String? = nil) async -> Result<CLIResult, CLIError> {
        guard let cli = cliProvider() else { return .failure(.notFound) }
        do {
            return .success(try await cli.run(["ai", "--provider", id] + args + ["--json"], stdin: stdin))
        } catch let error as CLIError {
            return .failure(error)
        } catch {
            return .failure(.failed(command: args.joined(separator: " "), message: error.localizedDescription))
        }
    }

    func run(_ id: String, _ args: [String]) async -> String? {
        guard let cli = cliProvider() else { return CLIError.notFound.localizedDescription }
        defer { Task { await refresh([id]) } }
        do {
            try await cli.checked(["ai", "--provider", id] + args + ["--json"])
            return nil
        } catch {
            return error.localizedDescription
        }
    }
}
