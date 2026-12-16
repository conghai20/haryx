import HaryXCore
import SwiftUI

/// The app-side AI settings shown among the CLI's own settings in AI Settings: where terminals open,
/// Claude Desktop following Use, and which notifications post. The menu bar is in App Preferences.

struct TerminalSettingsSection: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Prefs.terminal) private var terminal = TerminalApp.terminal.rawValue
    @AppStorage(Prefs.shell) private var shell = ""
    @AppStorage(Prefs.claudeFolder) private var claudeFolder = CSwapCLI.home

    var body: some View {
        Section("Terminal") {
            Picker("Open terminals in", selection: $terminal) {
                ForEach(TerminalApp.installed) { Text($0.title).tag($0.rawValue) }
            }
            Picker("Shell", selection: $shell) {
                ForEach(ShellChoice.allCases) { Text($0.title).tag($0.rawValue) }
            }
            LabeledContent("Default folder") {
                HStack {
                    Text(claudeFolder == NSHomeDirectory() ? "Home folder" : (claudeFolder as NSString).abbreviatingWithTildeInPath)
                        .lineLimit(1).truncationMode(.head)
                    Button("Choose…") { if let dir = AppStore.chooseFolder() { claudeFolder = dir } }
                }
            }
            Button("Test: Open a New Shell") { store.openTerminal() }
            if TerminalApp.preferred == .warp {
                Text("Warp opens through a launch configuration in ~/.warp/launch_configurations/ and uses its own shell setting (the Shell choice above doesn't apply).")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

struct DesktopSettingsSection: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Prefs.desktopFollows) private var desktopFollows = false
    @AppStorage(Prefs.desktopSkipConfirm) private var desktopSkipConfirm = false

    var body: some View {
        Section {
            Toggle("Claude Desktop per account", isOn: $desktopFollows)
                .onChange(of: desktopFollows) { Task { await store.reloadDesktop() } }
            Toggle(isOn: Binding(get: { !desktopSkipConfirm }, set: { desktopSkipConfirm = !$0 })) {
                Text("Ask before quitting Claude Desktop")
                Text("Open Desktop on a card quits the running Claude Desktop first.")
            }
            .disabled(!desktopFollows)
            if desktopFollows && !DesktopLauncher.isInstalled {
                Label("Claude Desktop is not installed.", systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(Brand.warn)
                Link("Download Claude Desktop from Anthropic", destination: ClaudeDesktop.downloadURL)
            }
        } header: { Text("Claude Desktop") } footer: {
            Text("Each account gets its own Claude Desktop folder: sign in once with Set Up Desktop on its card, then Open Desktop reopens Claude Desktop as that account. Use, auto-switch and AI Wake never quit or open Desktop. Each folder takes about 750 MB.")
        }
    }
}

struct NotificationSettingsSection: View {
    @Environment(AppStore.self) private var store
    @State private var showNotifyDenied = false

    var body: some View {
        Section("Notifications") {
            ForEach(Notice.Category.allCases, id: \.self) { NotifyToggle(category: $0) }
            Button("Send Test Notification") { Task { await sendTestNotification() } }
        }
        .alert("Notifications are turned off", isPresented: $showNotifyDenied) {
            Button("Open System Settings") { Notifier.openSystemSettings() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("HaryX isn't allowed to post notifications. Allow them in System Settings › Notifications › HaryX.")
        }
    }

    private func sendTestNotification() async {
        switch await store.notifier.ensurePermission() {
        case .granted:
            store.notifier.post(Notice(key: "test:\(Date().timeIntervalSince1970)", category: .switched,
                                       title: "HaryX notifications work", body: "You'll hear from your mascots here."),
                                force: true)
        case .denied:
            showNotifyDenied = true
        case .unavailable:
            store.flash("Notifications need the bundled HaryX.app (not `swift run`).", error: true)
        }
    }
}

private struct NotifyToggle: View {
    let category: Notice.Category
    @AppStorage private var on: Bool

    init(category: Notice.Category) {
        self.category = category
        _on = AppStorage(wrappedValue: true, Prefs.notifyKey(category))
    }

    var body: some View {
        Toggle(title, isOn: $on)
    }

    private var title: String {
        switch category {
        case .switched: "Account switched"
        case .usage: "Usage reaches 80% / 95% or is on pace to run out"
        case .login: "Re-login needed, login expiring, plan expired"
        case .reset: "Exhausted account is ready again"
        case .session: "Claude session finished (ran 1 min or longer) or needs you"
        case .autoSwitch: "Auto-switch problems (quarantine, all exhausted, errors)"
        case .brain: "Second brain conflict, sync keeps failing, sign-in needed"
        case .update: "A HaryX update is available or ready to install"
        }
    }
}

/// Live usage from Claude Code's statusline (`haryx ai statusline`): the account a session runs on
/// is read from every response Claude Code gets, instead of every few minutes from the usage
/// endpoint. The user's own statusline keeps showing.
struct LiveUsageSection: View {
    @Environment(AppStore.self) private var store
    @State private var status: StatuslineStatus?
    /// Why the status could not be read: shown in place of "Checking…", which would never end.
    @State private var loadError: String?
    @State private var working = false

    var body: some View {
        Section {
            Toggle(isOn: Binding(get: { status?.installed ?? false }, set: { on in Task { await set(on) } })) {
                Text("Live usage from Claude Code")
                Text(caption)
            }
            .help(loadError ?? "")
            .disabled(status == nil || working || store.cli == nil)
        } header: { Text("Live usage") } footer: {
            Text("Claude Code reads your usage from every reply it gets. With this on, its statusline hands that to HaryX, so the account a session runs on is current without asking the usage endpoint. Near your switch line, HaryX still asks it after a minute with no new reading: a session that hits its limit gets no more replies to read from. Sessions pick it up on their next update.")
        }
        .task { await load() }
    }

    private var caption: String {
        if loadError != nil { return LiveUsageSection.unreadable }
        guard let status else { return "Checking…" }
        if let previous = status.previous { return "Your statusline still shows: \(previous)" }
        if status.installed { return "The statusline shows 5-hour and weekly use." }
        if let command = status.command { return "Keeps your statusline (\(command)) showing." }
        return "Adds a statusline with 5-hour and weekly use."
    }

    private func load() async {
        guard let cli = store.cli, CSwapCLI.selectedFlavor == .haryx else { return }
        do {
            status = try await cli.json(StatuslineStatus.self, ["ai", "statusline", "status", "--json"])
            loadError = nil
        } catch {
            loadError = error.localizedDescription
        }
    }

    /// The caption when the status cannot be read; the Windows app uses the same words.
    static let unreadable = "Couldn't read Live usage. A haryx older than 0.3.5 has none: update it (haryx upgrade)."

    private func set(_ on: Bool) async {
        guard let cli = store.cli else { return }
        working = true
        defer { working = false }
        do {
            status = try await cli.json(StatuslineStatus.self, ["ai", "statusline", on ? "install" : "uninstall", "--json"])
            loadError = nil
            store.flash(on ? "Live usage on: sessions pick it up on their next update" : "Live usage off")
        } catch {
            store.flash("Live usage: \(error.localizedDescription)", error: true)
        }
    }
}
