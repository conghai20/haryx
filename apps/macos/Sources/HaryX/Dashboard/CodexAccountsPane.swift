import AppKit
import HaryXCore
import SwiftUI

/// AI › Accounts with Codex picked: ChatGPT sign-ins and OpenAI API keys for Codex CLI. The active
/// account is the one a plain `codex` (and the IDE extension and the Codex app) uses; it leads as the
/// wide card, the rest sit in the grid below.
struct CodexAccountsPane: View {
    @Environment(AppStore.self) private var store
    @State private var sheet: CodexSheet?
    @State private var removing: Codex.Account?

    var body: some View {
        let codex = store.codex
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                CodexNotices()
                GoogleSectionTitle(title: "Codex accounts",
                                   detail: "ChatGPT sign-ins and OpenAI API keys. Switching changes the account a plain `codex`, the IDE extension and the Codex app use.")
                content(codex)
                if let accounts = codex.accounts, !accounts.isEmpty {
                    CodexSessionsList(accounts: accounts)
                }
            }
            .padding(20)
        }
        .toolbar {
            ToolbarItemGroup {
                if codex.busy { ProgressView().controlSize(.small) }
                Menu {
                    Button("Sign In with ChatGPT…") { store.signInCodex() }
                    Button("Sign In with a Device Code…") { store.signInCodex(deviceCode: true) }
                    Button("Add API Key…") { sheet = .addKey }
                    Divider()
                    Button("Save Current Sign-In") { Task { _ = await codex.importCurrent() } }
                } label: {
                    Label("Add Account", systemImage: "plus")
                }
                .help("Add a ChatGPT sign-in or an OpenAI API key for Codex")
                Button { Task { await codex.load() } } label: { Label("Refresh", systemImage: "arrow.clockwise") }
                    .help("Read the Codex accounts and their limits again")
                    .disabled(codex.busy)
            }
        }
        .sheet(item: $sheet) { CodexSheetView(sheet: $0) }
        .confirmationDialog("Remove \(removing?.displayName ?? "")?",
                            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })) {
            Button("Remove", role: .destructive) {
                if let removing { Task { await codex.remove(removing) } }
            }
        } message: {
            Text("HaryX deletes its saved copy of this sign-in. The sign-in Codex uses now is left alone.")
        }
        .task { await codex.load() }
    }

    @ViewBuilder private func content(_ codex: CodexStore) -> some View {
        if let accounts = codex.accounts {
            if accounts.isEmpty {
                empty
            } else {
                let active = accounts.first(where: \.active)
                if let active { card(active, hero: true) }
                let rest = accounts.filter { !$0.active }
                if !rest.isEmpty {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 300), spacing: 14)], spacing: 14) {
                        ForEach(rest) { card($0) }
                    }
                }
            }
        } else {
            ProgressView().frame(maxWidth: .infinity).padding(.top, 40)
        }
    }

    private var empty: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("No Codex accounts yet. Sign in with ChatGPT to save one; Codex's own sign-in is left alone while you add it.")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack {
                Button("Sign In with ChatGPT") { store.signInCodex() }.buttonStyle(.glassProminent)
                Button("Add API Key") { sheet = .addKey }.buttonStyle(.glass)
                Button("Save Current Sign-In") { Task { _ = await store.codex.importCurrent() } }.buttonStyle(.glass)
                    .help("Save the account Codex is signed in to now")
            }
        }
    }

    private func card(_ account: Codex.Account, hero: Bool = false) -> some View {
        ProviderAccountCard(
            key: account.mascotKey, mood: account.mood, name: account.displayName,
            label: account.active ? "In use" : nil,
            detail: detail(account), hero: hero
        ) {
            CodexLimitsView(account: account)
        } actions: {
            actions(account)
        }
    }

    /// "alice@example.com · ChatGPT Plus", or "API key …abcd"; the email only when the alias hides it.
    private func detail(_ account: Codex.Account) -> String {
        var parts: [String] = []
        if let email = account.email, email != account.displayName { parts.append(email) }
        parts.append(account.kind)
        if !account.signedIn { parts.append("signed out") }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder private func actions(_ account: Codex.Account) -> some View {
        let codex = store.codex
        if !account.signedIn {
            Button("Sign In Again") { store.signInCodex(again: account) }.buttonStyle(.glassProminent)
                .help("Sign \(account.displayName) in to ChatGPT again; it keeps its number and name")
        } else if !account.active {
            Button("Switch") { Task { await codex.switchTo(account) } }.buttonStyle(.glassProminent)
                .disabled(codex.busy)
                .help("Make \(account.displayName) the account a plain `codex` uses")
        }
        Button("Run…") { run(account) }.buttonStyle(.glass)
            .disabled(!account.signedIn)
            .help("Switch to \(account.displayName), then open Codex CLI in a terminal, in a folder you pick")
        CardMenu(name: account.displayName) {
            Button("Rename…") { sheet = .rename(account) }
            if account.signedIn {
                Button("Continue a Session Here…") { sheet = .handoff(account) }
            }
            if !account.isAPIKey, account.signedIn {
                Button("Sign In Again…") { store.signInCodex(again: account) }
            }
            Divider()
            Button("Remove…", role: .destructive) { removing = account }
        }
    }

    private func run(_ account: Codex.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Codex Here") { store.runCodex(account, folder: dir) }
    }
}

/// The running-Codex warning after a switch, a sign-in HaryX doesn't know, the last error, and the
/// install banner when Codex CLI is missing.
private struct CodexNotices: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let codex = store.codex
        if let doctor = codex.doctor, let problem = doctor.problem {
            banner(Label(problem, systemImage: "exclamationmark.triangle.fill")) {
                if !doctor.installed {
                    Text(Codex.installCommand).font(.callout.monospaced()).textSelection(.enabled)
                }
            }
        }
        if let warning = codex.warning {
            banner(Label(warning, systemImage: "terminal")) {
                Button("OK") { codex.dismissWarning() }.controlSize(.small)
            }
        }
        if let unknown = codex.unknownSignIn {
            banner(Label(unknown, systemImage: "person.crop.circle.badge.questionmark")) {
                Button("Save as New Account") { Task { _ = await codex.importCurrent() } }
                    .buttonStyle(.glassProminent).controlSize(.small)
            }
        }
        if let error = codex.error {
            Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func banner<Leading: View, Trailing: View>(_ leading: Leading, @ViewBuilder trailing: () -> Trailing) -> some View {
        HStack(alignment: .center, spacing: 12) {
            leading.fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            trailing()
        }
        .padding(14)
        .glassEffect(.regular.tint(Brand.warn.opacity(0.1)), in: .rect(cornerRadius: 16))
    }
}
