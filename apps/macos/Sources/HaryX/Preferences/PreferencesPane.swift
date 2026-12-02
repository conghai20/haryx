import HaryXCore
import ServiceManagement
import SwiftUI

/// HaryX › App Preferences: the app itself, as on Windows. Starting at login and its look, the menu
/// bar, and the haryx command (which one runs, the terminal command, upgrade, data folder, log, and
/// the CLI's own look and update settings). Everything about AI accounts is in AI Settings.
struct PreferencesPane: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Prefs.theme) private var theme = AppTheme.system.rawValue
    @State private var launchAtLogin = SMAppService.mainApp.status == .enabled
    @State private var unsaved: Set<String> = []

    var body: some View {
        Form {
            Section("General") {
                Toggle("Launch at login", isOn: $launchAtLogin)
                    .onChange(of: launchAtLogin) { _, on in setLaunchAtLogin(on) }
                Picker("Theme", selection: $theme) {
                    ForEach(AppTheme.allCases) { Text($0.title).tag($0.rawValue) }
                }
                .onChange(of: theme) { AppTheme.applySaved() }
            }
            MenuBarSection()
            CommandLineSection(unsaved: $unsaved)
        }
        .formStyle(.grouped)
        .paneFrame()
        .overlay(alignment: .bottomTrailing) { UnsavedConfigNotice(keys: unsaved) }
        .animation(.default, value: unsaved)
    }

    private func setLaunchAtLogin(_ on: Bool) {
        do {
            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
        } catch {
            store.flash("Launch at login: \(error.localizedDescription)", error: true)
            launchAtLogin = SMAppService.mainApp.status == .enabled
        }
    }
}

/// How often usage is read and what the menu bar item shows.
private struct MenuBarSection: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Prefs.refreshSeconds) private var refreshSeconds = 60.0
    @AppStorage(Prefs.menuBarPercent) private var menuBarPercent = true

    var body: some View {
        Section("Menu bar") {
            Picker("Refresh usage every", selection: $refreshSeconds) {
                Text("30 seconds").tag(30.0)
                Text("1 minute").tag(60.0)
                Text("2 minutes").tag(120.0)
                Text("5 minutes").tag(300.0)
            }
            Toggle("Show 5-hour % in the menu bar", isOn: $menuBarPercent)
            Toggle("Show animated mascot in the menu bar", isOn: Binding(
                get: { store.menuBarMascot }, set: { store.setMenuBarMascot($0) }))
                .help("Replaces the HaryX mark with the active account's mascot, which walks while Claude runs. Costs a little CPU while it walks.")
        }
    }
}

/// The haryx command, in one place: the one the app runs (its version and path, shown once), whether
/// it's on the PATH as `haryx`, another one to use instead, and the CLI's own settings.
private struct CommandLineSection: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Prefs.cswapPath) private var cswapPath = ""
    @State private var install = CLIInstaller.current.state
    @State private var showOverride = false
    @Binding var unsaved: Set<String>

    private var name: String { store.cli?.flavor.rawValue ?? "haryx" }

    var body: some View {
        Section {
            LabeledContent(store.version.isEmpty ? name : "\(name) \(store.version)") {
                Text(store.cli.map { ($0.executable.path as NSString).abbreviatingWithTildeInPath } ?? "not found")
                    .lineLimit(1).truncationMode(.head)
                    .textSelection(.enabled)
            }
            installRow
            HStack {
                Button("Upgrade \(name)") { Task { await store.upgrade() } }
                    .disabled(store.cli == nil)
                Button("Open Data Folder") { NSWorkspace.shared.open(URL(fileURLWithPath: CSwapCLI.backupRoot)) }
                Button("Show Log") {
                    NSWorkspace.shared.selectFile(CSwapCLI.backupRoot + "/" + CSwapCLI.selectedFlavor.logFileName, inFileViewerRootedAtPath: "")
                }
            }
            Fold(isExpanded: $showOverride) {
                Text("Use another haryx")
            } content: {
                TextField("Path", text: $cswapPath, prompt: Text("Auto-detect"))
                    .onSubmit { store.relocateCLI(); Task { await store.refresh() } }
                Text("Leave blank to use the `haryx` inside HaryX, which updates with the app; without one, `haryx` (then `cswap`) in ~/.local/bin, /opt/homebrew/bin, /usr/local/bin or ~/.cargo/bin.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            ConfigRows(entries: ConfigLayout.groups(store.config).first { $0.title == "Command line" }?.entries ?? [],
                       unsaved: $unsaved)
        } header: { Text("Command line") }
        .onAppear {
            install = CLIInstaller.current.state
            showOverride = !cswapPath.isEmpty
        }
    }

    /// Whether `haryx` in a terminal runs the copy inside HaryX.app; the path itself is shown above.
    @ViewBuilder private var installRow: some View {
        switch install {
        case .linked(let path):
            LabeledContent("Terminal command") {
                HStack {
                    Text("Linked").foregroundStyle(.secondary).help(path)
                    Button("Remove") { store.removeCLI(at: path); install = CLIInstaller.current.state }
                }
            }
        case .otherInstall:
            LabeledContent("Terminal command", value: "Your own install")
        case .notInstalled:
            LabeledContent("Terminal command") {
                HStack {
                    Button("Install in /usr/local/bin…") { store.installCLI(systemWide: true); install = CLIInstaller.current.state }
                    Button("Install for Me Only") { store.installCLI(systemWide: false); install = CLIInstaller.current.state }
                }
            }
        case .notBundled:
            LabeledContent("Terminal command", value: "Not in this build")
                .help("This build has no bundled haryx; install it with Homebrew, npm, pip or cargo.")
        }
    }
}
