import HaryXCore
import SwiftUI

/// A collapsed row of the menu bar panel: the provider's in-use account (18 pt mascot with its badge),
/// the provider, the account, and its tightest window's % and reset clock. A click opens the row.
struct ProviderRow: View {
    @Environment(AppStore.self) private var store
    let id: String
    let open: () -> Void
    @State private var hovered = false

    var body: some View {
        let reading = self.reading
        Button(action: open) {
            HStack(spacing: 8) {
                mascot
                Text(store.providerName(id)).fontWeight(.medium)
                Text(reading.name).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 6)
                Text(reading.pct.map { "\(Int($0))%" } ?? "—")
                    .foregroundStyle((reading.pct ?? 0) >= 85 ? Brand.usageTextFill(UsageWindow(pct: reading.pct)) : .primary)
                Text(reading.clock ?? "").foregroundStyle(.secondary).frame(minWidth: 44, alignment: .trailing)
                Image(systemName: "chevron.right").font(.caption2.weight(.semibold)).foregroundStyle(.tertiary)
            }
            .font(.system(size: 12).monospacedDigit())
            .padding(.horizontal, 8).padding(.vertical, 5)
            .background(hovered ? AnyShapeStyle(.quaternary.opacity(0.5)) : AnyShapeStyle(.clear), in: .rect(cornerRadius: 6))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { hovered = $0 }
        .accessibilityLabel("\(store.providerName(id)), \(reading.name)\(reading.pct.map { ", \(Int($0)) percent used" } ?? "")")
        .accessibilityHint("Shows \(store.providerName(id))'s accounts")
    }

    @ViewBuilder private var mascot: some View {
        if id == "claude" {
            if let a = store.active {
                MascotView(style: store.style(for: a), mood: store.mood(for: a), size: 18, phase: store.phase(for: a), badge: "claude")
            } else {
                ProviderLogo(provider: id, size: 18)
            }
        } else if let a = store.feed.inUse(id) {
            ProviderMascot(provider: id, key: a.mascotKey, mood: a.mood, size: 18)
        }
    }

    private var reading: (name: String, pct: Double?, clock: String?) {
        if id == "claude" {
            guard let a = store.active else { return ("No account in use", nil, nil) }
            let five = a.usage?.fiveHour, week = a.usage?.sevenDay
            let weekLeads = a.usage?.weekLeads ?? false
            return (a.displayName, a.usage?.leadPct, weekLeads ? week?.resetsAt.map(Feed.Window.clock) : five?.clock)
        }
        guard let a = store.feed.inUse(id) else { return ("No account", nil, nil) }
        let tight = a.tightest
        return (a.label, tight?.pct, tight?.resetsAt.map(Feed.Window.clock))
    }
}

/// The open row of any provider but Claude: its notices, the account in use with each window as a
/// Usage Bar, the others in Claude's next-in-line columns (Switch, Sign In or Run), then Run and the
/// way into the dashboard.
struct ProviderPanelBody: View {
    @Environment(AppStore.self) private var store
    let id: String

    var body: some View {
        let accounts = store.feed.list(id)
        let lead = store.feed.inUse(id)
        VStack(alignment: .leading, spacing: 0) {
            ProviderNotices(id: id, compact: true).padding(.bottom, 8)
            if let lead { LeadAccount(account: lead) }
            if let error = store.feed.providers[id]?.error {
                Label(error, systemImage: "exclamationmark.circle").font(.caption).foregroundStyle(Brand.warn)
                    .lineLimit(3).padding(.top, 8)
            }
            OthersTable(accounts: accounts.filter { $0.id != lead?.id }, columns: ["Used", "Resets"]) { a in cells(a) }
            HStack(spacing: 8) {
                if let lead, lead.signedIn {
                    RunLead(name: lead.label, help: "Open \(store.providerName(id)) as \(lead.label) in a terminal, in a folder you pick") {
                        store.run(lead)
                    }
                }
                Button { DashboardRouter.shared.open(.accounts) } label: {
                    Label("Manage", systemImage: "gauge.with.dots.needle.50percent")
                }
                .buttonStyle(.glass)
                .help("Open \(store.providerName(id)) accounts in the dashboard")
            }
            .padding(.top, 12)
        }
    }

