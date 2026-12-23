import AppKit
import HaryXCore
import SwiftUI

/// The providers besides Claude: the feed that reads them, which ones the pages show, and the actions
/// a card, the side panel and the menu bar panel run on any provider's account.
extension AppStore {
    func wireFeed() {
        feed.cliProvider = { [weak self] in self?.cli }
        feed.beforeRead = { [weak self] ids in
            if ids.contains("codex") { await self?.codex.repair() }
        }
        feed.onRead = { [weak self] provider, accounts in self?.handOut(provider, accounts) }
        codex.reload = { [weak self] in await self?.feed.refresh(["codex"]) }
        gemini.reload = { [weak self] in await self?.feed.refresh(["gemini"]) }
        antigravity.reload = { [weak self] in await self?.feed.refresh(["antigravity"]) }
    }

    /// Each store gets its accounts in its own model, decoded from the feed's `extras`.
    private func handOut(_ provider: Feed.Provider, _ accounts: [Feed.Account]?) {
        func typed<T: Decodable>(_ type: T.Type) -> [T] {
            (accounts ?? []).sorted { $0.num < $1.num }.compactMap { try? $0.decodeExtras(T.self) }
        }
        let error = provider.error ?? "Couldn't read \(provider.name)'s accounts."
        switch provider.id {
        case "codex":
            accounts == nil ? codex.apply(error: error) : codex.apply(typed(Codex.Account.self))
        case "gemini":
            accounts == nil ? gemini.apply(error: error) : gemini.apply(typed(Gemini.Account.self))
        case "antigravity":
            guard let accounts else { return antigravity.apply(error: error) }
            antigravity.apply(typed(Antigravity.Account.self), autoSwitch: provider.autoSwitch?.on ?? false)
            DashboardRouter.shared.resolveOpenRow(antigravityHasAccount: !accounts.isEmpty)
        case let id where SwapProviders.contains(id):
            guard let accounts else { return }
            handOutSwap(provider, accounts)
        default: break
        }
    }

    /// Grok, Copilot, Zed and Kiro have no store: their notices and widget rows come straight from the feed.
    /// Zed reads no usage, so it only has the signed-out notice.
    private func handOutSwap(_ provider: Feed.Provider, _ accounts: [Feed.Account]) {
        let previous = swapSeen[provider.id] ?? []
        swapSeen[provider.id] = accounts
        notifier.handle(NotificationRules.feed(name: provider.name, previous: previous, current: accounts),
                        scope: .feed(provider.id))
        publishFeedWidget(provider.id, accounts)
    }

    /// At launch: every provider, Antigravity (whose read calls Google per account) after the others.
    func launchFeed() async {
        await feed.refresh(FeedStore.ids.filter { $0 != "antigravity" })
        // Once, on its own so it holds up no other provider: without it Antigravity has no row in
        // the panel and no count in the filter until a page that shows it opens.
        await feed.refresh(["antigravity"])
    }

    /// Each app poll. With the panel and dashboard closed only Codex is read, for its alerts and the
    /// widget, as before; Antigravity is read on open and Refresh only.
    func pollFeed() async {
        let onScreen = panelVisible || dashboardVisible
        let ids = onScreen ? feed.shownIds.filter { $0 != "antigravity" }
            : (codex.accounts?.isEmpty == false ? ["codex"] : [])
        await feed.refresh(ids)
        await codex.poll()
    }

    /// Accounts opened: every shown provider, and the install checks and settings its notices use.
    func openedAccounts() async {
        async let read: Void = feed.refresh()
        async let codexSettings: Void = codex.settings()
        async let geminiCheck: Void = gemini.checkInstall()
        async let agyCheck: Void = antigravity.checkInstall()
        _ = await (read, codexSettings, geminiCheck, agyCheck)
    }

    /// Refresh and ⌘R: the feed, Claude, Codex's settings and both Sessions lists.
    func refreshAll() async {
        feed.retryFeed()
        async let claude: Void = refresh()
        async let others: Void = openedAccounts()
        _ = await (claude, others)
        // Only once Sessions has shown them; the app poll keeps them fresh from then on.
        if codex.sessions != nil { await codex.reloadSessions() }
        await loadExtras()
    }

    /// Refreshes one provider: the panel's open row, a section's Refresh.
    func refresh(provider id: String) async {
        if id == "claude" { return await refresh() }
        if id == "codex" { async let s: Void = codex.reloadAuto(); await feed.refresh([id]); await s; return }
        await feed.refresh([id])
    }

    // MARK: which providers show

    func accountCount(_ id: String) -> Int { id == "claude" ? accounts.count : feed.list(id).count }

    func providerName(_ id: String) -> String {
        id == "claude" ? "Claude" : feed.providers[id]?.name ?? ProviderNames.name(id)
    }

