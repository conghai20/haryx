import Foundation
import HaryXCore

extension AppStore {
    /// Codex lists feed the same notifier and widget as Claude's; a repair says what it did.
    func wireCodex() {
        codex.cliProvider = { [weak self] in self?.cli }
        codex.onList = { [weak self] previous, current in
            guard let self else { return }
            notifier.handle(NotificationRules.codex(previous: previous, current: current), scope: .codex)
            publishCodexWidget(current)
        }
        codex.onRepair = { [weak self] message in
            guard let self else { return }
            notifier.post(Notice(key: "repair:codex:\(Date().timeIntervalSince1970)", category: .switched,
                                 title: "Codex switched back", body: message))
            flash(message)
        }
    }

    /// Codex's ChatGPT sign-in in the sign-in window: `codex login` in a staging home (the live
    /// sign-in is left alone). `again` signs a signed-out account in again, into its own slot.
    func signInCodex(again account: Codex.Account? = nil, deviceCode: Bool = false) {
        guard let cli else { return flash(CLIError.notFound.localizedDescription, error: true) }
        let title = account.map { "Sign In to Codex Again (\($0.displayName))" } ?? "Add Codex Account"
        var args = ["ai", "--provider", "codex", "add"]
        if let account { args += ["--again", String(account.num)] }
        if deviceCode { args.append("--device") }
        startInWindow(LoginSession(title: title, identityKey: account?.identityKey), cli.executable, args) { [weak self] finished in
            if case .succeeded(let message) = finished.state { self?.flash(message) }
            await self?.codex.reloadList()
        }
    }

    /// `haryx ai --provider codex run N` in a terminal, in `folder`: switches, then starts codex.
    func runCodex(_ account: Codex.Account, folder: String) {
        guard let cli else { return flash(CLIError.notFound.localizedDescription, error: true) }
        openTerminal(command: "\(shellQuote(cli.executable.path)) ai --provider codex run \(account.num)", folder: folder)
    }

    /// `haryx ai --provider codex handoff <session> N` in a terminal: switches to that account, then
    /// `codex resume <session>`. Runs in the session's folder when it still exists.
    func continueCodexSession(_ session: String, on account: Codex.Account, folder: String? = nil) {
        guard let cli else { return flash(CLIError.notFound.localizedDescription, error: true) }
        let id = session.trimmingCharacters(in: .whitespacesAndNewlines)
        guard Codex.isSessionId(id) else { return flash("That isn't a Codex session id.", error: true) }
        let dir = folder.flatMap { FileManager.default.fileExists(atPath: $0) ? $0 : nil }
        openTerminal(command: "\(shellQuote(cli.executable.path)) ai --provider codex handoff \(shellQuote(id)) \(account.num)",
                     folder: dir)
    }
}
