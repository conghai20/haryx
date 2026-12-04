import HaryXCore
import SwiftUI

/// Sidebar groups. AI holds everything about AI coding accounts (the `haryx ai` commands); later
/// sections (DevSecOps, SRE, Cloud…) become siblings of it. App holds the app's own settings.
enum DashboardGroup: String, CaseIterable, Identifiable {
    case ai, app
    var id: String { rawValue }

    var title: String {
        switch self {
        case .ai: "AI"
        case .app: "HaryX"
        }
    }

    /// HaryX Account is reached from the sidebar footer, not listed.
    var sections: [DashboardSection] { DashboardSection.allCases.filter { $0.group == self && $0 != .haryxAccount } }

    /// The sidebar headings this group's sections sit under, in order.
    var headings: [DashboardHeading] { DashboardHeading.allCases.filter { $0.group == self } }
}

/// The sidebar's sub-groups. AI splits by how often you visit: what you watch daily, what runs on its
/// own, and what you set up once. The Windows app uses the same headings, labels and order.
enum DashboardHeading: String, CaseIterable, Identifiable {
    case monitor, automate, setUp, app
    var id: String { rawValue }

    var group: DashboardGroup { self == .app ? .app : .ai }

    var title: String {
        switch self {
        case .monitor: "Monitor"
        case .automate: "Automate"
        case .setUp: "Set up"
        case .app: "HaryX"
        }
    }

    /// HaryX Account is reached from the sidebar footer, not listed.
    var sections: [DashboardSection] { DashboardSection.allCases.filter { $0.heading == self && $0 != .haryxAccount } }
}

enum DashboardSection: String, CaseIterable, Identifiable {
    case accounts, usage, sessions, autoSwitch, wake, mappings, profiles, config, maintenance, haryxAccount, team, preferences, about
    var id: String { rawValue }

    var heading: DashboardHeading {
        switch self {
        case .accounts, .usage, .sessions: .monitor
        case .autoSwitch, .wake, .mappings: .automate
        case .profiles, .config, .maintenance: .setUp
        case .haryxAccount, .team, .preferences, .about: .app
        }
    }

    var group: DashboardGroup {
        switch self {
        case .accounts, .usage, .sessions, .autoSwitch, .wake, .mappings, .profiles, .config, .maintenance: .ai
        case .haryxAccount, .team, .preferences, .about: .app
        }
    }

    var title: String {
        switch self {
        case .accounts: "Accounts"
        case .usage: "Usage"
        case .sessions: "Sessions"
        case .autoSwitch: "Auto-switch"
        case .wake: "Wake"
        case .mappings: "Folder mappings"
        case .profiles: "Setup profiles"
        case .config: "AI settings"
        case .maintenance: "Backup & maintenance"
        case .haryxAccount: "HaryX account"
        case .team: "Team"
        case .preferences: "App preferences"
        case .about: "About & updates"
        }
    }

    var icon: String {
        switch self {
        case .accounts: "person.2.fill"
        case .usage: "chart.bar.xaxis"
        case .sessions: "terminal"
        case .autoSwitch: "arrow.triangle.2.circlepath"
        case .wake: "alarm"
        case .mappings: "folder.badge.person.crop"
        case .profiles: "shippingbox"
        case .config: "slider.horizontal.3"
        case .maintenance: "externaldrive.badge.timemachine"
        case .haryxAccount: "person.crop.circle"
        case .team: "person.3"
        case .preferences: "gearshape"
        case .about: "info.circle"
        }
    }
}

/// Which AI tool's accounts the AI section and the menu bar panel show (one choice for both). Gemini and
/// Antigravity have Accounts and Usage only; the menu bar icon and its % stay Claude's.
enum AIProvider: String, CaseIterable, Identifiable {
    case claude, gemini, antigravity
    var id: String { rawValue }

    var title: String {
        switch self {
        case .claude: "Claude"
        case .gemini: "Gemini"
        case .antigravity: "Antigravity"
        }
    }

