import HaryXCore
import SwiftUI

/// The menu bar panel with Gemini or Antigravity picked (the same tabs as the dashboard sidebar):
/// each account with its quota where the tool reports one, Run, and the way into that provider's
/// Accounts pane. Switching, auto-switch and the tide stay Claude's.
struct ProviderPanelBody: View {
    let provider: AIProvider

    var body: some View {
        switch provider {
        case .claude: EmptyView()
        case .gemini: GeminiPanelList()
        case .antigravity: AntigravityPanelList()
        }
    }

    /// Loads what the picked provider's list shows: on panel open and on a tab change.
    @MainActor static func load(_ provider: AIProvider, store: AppStore) async {
        switch provider {
        case .claude: break
        case .gemini: await store.gemini.load()
        case .antigravity: await store.antigravity.load()
        }
    }
}

private struct GeminiPanelList: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let gemini = store.gemini
        ProviderPanelShell(
            provider: .gemini, accounts: gemini.accounts, error: gemini.error,
            problem: gemini.doctor?.problem, install: store.installGemini,
            empty: "No Gemini accounts yet. Add an API key or a Vertex AI project in the dashboard."
        ) { (account: Gemini.Account) in
            PanelAccountRow(name: account.displayName, detail: account.kind, badge: account.active ? "Default" : nil) {
                if !account.active {
                    Button("Make Default") { Task { await gemini.makeDefault(account) } }
                        .disabled(gemini.busy)
                        .help("Make \(account.displayName) the account a plain `gemini` uses")
                }
                RunButton(help: "Open Gemini CLI as \(account.displayName) in a terminal, in a folder you pick") {
                    if let dir = AppStore.chooseFolder(prompt: "Run Gemini Here") { store.runGemini(account, folder: dir) }
                }
            }
        }
    }
}

private struct AntigravityPanelList: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let agy = store.antigravity
        ProviderPanelShell(
            provider: .antigravity, accounts: agy.accounts, error: agy.error,
            problem: agy.doctor?.problem, install: { store.runAntigravity("install") },
            empty: "No Antigravity accounts yet. Add a Google sign-in in the dashboard."
        ) { (account: Antigravity.Account) in
            PanelAccountRow(
                name: account.displayName, detail: account.email ?? (account.signedIn ? nil : "Not signed in"),
                warn: !account.signedIn
            ) {
                if account.signedIn {
                    RunButton(help: "Open Antigravity CLI as \(account.displayName) in a terminal, in a folder you pick") {
                        if let dir = AppStore.chooseFolder(prompt: "Run Antigravity Here") {
                            store.runAntigravity("run", account: account, folder: dir)
                        }
                    }
                } else {
                    Button("Sign In") { store.runAntigravity("login", account: account) }
                        .help("Sign in with Google in Antigravity CLI, in a terminal")
                }
            } below: {
                if account.signedIn { quota(account.num) }
            }
        }
    }

    /// The window with least left, the one that stops the account first, as the dashboard draws it.
    @ViewBuilder private func quota(_ num: Int) -> some View {
        let agy = store.antigravity
        if let tightest = agy.quota[num]?.min(by: { $0.remainingFraction < $1.remainingFraction }) {
            QuotaBar(quota: tightest).help("\(tightest.group), the window with least left")
        } else if let error = agy.quotaErrors[num] {
            Text(error).font(.caption).foregroundStyle(.tertiary).lineLimit(1).help(error)
        } else if agy.usageLoading {
            Text("Reading quota…").font(.caption).foregroundStyle(.tertiary)
        }
    }
}

/// "Run…": the row's way into a terminal; its help says a folder is asked for first.
private struct RunButton: View {
    let help: String
    let action: () -> Void

    var body: some View {
        Button("Run…", action: action).help(help)
    }
}

/// Loading, not installed, empty and error states around a provider's rows, then the dashboard link.
private struct ProviderPanelShell<Item: Identifiable, Row: View>: View {
    let provider: AIProvider
    let accounts: [Item]?
    let error: String?
    let problem: String?
    let install: () -> Void
    let empty: String
    @ViewBuilder let row: (Item) -> Row

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let problem {
                VStack(alignment: .leading, spacing: 6) {
                    Label(problem, systemImage: "exclamationmark.triangle.fill")
                        .font(.callout).foregroundStyle(Brand.warn)
                        .fixedSize(horizontal: false, vertical: true)
                    Button("Install \(provider.title) CLI", action: install).buttonStyle(.glass).controlSize(.small)
                }
            }
            if let accounts {
                if accounts.isEmpty {
                    Text(empty).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                } else {
                    ScrollView {
                        VStack(spacing: 2) { ForEach(accounts) { row($0) } }
                    }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(maxHeight: 300)
                    .fixedSize(horizontal: false, vertical: true)
                }
            } else {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.mini)
                    Text("Loading \(provider.title) accounts…").font(.caption).foregroundStyle(.secondary)
                }
            }
            if let error {
                Label(error, systemImage: "exclamationmark.circle").font(.caption).foregroundStyle(Brand.warn)
                    .lineLimit(3)
            }
            Button {
                DashboardRouter.shared.provider = provider
                DashboardRouter.shared.open(.accounts)
            } label: {
                Label(accounts?.isEmpty == true ? "Add an Account in the Dashboard" : "Manage \(provider.title) Accounts",
                      systemImage: "gauge.with.dots.needle.50percent")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.glass)
            .padding(.top, 2)
        }
    }
}

/// One account: name over its detail with the row's buttons, then what `below` adds (the quota).
private struct PanelAccountRow<Actions: View, Below: View>: View {
    let name: String
    var detail: String?
    var badge: String?
    var warn = false
    @ViewBuilder let actions: () -> Actions
    @ViewBuilder var below: () -> Below

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        Text(name).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                        if let badge { BadgeText(badge) }
                    }
                    if let detail {
                        Text(detail).font(.caption)
                            .foregroundStyle(warn ? AnyShapeStyle(Brand.warn) : AnyShapeStyle(.secondary))
                            .lineLimit(1).truncationMode(.middle)
                    }
                }
                Spacer(minLength: 4)
                HStack(spacing: 6) { actions() }.buttonStyle(.glass).controlSize(.small)
            }
            below()
        }
        .padding(.vertical, 5)
    }
}

extension PanelAccountRow where Below == EmptyView {
    init(name: String, detail: String?, badge: String? = nil, warn: Bool = false,
         @ViewBuilder actions: @escaping () -> Actions) {
        self.init(name: name, detail: detail, badge: badge, warn: warn, actions: actions, below: { EmptyView() })
    }
}
