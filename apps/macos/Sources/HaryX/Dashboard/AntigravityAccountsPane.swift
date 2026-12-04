import AppKit
import HaryXCore
import SwiftUI

/// The Google tab's sign-ins (AI › Accounts): personal Google accounts, one Antigravity profile each,
/// run in Antigravity CLI. Add Google Account registers the account, then signs it in with Google in
/// the sign-in window. `GoogleAccountsPane` scrolls it with the API keys and loads both.
struct AntigravityAccountsSection: View {
    @Environment(AppStore.self) private var store
    @State private var sheet: AntigravitySheet?
    @State private var removing: Antigravity.Account?
    /// Cards opened to their quota by model.
    @State private var expanded: Set<Int> = []

    var body: some View {
        let agy = store.antigravity
        VStack(alignment: .leading, spacing: 16) {
            GoogleSectionTitle(title: "Google sign-ins",
                               detail: "Personal Google accounts (Free, Google One AI Pro and Ultra). They run in Antigravity CLI.")
            if let accounts = agy.accounts {
                if accounts.isEmpty { empty } else { list(accounts) }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .toolbar {
            ToolbarItem {
                Button { sheet = .add } label: { Label("Add Google Account", systemImage: "person.crop.circle.badge.plus") }
                    .help("Add a personal Google account, run in Antigravity CLI")
            }
        }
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
        AntigravityNotices()
    }

    private var empty: some View {
        VStack(alignment: .leading, spacing: 10) {
            notices
            Text("No Google accounts yet. Each one gets its own Antigravity profile; HaryX never reads your Google sign-in.")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Button("Add Google Account") { sheet = .add }.buttonStyle(.glassProminent)
        }
    }

    /// Every sign-in as an equal card: agy has no active account, so none is drawn as the lead.
    private func list(_ accounts: [Antigravity.Account]) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            notices
            autoSwitch
            CardFlow { ForEach(accounts) { card($0) } }
            Text("Click a card for its quota by model. Run… opens Antigravity CLI as that account in a folder. Quota is read from Google each time you open this pane or refresh.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var autoSwitch: some View {
        let agy = store.antigravity
        return HStack(spacing: 10) {
            Toggle("Run picks most quota", isOn: Binding(get: { agy.autoSwitch }, set: { on in Task { await agy.setAutoSwitch(on) } }))
                .toggleStyle(.switch).controlSize(.small)
                .fontWeight(.medium)
            Text("A run without an account starts as the signed-in one with the most quota left. A session already running keeps its account; agy has no active account to switch.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func card(_ account: Antigravity.Account) -> some View {
        let agy = store.antigravity
        let isOpen = expanded.contains(account.num)
        return ProviderAccountCard(
            key: account.mascotKey, mood: account.mood(agy.quota[account.num]), name: account.displayName,
            label: agy.autoSwitch && account.num == agy.next ? "Next run" : nil,
            detail: account.signedIn ? account.email.flatMap { $0 == account.displayName ? nil : $0 } : "Not signed in"
        ) {
            if isOpen, account.signedIn {
                AntigravityQuotaView(num: account.num, stacked: true)
            } else {
                AntigravityFigure(account: account, figureSize: 28, showsOthers: false)
            }
        } actions: {
            if account.signedIn {
                Button("Run…") { run(account) }.buttonStyle(.glassProminent)
                    .help("Open Antigravity CLI as \(account.displayName) in a terminal, in a folder you pick")
            } else {
                Button("Sign In") { signIn(account) }.buttonStyle(.glassProminent)
            }
            Spacer()
            CardMenu(name: account.displayName) { actions(account) }
        }
        .modifier(OpensOnClick(isOpen: isOpen, hint: isOpen ? "Shows the least quota left" : "Shows its quota by model") {
            withAnimation(.snappy(duration: 0.2)) {
                if isOpen { expanded.remove(account.num) } else { expanded.insert(account.num) }
            }
        })
        .contextMenu { actions(account) }
    }

    @ViewBuilder private func actions(_ account: Antigravity.Account) -> some View {
        Button("Run in Terminal…") { run(account) }
        Button(account.signedIn ? "Sign In Again" : "Sign In") { signIn(account) }
        Button("Rename…") { sheet = .rename(account) }
        Divider()
        Button("Remove…", role: .destructive) { removing = account }
    }

    private func signIn(_ account: Antigravity.Account) {
        store.signInAntigravity(account)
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

    var body: some View {
        let agy = store.antigravity
        VStack(alignment: .leading, spacing: 10) {
            if let doctor = agy.doctor, let problem = doctor.problem {
                AntigravityInstallBanner(problem: problem, command: doctor.install)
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

/// Antigravity CLI is missing or too old: say so, and install or update it in the install window.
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
                Button("Install Antigravity CLI") { store.install(.antigravity) }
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
    /// A card's width: each window's reset time goes on its own line under the bar.
    var stacked = false

    var body: some View {
        let agy = store.antigravity
        if let quota = agy.quota[num] {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Antigravity.grouped(quota), id: \.group) { group in
                    VStack(alignment: .leading, spacing: 3) {
                        Text(group.group).font(.caption.weight(.medium)).foregroundStyle(.secondary)
                        ForEach(group.windows, id: \.window) { QuotaBar(quota: $0, stacked: stacked) }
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

/// "Weekly ▬▬▬▬▬▬▬▬░░ 91% left · resets in 3 days"; `stacked` puts the reset under the bar.
struct QuotaBar: View {
    let quota: Antigravity.Quota
    var stacked = false

    var body: some View {
        let left = quota.percentLeft
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 8) {
                Text(quota.windowTitle).font(.caption).foregroundStyle(.secondary).frame(width: 48, alignment: .leading)
                ProgressView(value: Double(left), total: 100)
                    .tint(Color.usage(Double(100 - left)))
                    .frame(minWidth: stacked ? 40 : 80)
                Text("\(left)% left").font(.caption.monospacedDigit()).frame(width: 58, alignment: .trailing)
                if !stacked { reset }
            }
            if stacked { reset.padding(.leading, 56) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(quota.windowTitle) \(left) percent left")
    }

    @ViewBuilder private var reset: some View {
        if let reset = quota.resetTime {
            Text("resets \(reset, format: .relative(presentation: .named))")
                .font(.caption).foregroundStyle(.tertiary).lineLimit(1)
                .help(reset.formatted(date: .abbreviated, time: .shortened))
        }
    }
}

/// A card that opens on click (or Space/Return when focused): hover lifts it, focus rings it, and
/// VoiceOver reads it as a button. Its own buttons keep their clicks.
struct OpensOnClick: ViewModifier {
    let isOpen: Bool
    let hint: String
    let toggle: () -> Void
    @State private var hovered = false
    @FocusState private var focused: Bool

    func body(content: Content) -> some View {
        content
            .overlay {
                RoundedRectangle(cornerRadius: 16)
                    .strokeBorder(focused ? Color.accentColor : Color.primary.opacity(hovered || isOpen ? 0.14 : 0),
                                  lineWidth: focused ? 2 : 1)
            }
            .onTapGesture(perform: toggle)
            .onHover { hovered = $0 }
            .focusable(interactions: .activate)
            .focusEffectDisabled()
            .focused($focused)
            .onKeyPress(.space) { toggle(); return .handled }
            .onKeyPress(.return) { toggle(); return .handled }
            .accessibilityAddTraits(.isButton)
            .accessibilityHint(hint)
            .accessibilityAction(named: isOpen ? "Hide quota" : "Show quota", toggle)
    }
}
