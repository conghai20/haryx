import Foundation
import HaryXCore
import Observation

/// The second brain through `haryx brain …`: the app never runs git itself. Reads the status on the
/// page and the panel (every 30 s while either is on screen) and on the app's refresh tick, so the
/// notifications fire with both closed. A failed action's message is shown inline on the page.
@MainActor @Observable
final class BrainModel {
    enum Action { case setUp, sync, open, pause, schedule, agents, wecoap, token, move, disconnect, chooseSignIn, connect, disconnectService, runHere, workflow }

    /// nil until first read, or on a cswap backend.
    private(set) var status: BrainStatus?
    private(set) var loadError: String?
    /// The last action's failure; cleared when another action starts.
    var actionError: String?
    /// The action running now. One at a time: every action button waits for it.
    private(set) var running: Action?
    /// For setting up a new Mac: the GitHub sign-ins here and the private repositories the one in
    /// use reaches. nil until read (or when GitHub could not be asked).
    private(set) var signIns: BrainSignIns?
    private(set) var repos: BrainRepos?
    /// The vault's workflows; nil until read.
    private(set) var workflows: BrainWorkflows?
    /// Why the last list read failed; nil once one succeeds.
    private(set) var workflowsError: String?
    /// Why the last workflow action (add, apply, remove, delete) failed: shown under the workflows,
    /// not in the Sync section where `actionError` goes.
    var workflowActionError: String?
    /// The workflow running now with an agent (Run now), one at a time; nil when none.
    private(set) var workflowRun: WorkflowRun?
    /// How the last Run now ended, shown under its row until the next one starts.
    private(set) var workflowRunOutcome: WorkflowRunOutcome?

