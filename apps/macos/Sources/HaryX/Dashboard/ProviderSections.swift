import HaryXCore
import SwiftUI

// What every AI page shares now that one page covers every provider: the filter row, the provider
// section header, each provider's add actions, and the "For Claude" caption of a page for some.

/// Accounts, Usage and Sessions' filter: All, then each shown provider with accounts (logo, name,
/// count). One state for the three pages, remembered on this machine; hidden while only one provider
/// has accounts.
struct ProviderFilterRow: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Prefs.providerFilter) private var pick = ""

    var body: some View {
        let shown = store.shownProviders
        if shown.count > 1 {
            let current = shown.contains(pick) ? pick : ""
            // A segmented control drawn by hand: the system one cannot show the logos. The pick is a
            // neutral raised fill, as the tabs it replaces had; cyan is for live state.
            HStack(spacing: 2) {
                segment("", on: current == "") { Text("All") }
                ForEach(shown, id: \.self) { id in
                    segment(id, on: current == id) {
                        HStack(spacing: 5) {
                            ProviderLogo(provider: id, size: 12)
                            Text(store.providerName(id))
                            Text("\(store.accountCount(id))").foregroundStyle(.secondary).monospacedDigit()
                        }
                    }
                }
            }
            .padding(2)
            .background(.quaternary.opacity(0.6), in: .rect(cornerRadius: 7))
            .fixedSize()
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Provider")
            .help("One filter for Accounts, Usage and Sessions")
        }
    }

    private func segment(_ id: String, on: Bool, @ViewBuilder label: () -> some View) -> some View {
        Button { pick = id } label: {
            label()
                .font(.system(size: 12, weight: on ? .semibold : .medium))
                .padding(.horizontal, 10).padding(.vertical, 3)
                .foregroundStyle(on ? .primary : .secondary)
                .background(on ? Color.primary.opacity(0.13) : .clear, in: .rect(cornerRadius: 5))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// A provider's section: 16 pt logo, name, count, and at the trailing edge its auto-switch state (when
/// it has one) and, on Accounts, an Add menu. A provider whose read failed says why in one caption line.
struct ProviderSectionHeader: View {
    @Environment(AppStore.self) private var store
    let id: String
    var showsAdd = false
    /// Set where the section collapses: the title becomes the button that folds it.
    var collapse: Collapse?

    struct Collapse {
        let collapsed: Bool
        let toggle: () -> Void
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .center, spacing: 8) {
                if let collapse {
                    Button(action: collapse.toggle) { title(collapsed: collapse.collapsed) }
                        .buttonStyle(.plain)
                        .accessibilityLabel("\(store.providerName(id)), \(store.accountCount(id)) accounts")
                        .accessibilityValue(collapse.collapsed ? "Collapsed" : "Expanded")
                        .accessibilityHint(collapse.collapsed ? "Shows \(store.providerName(id))" : "Hides \(store.providerName(id))")
                } else {
                    title(collapsed: nil)
                }
                if store.feed.isLoading(id) { ProgressView().controlSize(.mini) }
                Spacer(minLength: 8)
                if store.supports(id).autoSwitch { AutoSwitchState(id: id) }
                // Room for the Add menu, drawn as an overlay as a group header's menu is: placed
                // inline, it drew nothing for a provider that launched folded.
                if showsAdd { Color.clear.frame(width: 20, height: 1) }
            }
            .overlay(alignment: .trailing) {
                if showsAdd {
                    Menu { ProviderAddActions(id: id) } label: { Image(systemName: "plus") }
                        .menuStyle(.button).buttonStyle(.borderless).menuIndicator(.hidden).fixedSize()
                        .help("Add a \(store.providerName(id)) account")
                        .accessibilityLabel("Add a \(store.providerName(id)) account")
                }
            }
            if let error = store.feed.providers[id]?.error {
                Text(error).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail).help(error)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isHeader)
    }

    /// Chevron (when it collapses), logo, name and count, as a group section's header.
    private func title(collapsed: Bool?) -> some View {
        HStack(alignment: .center, spacing: 8) {
            if let collapsed {
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .rotationEffect(.degrees(collapsed ? 0 : 90))
                    .frame(width: 10)
            }
            ProviderLogo(provider: id, size: 18)
            Text(store.providerName(id)).font(.title3.weight(.semibold))
            Text("\(store.accountCount(id))").font(.subheadline).foregroundStyle(.secondary).monospacedDigit()
            // Folded, the cards are gone: say how many are at or near their limit.
            if collapsed == true, let summary = ProviderRules.limitSummary(store.tightestUsed(id)) {
                Text(summary).font(.subheadline).foregroundStyle(Brand.warn).monospacedDigit()
            }
        }
        .contentShape(.rect)
    }
}

