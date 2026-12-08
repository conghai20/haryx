import HaryXCore
import SwiftUI

/// The menu bar panel with Codex picked: the account in use as a card with its 5-hour and weekly
/// bars, then the others in Claude's next-in-line table with Switch, then Run and the dashboard.
struct CodexPanelList: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let codex = store.codex
        let accounts = codex.accounts ?? []
        let active = accounts.first(where: \.active)
        let others = accounts.filter { !$0.active }
        VStack(alignment: .leading, spacing: 0) {
            if let problem = codex.doctor?.problem {
                Label(problem, systemImage: "exclamationmark.triangle.fill")
                    .font(.caption).foregroundStyle(Brand.warn).fixedSize(horizontal: false, vertical: true)
                    .padding(.bottom, 8)
            }
            if codex.accounts == nil {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.mini)
                    Text("Loading Codex accounts…").font(.caption).foregroundStyle(.secondary)
                }
                .padding(.bottom, 8)
            } else if accounts.isEmpty {
                Text("No Codex accounts yet. Sign in with ChatGPT or add an API key in the dashboard.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if let active { ActiveCodexCard(account: active) }
            if let warning = codex.warning {
                Label(warning, systemImage: "terminal").font(.caption).foregroundStyle(Brand.warn)
                    .fixedSize(horizontal: false, vertical: true).padding(.top, 8)
            }
            if let unknown = codex.unknownSignIn {
                Label(unknown, systemImage: "person.crop.circle.badge.questionmark").font(.caption)
                    .foregroundStyle(Brand.warn).fixedSize(horizontal: false, vertical: true).padding(.top, 8)
            }
            if !others.isEmpty {
                OthersTable(accounts: others, columns: ["Left"]) { a in cells(a) }
            }
            if let error = codex.error {
                Label(error, systemImage: "exclamationmark.circle").font(.caption).foregroundStyle(Brand.warn)
                    .lineLimit(3).padding(.top, 8)
            }
            HStack(spacing: 8) {
                if let active, active.signedIn {
                    RunLead(name: active.displayName, help: "Open Codex CLI as \(active.displayName) in a terminal, in a folder you pick") {
                        run(active)
                    }
                }
                Button {
                    DashboardRouter.shared.provider = .codex
                    DashboardRouter.shared.open(.accounts)
                } label: {
                    Label(accounts.isEmpty ? "Add an Account in the Dashboard" : "Manage",
                          systemImage: "gauge.with.dots.needle.50percent")
                        .frame(maxWidth: accounts.isEmpty ? .infinity : nil)
                }
                .buttonStyle(.glass)
                .help("Open Codex accounts in the dashboard")
            }
            .padding(.top, 12)
        }
    }

    @ViewBuilder private func cells(_ a: Codex.Account) -> some View {
        let codex = store.codex
        OtherName(key: a.mascotKey, mood: a.mood, name: a.displayName)
        Group {
            if !a.signedIn {
                Text("Signed out").foregroundStyle(Brand.warn)
            } else if let tight = a.tightest {
                Text("\(tight.window.percentLeft)%")
                    .foregroundStyle(tight.window.percentLeft <= 15 ? Color.usage(Double(100 - tight.window.percentLeft)) : .primary)
                    .help("\(tight.label) window: \(tight.window.percentLeft)% left")
            } else {
                Text(a.isAPIKey ? "Key" : "—").foregroundStyle(.secondary)
            }
        }
        HStack(spacing: 4) {
            if a.signedIn {
                Button("Switch") { Task { await codex.switchTo(a) } }
                    .disabled(codex.busy)
                    .help("Make \(a.displayName) the account a plain `codex` uses")
            } else {
                Button("Sign In") { store.signInCodex(again: a) }
                    .help("Sign \(a.displayName) in to ChatGPT again")
            }
        }
    }

    private func run(_ account: Codex.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Codex Here") { store.runCodex(account, folder: dir) }
    }
}

/// The account a plain `codex` uses: mascot, name and kind, then its limits.
private struct ActiveCodexCard: View {
    @Environment(AppStore.self) private var store
    let account: Codex.Account

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                ProviderMascot(key: account.mascotKey, mood: account.mood, size: 32)
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        Text(account.displayName).font(.headline).lineLimit(1).truncationMode(.middle)
                        LeadLabel(text: "In use")
                    }
                    Text(account.kind).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
                if !account.signedIn {
                    Button("Sign In Again") { store.signInCodex(again: account) }
                        .buttonStyle(.glassProminent).controlSize(.small)
                }
            }
            CodexLimitsView(account: account, compact: true)
        }
        .padding(12)
        .background(.fill.quaternary, in: .rect(cornerRadius: 14))
    }
}
