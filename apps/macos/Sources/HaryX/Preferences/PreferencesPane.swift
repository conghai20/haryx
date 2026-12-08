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
            ProvidersSection()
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

/// Which AI tools the AI pages and the menu bar panel show. Display only: a hidden provider's
/// auto-switch still runs. Synced as `providers.hidden`.
private struct ProvidersSection: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        Section {
            ForEach(Feed.order, id: \.self) { id in
                Toggle(isOn: Binding(get: { !store.feed.hidden.contains(id) }, set: { store.feed.setShown(id, $0) })) {
                    Label { Text("Show \(store.providerName(id))") } icon: { ProviderLogo(provider: id, size: 14) }
                }
            }
        } header: {
            Text("Providers")
        } footer: {
            Text("A provider shows once it has an account. Hiding one only hides it here, in the dashboard and the menu bar panel: its accounts, and its auto-switch, keep working.")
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
            showOverride = !cswapPath.isEmpty
        }
    }

    /// Whether `haryx` in a new terminal runs the copy inside HaryX.app; the path itself is shown above.
    @ViewBuilder private var installRow: some View {
        switch store.cliState {
        case .active(let path):
            LabeledContent("Terminal command") {
                HStack {
                    Text("On PATH").foregroundStyle(.secondary).help(path)
                    Button("Remove") { store.removeCLI(at: path) }
                }
            }
        case .inactive(let runs):
            LabeledContent("Terminal command") {
                HStack {
                    Text(runs.map { "Runs \(($0 as NSString).abbreviatingWithTildeInPath)" } ?? "Not on PATH")
                        .foregroundStyle(.secondary).lineLimit(1).truncationMode(.head)
                        .help(runs.map { "A new terminal runs \($0), not the haryx inside HaryX." } ?? "")
                    Button(runs == nil ? "Install" : "Use HaryX's") { store.installCLI() }
                        .help("Links it into ~/.local/bin and puts that folder first on your PATH. No password needed.")
                }
            }
        case .notBundled:
            LabeledContent("Terminal command", value: "Not in this build")
                .help("This build has no bundled haryx; install it with Homebrew, npm, pip or cargo.")
        }
    }
}