/// A provider's header and, unless it is collapsed, its content. Collapsed providers are shared by
/// Accounts and Usage and remembered on this machine only, as collapsed groups are.
struct CollapsibleProviderSection<Content: View>: View {
    @AppStorage(Prefs.collapsedProviders) private var collapsedIds = ""
    let id: String
    var showsAdd = false
    var spacing: CGFloat = 14
    @ViewBuilder let content: () -> Content

    private var collapsed: Bool { collapsedIds.split(separator: "\n").contains(Substring(id)) }

    var body: some View {
        VStack(alignment: .leading, spacing: spacing) {
            // The top level: a full-width hairline under the header sets a provider apart from the
            // groups inside it.
            VStack(alignment: .leading, spacing: 8) {
                ProviderSectionHeader(id: id, showsAdd: showsAdd, collapse: .init(collapsed: collapsed, toggle: toggle))
                Rectangle().fill(.separator).frame(height: 1)
            }
            if !collapsed { content() }
        }
    }

    private func toggle() {
        var ids = Set(collapsedIds.split(separator: "\n").map(String.init))
        if collapsed { ids.remove(id) } else { ids.insert(id) }
        withAnimation(.snappy) { collapsedIds = ids.sorted().joined(separator: "\n") }
    }
}

/// "Auto-switch on" beside a cyan dot (live), else "Auto-switch off", in secondary. Antigravity's says
/// which account `haryx ai run` starts as.
struct AutoSwitchState: View {
    @Environment(AppStore.self) private var store
    let id: String

    var body: some View {
        if let on = isOn {
            HStack(spacing: 4) {
                if on { Circle().fill(Brand.cyan).frame(width: 6, height: 6) }
                Text(id == "antigravity" ? (on ? "Run: most quota left" : "Run: account you choose")
                                         : (on ? "Auto-switch on" : "Auto-switch off"))
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            .help(id == "antigravity" ? "Which account `haryx ai run` starts Antigravity with." : "Change it in Auto-switch")
        }
    }

    private var isOn: Bool? {
        switch id {
        case "claude": store.auto.isRunning
        case "codex": store.codex.auto?.autoSwitch
        case "antigravity": store.antigravity.autoSwitch
        default: store.feed.providers[id]?.autoSwitch?.on
        }
    }
}

/// A provider's add actions, as menu items: in its section header and the menu bar panel's ＋ (that
/// provider's only), and the page's Add Account menu (a section per provider not hidden). A sheet
/// opens on Accounts, through the router.
struct ProviderAddActions: View {
    @Environment(AppStore.self) private var store
    let id: String

    var body: some View {
        let router = DashboardRouter.shared
        switch id {
        case "claude":
            Button("Sign In New Account…") { store.signInNew() }.disabled(store.addLoginPending)
            Button("Add Current Claude Login…") { router.add(.current) }
            Button("Add Setup Token or API Key…") { router.add(.token) }
        case "gemini":
            Button("Add Gemini API Key…") { router.open(.gemini(.addKey)) }
            Button("Add Vertex Project…") { router.open(.gemini(.addVertex)) }
        case "antigravity":
            Button("Add Google Account…") { router.open(.antigravity(.add)) }
        case "codex":
            Button("Sign In with ChatGPT…") { store.signInCodex() }
            Button("Sign In with a Device Code…") { store.signInCodex(deviceCode: true) }
            Button("Add OpenAI API Key…") { router.open(.codex(.addKey)) }
            Button("Save Codex's Current Sign-In") { Task { _ = await store.codex.importCurrent() } }
        case "grok":
            Button("Sign In to Grok…") { store.signInSwap("grok") }
            Button("Add xAI API Key…") { router.open(.swap(.addKey("grok"))) }
        case "copilot":
            Button("Sign In to GitHub Copilot…") { store.signInSwap("copilot") }
        case "zed":
            Button("Sign In to Zed…") { store.signInSwap("zed") }
        case "kiro":
            Button("Sign In to Kiro…") { store.signInSwap("kiro") }
        default:
            EmptyView()
        }
    }
}

/// A page for some providers only (Wake, Folder mappings, Setup profiles): under the title, "For
/// Claude" with its logo, from each provider's `supports`.
struct ForProviders<Content: View>: View {
    @Environment(AppStore.self) private var store
    let feature: KeyPath<Feed.Supports, Bool>
    @ViewBuilder let content: () -> Content

