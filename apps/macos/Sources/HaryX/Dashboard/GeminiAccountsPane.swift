import AppKit
import HaryXCore
import SwiftUI

/// AI › Accounts with Gemini picked: the Gemini CLI's API keys and Vertex AI projects. The default
/// is what a plain `gemini` uses; Run in Terminal… opens one account without changing it.
struct GeminiAccountsPane: View {
    @Environment(AppStore.self) private var store
    @State private var sheet: GeminiSheet?
    @State private var removing: Gemini.Account?

    var body: some View {
        let gemini = store.gemini
        Group {
            if let accounts = gemini.accounts {
                if accounts.isEmpty { empty } else { list(accounts) }
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .toolbar {
            ToolbarItemGroup {
                Button { sheet = .addKey } label: { Label("Add API Key", systemImage: "key") }
                    .help("Add a Gemini API key")
                Button { sheet = .addVertex } label: { Label("Add Vertex Project", systemImage: "cloud") }
                    .help("Add a Vertex AI project")
                Button { Task { await gemini.load() } } label: {
                    Label("Refresh", systemImage: "arrow.clockwise").spinning(gemini.busy)
                }
                .help("Refresh")
                .disabled(gemini.busy)
            }
        }
        .task { await gemini.load() }
        .sheet(item: $sheet) { GeminiSheetView(sheet: $0) }
        .confirmationDialog("Remove \(removing?.displayName ?? "")?",
                            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })) {
            Button("Remove", role: .destructive) {
                if let account = removing { Task { await gemini.remove(account) } }
            }
        } message: {
            Text("HaryX forgets this account and its stored key.")
        }
    }

    private var empty: some View {
        ScrollView {
            GeminiNotices().padding([.horizontal, .top], 20)
            ContentUnavailableView {
                Label("No Gemini accounts yet", systemImage: "person.crop.circle.badge.plus")
            } description: {
                Text("HaryX keeps Gemini API keys and Vertex AI projects. Personal Google sign-ins moved to Antigravity CLI.")
            } actions: {
                Button("Add API Key") { sheet = .addKey }.buttonStyle(.glassProminent)
                Button("Add Vertex Project") { sheet = .addVertex }.buttonStyle(.glass)
            }
            .padding(.top, 80)
        }
    }

    /// Claude's layout: the default in the wide card, the rest in the card grid.
    private func list(_ accounts: [Gemini.Account]) -> some View {
        let lead = accounts.first(where: \.active) ?? accounts[0]
        return ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                GeminiNotices()
                card(lead, hero: true)
                let others = accounts.filter { $0.num != lead.num }
                if !others.isEmpty {
                    CardFlow { ForEach(others) { card($0, hero: false) } }
                }
                Text("The default is the account a plain `gemini` uses. Run in Terminal… opens an account in a folder without changing the default.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .padding(20)
        }
    }

    private func card(_ account: Gemini.Account, hero: Bool) -> some View {
        let gemini = store.gemini
        return ProviderAccountCard(
            key: account.mascotKey, name: account.displayName,
            label: account.active ? "Default" : nil, detail: account.kind, hero: hero
        ) {
            Text(account.active ? "A plain gemini command uses this account." : "Run it in a folder, or make it the default.")
                .font(hero ? .body : .callout).foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
        } actions: {
            if !account.active {
                Button("Make Default") { Task { await gemini.makeDefault(account) } }
                    .buttonStyle(.glassProminent).disabled(gemini.busy)
            }
            if account.active {
                Button(hero ? "Run in Terminal…" : "Run…") { run(account) }.buttonStyle(.glassProminent)
                    .help("Open Gemini CLI as \(account.displayName) in a terminal, in a folder you pick")
            } else {
                Button(hero ? "Run in Terminal…" : "Run…") { run(account) }.buttonStyle(.glass)
                    .help("Open Gemini CLI as \(account.displayName) in a terminal, in a folder you pick")
            }
            if !hero { Spacer() }
            CardMenu(name: account.displayName) { actions(account) }
        }
        .contextMenu { actions(account) }
    }

    @ViewBuilder private func actions(_ account: Gemini.Account) -> some View {
        if !account.active {
            Button("Make Default") { Task { await store.gemini.makeDefault(account) } }
        }
        Button("Run in Terminal…") { run(account) }
        Button("Rename…") { sheet = .rename(account) }
        Divider()
        Button("Remove…", role: .destructive) { removing = account }
    }

    private func run(_ account: Gemini.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Gemini Here") { store.runGemini(account, folder: dir) }
    }
}

/// The install banner, the last error and the last switch's warnings, above the accounts.
private struct GeminiNotices: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let gemini = store.gemini
        VStack(alignment: .leading, spacing: 10) {
            if let doctor = gemini.doctor, let problem = doctor.problem {
                GeminiInstallBanner(problem: problem, command: doctor.install)
            }
            if let error = gemini.error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .textSelection(.enabled)
            }
            ForEach(gemini.warnings, id: \.self) { warning in
                Label(warning, systemImage: "exclamationmark.circle").foregroundStyle(Brand.warn)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Gemini CLI is missing or too old: say so, and install or update it in a terminal.
private struct GeminiInstallBanner: View {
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
                Button("Install Gemini CLI") { store.installGemini() }
                    .buttonStyle(.glassProminent)
                    .disabled(store.cli == nil)
                Button("Check Again") {
                    checking = true
                    Task { await store.gemini.checkInstall(); checking = false }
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

