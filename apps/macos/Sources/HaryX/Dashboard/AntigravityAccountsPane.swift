import AppKit
import HaryXCore
import SwiftUI

/// AI › Accounts with Antigravity picked: personal Google sign-ins, one Antigravity profile each.
/// Add Account registers the account, then opens `login N` in a terminal to sign in inside agy.
struct AntigravityAccountsPane: View {
    @Environment(AppStore.self) private var store
    @State private var sheet: AntigravitySheet?
    @State private var removing: Antigravity.Account?
    /// Set once Add Account or Sign In opened a terminal: the list only knows after a Refresh.
    @State private var signingIn = false

    var body: some View {
        let agy = store.antigravity
        Group {
            if let accounts = agy.accounts {
                if accounts.isEmpty { empty } else { list(accounts) }
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .toolbar {
            ToolbarItemGroup {
                Button { sheet = .add } label: { Label("Add Account", systemImage: "person.crop.circle.badge.plus") }
                    .help("Add an Antigravity account")
                Button { refresh() } label: {
                    Label("Refresh", systemImage: "arrow.clockwise").spinning(agy.busy || agy.usageLoading)
                }
                .help("Refresh")
                .disabled(agy.busy || agy.usageLoading)
            }
        }
        .task { await agy.load() }
        .sheet(item: $sheet) { sheet in
            AntigravitySheetView(sheet: sheet) { added in signIn(added) }
        }
        .confirmationDialog("Remove \(removing?.displayName ?? "")?",
                            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })) {
            Button("Remove", role: .destructive) {
                if let account = removing { Task { await agy.remove(account) } }
            }
        } message: {
            Text("Removes the account and its Antigravity profile: its sign-in, conversations and settings on this Mac.")
        }
    }

    private var notices: some View {
        AntigravityNotices(signingIn: signingIn)
    }

    private var empty: some View {
        ScrollView {
            notices.padding([.horizontal, .top], 20)
            ContentUnavailableView {
                Label("No Antigravity accounts yet", systemImage: "person.crop.circle.badge.plus")
            } description: {
                Text("Personal Google sign-ins (Free, Google One AI Pro and Ultra). Each account gets its own Antigravity profile; HaryX never reads your Google sign-in.")
            } actions: {
                Button("Add Account") { sheet = .add }.buttonStyle(.glassProminent)
            }
            .padding(.top, 80)
        }
    }

    /// Claude's layout: the account a run starts as in the wide card, the rest in the card grid.
    private func list(_ accounts: [Antigravity.Account]) -> some View {
        let agy = store.antigravity
        let lead = agy.lead ?? accounts[0]
        return ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                notices
                autoSwitch
                card(lead, hero: true)
                let others = accounts.filter { $0.num != lead.num }
                if !others.isEmpty {
                    CardFlow { ForEach(others) { card($0, hero: false) } }
                }
                Text("Run in Terminal… opens Antigravity CLI as that account in a folder. Quota is read from Google each time you open this pane or refresh.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .padding(20)
        }
    }

    private var autoSwitch: some View {
        let agy = store.antigravity
        return HStack(spacing: 10) {
            Toggle("Auto-switch", isOn: Binding(get: { agy.autoSwitch }, set: { on in Task { await agy.setAutoSwitch(on) } }))
                .toggleStyle(.switch).controlSize(.small)
                .fontWeight(.medium)
            Text("A run without an account starts as the signed-in one with the most quota left. A session already running keeps its account.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func card(_ account: Antigravity.Account, hero: Bool) -> some View {
        let agy = store.antigravity
        let isNext = agy.autoSwitch && account.num == agy.next
        return ProviderAccountCard(
            key: account.mascotKey, mood: account.mood(agy.quota[account.num]), name: account.displayName,
            label: hero && isNext ? "Next run" : nil,
            detail: account.email ?? (account.signedIn ? nil : "Not signed in"), hero: hero
        ) {
            AntigravityFigure(account: account, figureSize: hero ? 44 : 28, showsOthers: hero)
        } actions: {
            if account.signedIn {
                Button(hero ? "Run in Terminal…" : "Run…") { run(account) }.buttonStyle(.glassProminent)
                    .help("Open Antigravity CLI as \(account.displayName) in a terminal, in a folder you pick")
            } else {
                Button("Sign In") { signIn(account) }.buttonStyle(.glassProminent)
            }
            if !hero { Spacer() }
            CardMenu(name: account.displayName) { actions(account) }
        }
        .contextMenu { actions(account) }
    }

    @ViewBuilder private func actions(_ account: Antigravity.Account) -> some View {
        Button("Run in Terminal…") { run(account) }
        Button(account.signedIn ? "Sign In Again" : "Sign In") { signIn(account) }
        Button("Rename…") { sheet = .rename(account) }
        Divider()
        Button("Remove…", role: .destructive) { removing = account }
    }

    private func refresh() {
        signingIn = false
        Task { await store.antigravity.load() }
    }

    private func signIn(_ account: Antigravity.Account) {
        signingIn = true
        store.runAntigravity("login", account: account)
    }

    private func run(_ account: Antigravity.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Antigravity Here") {
            store.runAntigravity("run", account: account, folder: dir)
        }
    }
}

/// The install banner, the sign-in hint and the last error, above the accounts.
private struct AntigravityNotices: View {
    @Environment(AppStore.self) private var store
    let signingIn: Bool