    /// What a provider supports. Claude's are known; the feed reads only the others.
    func supports(_ id: String) -> Feed.Supports {
        id == "claude" ? Feed.Supports(switch: true, sessions: true, autoSwitch: true, wake: true, mappings: true, profiles: true, ci: true)
            : feed.providers[id]?.supports ?? Feed.Supports()
    }

    /// The providers the AI pages and the panel show (`ProviderRules.shown`): switched on in
    /// Preferences; Claude always, the others with accounts or a failed read.
    var shownProviders: [String] {
        ProviderRules.shown(hidden: feed.hidden,
                            accounts: Dictionary(uniqueKeysWithValues: Feed.order.map { ($0, accountCount($0)) }),
                            failed: Set(feed.providers.values.filter { $0.error != nil }.map(\.id)))
    }

    /// Each account's tightest window, % used, for a folded section's summary.
    func tightestUsed(_ id: String) -> [Double?] {
        id == "claude" ? accounts.map { $0.usage?.leadPct } : feed.list(id).map { $0.tightest?.pct }
    }

    /// The shown providers the filter row lets through (`Prefs.providerFilter`), for Accounts, Usage
    /// and Sessions; `where` narrows them to the ones a page covers.
    func filteredProviders(_ pick: String, where covers: (String) -> Bool = { _ in true }) -> [String] {
        let shown = shownProviders.filter(covers)
        return shown.contains(pick) ? [pick] : shown
    }

    /// The menu bar panel's open row: the saved one while it is shown, else the first shown.
    var panelRow: String {
        let rows = shownProviders
        let saved = DashboardRouter.shared.openRow
        return rows.contains(saved) ? saved : rows[0]
    }

    /// The menu bar's %: the open row's in-use account when it has a reading, else Claude's.
    var menuBarPct: Double? {
        let row = panelRow
        if row != "claude", let pct = feed.inUse(row)?.tightest?.pct { return pct }
        return active?.usage?.leadPct
    }

    /// Antigravity's account `haryx ai run` starts as with no account named, while its auto mode is on.
    func isNextRun(_ a: Feed.Account) -> Bool {
        a.provider == "antigravity" && antigravity.autoSwitch && Feed.mostLeft(feed.list("antigravity"))?.id == a.id
    }

    /// What VoiceOver reads for a feed account's card.
    func cardLabel(_ a: Feed.Account) -> String {
        let lead = a.tightest
        return ProviderRules.cardLabel(name: a.label, provider: providerName(a.provider), pct: lead?.pct,
                                       span: lead?.label, inUse: a.active)
    }

    /// What VoiceOver reads for a Claude account's card.
    func cardLabel(_ a: Account) -> String {
        let usage = a.usage
        let weekLeads = usage?.weekLeads ?? false
        return ProviderRules.cardLabel(name: a.displayName, provider: "Claude", pct: usage?.leadPct,
                                       span: weekLeads ? "Week" : "5-hour", inUse: a.active)
    }

    // MARK: actions on any provider's account

    func codexAccount(_ a: Feed.Account) -> Codex.Account? { codex.accounts?.first { $0.num == a.num } }
    func geminiAccount(_ a: Feed.Account) -> Gemini.Account? { gemini.accounts?.first { $0.num == a.num } }
    func antigravityAccount(_ a: Feed.Account) -> Antigravity.Account? { antigravity.accounts?.first { $0.num == a.num } }

    func canSwitch(_ a: Feed.Account) -> Bool { !a.active && a.signedIn && supports(a.provider).switch }

    /// Codex's ChatGPT sign-ins and Antigravity's Google sign-ins sign in again; keys never do.
    func offersSignIn(_ a: Feed.Account) -> Bool {
        switch a.provider {
        case "codex": !a.isAPIKey
        case "antigravity": true
        case let id where SwapProviders.contains(id): !a.signedIn && !a.isAPIKey
        default: false
        }
    }

    func isBusy(_ provider: String) -> Bool {
        switch provider {
        case "codex": codex.busy
        case "gemini": gemini.busy
        case "antigravity": antigravity.busy
        default: false
        }
    }

    func switchTo(_ a: Feed.Account) async {
        switch a.provider {
        case "codex": if let t = codexAccount(a) { await codex.switchTo(t) }
        case "gemini": if let t = geminiAccount(a) { await gemini.makeDefault(t) }
        case let id where SwapProviders.contains(id): await switchSwap(a)
        default: if let error = await feed.run(a.provider, ["switch", String(a.num)]) { flash(error, error: true) }
        }
    }

    func signIn(_ a: Feed.Account) {
        switch a.provider {
        case "codex": if let t = codexAccount(a) { signInCodex(again: t) }
        case "antigravity": if let t = antigravityAccount(a) { signInAntigravity(t) }
        case let id where SwapProviders.contains(id): signInSwap(id, again: a)
        default: break
        }
    }

