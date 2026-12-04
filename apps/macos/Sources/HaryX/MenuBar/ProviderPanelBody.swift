import HaryXCore
import SwiftUI

/// The menu bar panel with Gemini or Antigravity picked, laid out like Claude's: the lead account on
/// top (Antigravity: the one a run starts as; Gemini: the default), the others in a table, then Run
/// and the way into the dashboard. Switching and the tide stay Claude's.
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
        ) { accounts in
            let lead = accounts.first(where: \.active) ?? accounts[0]
            PanelHero(key: lead.mascotKey, mood: .idle, name: lead.displayName,
                      label: lead.active ? "Default" : nil, detail: lead.kind) {
                Text(lead.active ? "A plain gemini command uses this account." : "No default yet: Make Default picks one.")
                    .font(.callout).foregroundStyle(.secondary)
            }
            OthersTable(accounts: accounts.filter { $0.num != lead.num }, columns: ["Kind"]) { a in
                OtherName(key: a.mascotKey, mood: .idle, name: a.displayName)
                Text(a.kind).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                HStack(spacing: 4) {
                    Button("Default") { Task { await gemini.makeDefault(a) } }
                        .disabled(gemini.busy)
                        .help("Make \(a.displayName) the account a plain `gemini` uses")
                    RunButton(help: "Open Gemini CLI as \(a.displayName) in a terminal, in a folder you pick") { run(a) }
                }
            }
        } run: { accounts in
            let lead = accounts.first(where: \.active) ?? accounts[0]
            RunLead(name: lead.displayName, help: "Open Gemini CLI as \(lead.displayName) in a terminal, in a folder you pick") {
                run(lead)
            }
        }
    }

    private func run(_ account: Gemini.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Gemini Here") { store.runGemini(account, folder: dir) }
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
        ) { accounts in
            let lead = agy.lead ?? accounts[0]
            PanelHero(key: lead.mascotKey, mood: lead.mood(agy.quota[lead.num]), name: lead.displayName,
                      label: agy.autoSwitch && lead.num == agy.next ? "Next run" : nil,
                      detail: lead.email) {
                AntigravityFigure(account: lead, figureSize: 44)
                if !lead.signedIn {
                    Button("Sign In") { store.runAntigravity("login", account: lead) }
                        .buttonStyle(.glass).controlSize(.small)
                }
            }
            OthersTable(accounts: accounts.filter { $0.num != lead.num }, columns: ["Left", "Resets"]) { a in
                let tight = agy.quota[a.num].flatMap(Antigravity.tightest)
                OtherName(key: a.mascotKey, mood: a.mood(agy.quota[a.num]), name: a.displayName)
                Text(tight.map { "\($0.percentLeft)%" } ?? "—")
                    // Like Claude's rows: plain until low, then amber, red when spent.
                    .foregroundStyle(tight.map { $0.percentLeft <= 15 ? Color.usage(Double(100 - $0.percentLeft)) : .primary } ?? .secondary)
                Text(tight?.resetClock ?? (a.signedIn ? "" : "signed out"))
                    .foregroundStyle(a.signedIn ? .secondary : Brand.warn)
                if a.signedIn {
                    RunButton(help: "Open Antigravity CLI as \(a.displayName) in a terminal, in a folder you pick") { run(a) }
                } else {
                    Button("Sign In") { store.runAntigravity("login", account: a) }
                        .help("Sign in with Google in Antigravity CLI, in a terminal")
                }
            }
        } run: { accounts in
            let lead = agy.lead ?? accounts[0]
            RunLead(name: lead.displayName,
                    help: "Open Antigravity CLI as \(lead.displayName), the account with the most quota left, in a folder you pick") {
                run(lead)
            }
            .disabled(!lead.signedIn)
        }
    }

    private func run(_ account: Antigravity.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Antigravity Here") {
            store.runAntigravity("run", account: account, folder: dir)
        }
    }
}

/// The lead account like Claude's active one: mascot, name with its cyan label, a detail line, then
/// what `content` reads out (the quota figure).
private struct PanelHero<Content: View>: View {
    let key: String
    let mood: Mood
    let name: String
    let label: String?
    let detail: String?
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                ProviderMascot(key: key, mood: mood, size: 36)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(name).font(.headline).lineLimit(1).truncationMode(.middle)
                        if let label { LeadLabel(text: label).font(.caption) }
                    }
                    if let detail {
                        Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    }
                }
                Spacer(minLength: 0)
            }
            content()
        }
    }
}

/// "Others": the remaining accounts in Claude's next-in-line columns, each row's buttons last.
private struct OthersTable<Item: Identifiable, Cells: View>: View {
    let accounts: [Item]
    let columns: [String]
    @ViewBuilder let cells: (Item) -> Cells

    var body: some View {
        if !accounts.isEmpty {
            Rectangle().fill(.separator).frame(height: 1).padding(.vertical, 10)
            ScrollView {
                Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 0) {
                    GridRow {
                        Text("Others")
                        ForEach(columns, id: \.self) { Text($0).gridColumnAlignment(.trailing) }
                        Color.clear.frame(width: 1, height: 1)
                    }
                    .font(.caption2.weight(.medium)).foregroundStyle(.tertiary)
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
private struct OtherName: View {
    let key: String
    let mood: Mood
    let name: String

    var body: some View {
        HStack(spacing: 6) {
            ProviderMascot(key: key, mood: mood, size: 18)
            Text(name).lineLimit(1).truncationMode(.middle)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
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

/// The panel's prominent action, like Claude's Switch: run the lead account.
private struct RunLead: View {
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

/// Loading, not installed, empty and error states around a provider's accounts, then Run and the
/// dashboard link in one row, like Claude's quick actions.
private struct ProviderPanelShell<Item: Identifiable, Content: View, Run: View>: View {
    let provider: AIProvider
    let accounts: [Item]?
    let error: String?
    let problem: String?
    let install: () -> Void
    let empty: String
    @ViewBuilder let content: ([Item]) -> Content
    @ViewBuilder let run: ([Item]) -> Run

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let problem {
                VStack(alignment: .leading, spacing: 6) {
                    Label(problem, systemImage: "exclamationmark.triangle.fill")
                        .font(.callout).foregroundStyle(Brand.warn)
                        .fixedSize(horizontal: false, vertical: true)
                    Button("Install \(provider.title) CLI", action: install).buttonStyle(.glass).controlSize(.small)
                }
                .padding(.bottom, 10)
            }
            if let accounts {
                if accounts.isEmpty {
                    Text(empty).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                } else {
                    content(accounts)
                }
            } else {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.mini)
                    Text("Loading \(provider.title) accounts…").font(.caption).foregroundStyle(.secondary)
                }
            }
            if let error {
                Label(error, systemImage: "exclamationmark.circle").font(.caption).foregroundStyle(Brand.warn)
                    .lineLimit(3).padding(.top, 8)
            }
            HStack(spacing: 8) {
                if let accounts, !accounts.isEmpty { run(accounts) }
                Button {
                    DashboardRouter.shared.provider = provider
                    DashboardRouter.shared.open(.accounts)
                } label: {
                    Label(accounts?.isEmpty == true ? "Add an Account in the Dashboard" : "Manage",
                          systemImage: "gauge.with.dots.needle.50percent")
                        .frame(maxWidth: accounts?.isEmpty == true ? .infinity : nil)
                }
                .buttonStyle(.glass)
                .help("Open \(provider.title) accounts in the dashboard")
            }
            .padding(.top, 12)
        }
    }
}
