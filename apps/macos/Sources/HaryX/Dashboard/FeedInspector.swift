import HaryXCore
import SwiftUI

/// Any other provider's account in detail, as Claude's side panel reads one: mascot with its badge,
/// name, plan and credential; each window as a Usage Bar; the actions its provider supports; then the
/// provider's extras (Codex: its recent sessions and key; Gemini: its key or Vertex project).
struct FeedInspector: View {
    @Environment(AppStore.self) private var store
    let account: Feed.Account
    @State private var showAdvanced = false

    var body: some View {
        let router = DashboardRouter.shared
        Form {
            Section {
                HStack(spacing: 12) {
                    ProviderMascot(provider: account.provider, key: account.mascotKey, mood: account.mood, size: 56)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(account.label).font(.title3.weight(.semibold)).lineLimit(1).truncationMode(.middle)
                        if let detail { Text(detail).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle) }
                        Text(state).font(.callout.weight(.medium))
                            .foregroundStyle(account.active ? Brand.cyanText : account.signedIn ? .secondary : Brand.warn)
                    }
                    Spacer(minLength: 0)
                }
                HStack {
                    FeedPrimaryAction(account: account, prominent: true)
                    Button("Run…") { store.run(account) }.disabled(!account.signedIn)
                        .help("Open \(store.providerName(account.provider)) as \(account.label) in a terminal, in a folder you pick")
                    Spacer(minLength: 0)
                }
            }
            Section("Usage") {
                if account.windows.isEmpty {
                    Text(FeedStatusLine.status(account).0 ?? "No reading yet").foregroundStyle(.secondary)
                }
                ForEach(account.windows, id: \.label) { w in
                    UsageBar(label: w.label, window: w.usage(), off: account.disabled)
                }
            }
            extras
            Section {
                if let rename = store.renameSheet(account) {
                    Button("Rename…") { router.providerSheet = rename }
                }
                if account.signedIn, store.offersSignIn(account) {
                    Button("Sign In Again…") { store.signIn(account) }
                }
                Button("Remove Account…", role: .destructive) { router.removing = account }
            }
            Section {
                Fold("Advanced", isExpanded: $showAdvanced) {
                    MascotControls(key: account.mascotKey, style: store.styles.style(for: account.mascotKey))
                }
            }
        }
        .formStyle(.grouped)
    }

    private var detail: String? {
        if let zed = SwapProviders.detail(account) { return zed }
        let parts = [account.email == account.label ? nil : account.email, account.plan.map { $0.capitalized }, store.kind(account)]
            .compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    private var state: String {
        if account.active { return "In use" }
        if !account.signedIn { return "Sign-in needed" }
        if account.disabled { return "Out of rotation" }
        return "Ready"
    }

    @ViewBuilder private var extras: some View {
        switch account.provider {
        case "codex":
            if let key = account.keyHint, account.isAPIKey {
                Section("Key") { LabeledContent("Ends in", value: "…\(key)").monospacedDigit() }
            }
            CodexAccountSessions(account: account)
        case "gemini":
            if let gemini = store.geminiAccount(account) {
                Section(gemini.vertex == nil ? "Key" : "Vertex AI") {
                    if let vertex = gemini.vertex {
                        LabeledContent("Project", value: vertex.project)
                        LabeledContent("Location", value: vertex.location)
                    }
                    LabeledContent("Key", value: gemini.keyHint.map { "…\($0)" } ?? "None stored")
                }
            }
        default:
            EmptyView()
        }
    }
}

/// The Codex sessions this account ran, each with Continue on Another Account.
private struct CodexAccountSessions: View {
    @Environment(AppStore.self) private var store
    let account: Feed.Account

    var body: some View {
        let mine = (store.codex.sessions ?? []).filter { $0.account?.num == account.num }
        Section("Recent sessions") {
            if store.codex.sessions == nil {
                ProgressView().controlSize(.small)
            } else if mine.isEmpty {
                Text("No recent Codex sessions on this account.").foregroundStyle(.secondary)
            }
            ForEach(mine) { CodexSessionRow(session: $0, showsOwner: false) }
        }
        .task { if store.codex.sessions == nil { await store.codex.reloadSessions() } }
    }
}
