import HaryXCore
import SwiftUI

/// Edits one `cswap config` key with a control matched to its value type.
struct ConfigRow: View {
    @Environment(AppStore.self) private var store
    let entry: ConfigEntry
    /// Told whenever the text field starts or stops holding an edit that is not saved yet.
    var onUnsavedChange: (Bool) -> Void = { _ in }
    @State private var text = ""

    static let choices: [String: [String]] = [
        "autoswitch.strategy": ["best", "weekly-first", "consume-first", "priority-consume-first"],
        "ui.theme": ["auto", "dark", "light"],
        "ui.orgTag": ["auto", "on", "off"],
        "history.import": ["all", "none", "ask"],
    ]

    /// What each key reads as in the app: a plain label, a caption and the unit after a number field.
    /// The dotted key itself only shows in the hover help. The Windows app uses the same copy.
    struct Copy {
        let label: String
        var caption: String? = nil
        var unit: String? = nil
        /// What a blank field means, in place of "default": another key's value, or fixed words.
        var blankFrom: String? = nil
        var blankText: String? = nil
    }

    static let copy: [String: Copy] = [
        "autoswitch.threshold": Copy(label: "Switch away at", caption: "When the active account's 5-hour window reaches this. 50–99.9.", unit: "%"),
        "autoswitch.weeklyThreshold": Copy(label: "Weekly switch line", caption: "For weekly and per-model limits. Blank uses the line above.", unit: "%",
                                           blankFrom: "autoswitch.threshold"),
        "autoswitch.intervalSeconds": Copy(label: "Check every", caption: "How often auto-switch reads usage. 15–3600.", unit: "s"),
        "autoswitch.cooldownSeconds": Copy(label: "Wait between switches", caption: "0–86400.", unit: "s"),
        "autoswitch.hysteresisPct": Copy(label: "Headroom margin", caption: "Only switch to an account with this many more points of headroom. 0–50.", unit: "pts"),
        "autoswitch.strategy": Copy(label: "Pick the next account by"),
        "autoswitch.includeApiKeyAccounts": Copy(label: "Include API-key accounts", caption: "They bill per token."),
        "autoswitch.unhealthyTicks": Copy(label: "Failed checks before quarantine"),
        "autoswitch.model": Copy(label: "Also watch model limits", caption: "Per-model weekly limits to count, e.g. Fable, Fable,Opus or all.",
                                 blankText: "none"),
        "usage.headerProbe": Copy(label: "Read setup-token usage with a 1-token request", caption: "Uses a little quota."),
        "usage.fableProbe": Copy(label: "Also read Fable's weekly limit", caption: "Needs the setting above. Uses a little Fable quota."),
        "usage.shareBetweenMachines": Copy(label: "Share usage readings with your other machines", caption: "Through HaryX sync, so each account spends one usage budget."),
        "run.shareHistory": Copy(label: "Share one chat history across accounts", caption: "For haryx ai run."),
        "updates.check": Copy(label: "Check for updates hourly"),
        "ui.theme": Copy(label: "Terminal colour theme", caption: "Auto follows the terminal background."),
        "ui.orgTag": Copy(label: "Show organisation tag", caption: "Auto shows it only where accounts share an email."),
        "history.enabled": Copy(label: "Keep a usage history", caption: "From Claude Code's transcripts on this Mac. No conversation text is stored."),
        "history.import": Copy(label: "Past transcripts on first read"),
        "history.keepDays": Copy(label: "Keep usage history for", caption: "0 keeps everything.", unit: "days"),
    ]

    @FocusState private var focused: Bool