    var body: some View {
        let agy = store.antigravity
        VStack(alignment: .leading, spacing: 10) {
            if let doctor = agy.doctor, let problem = doctor.problem {
                AntigravityInstallBanner(problem: problem, command: doctor.install)
            }
            if signingIn {
                Label("Sign in with Google in the terminal, type /exit, then Refresh.", systemImage: "terminal")
                    .foregroundStyle(Brand.cyanText)
            }
            if let error = agy.error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .textSelection(.enabled)
            }
            if let error = agy.usageError {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .textSelection(.enabled)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Antigravity CLI is missing or too old: say so, and install or update it in a terminal.
private struct AntigravityInstallBanner: View {
    @Environment(AppStore.self) private var store
    let problem: String
    let command: String
    @State private var checking = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(problem, systemImage: "exclamationmark.triangle.fill")
                .font(.headline).foregroundStyle(Brand.warn)
            Text(command).font(.callout.monospaced()).textSelection(.enabled)
            HStack {
                Button("Install Antigravity CLI") { store.runAntigravity("install") }
                    .buttonStyle(.glassProminent)
                    .disabled(store.cli == nil)
                Button("Check Again") {
                    checking = true
                    Task { await store.antigravity.checkInstall(); checking = false }
                }
                .buttonStyle(.glass)
                .disabled(checking)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular.tint(Brand.warn.opacity(0.1)), in: .rect(cornerRadius: 16))
    }
}

/// One account's quota: a compact bar per window for each model group, a spinner while usage
/// runs, or the error when this account's read failed. Shared by Accounts and Usage.
struct AntigravityQuotaView: View {
    @Environment(AppStore.self) private var store
    let num: Int

    var body: some View {
        let agy = store.antigravity
        if let quota = agy.quota[num] {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Antigravity.grouped(quota), id: \.group) { group in
                    VStack(alignment: .leading, spacing: 3) {
                        Text(group.group).font(.caption.weight(.medium)).foregroundStyle(.secondary)
                        ForEach(group.windows, id: \.window) { QuotaBar(quota: $0) }
                    }
                }
            }
        } else if let error = agy.quotaErrors[num] {
            Label(error, systemImage: "exclamationmark.circle").font(.caption).foregroundStyle(Brand.warn)
                .fixedSize(horizontal: false, vertical: true)
        } else if agy.usageLoading {
            HStack(spacing: 6) {
                ProgressView().controlSize(.mini)
                Text("Reading quota…").font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

/// "Weekly ▬▬▬▬▬▬▬▬░░ 91% left · resets in 3 days".
struct QuotaBar: View {
    let quota: Antigravity.Quota

    var body: some View {
        let left = quota.percentLeft
        HStack(spacing: 8) {
            Text(quota.windowTitle).font(.caption).foregroundStyle(.secondary).frame(width: 48, alignment: .leading)
            ProgressView(value: Double(left), total: 100)
                .tint(Color.usage(Double(100 - left)))
                .frame(minWidth: 80)
            Text("\(left)% left").font(.caption.monospacedDigit()).frame(width: 58, alignment: .trailing)
            if let reset = quota.resetTime {
                Text("resets \(reset, format: .relative(presentation: .named))")
                    .font(.caption).foregroundStyle(.tertiary).lineLimit(1)
                    .help(reset.formatted(date: .abbreviated, time: .shortened))
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(quota.windowTitle) \(left) percent left")
    }
}
