import HaryXCore
import SwiftUI

/// The menu bar panel with Google or Codex picked. Google: the Google sign-ins as equal cards (agy has
/// no active account, so none leads), then the API keys and Vertex projects (Gemini CLI's), then
/// Run and the way into the dashboard. Codex: see `CodexPanelList`. The tide stays Claude's.
struct ProviderPanelBody: View {
    let provider: AIProvider

    var body: some View {
        switch provider {
        case .google: GooglePanelList()
        case .codex: CodexPanelList()
        case .claude: EmptyView()
        }
    }

    /// Loads what the picked provider's list shows: on panel open and on a tab change.
    @MainActor static func load(_ provider: AIProvider, store: AppStore) async {
        if provider == .codex { return await store.codex.load() }
        guard provider == .google else { return }
        async let agy: Void = store.antigravity.load()
        async let gemini: Void = store.gemini.load()
        _ = await (agy, gemini)
    }
}

private struct GooglePanelList: View {
    @Environment(AppStore.self) private var store
    /// The sign-in card open to its full quota; one at a time.
    @State private var expanded: Int?

    var body: some View {
        let agy = store.antigravity, gemini = store.gemini
        let signIns = agy.accounts ?? [], keys = gemini.accounts ?? []
        VStack(alignment: .leading, spacing: 0) {
            if let problem = agy.doctor?.problem {
                InstallNote(problem: problem, tool: .antigravity)
            }
            if agy.accounts == nil || gemini.accounts == nil {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.mini)
                    Text("Loading Google accounts…").font(.caption).foregroundStyle(.secondary)
                }
                .padding(.bottom, 8)
            }
            if !signIns.isEmpty {
                SignInCards(accounts: signIns, expanded: $expanded) { run($0) }
            } else if agy.accounts != nil, gemini.accounts != nil, keys.isEmpty {
                Text("No Google accounts yet. Add a Google sign-in or an API key in the dashboard.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if !keys.isEmpty {
                if let problem = gemini.doctor?.problem {
                    InstallNote(problem: problem, tool: .gemini).padding(.top, 10)
                }
                OthersTable(title: "API keys · Gemini CLI", accounts: keys, columns: ["Kind"]) { a in
                    keyCells(a)
                }
            }
            ForEach([agy.error, gemini.error].compactMap { $0 }, id: \.self) { error in
                Label(error, systemImage: "exclamationmark.circle").font(.caption).foregroundStyle(Brand.warn)
                    .lineLimit(3).padding(.top, 8)
            }
            HStack(spacing: 8) {
                runLead(signIns: signIns, keys: keys)
                Button {
                    DashboardRouter.shared.provider = .google
                    DashboardRouter.shared.open(.accounts)
                } label: {
                    Label(signIns.isEmpty && keys.isEmpty ? "Add an Account in the Dashboard" : "Manage",
                          systemImage: "gauge.with.dots.needle.50percent")
                        .frame(maxWidth: signIns.isEmpty && keys.isEmpty ? .infinity : nil)
                }
                .buttonStyle(.glass)
                .help("Open Google accounts in the dashboard")
            }
            .padding(.top, 12)
        }
    }

    @ViewBuilder private func keyCells(_ a: Gemini.Account) -> some View {
        let gemini = store.gemini
        OtherName(key: a.mascotKey, mood: .idle, name: a.displayName)
        Text(a.active ? "\(a.kind), default" : a.kind).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
        HStack(spacing: 4) {
            if !a.active {
                Button("Default") { Task { await gemini.makeDefault(a) } }
                    .disabled(gemini.busy)
                    .help("Make \(a.displayName) the account a plain `gemini` uses")
            }
            RunButton(help: "Open Gemini CLI as \(a.displayName) in a terminal, in a folder you pick") { run(a) }
        }
    }

    /// Run the sign-in a run starts as; with no sign-ins, the default key.
    @ViewBuilder private func runLead(signIns: [Antigravity.Account], keys: [Gemini.Account]) -> some View {
        if let lead = store.antigravity.lead ?? signIns.first {
            RunLead(name: lead.displayName,
                    help: "Open Antigravity CLI as \(lead.displayName), the account with the most quota left, in a folder you pick") {
                run(lead)
            }
            .disabled(!lead.signedIn)
        } else if let lead = keys.first(where: \.active) ?? keys.first {
            RunLead(name: lead.displayName, help: "Open Gemini CLI as \(lead.displayName) in a terminal, in a folder you pick") {
                run(lead)
            }
        }
    }

    private func run(_ account: Antigravity.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Antigravity Here") {
            store.runAntigravity("run", account: account, folder: dir)
        }
    }

    private func run(_ account: Gemini.Account) {
        if let dir = AppStore.chooseFolder(prompt: "Run Gemini Here") { store.runGemini(account, folder: dir) }
    }
}

/// A CLI the Google tab runs is missing or too old: say so, with its install window.
private struct InstallNote: View {
    @Environment(AppStore.self) private var store
    let problem: String
    let tool: ToolInstall

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label(problem, systemImage: "exclamationmark.triangle.fill")
                .font(.callout).foregroundStyle(Brand.warn)
                .fixedSize(horizontal: false, vertical: true)
            Button(tool.title) { store.install(tool) }.buttonStyle(.glass).controlSize(.small)
        }
        .padding(.bottom, 10)
    }
}

