import AppKit
import HaryXCore

/// Grok, GitHub Copilot, Zed and Kiro: providers with no store of their own. Their accounts come from the
/// feed; every action is `haryx ai --provider <id> …` (`FeedStore.runRaw`). Same rules and words as
/// the Windows app (`SwapProviders`).
extension AppStore {
    /// Add an account, or sign a signed-out one in again (the CLI keeps one slot per identity): the
    /// tool's own sign-in in the sign-in window. Grok and Copilot run `grok login` / `copilot login`
    /// there; Zed and Kiro open and HaryX waits for the sign-in, after saying so (it quits and reopens
    /// the app first if it is open). The same steps and words as the Windows app.
    func signInSwap(_ id: String, again account: Feed.Account? = nil) {
        guard let cli else { return flash(CLIError.notFound.localizedDescription, error: true) }
        var args = ["ai", "--provider", id] + (account.map { ["login", String($0.num)] } ?? ["add"])
        if SwapProviders.appSignIn.contains(id) {
            guard Self.confirmAppAdd(id) else { return }
            if Self.isAppRunning(id) { args.append("--reopen") }
        }
        let name = providerName(id)
        let title = account.map { "Sign In to \(name) Again (\($0.label))" } ?? "Add \(name) Account"
        let session = LoginSession(title: title, identityKey: nil, kind: .swapSignIn(id))
        startInWindow(session, cli.executable, args) { [weak self] _ in
            await self?.feed.refresh([id])
        }
    }

    /// `add-key -`: a Grok API key on stdin. Returns the CLI's error, or nil.
    func addSwapKey(_ id: String, key: String, alias: String) async -> String? {
        let trimmed = alias.trimmingCharacters(in: .whitespaces)
        var args = ["add-key", "-"]
        if !trimmed.isEmpty { args += ["--alias", trimmed] }
        let outcome = await feed.runRaw(id, args, stdin: key + "\n")
        await feed.refresh([id])
        switch outcome {
        case .failure(let error): return error.localizedDescription
        case .success(let r): return r.status == 0 ? nil : CSwapCLI.errorMessage(r)
        }
    }

    /// `switch N`; with the tool's app open (Zed), asks to quit it and runs again with `--reopen`.
    func switchSwap(_ a: Feed.Account, reopen: Bool = false) async {
        let args = ["switch", String(a.num)] + (reopen ? ["--reopen"] : [])
        let outcome = await feed.runRaw(a.provider, args)
        switch outcome {
        case .failure(let error):
            await feed.refresh([a.provider])
            flash(error.localizedDescription, error: true)
        case .success(let r) where r.status == 0:
            await feed.refresh([a.provider])
            let done = try? CSwapJSON.decoder.decode(SwapProviders.Switched.self, from: r.stdout)
            let note = SwapProviders.runningSessionsNote(provider: a.provider, account: a.label,
                                                         running: done?.runningCli.count ?? 0)
            flash(["\(providerName(a.provider)) now uses \(a.label).", note].compactMap { $0 }.joined(separator: " "))
        case .success(let r):
            if !reopen, let running = SwapProviders.AppRunning.parse(r.stdout) {
                guard Self.confirmQuit(running) else { return }
                return await switchSwap(a, reopen: true)
            }
            await feed.refresh([a.provider])
            flash(CSwapCLI.errorMessage(r), error: true)
        }
    }

    /// `auto on|off` and `--threshold N` (50–100).
    func setSwapAuto(_ id: String, on: Bool? = nil, threshold: Double? = nil) async {
        var args = ["auto"]
        if let on { args.append(on ? "on" : "off") }
        if let threshold { args += ["--threshold", ThresholdRule.figure(ThresholdRule.swap.clamped(threshold))] }
        if let error = await feed.run(id, args) { flash(error, error: true) }
    }

    /// The auto-switch policy the feed last read; off at 95% before the first read.
    func swapAuto(_ id: String) -> Feed.AutoSwitch {
        feed.providers[id]?.autoSwitch ?? Feed.AutoSwitch(on: false, threshold: SwapProviders.defaultThreshold)
    }

    /// `doctor --json`'s warnings for this provider (Copilot: GH_TOKEN wins over the saved sign-in).
    func swapWarnings(_ id: String) -> [String] { claudeSetup?.warnings(for: id) ?? [] }

    private static func isAppRunning(_ id: String) -> Bool {
        guard let bundle = SwapProviders.bundleId(id) else { return false }
        return !NSRunningApplication.runningApplications(withBundleIdentifier: bundle).isEmpty
    }

    /// "Quit Zed to switch? It reopens on the new account."
    private static func confirmQuit(_ running: SwapProviders.AppRunning) -> Bool {
        confirm(running.question, running.detail, button: SwapProviders.AppRunning.quitButton)
    }

    /// "Sign in in Zed, then come back": an app's Add says what happens before it quits or opens it.
    private static func confirmAppAdd(_ id: String) -> Bool {
        confirm(SwapProviders.appAddTitle(id), SwapProviders.appAddMessage(id), button: SwapProviders.appAddButton(id))
    }

    private static func confirm(_ title: String, _ text: String, button: String) -> Bool {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = text
        alert.addButton(withTitle: button)
        alert.addButton(withTitle: "Cancel")
        NSApp.activate()
        return alert.runModal() == .alertFirstButtonReturn
    }
}