    init(_ feature: KeyPath<Feed.Supports, Bool>, @ViewBuilder content: @escaping () -> Content) {
        self.feature = feature
        self.content = content
    }

    var body: some View {
        let ids = Feed.order.filter { store.supports($0)[keyPath: feature] }
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                ForEach(ids, id: \.self) { ProviderLogo(provider: $0, size: 12) }
                Text("For " + ListFormatter.localizedString(byJoining: ids.map(store.providerName)))
            }
            .font(.caption).foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20).padding(.top, 8).padding(.bottom, 4)
            .accessibilityElement(children: .combine)
            content()
        }
    }
}

/// The located haryx is older than the app and the app has none of its own to read the feed with.
struct FeedOutdatedNotice: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        if store.feed.outdated {
            Label(FeedStore.outdatedNotice, systemImage: "arrow.down.circle")
                .font(.callout).foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

// MARK: - a feed account's look

extension Feed.Account {
    /// The species a provider's account gets: the same keys the per-provider pages used.
    var mascotKey: String {
        switch provider {
        case "codex": "codex|\(email ?? keyHint.map { "key-\($0)" } ?? "num-\(num)")"
        case "antigravity": "antigravity|\(email ?? String(num))"
        case "gemini": "gemini|\(num)"
        default: "\(provider)|\(email ?? String(num))"
        }
    }

    /// Signed out → error; then by the tightest window's use, as Claude's.
    var mood: Mood {
        guard signedIn else { return .error }
        guard let used = tightest?.pct else { return disabled ? .sleeping : .idle }
        if used >= 100 { return .sleeping }
        if used >= 90 { return .tired }
        return used >= 75 ? .angry : .idle
    }
}

extension Feed.Window {
    /// The window as the Tide Staff and Usage Bar read one, with its countdown and clock.
    func usage(now: Date = Date()) -> UsageWindow {
        let window = UsageWindow(pct: pct, resetsAt: resetsAt, countdown: resetsAt.flatMap { Self.countdown(to: $0, now: now) },
                                 clock: resetsAt.map(Self.clock), expectedPct: expectedPct,
                                 projectedExhaustionAt: projectedExhaustionAt, willLastToReset: willLastToReset)
        return seconds.map { window.withPace(windowSeconds: $0, now: now) } ?? window
    }

    /// "4d 20h", "3h 18m", "47m"; nil once past.
    static func countdown(to date: Date, now: Date) -> String? {
        let minutes = Int(date.timeIntervalSince(now) / 60)
        guard minutes > 0 else { return nil }
        let (d, h, m) = (minutes / 1440, minutes % 1440 / 60, minutes % 60)
        return d > 0 ? "\(d)d \(h)h" : h > 0 ? "\(h)h \(m)m" : "\(m)m"
    }

    /// "18:10" today, else "Mon 18:10".
    static func clock(_ date: Date) -> String {
        Calendar.current.isDateInToday(date)
            ? date.formatted(date: .omitted, time: .shortened)
            : date.formatted(.dateTime.weekday(.abbreviated).hour().minute())
    }

    /// The label without Antigravity's model group, once the group is said above it.
    var shortLabel: String { group.map { label.replacingOccurrences(of: "\($0) · ", with: "") } ?? label }
}