/// The Google sign-ins as equal cards: agy has no active account, so none leads. A card opens on
/// click to its quota by model and its Run or Sign In; "Next run" marks the account a run without
/// one starts as, when Run picks most quota is on.
private struct SignInCards: View {
    @Environment(AppStore.self) private var store
    let accounts: [Antigravity.Account]
    @Binding var expanded: Int?
    let run: (Antigravity.Account) -> Void

    var body: some View {
        let agy = store.antigravity
        VStack(alignment: .leading, spacing: 6) {
            Text("Google sign-ins · Antigravity CLI")
                .font(.caption2.weight(.medium)).foregroundStyle(.secondary)
                .padding(.horizontal, 2)
            ScrollView {
                VStack(spacing: 6) {
                    ForEach(accounts) { a in
                        SignInCard(account: a, isNext: agy.autoSwitch && a.num == agy.next,
                                   expanded: expanded == a.num) {
                            withAnimation(.snappy(duration: 0.2)) { expanded = expanded == a.num ? nil : a.num }
                        } run: { run(a) }
                    }
                }
            }
            .scrollBounceBehavior(.basedOnSize)
            .frame(maxHeight: 340)
            .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// One sign-in: mascot, name, the least quota left and when it resets. Click opens it.
private struct SignInCard: View {
    @Environment(AppStore.self) private var store
    let account: Antigravity.Account
    let isNext: Bool
    let expanded: Bool
    let toggle: () -> Void
    let run: () -> Void
    @State private var hovered = false

    var body: some View {
        let quota = store.antigravity.quota[account.num]
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                HStack(spacing: 8) {
                    ProviderMascot(key: account.mascotKey, mood: account.mood(quota), size: 24)
                    VStack(alignment: .leading, spacing: 1) {
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text(account.displayName).font(.callout.weight(.medium))
                                .lineLimit(1).truncationMode(.middle)
                            if isNext { LeadLabel(text: "Next run").font(.caption2) }
                        }
                        if expanded, let email = account.email, email != account.displayName {
                            Text(email).font(.caption).foregroundStyle(.secondary)
                                .lineLimit(1).truncationMode(.middle)
                        }
                    }
                    Spacer(minLength: 6)
                    summary(quota.flatMap(Antigravity.tightest))
                    Image(systemName: "chevron.right")
                        .font(.caption2.weight(.semibold)).foregroundStyle(.tertiary)
                        .rotationEffect(.degrees(expanded ? 90 : 0))
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(account.displayName)\(isNext ? ", next run" : "")")
            .accessibilityHint(expanded ? "Hides its quota" : "Shows its quota and Run")
            if expanded {
                VStack(alignment: .leading, spacing: 10) {
                    if account.signedIn { AntigravityQuotaView(num: account.num) }
                    HStack(spacing: 10) {
                        if account.signedIn {
                            Button("Run…", action: run).buttonStyle(.glassProminent)
                                .help("Open Antigravity CLI as \(account.displayName) in a terminal, in a folder you pick")
                        }
                        if account.signedIn {
                            Button("Sign In Again") { store.signInAntigravity(account) }.buttonStyle(.glass)
                                .help("Sign in with Google again in Antigravity CLI, in HaryX's sign-in window")
                        } else {
                            Button("Sign In") { store.signInAntigravity(account) }.buttonStyle(.glassProminent)
                                .help("Sign in with Google in Antigravity CLI, in HaryX's sign-in window")
                        }
                    }
                    .controlSize(.small)
                }
                .padding(.top, 10)
                .transition(.opacity)
            }
        }
        .padding(10)
        .background(hovered || expanded ? AnyShapeStyle(.fill.tertiary) : AnyShapeStyle(.fill.quaternary),
                    in: .rect(cornerRadius: 12))
        .onHover { hovered = $0 }
        .accessibilityElement(children: .contain)
    }

    /// "62% 14:05": the window with least left; "Signed out" in amber when it needs a sign-in.
    @ViewBuilder private func summary(_ tight: Antigravity.Quota?) -> some View {
        let agy = store.antigravity
        if !account.signedIn {
            Text("Signed out").font(.caption).foregroundStyle(Brand.warn)
        } else if let tight {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text("\(tight.percentLeft)%").font(.callout.monospacedDigit().weight(.medium))
                    .foregroundStyle(tight.percentLeft <= 15 ? Color.usage(Double(100 - tight.percentLeft)) : .primary)
                if let clock = tight.resetClock {
                    Text(clock).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                }
            }
            .help("\(tight.group), \(tight.windowTitle.lowercased()) window: \(tight.percentLeft)% left")
        } else if agy.quotaErrors[account.num] != nil {
            Image(systemName: "exclamationmark.circle").foregroundStyle(Brand.warn)
                .help(agy.quotaErrors[account.num] ?? "")
        } else if agy.usageLoading {
            ProgressView().controlSize(.mini)
        } else {
            Text("—").foregroundStyle(.secondary)
        }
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
struct RunButton: View {
    let help: String
    let action: () -> Void

    var body: some View {
        Button("Run…", action: action).help(help)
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
