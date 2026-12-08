import Foundation
import HaryXCore
import Observation
import OSLog

/// AI › Accounts and Usage while the sidebar's provider is Codex: `haryx ai --provider codex …`.
/// Kept apart from `AppStore` so no Claude call has to carry a provider. Keys go in on stdin only.
///
/// Repair: a running Codex session can write the old account's refreshed sign-in back after a
/// switch. HaryX runs `repair` before every list (on open, on each poll) and whenever
/// `$CODEX_HOME/auth.json` changes, and says so when it put the active account back.
@MainActor @Observable
final class CodexStore {
    enum Grouping: String, CaseIterable, Identifiable {
        case account, model, project, day
        var id: String { rawValue }
        var title: String { rawValue.capitalized }
    }

    enum Range: String, CaseIterable, Identifiable {
        case week = "7d", month = "30d", all = "all"
        var id: String { rawValue }
        var title: String {
            switch self {
            case .week: "7 days"
            case .month: "30 days"
            case .all: "All"
            }
        }
    }

    /// nil until the first list read.
    private(set) var accounts: [Codex.Account]?
    private(set) var doctor: Codex.Doctor?
    private(set) var auto: Codex.AutoSwitch?
    /// The last failed command's message (the CLI's stderr), shown inline.
    private(set) var error: String?
    /// What the last switch warned about: Codex sessions already running stay on the old account.
    private(set) var warning: String?
    /// Codex is signed in as an account HaryX doesn't know (`repair` result `unknown`).
    private(set) var unknownSignIn: String?
    private(set) var busy = false
    /// `sessions --json`: recent Codex sessions; nil until the first read.
    private(set) var sessions: [Codex.Session]?