    /// The sidebar tab's symbol: a neutral letter mark (the tools' own marks are not ours to use, and
    /// stand-ins like an asterisk read as something else). Windows draws the same letters.
    var icon: String {
        switch self {
        case .claude: "c.circle"
        case .gemini: "g.circle"
        case .antigravity: "a.circle"
        }
    }

    func shows(_ section: DashboardSection) -> Bool {
        self == .claude || section.group == .app || section == .accounts || section == .usage
    }
}

extension View {
    /// The frame every form-style pane uses: the form at most `maxWidth` wide and centred, inside a
    /// scroll area that fills the window. A grouped Form caps its own content at
    /// about 720 pt and centres it in anything wider, so the Form stops scrolling itself and sits in a
    /// full-width ScrollView instead: scrolling and the scroll bar then work across the whole pane.
    func paneFrame(maxWidth: CGFloat = 720) -> some View {
        ScrollView {
            scrollDisabled(true)
                .scrollContentBackground(.hidden)
                .frame(maxWidth: maxWidth)
                .frame(maxWidth: .infinity)
        }
    }
}

/// Lets the menu bar deep-link into the dashboard.
@MainActor @Observable
final class DashboardRouter {
    static let shared = DashboardRouter()
    var section: DashboardSection? = .accounts
    /// Remembered on this machine; Claude until the user picks Gemini or Antigravity.
    var provider = AIProvider(rawValue: Prefs.d.string(forKey: Prefs.aiProvider) ?? "") ?? .claude {
        didSet {
            Prefs.d.set(provider.rawValue, forKey: Prefs.aiProvider)
            if let section, !provider.shows(section) { self.section = .accounts }
        }
    }
    var selectedSlot: Int?
    /// Accounts the next export starts with ticked, set by a card's "Export…".
    var exportSelection: Set<Int>?

    /// How long the details panel takes to open or close, with the cards moving and resizing alongside.
    static let detailsAnimation = Animation.smooth(duration: 0.32)

    /// Opens the details panel on `slot`, or closes it with nil. Animated, so the cards move and
    /// resize with the panel instead of jumping to their new places; instant under Reduce Motion.
    func showDetails(_ slot: Int?) {
        guard slot != selectedSlot else { return }
        if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            selectedSlot = slot
        } else {
            withAnimation(Self.detailsAnimation) { selectedSlot = slot }
        }
    }

    /// Every deep link to an account is to a Claude account (the panel's other providers open Accounts instead).
    func select(_ slot: Int) {
        provider = .claude
        section = .accounts
        selectedSlot = slot
    }

    /// Opens the dashboard on a section.
    func open(_ section: DashboardSection) {
        if !provider.shows(section) { provider = .claude }
        self.section = section
        DashboardWindow.shared.show()
    }

    /// Opens Maintenance with these accounts ticked for export.
    func export(_ slots: Set<Int>) {
        exportSelection = slots
        open(.maintenance)
    }

    /// The group being renamed (the Rename sheet is up) or about to be deleted (its confirmation is up).
    var renamingGroup: String?
    var deletingGroup: String?

    /// Accounts the New Group sheet starts with ticked; non-nil while the sheet is up.
    var newGroupSelection: Set<Int>?

    /// Opens the Accounts pane with the New Group sheet, these accounts ticked.
    func newGroup(_ slots: Set<Int> = []) {
        provider = .claude
        section = .accounts
        newGroupSelection = slots
        DashboardWindow.shared.show()
    }

    /// The Accounts pane's add sheet, when it is up.
    var addSheet: AddAccountSheet.Mode?

    /// Opens the Accounts pane with the add sheet in this mode (the menu bar panel's ＋ menu).
    func add(_ mode: AddAccountSheet.Mode) {
        provider = .claude
        section = .accounts
        addSheet = mode
        DashboardWindow.shared.show()
    }

    /// The account the "Replace with Setup Token" sheet is up for.
    var replacingWithToken: Int?

    /// Opens the Accounts pane with the token sheet set to replace this account, keeping its settings.
    func replaceWithToken(_ slot: Int) {
        select(slot)
        replacingWithToken = slot
        DashboardWindow.shared.show()
    }

    /// The account the Share with Team sheet is up for.
    var sharing: Int?

    /// Opens the Accounts pane with the Share with Team sheet up for this account.
    func share(_ slot: Int) {
        select(slot)
        sharing = slot
        DashboardWindow.shared.show()
    }

    /// Opens the dashboard on this account's detail inspector.
    func reveal(_ slot: Int) {
        select(slot)
        DashboardWindow.shared.show()
    }
}