    var body: some View {
        LabeledContent {
            HStack {
                // Before the control, so every control keeps the trailing edge the app's own rows use.
                if entry.isSet {
                    Button { Task { await store.configUnset(entry.key) } } label: { Image(systemName: "arrow.uturn.backward") }
                        .buttonStyle(.borderless).help("Reset to default")
                }
                editor.disabled(ConfigLayout.isBlocked(entry.key, in: store.config))
            }
        } label: {
            Text(Self.copy[entry.key]?.label ?? entry.key)
            if let caption = Self.copy[entry.key]?.caption { Text(caption) }
        }
        .help(entry.key)
        .onAppear { text = entry.value.description }
        .onChange(of: entry) { text = entry.value.description }
        .onChange(of: hasUnsavedEdit) { _, unsaved in onUnsavedChange(unsaved) }
    }

    @ViewBuilder private var editor: some View {
        if let options = Self.choices[entry.key] {
            Picker("", selection: Binding(get: { entry.value.description }, set: { v in Task { await store.configSet(entry.key, v) } })) {
                ForEach(options, id: \.self) { Text(ConfigLayout.choiceLabel(entry.key, $0)).tag($0) }
            }
            .labelsHidden().fixedSize()
        } else if case .bool(let on) = entry.value {
            Toggle("", isOn: Binding(get: { on }, set: { v in Task { await store.configSet(entry.key, v ? "true" : "false") } }))
                .labelsHidden().toggleStyle(.switch)
        } else {
            HStack(spacing: 4) {
                TextField("", text: $text, prompt: Text(blankPrompt))
                    .frame(width: Self.copy[entry.key]?.unit == nil ? 140 : 80)
                    .multilineTextAlignment(.trailing)
                    .focused($focused)
                    .onSubmit { Task { await commit() } }
                    .onExitCommand { text = entry.value.description }
                    // Saves when you leave the field too, so nothing typed is left unsaved.
                    .onChange(of: focused) { _, isFocused in if !isFocused { Task { await commit() } } }
                if let unit = Self.copy[entry.key]?.unit, !text.isEmpty { Text(unit).foregroundStyle(.secondary) }
            }
        }
    }

    /// What a blank field means: the value it falls back to ("50% (as above)"), else "default".
    private var blankPrompt: String {
        let copy = Self.copy[entry.key]
        if let key = copy?.blankFrom, let other = store.config.first(where: { $0.key == key }) {
            return "\(other.value.description)\(Self.copy[key]?.unit ?? "") (as above)"
        }
        return copy?.blankText ?? "default"
    }

    /// The field differs from the stored value: an edit that `commit()` would send but hasn't yet.
    private var hasUnsavedEdit: Bool {
        let value = text.trimmingCharacters(in: .whitespaces)
        return value.isEmpty ? entry.isSet : value != entry.value.description
    }

    private func commit() async {
        let value = text.trimmingCharacters(in: .whitespaces)
        if value.isEmpty { await store.configUnset(entry.key) }
        else if value != entry.value.description { await store.configSet(entry.key, value) }
    }
}

/// Config rows in `ConfigLayout` order, recording which keys hold an unsaved text edit in `unsaved`.
struct ConfigRows: View {
    let entries: [ConfigEntry]
    @Binding var unsaved: Set<String>

    var body: some View {
        ForEach(ConfigLayout.ordered(entries)) { entry in
            ConfigRow(entry: entry) { isUnsaved in
                unsaved = isUnsaved ? unsaved.union([entry.key]) : unsaved.subtracting([entry.key])
            }
        }
    }
}

/// A form section of config rows; nothing at all when there are no entries.
struct ConfigSection: View {
    let title: String
    let entries: [ConfigEntry]
    @Binding var unsaved: Set<String>

    var body: some View {
        if !entries.isEmpty {
            Section(title) { ConfigRows(entries: entries, unsaved: $unsaved) }
        }
    }
}

/// Bottom-right notice listing settings typed but not saved yet; hidden while there are none.
struct UnsavedConfigNotice: View {
    let keys: Set<String>

