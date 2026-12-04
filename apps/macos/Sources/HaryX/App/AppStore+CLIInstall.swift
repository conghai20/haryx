import AppKit
import HaryXCore

/// Installing the bundled `haryx` command (DMG builds): offered once on first launch, and from
/// Preferences any time. Installing links it into ~/.local/bin and, when a new terminal would run
/// another `haryx` or none, puts that folder first on the PATH in the shell's startup file.
extension AppStore {
    var cliState: CLIInstaller.State { CLIInstaller.current.state(shellPath: shellPath) }

    /// Ask once, on the first launch of a build that carries the CLI that a terminal does not run.
    func offerCLIInstallIfNeeded() {
        guard case .inactive(let runs) = cliState, !Prefs.d.bool(forKey: Prefs.cliInstallOffered) else { return }
        Prefs.d.set(true, forKey: Prefs.cliInstallOffered)
        let alert = NSAlert()
        alert.messageText = "Install the haryx command?"
        let other = runs.map { " Your terminal runs \(($0 as NSString).abbreviatingWithTildeInPath) now; it stays installed, behind HaryX's." } ?? ""
        alert.informativeText = """
            HaryX includes the haryx command-line tool (accounts, usage, setup profiles). Install links it \
            into ~/.local/bin and adds that folder to your PATH, so any new terminal runs it. No password \
            needed, and updating HaryX updates the command too.\(other) You can remove it in Preferences.
            """
        alert.addButton(withTitle: "Install")
        alert.addButton(withTitle: "Not Now")
        NSApp.activate()
        if alert.runModal() == .alertFirstButtonReturn { installCLI() }
    }

    /// Link the bundled CLI at ~/.local/bin and, if a new terminal still would not run it, add that
    /// folder to the front of the PATH in the shell's startup file.
    func installCLI() {
        let installer = CLIInstaller.current
        do {
            try installer.installLink()
        } catch {
            flash("Could not install haryx: \(error.localizedDescription)", error: true)
            return
        }
        relocateCLI()
        if case .active = cliState {
            flash("Installed haryx in ~/.local/bin.")
            return
        }
        guard let profile = ShellProfile.current else {
            flash("Installed haryx in ~/.local/bin. Add that folder to the front of your shell's PATH to use it.")
            return
        }
        do {
            try profile.apply(true)
        } catch {
            flash("Installed haryx in ~/.local/bin, but could not add it to your PATH: \(error.localizedDescription)", error: true)
            return
        }
        flash("Installed haryx and added ~/.local/bin to your PATH in \((profile.file as NSString).abbreviatingWithTildeInPath). Open a new terminal to use it.")
        rereadShellPath()
    }

    /// Remove the link a terminal runs, and HaryX's PATH block with the per-user one.
    func removeCLI(at path: String) {
        let installer = CLIInstaller.current
        do {
            if path == CLIInstaller.systemLink {
                try runAsAdmin(installer.adminRemoveCommand(at: path))
            } else {
                try installer.removeLink(at: path)
                try ShellProfile.current?.apply(false)
            }
            relocateCLI()
            flash("Removed the haryx command from \((path as NSString).deletingLastPathComponent)")
        } catch AdminError.cancelled {
        } catch {
            flash("Could not remove haryx: \(error.localizedDescription)", error: true)
        }
        rereadShellPath()
    }

    /// The login shell's PATH after its startup file changed; a shell launch, so off the main thread.
    private func rereadShellPath() {
        Task.detached(priority: .userInitiated) {
            let path = CSwapCLI.readLoginShellPath()
            await MainActor.run { self.shellPath = path }
        }
    }

    enum AdminError: LocalizedError {
        case cancelled
        case failed(String)
        var errorDescription: String? {
            switch self {
            case .cancelled: "Cancelled"
            case .failed(let message): message
            }
        }
    }

    /// Run a fixed shell command (paths quoted by CLIInstaller) with the macOS admin prompt.
    private func runAsAdmin(_ command: String) throws {
        let escaped = command.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")
        let script = NSAppleScript(source: "do shell script \"\(escaped)\" with administrator privileges")
        var error: NSDictionary?
        script?.executeAndReturnError(&error)
        guard let error else { return }
        if (error[NSAppleScript.errorNumber] as? Int) == -128 { throw AdminError.cancelled }
        throw AdminError.failed(error[NSAppleScript.errorMessage] as? String ?? "Unknown error")
    }
}