struct DashboardView: View {
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared

    var body: some View {
        NavigationSplitView {
            List(selection: $router.section) {
                ForEach(DashboardHeading.allCases) { heading in
                    let sections = heading.sections.filter(router.provider.shows)
                    if !sections.isEmpty {
                        Section(heading.title) {
                            ForEach(sections) { section in
                                Label(section.title, systemImage: section.icon).tag(section)
                            }
                        }
                    }
                }
            }
            .safeAreaInset(edge: .top) {
                VStack(alignment: .leading, spacing: 10) {
                    BrandLockup(size: 20)
                    ProviderTabs(selection: $router.provider)
                }
                .padding(.horizontal, 12).padding(.vertical, 6)
            }
            .safeAreaInset(edge: .bottom) { AccountFooter() }
            .navigationSplitViewColumnWidth(min: 190, ideal: 210)
        } detail: {
            Group {
                switch router.section ?? .accounts {
                case .accounts:
                    switch router.provider {
                    case .claude: AccountsPane()
                    case .gemini: GeminiAccountsPane()
                    case .antigravity: AntigravityAccountsPane()
                    }
                case .usage:
                    switch router.provider {
                    case .claude: UsagePane()
                    case .gemini: GeminiUsagePane()
                    case .antigravity: AntigravityUsagePane()
                    }
                case .sessions: SessionsPane()
                case .autoSwitch: AutoSwitchPane()
                case .wake: WakePane()
                case .mappings: MappingsPane()
                case .profiles: ProfilesPane()
                case .config: ConfigPane()
                case .maintenance: MaintenancePane()
                case .haryxAccount: HaryXAccountPane()
                case .team: TeamPane()
                case .preferences: PreferencesPane()
                case .about: AboutPane()
                }
            }
            .navigationTitle((router.section ?? .accounts).title)
            // Keep the window toolbar in every section. SwiftUI drops it when the visible section has
            // no toolbar items, shrinking the title bar and moving the window buttons on switch, so
            // one invisible item is always present.
            .toolbar {
                ToolbarItem(placement: .navigation) {
                    Color.clear.frame(width: 1, height: 1).accessibilityHidden(true)
                }
                .sharedBackgroundVisibility(.hidden)
            }
        }
        .overlay(alignment: .bottom) {
            if let banner = store.banner {
                BannerView(banner: banner).frame(maxWidth: 520).padding()
            }
        }
        .animation(.snappy, value: store.banner)
        .frame(minWidth: 860, minHeight: 560)
        .environment(\.mascotsPaused, !store.dashboardVisible)
        .task { await store.loadExtras() }
    }
}

private struct AccountGrid: View {
    @Bindable private var router = DashboardRouter.shared
    let accounts: [Account]

    var body: some View {
        CardFlow {
            ForEach(accounts) { a in
                AccountCard(account: a, selected: router.selectedSlot == a.number)
                    .onTapGesture { router.showDetails(a.number) }
            }
        }
    }
}

/// One group's cards under a header that collapses them. Collapsed groups are remembered on this
/// machine only.
private struct GroupSection: View {
    @AppStorage(Prefs.collapsedGroups) private var collapsedKeys = ""
    let section: AccountGroups.Section