    var body: some View {
        if !keys.isEmpty {
            Label("Not saved: \(keys.sorted().map { ConfigRow.copy[$0]?.label ?? $0 }.joined(separator: ", ")). Press Return to save, Esc to discard.",
                  systemImage: "exclamationmark.triangle.fill")
                .font(.callout)
                .foregroundStyle(.orange)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .glassEffect(.regular, in: .capsule)
                .padding(16)
                .transition(.opacity)
        }
    }
}

struct ConfigPane: View {
    @Environment(AppStore.self) private var store
    @State private var unsaved: Set<String> = []

    var body: some View {
        // Ordered by task: how usage is read, what tells you, what runs Claude. The autoswitch.* rules
        // live in Auto-switch only; the app itself (menu bar, the haryx command) is in App Preferences.
        let groups = ConfigLayout.groups(store.config)
        let cli = { (title: String) in groups.first { $0.title == title }?.entries ?? [] }
        Form {
            LiveUsageSection()
            ConfigSection(title: "Usage reading", entries: cli("Usage reading"), unsaved: $unsaved)
            NotificationSettingsSection()
            ConfigSection(title: "Usage history", entries: cli("Usage history"), unsaved: $unsaved)
            TerminalSettingsSection()
            ConfigSection(title: "Run", entries: cli("Run"), unsaved: $unsaved)
            DesktopSettingsSection()
            ForEach(groups.filter { !ConfigLayout.knownTitles.contains($0.title) }) { group in
                ConfigSection(title: group.title, entries: group.entries, unsaved: $unsaved)
            }
            Section {
                LabeledContent("File", value: store.configPath)
                Button("Reveal in Finder") { NSWorkspace.shared.selectFile(store.configPath, inFileViewerRootedAtPath: "") }
                    .disabled(store.configPath.isEmpty)
            } footer: {
                Text("Auto-switch rules are in Auto-switch. Unknown keys and hand edits in settings.json are preserved.")
            }
        }
        .paneFrame()
        .overlay(alignment: .bottomTrailing) { UnsavedConfigNotice(keys: unsaved) }
        .animation(.default, value: unsaved)
    }
}

struct AutoSwitchPane: View {
    @Environment(AppStore.self) private var store
    @State private var unsaved: Set<String> = []
    /// Folds each run of routine checks (polls, no-switch decisions with nothing to act on) into
    /// one line, as the Windows app does.
    @State private var hidePolls = true

    private var shownEvents: [AutoLogLine] {
        hidePolls ? AutoLogLine.fold(store.auto.events)
                  : store.auto.events.map(AutoLogLine.init)
    }

    var body: some View {
        let ids = store.shownProviders.filter { store.supports($0).autoSwitch }
        HSplitView {
            ScrollView {
                Form {
                    if store.feed.outdated { Section { FeedOutdatedNotice() } }
                    if ids.contains("claude") { ClaudeAutoSwitchSection(unsaved: $unsaved) }
                    if ids.contains("codex") { CodexAutoSwitchSection() }
                    if ids.contains("antigravity") { AntigravityAutoSwitchSection() }
                    ForEach(SwapProviders.autoSwitchIds.filter(ids.contains), id: \.self) { SwapAutoSwitchSection(id: $0) }
                }
                .formStyle(.tide)
            }
            .frame(minWidth: 380, maxWidth: 680)
            .task { if ids.contains("codex") { await store.codex.reloadAuto() } }

            VStack(spacing: 0) {
                HStack {
                    Text("Claude's log").font(.headline)
                    Spacer()
                    Toggle("Hide routine checks", isOn: $hidePolls).controlSize(.small)
                }
                .padding(.horizontal, 12).padding(.vertical, 8)
                Divider()
                List(shownEvents) { line in
                    HStack(alignment: .firstTextBaseline) {
                        Image(systemName: icon(line.event)).foregroundStyle(color(line.event))
                        VStack(alignment: .leading, spacing: 2) {
                            Text(line.summary { $0.formatted(date: .omitted, time: .shortened) }).font(.callout)
                            Text(line.event.date.formatted(date: .omitted, time: .shortened)).font(.caption2).foregroundStyle(.secondary)
                        }
                    }
                }
                .overlay { if shownEvents.isEmpty { ContentUnavailableView("No events yet", systemImage: "list.bullet.rectangle") } }
            }
            .frame(minWidth: 300)
        }
        .overlay(alignment: .bottomTrailing) { UnsavedConfigNotice(keys: unsaved) }
        .animation(.default, value: unsaved)
    }