    func remove(_ a: Feed.Account, everywhere: Bool = false) async {
        switch a.provider {
        case "codex": if let t = codexAccount(a) { await codex.remove(t, everywhere: everywhere) }
        case "gemini": if let t = geminiAccount(a) { await gemini.remove(t, everywhere: everywhere) }
        case "antigravity": if let t = antigravityAccount(a) { await antigravity.remove(t, everywhere: everywhere) }
        default: if let error = await feed.run(a.provider, ["remove", String(a.num)] + RemovalText.flags(everywhere: everywhere)) { flash(error, error: true) }
        }
        if DashboardRouter.shared.selectedOther == a.id { DashboardRouter.shared.showDetails(nil) }
    }

    /// The rename sheet of a provider with a store; nil for one without (no rename offered).
    func renameSheet(_ a: Feed.Account) -> ProviderSheet? {
        switch a.provider {
        case "codex": codexAccount(a).map { .codex(.rename($0)) }
        case "gemini": geminiAccount(a).map { .gemini(.rename($0)) }
        case "antigravity": antigravityAccount(a).map { .antigravity(.rename($0)) }
        case let id where SwapProviders.contains(id): .swap(.rename(a))
        default: nil
        }
    }

    /// What the remove confirmation says happens.
    static func removeMessage(_ provider: String) -> String {
        switch provider {
        case "codex": "HaryX deletes its saved copy of this sign-in. The sign-in Codex uses now is left alone."
        case "gemini": "HaryX forgets this account and its stored key."
        case "antigravity": "Removes the account and its Antigravity profile: its sign-in, conversations and settings."
        case let id where SwapProviders.contains(id): SwapProviders.removeMessage
        default: "HaryX forgets this account."
        }
    }

    /// `haryx ai --provider <id> run N` in a terminal, in a folder the user picks: switches when the
    /// provider has an active account (Codex), else opens that account without changing the default.
    func run(_ a: Feed.Account) {
        guard let dir = AppStore.chooseFolder(prompt: "Run \(providerName(a.provider)) Here") else { return }
        guard let cli else { return flash(CLIError.notFound.localizedDescription, error: true) }
        openTerminal(command: "\(shellQuote(cli.executable.path)) ai --provider \(shellQuote(a.provider)) run \(a.num)", folder: dir)
    }

    /// "ChatGPT", "API key …abcd", "Vertex my-proj (us-central1)", "Google sign-in".
    func kind(_ a: Feed.Account) -> String? {
        switch (a.provider, a.credential) {
        case ("gemini", _): return geminiAccount(a)?.kind
        case (_, "api_key"): return a.keyHint.map { "API key …\($0)" } ?? "API key"
        case (_, "chatgpt"): return "ChatGPT"
        case (_, "google"): return "Google sign-in"
        case (_, let other): return other
        }
    }
}

/// A Gemini, Antigravity or Codex sheet, opened from anywhere through the router.
enum ProviderSheet: Identifiable {
    case codex(CodexSheet), gemini(GeminiSheet), antigravity(AntigravitySheet), swap(SwapSheet)

    var id: String {
        switch self {
        case .codex(let s): "codex-\(s.id)"
        case .gemini(let s): "gemini-\(s.id)"
        case .antigravity(let s): "antigravity-\(s.id)"
        case .swap(let s): "swap-\(s.id)"
        }
    }
}

private struct ProviderSheets: ViewModifier {
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared

    func body(content: Content) -> some View {
        content
            .sheet(item: $router.providerSheet) { sheet in
                switch sheet {
                case .codex(let s): CodexSheetView(sheet: s)
                case .gemini(let s): GeminiSheetView(sheet: s)
                case .antigravity(let s): AntigravitySheetView(sheet: s) { store.signInAntigravity($0) }
                case .swap(let s): SwapSheetView(sheet: s)
                }
            }
            .confirmationDialog("Remove \(router.removing?.label ?? "")?",
                                isPresented: Binding(get: { router.removing != nil }, set: { if !$0 { router.removing = nil } }),
                                presenting: router.removing) { a in
                RemoveButtons(offersEverywhere: store.canRemoveEverywhere) { everywhere in
                    Task { await store.remove(a, everywhere: everywhere) }
                }
            } message: { a in
                Text(RemovalText.message(AppStore.removeMessage(a.provider), offersEverywhere: store.canRemoveEverywhere))
            }
    }
}

/// The answers to "Remove …?": from this Mac, or from every machine that syncs.
struct RemoveButtons: View {
    let offersEverywhere: Bool
    let remove: (_ everywhere: Bool) -> Void

    var body: some View {
        Button(offersEverywhere ? RemovalText.hereButton : "Remove", role: .destructive) { remove(false) }
        if offersEverywhere {
            Button(RemovalText.everywhereButton, role: .destructive) { remove(true) }
        }
    }
}

extension View {
    /// The provider sheets and the remove confirmation, on the page that hosts the cards.
    func providerSheets() -> some View { modifier(ProviderSheets()) }
}