    private var collapsed: Bool { collapsedKeys.split(separator: "\n").contains(Substring(section.id)) }
    private var title: String { section.name ?? "Ungrouped" }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button {
                var keys = Set(collapsedKeys.split(separator: "\n").map(String.init))
                if collapsed { keys.remove(section.id) } else { keys.insert(section.id) }
                withAnimation(.snappy) { collapsedKeys = keys.sorted().joined(separator: "\n") }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .rotationEffect(.degrees(collapsed ? 0 : 90))
                    Text(title).font(.headline)
                    Text("\(section.accounts.count)").font(.subheadline).foregroundStyle(.secondary).monospacedDigit()
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(title), \(section.accounts.count) accounts")
            .accessibilityValue(collapsed ? "Collapsed" : "Expanded")
            .accessibilityHint(collapsed ? "Shows this group's accounts" : "Hides this group's accounts")
            .contextMenu { if let name = section.name { GroupActions(name: name) } }
            .overlay(alignment: .trailing) {
                if let name = section.name {
                    Menu { GroupActions(name: name) } label: { Image(systemName: "ellipsis.circle") }
                        .menuStyle(.button).buttonStyle(.borderless).menuIndicator(.hidden).fixedSize()
                        .help("Rename or delete \(name)")
                        .accessibilityLabel("\(name) actions")
                        .offset(x: 28)
                }
            }
            if !collapsed { AccountGrid(accounts: section.accounts) }
        }
    }
}

struct AccountsPane: View {
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared
    @State private var filter = AccountFilter()

    var body: some View {
        ScrollView {
            if store.claudeSetup?.ready == false { ClaudeSetupBanner().padding([.horizontal, .top], 20) }
            if store.accounts.isEmpty {
                ContentUnavailableView {
                    Label("No accounts yet", systemImage: "person.crop.circle.badge.plus")
                } description: {
                    Text(store.refreshError ?? "Sign in with your Claude account to add it.")
                } actions: {
                    Button("Sign In…") { store.signInNew() }
                        .buttonStyle(.glassProminent)
                        .disabled(store.addLoginPending)
                    if store.canImportFromCswap {
                        Button("Import Accounts from cswap") { Task { await store.importFromCswap() } }
                            .buttonStyle(.glassProminent)
                    }
                }
                .padding(.top, 80)
            }
            let all = store.active.map { [$0] + store.nextInLine } ?? store.nextInLine
            let shown = filter.pruned(for: all).apply(all)
            if filter.isActive, !all.isEmpty {
                FilterBar(filter: $filter, shown: shown.count, total: all.count).padding([.horizontal, .top], 20)
            }
            if !all.isEmpty, shown.isEmpty {
                ContentUnavailableView {
                    Label("No accounts match", systemImage: "line.3.horizontal.decrease.circle")
                } actions: {
                    Button("Clear Filters") { filter = AccountFilter() }
                }
                .padding(.top, 40)
            } else {
                if let active = shown.first(where: \.active) {
                    ActiveAccountCard(account: active, selected: router.selectedSlot == active.number)
                        .onTapGesture { router.showDetails(active.number) }
                        .padding([.horizontal, .top], 20)
                }
                if AccountGroups.inUse(all) {
                    VStack(alignment: .leading, spacing: 20) {
                        ForEach(AccountGroups.sections(shown, excludingActive: true)) { GroupSection(section: $0) }
                    }
                    .padding(20)
                } else {
                    AccountGrid(accounts: shown.filter { !$0.active }).padding(20)
                }
            }
            OtherMachineAccountsSection()
        }
        // A click on empty space (not on a card, whose own tap wins) closes the details panel.
        .contentShape(.rect)
        .onTapGesture { router.showDetails(nil) }
        .inspector(isPresented: Binding(get: { router.selectedSlot != nil }, set: { if !$0 { router.showDetails(nil) } })) {
            if let slot = router.selectedSlot, let a = store.account(slot: slot) {
                AccountInspector(account: a).inspectorColumnWidth(min: 300, ideal: 340, max: 420)
            } else {
                ContentUnavailableView("Select an account", systemImage: "person.crop.square")
            }
        }
        .toolbar {
            ToolbarItemGroup {
                Menu {
                    Section("Add") {
                        Button("Sign In New Account…") { router.addSheet = .login }
                        Button("Add Current Claude Login…") { router.addSheet = .current }
                        Button("Add Setup Token / API Key…") { router.addSheet = .token }
                    }
                    SignInMenuSection(showsNewAccount: false)
                } label: { Label("Add or Sign In", systemImage: "plus") }
                FilterMenu(filter: $filter)
                Button { router.newGroup() } label: { Label("New Group…", systemImage: "folder.badge.plus") }
                    .help("Make a group and choose its accounts")
                    .disabled(store.accounts.isEmpty)
                Menu {
                    ForEach(AppStore.SwitchMode.allCases) { mode in
                        Button(mode.title) { Task { await store.switchNext(mode) } }
                    }
                } label: { Label("Switch", systemImage: "arrow.left.arrow.right") }
                    .help("Switch to another account (⌘] next, ⇧⌘] most headroom)")
                Button { Task { await store.refresh(); await store.loadExtras() } } label: {
                    Label("Refresh", systemImage: "arrow.clockwise").spinning(store.isRefreshing)
                }
                .help("Refresh (⌘R)")
                .disabled(store.isRefreshing)
            }
        }
        .sheet(item: $router.addSheet) { AddAccountSheet(mode: $0) }
        .sheet(isPresented: Binding(get: { router.replacingWithToken != nil },
                                    set: { if !$0 { router.replacingWithToken = nil } })) {
            if let slot = router.replacingWithToken, let account = store.account(slot: slot) {
                AddAccountSheet(mode: .token, replacing: account)
            }
        }
        .sheet(isPresented: Binding(get: { router.sharing != nil },
                                    set: { if !$0 { router.sharing = nil } })) {
            if let slot = router.sharing, let account = store.account(slot: slot) { ShareAccountSheet(account: account) }
        }
        .sheet(isPresented: Binding(get: { router.renamingGroup != nil },
                                    set: { if !$0 { router.renamingGroup = nil } })) {
            if let name = router.renamingGroup { RenameGroupSheet(name: name) }
        }
        .confirmationDialog("Delete group \(router.deletingGroup ?? "")?",
                            isPresented: Binding(get: { router.deletingGroup != nil },
                                                 set: { if !$0 { router.deletingGroup = nil } })) {
            Button("Delete Group", role: .destructive) {
                if let name = router.deletingGroup { Task { await store.deleteGroup(name) } }
            }
        } message: {
            let n = store.accounts.filter { $0.isInGroup(router.deletingGroup ?? "") }.count
            Text("Removes the group from \(n) account\(n == 1 ? "" : "s"). The accounts stay, in their other groups or Ungrouped.")
        }
        .sheet(isPresented: Binding(get: { router.newGroupSelection != nil },
                                    set: { if !$0 { router.newGroupSelection = nil } })) {
            NewGroupSheet(initial: router.newGroupSelection ?? [])
        }
    }
}


