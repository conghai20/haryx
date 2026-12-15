import HaryXCore
import SwiftUI

/// A provider's part of Accounts (every provider but Claude): its notices, then every account on the
/// card Claude's use, the one in use first, then by number.
struct OtherAccountsSection: View {
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared
    let id: String

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            ProviderNotices(id: id)
            CardFlow {
                ForEach(store.feed.list(id)) { a in
                    FeedAccountCard(account: a, selected: router.selectedOther == a.id)
                        .opensDetails(store.cardLabel(a)) { router.showDetails(other: a.id) }
                }
            }
        }
    }
}

/// Claude's grid card for any other provider's account, the same size and layout: mascot with its
/// provider badge, name, kind, badges, the reading of its tightest window over the other one, the
/// status line, and Switch (or Sign In Again), Run and the account menu.
struct FeedAccountCard: View {
    @Environment(AppStore.self) private var store
    let account: Feed.Account
    let selected: Bool

    var body: some View {
        let fill = selected ? AnyShapeStyle(Color.accentColor.opacity(0.18))
            : account.disabled ? AnyShapeStyle(.fill.quinary) : AnyShapeStyle(.fill.quaternary)
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 12) {
                ProviderMascot(provider: account.provider, key: account.mascotKey, mood: account.mood, size: 72)
                VStack(alignment: .leading, spacing: 3) {
                    Text(account.label).font(.headline).lineLimit(1).truncationMode(.middle)
                        .foregroundStyle(account.disabled ? .secondary : .primary)
                    Text(meta).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle).help(meta)
                    FeedBadges(account: account)
                }
                Spacer(minLength: 0)
            }
            FeedReading(account: account)
            FeedStatusLine(account: account)
            HStack {
                FeedPrimaryAction(account: account)
                Spacer()
                Button { store.run(account) } label: { Image(systemName: "terminal") }
                    .buttonStyle(.glass)
                    .disabled(!account.signedIn)
                    .accessibilityLabel("Run \(store.providerName(account.provider)) as this account")
                    .help("Open \(store.providerName(account.provider)) as \(account.label) in a terminal, in a folder you pick")
                CardMenu(name: account.label) { FeedAccountMenu(account: account) }
            }
            .controlSize(.small)
        }
        .padding(14)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(fill, in: .rect(cornerRadius: 16))
        .badgeRing(fill)
        .contentShape(.rect(cornerRadius: 16))
        .contextMenu { FeedAccountMenu(account: account) }
    }

    /// The email when the name is an alias, then the kind ("ChatGPT", "API key …abcd").
    private var meta: String {
        if let zed = SwapProviders.detail(account) { return zed }
        return [account.email == account.label ? nil : account.email, store.kind(account)].compactMap { $0 }.joined(separator: " · ")
    }
}

/// In use (or Antigravity's next run), the plan, and the Off or At limit badges.
struct FeedBadges: View {
    @Environment(AppStore.self) private var store
    let account: Feed.Account

    var body: some View {
        HStack(spacing: 4) {
            if account.active { PlanBadge(text: "In use", tint: Brand.cyanText) }
            if store.isNextRun(account) {
                PlanBadge(text: "Next run", tint: Brand.cyanText).help("A run without an account starts as this one")
            }
            if let plan = account.plan, !plan.isEmpty { PlanBadge(text: plan, tint: .secondary) }
            if account.disabled { PlanBadge(text: "Off", tint: .gray) }
            if account.tightest?.pct ?? 0 >= ProviderRules.atLimit { AtLimitBadge() }
        }
    }
}

/// The tightest window leads (Display Card figure, staff, pace); the next tightest is the Week Staff
/// line, a week drawn as its Week Tide.
struct FeedReading: View {
    let account: Feed.Account
    var figureSize: CGFloat = 28

    @ViewBuilder var body: some View {
        // Zed has no reading: no empty figure and bars, its status line says so instead.
        if account.windows.isEmpty, !SwapProviders.readsUsage(account.provider) { EmptyView() } else { reading }
    }