    private func icon(_ e: AutoEvent) -> String {
        switch e.severity {
        case .info: "circle.dotted"
        case .notable: "arrow.left.arrow.right.circle.fill"
        case .problem: "exclamationmark.triangle.fill"
        }
    }

    private func color(_ e: AutoEvent) -> Color {
        switch e.severity {
        case .info: .secondary
        case .notable: Brand.cyan
        case .problem: .red
        }
    }
}

/// Claude's rule block: the in-app `haryx auto --json` loop on or off, the `autoswitch.*` settings
/// (threshold and strategy in view, the rest under Advanced), and a check run now.
private struct ClaudeAutoSwitchSection: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Prefs.autoDryRun) private var dryRun = false
    @AppStorage(Prefs.autoOnLaunch) private var onLaunch = false
    @Binding var unsaved: Set<String>
    @State private var threshold: Double?
    @State private var saveTask: Task<Void, Never>?

    /// Shown in the block itself; every other `autoswitch.*` key, including any new one, is Advanced.
    private static let inView: Set<String> = ["autoswitch.threshold", "autoswitch.strategy"]

    private var stored: Double {
        if case .number(let n) = store.configValue("autoswitch.threshold") { return n }
        return 90
    }

    var body: some View {
        let rules = store.config.filter { $0.key.hasPrefix("autoswitch.") }
        AutoSwitchRule(
            provider: "claude",
            isOn: Binding(get: { store.auto.isRunning }, set: { on in if on != store.auto.isRunning { store.toggleAuto() } }),
            caption: "Moves Claude to another of your own accounts when the one in use reaches the line.",
            threshold: Binding(get: { threshold ?? stored }, set: { save($0) }),
            rule: .claude,
            footer: "Runs `haryx auto --json` inside HaryX, and every decision appears in the log. Plan limits are set by Anthropic; use only accounts you hold yourself."
        ) {
            AutoRunStatus()
        } extra: {
            ConfigRows(entries: rules.filter { $0.key == "autoswitch.strategy" }, unsaved: $unsaved)
            Toggle(isOn: $onLaunch) {
                Text("Always start when HaryX launches")
                Text("Off: it comes back after a quit only if it was running.")
            }
            SettingActions {
                Button("Check Once Now") { Task { await store.runAutoOnce() } }
            }
        } advanced: {
            ConfigRows(entries: rules.filter { !Self.inView.contains($0.key) }, unsaved: $unsaved)
            Toggle(isOn: $dryRun) {
                Text("Dry run")
                Text("Log the decisions without switching.")
            }
            .disabled(store.auto.isRunning)
        }
    }

    /// Saves once the stepper rests, so a run of clicks is one `haryx config set`.
    private func save(_ value: Double) {
        threshold = value
        saveTask?.cancel()
        saveTask = Task {
            try? await Task.sleep(for: .milliseconds(600))
            guard !Task.isCancelled else { return }
            await store.configSet("autoswitch.threshold", ThresholdRule.figure(value))
            threshold = nil
        }
    }
}