    @ViewBuilder private func cells(_ a: Feed.Account) -> some View {
        let tight = a.tightest
        OtherName(provider: id, key: a.mascotKey, mood: a.mood, name: a.label)
        Group {
            if !a.signedIn {
                Text("Sign-in needed").foregroundStyle(Brand.warn)
            } else {
                Text(tight?.pct.map { "\(Int($0))%" } ?? (a.isAPIKey ? "Key" : "—"))
                    .foregroundStyle((tight?.pct ?? 0) >= 85 ? Brand.usageTextFill(UsageWindow(pct: tight?.pct)) : .primary)
                    .help(tight.map { "\($0.label): \(Int($0.pct ?? 0))% used" } ?? "")
            }
        }
        Text(tight?.resetsAt.map(Feed.Window.clock) ?? "").foregroundStyle(.secondary)
        HStack(spacing: 4) {
            if !a.signedIn, store.offersSignIn(a) {
                Button("Sign In") { store.signIn(a) }
            } else if store.canSwitch(a) {
                Button("Use") { Task { await store.switchTo(a) } }
                    .disabled(store.isBusy(id) || a.isAtLimit)
                    .help(a.isAtLimit ? "\(a.label): \(LimitCopy.atLimitUntil(a.limitResetsAt).lowercased())"
                                      : "Make \(a.label) the account a plain `\(id)` uses")
            } else {
                Button("Run…") { store.run(a) }
                    .disabled(!a.signedIn)
                    .help("Open \(store.providerName(id)) as \(a.label) in a terminal, in a folder you pick")
            }
        }
    }
}

/// The account in use (Antigravity: the one a run starts as): mascot, name and kind, then its windows.
private struct LeadAccount: View {
    @Environment(AppStore.self) private var store
    let account: Feed.Account

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                ProviderMascot(provider: account.provider, key: account.mascotKey, mood: account.mood, size: 36)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(account.label).font(.headline).lineLimit(1).truncationMode(.middle)
                        if account.active { PlanBadge(text: "In use", tint: Brand.cyanText) }
                    }
                    Text([account.active ? nil : account.provider == "antigravity" ? "Most quota left" : nil,
                          account.plan?.capitalized, store.kind(account)].compactMap { $0 }.joined(separator: " · "))
                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                FeedPrimaryAction(account: account, prominent: true).controlSize(.small)
            }
            if account.windows.isEmpty, SwapProviders.readsUsage(account.provider) || !account.signedIn {
                Text(FeedStatusLine.status(account).0 ?? "No reading yet").font(.callout)
                    .foregroundStyle(account.signedIn ? .secondary : Brand.warn)
            }
            ForEach(account.windows.prefix(4), id: \.label) { w in
                UsageBar(label: w.label, window: w.usage(), off: account.disabled)
            }
        }
        .contentShape(.rect)
        .opensDetails(store.cardLabel(account)) {
            DashboardRouter.shared.open(.accounts)
            DashboardRouter.shared.showDetails(other: account.id)
        }
        .help("Click for its details in the dashboard")
    }
}

/// "Others": the remaining accounts in Claude's next-in-line columns, each row's buttons last.
struct OthersTable<Item: Identifiable, Cells: View>: View {
    var title = "Others"
    let accounts: [Item]
    let columns: [String]
    @ViewBuilder let cells: (Item) -> Cells

    var body: some View {
        if !accounts.isEmpty {
            Rectangle().fill(.separator).frame(height: 1).padding(.vertical, 10)
            ScrollView {
                Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 0) {
                    GridRow {
                        Text(title)
                        ForEach(columns, id: \.self) { Text($0).gridColumnAlignment(.trailing) }
                        Color.clear.frame(width: 1, height: 1)
                    }
                    .font(.caption2.weight(.medium)).foregroundStyle(.secondary)
                    .padding(.bottom, 2)
                    .accessibilityHidden(true)
                    ForEach(accounts) { a in
                        GridRow { cells(a) }
                            .font(.callout.monospacedDigit())
                            .buttonStyle(.glass).controlSize(.mini)
                            .padding(.vertical, 4)
                    }
                }
                .padding(.horizontal, 8)
            }
            .scrollBounceBehavior(.basedOnSize)
            .frame(maxHeight: 300)
            .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// A table row's mascot and name.
struct OtherName: View {
    let provider: String
    let key: String
    let mood: Mood
    let name: String

    var body: some View {
        HStack(spacing: 6) {
            ProviderMascot(provider: provider, key: key, mood: mood, size: 18)
            Text(name).lineLimit(1).truncationMode(.middle)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The panel's prominent action, like Claude's Switch: run the lead account.
struct RunLead: View {
    let name: String
    let help: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text("Run \(name)…").lineLimit(1).truncationMode(.tail).frame(maxWidth: .infinity)
        }
        .buttonStyle(.glassProminent)
        .help(help)
    }
}