    @ViewBuilder private var reading: some View {
        let lead = account.tightest
        let other = Feed.tightest(account.windows.filter { $0 != lead })
        let week = other?.kind == "sevenDay" ? other : lead?.kind == "sevenDay" ? lead : nil
        // A model window's group goes on the status line: beside the figure only its span fits.
        let leadSpan = lead.map { $0.group == nil ? $0.label : $0.label.components(separatedBy: " · ").last ?? $0.label }
        CardReading(lead: lead?.usage(), leadLabel: leadSpan ?? (account.windows.isEmpty ? "No limits read" : "—"),
                    // The same model group is said once, on the status line.
                    other: other?.usage(), otherTitle: (other?.group == lead?.group ? other?.shortLabel : other?.label) ?? "—",
                    otherSeconds: other?.seconds ?? UsageWindow.sevenDaySeconds,
                    readings: other?.kind == "sevenDay" ? [] : nil, weekPace: week?.usage(),
                    off: account.disabled, figureSize: figureSize)
    }
}

/// One reserved caption line: why there is no reading, or nothing.
struct FeedStatusLine: View {
    let account: Feed.Account

    var body: some View {
        let (text, warn) = Self.status(account)
        Text(text ?? " ")
            .font(.caption).foregroundStyle(warn ? Brand.warn : .secondary)
            .lineLimit(1).truncationMode(.tail)
            .help(text ?? "")
    }

    static func status(_ a: Feed.Account) -> (String?, Bool) {
        if !a.signedIn { return ("Sign-in needed", true) }
        if a.disabled { return ("Off: out of rotation", false) }
        if let error = a.usageError { return (error, true) }
        if a.isAtLimit { return (LimitCopy.atLimitUntil(a.limitResetsAt), false) }
        if a.windows.isEmpty, !SwapProviders.readsUsage(a.provider) { return (SwapProviders.noUsageNote(a.provider), false) }
        if a.windows.isEmpty { return (a.isAPIKey ? "API key: billed per token, no 5-hour or weekly limit" : "No reading yet", false) }
        if let stale = a.windows.first(where: \.stale) { return ("\(stale.label): last reading shown", false) }
        if let group = a.tightest?.group { return ("Closest to its limit: \(group)", false) }
        return (nil, false)
    }
}

/// Sign In Again for a signed-out sign-in, else Switch when the provider switches; nothing otherwise.
struct FeedPrimaryAction: View {
    @Environment(AppStore.self) private var store
    let account: Feed.Account
    var prominent = false

    var body: some View {
        if !account.signedIn, store.offersSignIn(account) {
            Button(account.provider == "antigravity" ? "Sign In" : "Sign In Again") { store.signIn(account) }
                .buttonStyle(.glassProminent).tint(Brand.warn)
                .help("Sign \(account.label) in again; it keeps its number and name")
        } else if store.canSwitch(account) {
            Group {
                if account.isAtLimit && !account.active {
                    // Still switchable, but never the prominent action: it has no headroom.
                    Button("Switch") { Task { await store.switchTo(account) } }
                        .buttonStyle(.borderless).foregroundStyle(.secondary)
                } else if prominent {
                    Button("Switch") { Task { await store.switchTo(account) } }.buttonStyle(.glassProminent)
                } else {
                    Button("Switch") { Task { await store.switchTo(account) } }.buttonStyle(.glass)
                }
            }
            .disabled(store.isBusy(account.provider))
            .help(account.isAtLimit && !account.active
                  ? "\(LimitCopy.atLimitUntil(account.limitResetsAt)): switching to it gives no headroom"
                  : "Make \(account.label) the account a plain `\(account.provider)` uses")
        }
    }
}

/// The account menu of a card and its right-click.
struct FeedAccountMenu: View {
    @Environment(AppStore.self) private var store
    let account: Feed.Account

    var body: some View {
        let router = DashboardRouter.shared
        if store.canSwitch(account) {
            Button("Switch") { Task { await store.switchTo(account) } }
        }
        Button("Run…") { store.run(account) }.disabled(!account.signedIn)
        if store.offersSignIn(account) {
            Button(account.signedIn ? "Sign In Again…" : "Sign In…") { store.signIn(account) }
        }
        if account.provider == "codex", account.signedIn, let codex = store.codexAccount(account) {
            Button("Continue a Session Here…") { router.open(.codex(.handoff(codex))) }
        }
        if let rename = store.renameSheet(account) {
            Button("Rename…") { router.providerSheet = rename }
        }
        Button("Show Details") { router.showDetails(other: account.id) }
        Divider()
        Button("Remove…", role: .destructive) { router.removing = account }
    }
}