    struct WorkflowRun { let name: String; let provider: String; let startedAt: Date; let task: Task<Void, Never> }
    struct WorkflowRunOutcome: Equatable { let name: String; let text: String; let failed: Bool }

    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }
    @ObservationIgnored var notify: (Notice) -> Void = { _ in }
    private var cli: CSwapCLI? { cliProvider().flatMap { $0.flavor == .haryx ? $0 : nil } }

    static let pollSeconds = 30
    /// `brain auth --wecoap` waits up to 5 minutes for the browser; a little past that, stop it.
    static let wecoapTimeout: Duration = .seconds(330)

    // MARK: reading

    func reload() async {
        guard let cli else { status = nil; return }
        switch await cli.reply(BrainStatus.self, ["brain", "status", "--json"]) {
        case .success(let s): apply(s)
        case .failure(let f): loadError = f.message
        }
    }

    /// Reads now and every 30 s until the calling view's task is cancelled (it left the screen).
    func poll() async {
        while !Task.isCancelled {
            await reload()
            try? await Task.sleep(for: .seconds(Self.pollSeconds))
        }
    }

    private func apply(_ s: BrainStatus) {
        status = s
        loadError = nil
        let (notices, memory) = NotificationRules.brain(s, memory: Self.savedMemory)
        if memory != Self.savedMemory { Self.savedMemory = memory }
        notices.forEach(notify)
    }

    private static var savedMemory: BrainNoticeMemory {
        get {
            Prefs.d.data(forKey: Prefs.brainNotified)
                .flatMap { try? JSONDecoder().decode(BrainNoticeMemory.self, from: $0) } ?? BrainNoticeMemory()
        }
        set { Prefs.d.set(try? JSONEncoder().encode(newValue), forKey: Prefs.brainNotified) }
    }

    // MARK: actions

    func setUp(folder: String, repo: String?) async {
        var args = ["brain", "init", folder]
        if let repo, !repo.isEmpty {
            guard Brain.validRepo(repo) else {
                actionError = "That is not a repository: give owner/name or an https:// URL."
                return
            }
            args += ["--repo", repo.trimmingCharacters(in: .whitespaces)]
        }
        await runStatus(.setUp, args + ["--json"])
    }

    /// Point this Mac at another folder for the vault: an empty one, or a copy of it.
    func move(to folder: String) async { await runStatus(.move, ["brain", "move", folder, "--json"]) }

    /// Stop syncing here; the notes stay in their folder.
    func disconnect() async { await runStatus(.disconnect, ["brain", "disconnect", "--json"]) }

    /// A failed sync still prints the status (with its error), so the page shows that, not a line.
    func syncNow() async { await runStatus(.sync, ["brain", "sync", "--json"]) }

    func open() async { await perform(.open, BrainOpenReply.self, ["brain", "open", "--json"]) }
    func setPaused(_ paused: Bool) async { await perform(.pause, OKReply.self, ["brain", paused ? "pause" : "resume", "--json"]) }
    func setSchedule(_ on: Bool) async { await perform(.schedule, OKReply.self, ["brain", "schedule", on ? "on" : "off", "--json"]) }
    func setAgents(_ on: Bool) async { await perform(.agents, OKReply.self, ["brain", "agents", on ? "on" : "off", "--json"]) }

    /// The token goes on stdin, never in argv (where `ps` shows it to every user on the Mac).
    func useToken(_ token: String) async {
        await perform(.token, OKReply.self, ["brain", "auth", "--token", "-", "--json"], stdin: token)
        await syncAfterSignIn()
    }

    /// Once git has a way in, sync at once on a set-up Mac, so a sign-in error clears now and not
    /// at the next background sync.
    private func syncAfterSignIn() async {
        guard actionError == nil, status?.configured == true else { return }
        await syncNow()
    }

    /// Opens the browser to link GitHub to the WeCoAp sign-in. The CLI prints a browser event line
    /// first, then its answer; only the answer is read.
    func signInWithWeCoAp() async {
        guard let cli else { actionError = CLIError.notFound.localizedDescription; return }
        start(.wecoap)
        defer { running = nil }
        do {
            let r = try await cli.run(["brain", "auth", "--wecoap", "--json"], timeout: Self.wecoapTimeout)
            let reply = HaryXFailure.decode(OKReply.self, stdout: Brain.lastLine(r.stdout), status: r.status, stderr: r.stderr)
            if case .failure(let f) = reply { actionError = f.message }
        } catch {
            actionError = error.localizedDescription
        }
        await reload()
        await syncAfterSignIn()
    }

    /// Reads the sign-ins and the repositories for the setup page. Asks GitHub, so only on that page.
    func loadChoices() async {
        guard let cli else { return }
        if case .success(let list) = await cli.reply(BrainSignIns.self, ["brain", "auth", "--list", "--json"]) {
            signIns = list
        }
        guard status?.auth != "none" else { repos = nil; return }
        switch await cli.reply(BrainRepos.self, ["brain", "repos", "--json"]) {
        case .success(let r): repos = r
        case .failure: repos = nil
        }
    }

    /// git uses only `way` on this Mac from now on (`auto`: the first that works).
    func chooseSignIn(_ way: String) async {
        await perform(.chooseSignIn, OKReply.self, ["brain", "auth", "--use", way, "--json"])
        await loadChoices()
        await syncAfterSignIn()
    }

    /// Connects Notion with its root page's link. The token goes on stdin.
    func connect(_ service: BrainConnection.Service, token: String, root: String?) async {
        var args = ["brain", service.rawValue, "connect", "--token", "-"]
        if let root, !root.isEmpty { args += ["--root", root] }
        await perform(.connect, OKReply.self, args + ["--json"], stdin: token)
        if actionError == nil { await syncNow() }
    }

    func disconnect(_ service: BrainConnection.Service) async {
        await perform(.disconnectService, OKReply.self, ["brain", service.rawValue, "disconnect", "--json"])
    }

    func runHere(_ service: BrainConnection.Service) async {
        await perform(.runHere, OKReply.self, ["brain", service.rawValue, "run-here", "--json"])
        if actionError == nil { await syncNow() }
    }

    // MARK: workflows

    /// Reads the list; a failure here is not an action's, so it leaves the page's error alone.
    func loadWorkflows() async {
        guard let cli else { return }
        switch await cli.reply(BrainWorkflows.self, ["brain", "workflow", "list", "--json"]) {
        case .success(let list):
            workflows = list
            workflowsError = nil
        case .failure(let failure):
            workflowsError = failure.message
        }
    }

    func addPreset(_ name: String) async { await workflowAction(OKReply.self, ["add", name]) }

    /// `sha` is the text the user was shown; the CLI refuses when the vault file changed since.
    func applyWorkflow(_ name: String, sha: String) async -> Bool {
        await workflowAction(OKReply.self, ["apply", name, "--sha", sha, "--yes"])
    }

    func removeWorkflow(_ name: String, delete: Bool) async {
        await workflowAction(OKReply.self, ["remove", name] + (delete ? ["--delete"] : []))
    }

    /// Runs the provider in the vault; cancelling the calling task ends the CLI. Not an action
    /// (the page stays usable), so errors come back to the sheet instead of `actionError`.
    func generateWorkflow(provider: String, name: String, description: String, replace: Bool) async -> Result<BrainWorkflowGenerated, HaryXFailure> {
        guard let cli else { return .failure(HaryXFailure(code: "unexpected", message: CLIError.notFound.localizedDescription)) }
        let args = ["brain", "workflow", "generate", "--provider", provider, "--name", name]
            + (replace ? ["--replace"] : []) + ["--json", "--", description]
        let result = await cli.reply(BrainWorkflowGenerated.self, args, cancellable: true)
        await loadWorkflows()
        return result
    }

    /// Runs an applied workflow now, read-only (up to 10 minutes). Not an action: the page stays
    /// usable. `provider` nil uses the schedule's. Cancelling it ends the CLI.
    func runWorkflow(_ name: String, provider: String?, providerTitle: String) {
        guard workflowRun == nil else { return }
        workflowRunOutcome = nil
        let task = Task { [weak self] in
            guard let self else { return }
            let outcome = await self.runWorkflowCLI(name, provider: provider)
            if !Task.isCancelled { self.workflowRunOutcome = outcome }
            self.workflowRun = nil
            await self.loadWorkflows()
        }
        workflowRun = WorkflowRun(name: name, provider: providerTitle, startedAt: Date(), task: task)
    }

    func cancelWorkflowRun() { workflowRun?.task.cancel() }

    private func runWorkflowCLI(_ name: String, provider: String?) async -> WorkflowRunOutcome {
        guard let cli else { return WorkflowRunOutcome(name: name, text: CLIError.notFound.localizedDescription, failed: true) }
        let args = ["brain", "workflow", "run", name] + (provider.map { ["--provider", $0] } ?? []) + ["--json"]
        switch await cli.reply(BrainWorkflowRan.self, args, cancellable: true) {
        case .success(let r): return WorkflowRunOutcome(name: name, text: BrainWorkflowSchedule.savedLine(r.note), failed: false)
        case .failure(let f): return WorkflowRunOutcome(name: name, text: f.message, failed: true)
        }
    }

    /// Sets or clears when a workflow runs by itself here. True when the CLI took it.
    func scheduleWorkflow(_ name: String, _ choice: BrainWorkflowSchedule.Choice) async -> Bool {
        await workflowAction(BrainWorkflowScheduled.self, BrainWorkflowSchedule.args(name, choice))
    }

    func discardWorkflow(_ name: String) async { await workflowAction(OKReply.self, ["remove", name, "--delete"]) }

    func workflowDiff(_ name: String) async -> Result<String, HaryXFailure> {
        guard let cli else { return .failure(HaryXFailure(code: "unexpected", message: CLIError.notFound.localizedDescription)) }
        return await cli.reply(BrainWorkflowDiff.self, ["brain", "workflow", "diff", name, "--json"]).map(\.diff)
    }

    /// True when the command succeeded. The list is read again either way.
    @discardableResult
    private func workflowAction<T: Decodable>(_ type: T.Type, _ args: [String]) async -> Bool {
        guard let cli else { workflowActionError = CLIError.notFound.localizedDescription; return false }
        start(.workflow)
        workflowActionError = nil
        defer { running = nil }
        var ok = true
        if case .failure(let f) = await cli.reply(T.self, ["brain", "workflow"] + args + ["--json"]) { workflowActionError = f.message; ok = false }
        await loadWorkflows()
        return ok
    }

    private func start(_ action: Action) {
        running = action
        actionError = nil
    }

    private func runStatus(_ action: Action, _ args: [String]) async {
        guard let cli else { actionError = CLIError.notFound.localizedDescription; return }
        start(action)
        defer { running = nil }
        switch await cli.reply(BrainStatus.self, args) {
        case .success(let s): apply(s)
        case .failure(let f): actionError = f.message
        }
    }

    private func perform<T: Decodable>(_ action: Action, _ type: T.Type, _ args: [String], stdin: String? = nil) async {
        guard let cli else { actionError = CLIError.notFound.localizedDescription; return }
        start(action)
        defer { running = nil }
        if case .failure(let f) = await cli.reply(T.self, args, stdin: stdin) { actionError = f.message }
        await reload()
    }
}
