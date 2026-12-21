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
    case accounts, usage, sessions, autoSwitch, wake, ciSecrets, mappings, profiles, config, maintenance, secondBrain, haryxAccount, team, preferences, about
    var id: String { rawValue }

    var heading: DashboardHeading {
        switch self {
        case .accounts, .usage, .sessions: .monitor
        case .autoSwitch, .wake, .ciSecrets, .mappings: .automate
        case .secondBrain, .profiles, .config, .maintenance: .setUp
        case .haryxAccount, .team, .preferences, .about: .app
        }
    }

    var group: DashboardGroup {
        switch self {
        case .accounts, .usage, .sessions, .autoSwitch, .wake, .ciSecrets, .mappings, .secondBrain, .profiles, .config, .maintenance: .ai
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
        case .ciSecrets: "CI secrets"
        case .mappings: "Folder mappings"
        case .secondBrain: "Second brain"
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
        case .ciSecrets: "key.horizontal"
        case .mappings: "folder.badge.person.crop"
        case .secondBrain: "brain"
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

extension View {
    /// The frame every settings-style pane uses (DESIGN.md "Settings Row"): the Form in the HaryX
    /// settings style, one column as wide as the window, inside a scroll area that fills it.
    func paneFrame() -> some View {
        ScrollView {
            // The tide style is a plain stack, so the page scrolls as one; a list inside it (the
            // This machine table) keeps its own scrolling.
            formStyle(.tide)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// Lets the menu bar deep-link into the dashboard.
@MainActor @Observable
final class DashboardRouter {
    static let shared = DashboardRouter()
    var section: DashboardSection? = .accounts
    /// What the menu bar panel's open row was saved as: a provider id, or the tabbed version's tab
    /// (`google` until Antigravity's accounts are known, see `resolveOpenRow`).
    private var savedRow = Prefs.d.string(forKey: Prefs.aiProvider)
    /// The menu bar panel's open row, a provider id; remembered on this machine.
    var openRow: String {
        get { OpenRowMigration.openRow(saved: savedRow, antigravityHasAccount: false) }
        set {
            savedRow = newValue
            Prefs.d.set(newValue, forKey: Prefs.aiProvider)
        }
    }

    /// The tabbed version's `google` tab becomes Antigravity's row or Gemini's, written back once.
    func resolveOpenRow(antigravityHasAccount: Bool) {
        guard savedRow == "google" else { return }
        openRow = OpenRowMigration.openRow(saved: savedRow, antigravityHasAccount: antigravityHasAccount)
    }


    /// The Claude account the details panel shows.
    var selectedSlot: Int?
    /// Another provider's account the details panel shows (a feed id, `codex:1`).
    var selectedOther: String?
    /// A Gemini, Antigravity or Codex sheet, opened from a card, a header, the toolbar or the panel.
    var providerSheet: ProviderSheet?
    /// The account whose removal is being confirmed.
    var removing: Feed.Account?
    /// Accounts the next export starts with ticked, set by a card's "Export…".
    var exportSelection: Set<Int>?

    /// How long the details panel takes to open or close, with the cards moving and resizing alongside.
    static let detailsAnimation = Animation.smooth(duration: 0.32)

    /// Opens the details panel on `slot`, or closes it with nil. Animated, so the cards move and
    /// resize with the panel instead of jumping to their new places; instant under Reduce Motion and
    /// when the panel is already open.
    func showDetails(_ slot: Int?) {
        setDetails(slot: slot, other: nil)
    }

    /// Opens the details panel on another provider's account (a feed id).
    func showDetails(other id: String) {
        setDetails(slot: nil, other: id)
    }

    private func setDetails(slot: Int?, other: String?) {
        guard slot != selectedSlot || other != selectedOther else { return }
        let change = { self.selectedSlot = slot; self.selectedOther = other }
        // Animate only the panel opening or closing. Moving between accounts with it open changes
        // only its contents; animating that re-laid out the whole window every frame (~0.8 s CPU a click).
        let wasOpen = selectedSlot != nil || selectedOther != nil
        let opensOrCloses = wasOpen != (slot != nil || other != nil)
        if !opensOrCloses || NSWorkspace.shared.accessibilityDisplayShouldReduceMotion { change() }
        else { withAnimation(Self.detailsAnimation, change) }
    }

    /// A deep link to a Claude account.
    func select(_ slot: Int) {
        section = .accounts
        selectedOther = nil
        selectedSlot = slot
    }

    /// Opens the dashboard on a section.
    func open(_ section: DashboardSection) {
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
        section = .accounts
        newGroupSelection = slots
        DashboardWindow.shared.show()
    }

    /// Opens the Accounts pane with a Gemini, Antigravity or Codex sheet (the panel's ＋ menu).
    func open(_ sheet: ProviderSheet) {
        section = .accounts
        providerSheet = sheet
        DashboardWindow.shared.show()
    }

    /// The Accounts pane's add sheet, when it is up.
    var addSheet: AddAccountSheet.Mode?

    /// Opens the Accounts pane with the add sheet in this mode (the menu bar panel's ＋ menu).
    func add(_ mode: AddAccountSheet.Mode) {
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
                    Section(heading.title) {
                        ForEach(heading.sections) { section in
                            Label(section.title, systemImage: section.icon).tag(section)
                        }
                    }
                }
            }
            .safeAreaInset(edge: .top) {
                BrandLockup(size: 20)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 12).padding(.vertical, 6)
            }
            .safeAreaInset(edge: .bottom) { AccountFooter() }
            .navigationSplitViewColumnWidth(min: 190, ideal: 210)
        } detail: {
            Group {
                switch router.section ?? .accounts {
                case .accounts: AccountsPane()
                case .usage: UsagePane()
                case .sessions: SessionsPane()
                case .autoSwitch: AutoSwitchPane()
                case .wake: ForProviders(\.wake) { WakePane() }
                case .ciSecrets: ForProviders(\.ci) { CiSecretsPane() }
                case .mappings: ForProviders(\.mappings) { MappingsPane() }
                case .secondBrain: SecondBrainPane()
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
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared
    let accounts: [Account]

    var body: some View {
        CardFlow {
            ForEach(accounts) { a in
                AccountCard(account: a, selected: router.selectedSlot == a.number)
                    .opensDetails(store.cardLabel(a)) { router.showDetails(a.number) }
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
        VStack(alignment: .leading, spacing: 10) {
            Button {
                var keys = Set(collapsedKeys.split(separator: "\n").map(String.init))
                if collapsed { keys.remove(section.id) } else { keys.insert(section.id) }
                withAnimation(.snappy) { collapsedKeys = keys.sorted().joined(separator: "\n") }
            } label: {
                // A level below the provider's header: smaller, secondary, and a folder, as a card
                // names its group.
                HStack(spacing: 6) {
                    Image(systemName: "chevron.right")
                        .font(.caption2.weight(.semibold))
                        .rotationEffect(.degrees(collapsed ? 0 : 90))
                        .frame(width: 10)
                    Image(systemName: "folder").font(.caption)
                    Text(title).font(.subheadline.weight(.semibold))
                    Text("\(section.accounts.count)").font(.subheadline).foregroundStyle(.tertiary).monospacedDigit()
                }
                .foregroundStyle(.secondary)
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
            if !collapsed {
                // Indented under the chevron, with a hairline rail down the group's cards.
                AccountGrid(accounts: section.accounts)
                    .padding(.leading, 16)
                    .overlay(alignment: .leading) {
                        Rectangle().fill(.separator).frame(width: 1).padding(.leading, 4.5)
                    }
            }
        }
    }
}

/// AI › Accounts: a section per shown provider with accounts, in provider order, filtered. Claude's is
/// its own content (banners, groups, cards); the others draw every account on the same card.
struct AccountsPane: View {
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared
    @State private var filter = AccountFilter()
    @AppStorage(Prefs.providerFilter) private var pick = ""

    private var shownIDs: [String] { store.filteredProviders(pick) }
    private var claudeShown: Bool { shownIDs.contains("claude") }

    private func dropHiddenSelection() {
        if router.selectedSlot != nil, !claudeShown { router.showDetails(nil) }
        if let id = router.selectedOther, let a = store.feed.account(id: id), !shownIDs.contains(a.provider) {
            router.showDetails(nil)
        }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 32) {
                FeedOutdatedNotice()
                ProviderFilterRow()
                ForEach(store.filteredProviders(pick), id: \.self) { id in
                    CollapsibleProviderSection(id: id, showsAdd: true) {
                        if id == "claude" { ClaudeAccountsSection(filter: $filter) } else { OtherAccountsSection(id: id) }
                    }
                }
            }
            .padding(20)
        }
        // A click on empty space (not on a card, whose own tap wins) closes the details panel.
        .contentShape(.rect)
        .onTapGesture { router.showDetails(nil) }
        .inspector(isPresented: Binding(get: { router.selectedSlot != nil || router.selectedOther != nil },
                                        set: { if !$0 { router.showDetails(nil) } })) {
            Group {
                // Only an account the provider filter shows: the details never outlive the filter.
                if let slot = router.selectedSlot, claudeShown, let a = store.account(slot: slot) {
                    AccountInspector(account: a)
                } else if let id = router.selectedOther, let a = store.feed.account(id: id), shownIDs.contains(a.provider) {
                    FeedInspector(account: a)
                } else {
                    ContentUnavailableView("Select an account", systemImage: "person.crop.square")
                }
            }
            .inspectorColumnWidth(min: 300, ideal: 340, max: 420)
        }
        .toolbar {
            ToolbarItemGroup {
                Menu {
                    let ids = ProviderRules.addMenu(hidden: store.feed.hidden)
                    ForEach(ids, id: \.self) { id in
                        Section(store.providerName(id)) { ProviderAddActions(id: id) }
                    }
                    if ids.contains("claude") { SignInMenuSection(showsNewAccount: false) }
                } label: { Label("Add Account", systemImage: "plus") }
                    .help("Add an account for any AI tool")
                // Claude's own tools (its filter, groups, switch strategies) only while Claude is shown.
                if claudeShown {
                    FilterMenu(filter: $filter)
                    Button { router.newGroup() } label: { Label("New Group…", systemImage: "folder.badge.plus") }
                        .help("Make a group of Claude accounts and choose them")
                        .disabled(store.accounts.isEmpty)
                    Menu {
                        ForEach(AppStore.SwitchMode.allCases) { mode in
                            Button(mode.title) { Task { await store.switchNext(mode) } }
                        }
                    } label: { Label("Switch", systemImage: "arrow.left.arrow.right") }
                        .help("Switch to another Claude account (⌘] next, ⇧⌘] most headroom)")
                }
                Button { Task { await store.refreshAll() } } label: {
                    Label("Refresh", systemImage: "arrow.clockwise").spinning(store.isRefreshing || store.feed.isLoading)
                }
                .help("Refresh (⌘R)")
                .disabled(store.isRefreshing)
            }
        }
        .task { await store.openedAccounts() }
        // A filter that leaves the selected account out closes its details.
        .onChange(of: shownIDs) { dropHiddenSelection() }
        .onAppear { dropHiddenSelection() }
        .providerSheets()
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

/// Claude's part of Accounts, as it was before the providers shared the page: the setup banner, the
/// first-run sign-in, the filter, the In use card, then the groups or the grid.
private struct ClaudeAccountsSection: View {
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared
    @Binding var filter: AccountFilter

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            if store.claudeSetup?.ready == false { ClaudeSetupBanner() }
            if store.accounts.isEmpty {
                ContentUnavailableView {
                    Label("No accounts yet", systemImage: "person.crop.circle.badge.plus")
                } description: {
                    Text(store.refreshError ?? "Sign in with your Claude account to add it, or add another AI tool's account with Add Account.")
                } actions: {
                    Button("Sign In…") { store.signInNew() }
                        .buttonStyle(.glassProminent)
                        .disabled(store.addLoginPending)
                    if store.canImportFromCswap {
                        Button("Import Accounts from cswap") { Task { await store.importFromCswap() } }
                            .buttonStyle(.glassProminent)
                    }
                }
                .padding(.top, 40)
            }
            let all = store.active.map { [$0] + store.nextInLine } ?? store.nextInLine
            let shown = filter.pruned(for: all).apply(all)
            if filter.isActive, !all.isEmpty {
                FilterBar(filter: $filter, shown: shown.count, total: all.count)
            }
            if !all.isEmpty, shown.isEmpty {
                ContentUnavailableView {
                    Label("No accounts match", systemImage: "line.3.horizontal.decrease.circle")
                } actions: {
                    Button("Clear Filters") { filter = AccountFilter() }
                }
            } else {
                if let active = shown.first(where: \.active) {
                    ActiveAccountCard(account: active, selected: router.selectedSlot == active.number)
                        .opensDetails(store.cardLabel(active)) { router.showDetails(active.number) }
                }
                if AccountGroups.inUse(all) {
                    VStack(alignment: .leading, spacing: 20) {
                        ForEach(AccountGroups.sections(shown, excludingActive: true)) { GroupSection(section: $0) }
                    }
                } else {
                    AccountGrid(accounts: shown.filter { !$0.active })
                }
            }
            OtherMachineAccountsSection()
        }
    }
}