/// Whose accounts the AI section and the menu bar panel show: three equal tabs. In the 190 pt sidebar
/// a letter mark sits over each name, so "Antigravity" fits; the panel's `compact` row is text only, so
/// it stays below the active account in weight. The pick is a neutral raised fill: cyan is for live state.
struct ProviderTabs: View {
    @Binding var selection: AIProvider
    var compact = false

    var body: some View {
        HStack(spacing: 2) {
            ForEach(AIProvider.allCases) { provider in
                tab(provider, on: provider == selection)
            }
        }
        .padding(2)
        .background(.quaternary.opacity(0.6), in: .rect(cornerRadius: compact ? 7 : 9))
        .accessibilityElement(children: .contain)
        .accessibilityLabel("AI provider")
    }

    private func tab(_ provider: AIProvider, on: Bool) -> some View {
        Button { selection = provider } label: {
            Group {
                if compact {
                    Text(provider.title).font(.system(size: 12, weight: on ? .semibold : .medium))
                } else {
                    VStack(spacing: 3) {
                        Image(systemName: provider.icon).font(.system(size: 13, weight: on ? .semibold : .regular))
                            .frame(height: 16)
                        Text(provider.title).font(.system(size: 10.5, weight: on ? .semibold : .medium))
                    }
                }
            }
            .lineLimit(1).minimumScaleFactor(0.8)
            .frame(maxWidth: .infinity)
            .padding(.vertical, compact ? 3 : 6)
            .foregroundStyle(on ? .primary : .secondary)
            .background(on ? Color.primary.opacity(0.13) : .clear, in: .rect(cornerRadius: compact ? 5 : 7))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .help("Show \(provider.title) accounts")
    }
}