    var grouping: Grouping = .account
    var range: Range = .week
    private(set) var report: UsageHistory.Report?
    private(set) var usageError: String?
    private(set) var usageLoading = false

    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }
    /// Each list read: the previous accounts and the new ones (notifications, the widget).
    @ObservationIgnored var onList: (_ previous: [Codex.Account], _ current: [Codex.Account]) -> Void = { _, _ in }
    /// A repair put the active account back: the plan's message, for a notification.
    @ObservationIgnored var onRepair: (_ message: String) -> Void = { _ in }

    @ObservationIgnored private var watcher: DispatchSourceFileSystemObject?
    @ObservationIgnored private var watchedHome: String?
    @ObservationIgnored private var pendingRepair: Task<Void, Never>?
    /// `auth.json`'s mtime after HaryX's own last repair and list, so its own writes cause no loop.
    @ObservationIgnored private var seenAuthMTime: Date?
    @ObservationIgnored private let log = Logger(subsystem: "dev.haryx.app", category: "codex")

    private static let base = ["ai", "--provider", "codex"]
    /// How many recent sessions the pane lists.
    private static let sessionLimit = 10
    /// File events come in bursts (temp file, rename, lock): wait for the last one.
    private static let watchDebounce: Duration = .seconds(1)

    /// Only haryx has Codex accounts; the legacy cswap backend has no `--provider`.
    private func haryx() throws -> CSwapCLI {
        guard let cli = cliProvider() else { throw CLIError.notFound }
        guard cli.flavor == .haryx else {
            throw CLIError.failed(command: "ai --provider codex", message: "Codex accounts need the haryx command.")
        }
        return cli
    }

    private func call<T: Decodable>(_ type: T.Type, _ args: [String], stdin: String? = nil) async throws -> T {
        let cli = try haryx()
        let full = Self.base + args + ["--json"]
        let text = try await cli.checked(full, stdin: stdin)
        do {
            return try Codex.decode(T.self, Data(text.utf8))
        } catch {
            throw CLIError.decode(command: full.joined(separator: " "), message: "\(error)")
        }
    }

    // MARK: accounts

    /// Once at launch: read the accounts and start watching Codex's sign-in file.
    func start() async {
        await load()
        watchLiveSignIn()
    }

    /// The list, `doctor` and auto-switch, as the Accounts pane opens.
    func load() async {
        async let list: Void = reloadList()
        async let check: Void = checkInstall()
        async let settings: Void = reloadAuto()
        async let recent: Void = reloadSessions()
        _ = await (list, check, settings, recent)
    }

    /// Each app poll: only once there is a Codex account (the list reads limits over the network).
    func poll() async {
        guard let accounts, !accounts.isEmpty else { return }
        await reloadList()
        if sessions != nil { await reloadSessions() } // only once the pane has shown them
        if watcher == nil { watchLiveSignIn() } // CODEX_HOME may have appeared since launch
    }

    /// `repair`, then `list`: `list --json` repairs silently, so the repair runs first to report it.
    func reloadList() async {
        await repair()
        do {
            let list = try await call(Codex.List.self, ["list"])
            let previous = accounts ?? []
            accounts = list.accounts
            error = nil
            onList(previous, list.accounts)
            seenAuthMTime = Self.authMTime()
        } catch {
            if accounts == nil { accounts = [] }
            self.error = error.localizedDescription
        }
    }

    /// `repair --json`; a failure is logged only (the list right after says what is wrong).
    func repair() async {
        do {
            let result = try await call(Codex.RepairEnvelope.self, ["repair"]).repair
            switch result {
            case .reinstalled:
                if let message = result.message(accounts: accounts ?? []) { onRepair(message) }
                unknownSignIn = nil
            case .unknown(let email):
                unknownSignIn = result.message(accounts: accounts ?? []) ?? email
            case .clean, .adopted, .idle, .other:
                unknownSignIn = nil
            }
        } catch {
            log.error("codex repair failed: \(error.localizedDescription)")
        }
    }

    /// A failed doctor leaves no banner: the list's own error already says what is wrong.
    func checkInstall() async {
        doctor = try? await call(Codex.Doctor.self, ["doctor"])
    }

    /// A failed read keeps the last sessions; the list's own error says what is wrong.
    func reloadSessions() async {
        do {
            sessions = try await call(Codex.Sessions.self, ["sessions", "--limit", String(Self.sessionLimit)]).sessions
        } catch {
            log.error("codex sessions failed: \(error.localizedDescription, privacy: .public)")
            if sessions == nil { sessions = [] }
        }
    }

    func reloadAuto() async {
        auto = try? await call(Codex.AutoSwitch.self, ["auto"])
    }

    func setAutoSwitch(_ on: Bool) async {
        do {
            auto = try await call(Codex.AutoSwitch.self, ["auto", on ? "on" : "off"])
        } catch {
            self.error = error.localizedDescription
        }
    }

    func addKey(_ key: String, alias: String) async -> Bool {
        await mutate(Codex.Saved.self, ["add-key", "-"] + Self.aliasArgs(alias), stdin: key + "\n")
    }

    /// `import`: save the sign-in Codex uses now (the one HaryX didn't know).
    func importCurrent(alias: String = "") async -> Bool {
        let ok = await mutate(Codex.Saved.self, ["import"] + Self.aliasArgs(alias))
        if ok { unknownSignIn = nil }
        return ok
    }

    /// Switch, keeping the CLI's running-Codex warning to show beside the cards.
    func switchTo(_ account: Codex.Account) async {
        busy = true
        defer { busy = false }
        do {
            let result = try await call(Codex.SwitchResult.self, ["switch", String(account.num)])
            warning = result.warning
            await reloadList()
        } catch {
            warning = nil
            self.error = error.localizedDescription
        }
    }

    func dismissWarning() { warning = nil }

    /// An empty name clears the alias.
    func rename(_ account: Codex.Account, to name: String) async -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        return await mutate(Codex.Saved.self, ["alias", String(account.num)] + (trimmed.isEmpty ? ["--unset"] : [trimmed]))
    }

    func remove(_ account: Codex.Account) async {
        await mutate(Codex.Removed.self, ["remove", String(account.num)])
    }

    private static func aliasArgs(_ alias: String) -> [String] {
        let trimmed = alias.trimmingCharacters(in: .whitespaces)
        return trimmed.isEmpty ? [] : ["--alias", trimmed]
    }

    /// Runs one change, then re-reads the list (the source of truth for which account is active).
    @discardableResult
    private func mutate<T: Decodable>(_ type: T.Type, _ args: [String], stdin: String? = nil) async -> Bool {
        busy = true
        defer { busy = false }
        do {
            _ = try await call(T.self, args, stdin: stdin)
            warning = nil
            await reloadList()
            return true
        } catch {
            self.error = error.localizedDescription
            return false
        }
    }

    // MARK: live sign-in watcher

    /// Watches `$CODEX_HOME` (default `~/.codex`): Codex replaces `auth.json` by rename, so the
    /// directory, not the file, sees every write. Each burst runs one repair and list.
    func watchLiveSignIn() {
        let home = Codex.home()
        guard watcher == nil || watchedHome != home else { return }
        watcher?.cancel()
        watcher = nil
        let fd = open(home, O_EVTONLY)
        guard fd >= 0 else { return } // no Codex home yet: `poll` tries again
        let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: [.write, .delete, .rename],
                                                               queue: .main)
        source.setEventHandler { [weak self, weak source] in
            MainActor.assumeIsolated {
                guard let self else { return }
                if let events = source?.data, !events.isDisjoint(with: [.delete, .rename]) {
                    // The home itself went away or moved: watch it again at the next poll.
                    self.watcher?.cancel()
                    self.watcher = nil
                    return
                }
                self.scheduleRepair()
            }
        }
        source.setCancelHandler { close(fd) }
        source.resume()
        watcher = source
        watchedHome = home
    }

    private static func authMTime() -> Date? {
        let path = (Codex.home() as NSString).appendingPathComponent("auth.json")
        return (try? FileManager.default.attributesOfItem(atPath: path))?[.modificationDate] as? Date
    }

    private func scheduleRepair() {
        guard let accounts, !accounts.isEmpty else { return }
        pendingRepair?.cancel()
        pendingRepair = Task { [weak self] in
            try? await Task.sleep(for: Self.watchDebounce)
            guard !Task.isCancelled, let self, !self.busy, Self.authMTime() != self.seenAuthMTime else { return }
            await self.reloadList()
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

    /// "1. home" for an account number; nil when the account is gone.
    func name(_ num: Int) -> String? {
        accounts?.first { $0.num == num }.map { "\($0.num). \($0.displayName)" }
    }
}
