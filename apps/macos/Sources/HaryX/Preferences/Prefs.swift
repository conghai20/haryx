import AppKit
import HaryXCore

/// UserDefaults keys and defaults, shared by `@AppStorage` views and services.
enum Prefs {
    static let cswapPath = "cswapPath"
    static let refreshSeconds = "refreshSeconds"
    static let terminal = "terminal"
    static let shell = "shell"
    static let claudeFolder = "claudeFolder"
    static let autoOnLaunch = "autoOnLaunch"
    /// Live usage from Claude Code's statusline is on by default: the app turns it on once and
    /// records that here, so a user who turns it off keeps it off.
    static let liveUsageDefaulted = "liveUsageDefaulted"
    static let autoDryRun = "autoDryRun"
    /// Whether the user last left auto-switch on; quitting keeps it, so the next launch resumes.
    static let autoWasOn = "autoWasOn"
    static let menuBarPercent = "menuBarPercent"
    /// `AppTheme` raw value: follow the system, or always light or dark.
    static let theme = "theme"
    static let menuBarMascot = "menuBarMascot"
    static let mascotStyles = "mascotStyles"
    /// The Accounts pane's collapsed group sections (group keys, one per line). This machine only.
    static let collapsedGroups = "collapsedGroups"
    /// The provider sections collapsed on Accounts and Usage (provider ids, one per line). This machine only.
    static let collapsedProviders = "collapsedProviders"
    static let cliInstallOffered = "cliInstallOffered"
    /// "Claude Desktop per account" (off by default; the key keeps its old name, which sync uses)
    /// and its confirm's "Don't ask again".
    static let desktopFollows = "desktopFollows"
    static let desktopSkipConfirm = "desktopSkipConfirm"
    /// In-app updates: `UpdateMode` raw value, the last lookup, and a release the user skipped.
    static let updateMode = "updateMode"
    static let lastUpdateCheck = "lastUpdateCheck"
    static let skippedVersion = "skippedVersion"
    /// Usage history: a weekly summary notification (off by default) and when it last went out.
    static let weeklySummary = "weeklySummary"
    static let lastWeeklySummary = "lastWeeklySummary"
    /// Whether this Mac syncs with the HaryX account (on by default). App-local, never synced.
    static let syncEnabled = "syncEnabled"
    /// The menu bar panel's open row (a provider id). The tabbed version kept its provider tab here
    /// (`claude`, `google`, `codex`); `OpenRowMigration` reads those. This machine only.
    static let aiProvider = "aiProvider"
    /// Accounts, Usage and Sessions' provider filter: a provider id, or empty for All. This machine only.
    static let providerFilter = "providerFilter"
    /// Preferences › Providers: ids switched off, comma-separated. Synced as `providers.hidden`.
    static let providersHidden = "providersHidden"
    /// What the Second brain notifications last went out for (`BrainNoticeMemory` as JSON), so a
    /// relaunch does not repeat them. This machine only.
    static let brainNotified = "brainNotified"
    static let sessionMinSeconds = 60.0

    /// Whether a provider's auto-switch "Advanced" options are open (closed until first opened).
    static func autoAdvancedShown(_ provider: String) -> String { "autoAdvanced.\(provider)" }
    static func notifyKey(_ c: Notice.Category) -> String { "notify.\(c.rawValue)" }

    static func register() {
        var defaults: [String: Any] = [
            refreshSeconds: 60.0, terminal: TerminalApp.terminal.rawValue, shell: "",
            claudeFolder: CSwapCLI.home, autoOnLaunch: false, autoWasOn: false, autoDryRun: false, desktopFollows: false, desktopSkipConfirm: false, menuBarPercent: true, menuBarMascot: false,
            updateMode: UpdateMode.notify.rawValue, weeklySummary: false, theme: AppTheme.system.rawValue, syncEnabled: true,
        ]
        for c in Notice.Category.allCases { defaults[notifyKey(c)] = true }
        UserDefaults.standard.register(defaults: defaults)
    }

    static var d: UserDefaults { .standard }
}

/// The app's light or dark look. System leaves `NSApp.appearance` nil so macOS decides.
enum AppTheme: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: "System"
        case .light: "Light"
        case .dark: "Dark"
        }
    }

    @MainActor static func applySaved() {
        let theme = AppTheme(rawValue: Prefs.d.string(forKey: Prefs.theme) ?? "") ?? .system
        NSApp.appearance = switch theme {
        case .system: nil
        case .light: NSAppearance(named: .aqua)
        case .dark: NSAppearance(named: .darkAqua)
        }
    }
}