/// Whether Claude's loop runs: live in cyan with its last poll, or off; its last exit in red.
private struct AutoRunStatus: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 6) {
                Image(systemName: "arrow.triangle.2.circlepath")
                    .foregroundStyle(store.auto.isRunning ? Brand.cyanText : .secondary)
                    .symbolEffect(.rotate, isActive: store.auto.isRunning)
                Text(store.auto.isRunning ? "Running" : "Off")
                    .foregroundStyle(store.auto.isRunning ? Brand.cyanText : .secondary)
                if let poll = store.auto.lastPoll {
                    Text("· last poll \(poll.formatted(.relative(presentation: .named)))").foregroundStyle(.secondary)
                }
            }
            .font(.callout)
            if let exit = store.auto.lastExit { Text(exit).font(.caption).foregroundStyle(Brand.limit) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Codex's rule block: on or off, the percent it moves on at, and (Advanced) whether API keys take over.
private struct CodexAutoSwitchSection: View {
    @Environment(AppStore.self) private var store
    @State private var threshold: Double?
    @State private var saveTask: Task<Void, Never>?

    var body: some View {
        let codex = store.codex
        if let auto = codex.auto {
            AutoSwitchRule(
                provider: "codex",
                isOn: Binding(get: { auto.autoSwitch }, set: { on in Task { await codex.setAutoSwitch(on) } }),
                caption: "Moves Codex to the ChatGPT account with the most left when the one in use reaches the line.",
                threshold: Binding(get: { threshold ?? auto.threshold }, set: { save($0) }),
                rule: .codex,
                footer: "Checks every 5 minutes, even with HaryX closed."
            ) {
                EmptyView()
            } extra: {
                EmptyView()
            } advanced: {
                Toggle(isOn: Binding(get: { auto.apiKeysAsOverflow }, set: { on in Task { await codex.setAPIKeysAsOverflow(on) } })) {
                    Text("Include API-key accounts")
                    Text("When every ChatGPT account is spent, an API key takes over. Keys bill per token.")
                }
            }
        } else {
            Section {
                Text(codex.error ?? "Reading Codex's settings…").foregroundStyle(.secondary)
            } header: {
                ProviderSectionHeader(id: "codex")
            }
        }
    }

    private func save(_ value: Double) {
        threshold = value
        saveTask?.cancel()
        saveTask = Task {
            try? await Task.sleep(for: .milliseconds(600))
            guard !Task.isCancelled else { return }
            await store.codex.setThreshold(Codex.AutoSwitch.clampedThreshold(value))
            threshold = nil
        }
    }
}

/// Antigravity has no active account to switch: a run without an account starts as the one with the
/// most quota left. Same block, without a threshold.
private struct AntigravityAutoSwitchSection: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let agy = store.antigravity
        AutoSwitchRule(
            provider: "antigravity",
            isOn: Binding(get: { agy.autoSwitch }, set: { on in Task { await agy.setAutoSwitch(on) } }),
            caption: "Run picks most quota: a run without an account starts as the signed-in one with the most left.",
            footer: "A session already running keeps its account."
        )
    }
}

/// Grok's and Copilot's rule block: on or off and the percent it moves on at (`auto`), like Codex's.
private struct SwapAutoSwitchSection: View {
    @Environment(AppStore.self) private var store
    let id: String
    @State private var threshold: Double?
    @State private var saveTask: Task<Void, Never>?

    var body: some View {
        let auto = store.swapAuto(id)
        AutoSwitchRule(
            provider: id,
            isOn: Binding(get: { auto.on }, set: { on in Task { await store.setSwapAuto(id, on: on) } }),
            caption: SwapProviders.autoSwitchCaption(name: store.providerName(id)),
            threshold: Binding(get: { threshold ?? auto.threshold ?? SwapProviders.defaultThreshold }, set: { save($0) }),
            rule: .swap,
            footer: SwapProviders.autoSwitchFooter
        ) {
            EmptyView()
        } extra: {
            EmptyView()
        } advanced: {
            EmptyView()
        }
    }

    private func save(_ value: Double) {
        threshold = value
        saveTask?.cancel()
        saveTask = Task {
            try? await Task.sleep(for: .milliseconds(600))
            guard !Task.isCancelled else { return }
            await store.setSwapAuto(id, threshold: value)
            threshold = nil
        }
    }
}
