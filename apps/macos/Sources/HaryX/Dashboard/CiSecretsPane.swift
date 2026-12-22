import HaryXCore
import SwiftUI

/// `haryx ai ci`: GitHub Actions secrets and GitLab CI/CD variables kept on the token account with the
/// most quota left. The CLI pushes with the user's `gh` or `glab`; this page lists the secrets, adds
/// and removes them, and syncs.
struct CiSecretsPane: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let ci = store.ciSecrets
        Form {
            if CSwapCLI.selectedFlavor != .haryx {
                Section { Text("CI secrets need the haryx CLI. The selected backend is cswap.").foregroundStyle(.secondary) }
            } else if let status = ci.status {
                CiTargetsSection(status: status)
                CiAddSection(status: status)
                CiAccountsSection(status: status)
            } else if let error = ci.loadError {
                Section { Text(error).foregroundStyle(Brand.limit) }
            } else {
                Section { ProgressView("Loading CI secrets…") }
            }
        }
        .paneFrame()
        .task { await ci.reload() }
    }
}

// MARK: - Targets

private struct CiTargetsSection: View {
    @Environment(AppStore.self) private var store
    let status: CiStatus
    @State private var removing: CiTarget?

    var body: some View {
        let ci = store.ciSecrets
        Section {
            if status.targets.isEmpty {
                emptyState
            } else {
                ForEach(status.targets) { target in
                    row(target)
                }
                SettingActions {
                    Button("Sync All") { Task { await ci.sync(nil) } }
                    if let working = ci.working { ProgressView().controlSize(.small); Text("\(working)…").foregroundStyle(.secondary) }
                }
                .disabled(ci.working != nil)
            }
            if let error = ci.syncError { Text(error).font(.caption).foregroundStyle(Brand.limit) }
        } header: {
            Text("Secrets")
        } footer: {
            Text("HaryX checks every five minutes while it runs and moves each secret to the account with the most quota left, through your gh or glab sign-in. Tokens never pass through the app.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .confirmationDialog("Remove \(removing?.repo ?? "")?", isPresented: Binding(
            get: { removing != nil }, set: { if !$0 { removing = nil } })) {
            if let target = removing {
                Button("Remove") { Task { await ci.remove(target, deleteSecret: false) } }
                Button("Remove and Delete Secret", role: .destructive) { Task { await ci.remove(target, deleteSecret: true) } }
                Button("Cancel", role: .cancel) {}
            }
        } message: {
            Text("HaryX stops keeping \(removing?.secret ?? "the secret") filled. Remove leaves the secret on GitHub as it is; Remove and Delete Secret also deletes it there.")
        }
    }

    private var emptyState: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("No CI secrets yet.")
            Text("Add a repository below. Pushing a secret needs the GitHub CLI signed in (`gh auth login`) or, for GitLab, the GitLab CLI (`glab auth login`), and a setup-token account: run `claude setup-token`, then add the token in HaryX from Accounts.")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, 4)
    }

    private func row(_ target: CiTarget) -> some View {
        let ci = store.ciSecrets
        return HStack(alignment: .firstTextBaseline, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(target.whereText).fontWeight(.medium)
                Text("\(target.secret) · \(target.followText)").font(.caption).foregroundStyle(.secondary)
                Text(carriesText(target)).font(.caption).foregroundStyle(.secondary)
                if let error = target.lastError {
                    Text(error).font(.caption).foregroundStyle(Brand.limit)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 16)
            Button("Sync Now") { Task { await ci.sync(target) } }
                .disabled(ci.working != nil)
            Button("Remove…") { removing = target }
                .buttonStyle(.destructive)
                .disabled(ci.working != nil)
        }
        .padding(.vertical, 4)
    }

    /// "Carries b@example.com since 3:10 PM", or "Not pushed yet".
    private func carriesText(_ target: CiTarget) -> String {
        guard let account = target.pushedAccount else { return "Not pushed yet" }
        guard let at = target.pushedAt else { return "Carries \(account)" }
        let when = Calendar.current.isDateInToday(at)
            ? at.formatted(date: .omitted, time: .shortened)
            : at.formatted(date: .abbreviated, time: .shortened)
        return "Carries \(account), pushed \(when)"
    }
}

// MARK: - Add

private struct CiAddSection: View {
    @Environment(AppStore.self) private var store
    let status: CiStatus
    @State private var forge: CiForge = .github
    @State private var repo = ""
    @State private var environment = ""
    @State private var secret = ""
    @State private var follow: CiFollow = .mostQuota
    @State private var error: String?

    var body: some View {
        let ci = store.ciSecrets
        Section("Add a secret") {
            SettingRow("Hosted on", caption: hostCaption) {
                Picker("Hosted on", selection: $forge) {
                    ForEach(CiForge.allCases, id: \.self) { Text($0.name).tag($0) }
                }
                .pickerStyle(.segmented).fixedSize()
            }
            SettingRow(isGitlab ? "Project" : "Repository", caption: isGitlab
                       ? "GROUP/PROJECT (groups may nest) or its GitLab URL"
                       : "OWNER/REPO or its GitHub URL", width: 260) {
                TextField("Repository", text: $repo, prompt: Text(isGitlab ? "group/project" : "acme/app"))
            }
            SettingRow(isGitlab ? "Environment scope" : "Environment", caption: isGitlab
                       ? "Optional: a variable for one environment scope (wildcards like review/* work) instead of all"
                       : "Optional: a deployment environment's secret instead of the repository's", width: 260) {
                TextField("Environment", text: $environment,
                          prompt: Text(isGitlab ? "Environment scope (optional)" : "none"))
            }
            SettingRow("Follows", caption: "Which token account the secret carries") {
                Picker("Follows", selection: $follow) {
                    Text("Most quota left").tag(CiFollow.mostQuota)
                    if !status.groups.isEmpty {
                        Divider()
                        ForEach(status.groups, id: \.self) { Text("Group \($0)").tag(CiFollow.group($0)) }
                    }
                    if !status.usableAccounts.isEmpty {
                        Divider()
                        ForEach(status.usableAccounts) { a in
                            Text(a.email).tag(CiFollow.account(a.number))
                        }
                    }
                }
            }
            SettingRow(isGitlab ? "Variable name" : "Secret name", caption: "Optional", width: 260) {
                TextField("Secret name", text: $secret, prompt: Text(CiArgs.defaultSecret(pinned: pinned)))
            }
            SettingActions {
                Button("Add and Push") { Task { await add() } }
                    .buttonStyle(.glassProminent)
                    .disabled(repo.trimmingCharacters(in: .whitespaces).isEmpty || ci.working != nil)
            }
            if let error { Text(error).font(.caption).foregroundStyle(Brand.limit) }
        }
    }

    private var isGitlab: Bool { forge == .gitlab }

    private var hostCaption: String {
        isGitlab ? "A GitLab CI/CD variable, pushed with the GitLab CLI: sign in with glab auth login"
                 : "A GitHub Actions secret, pushed with the GitHub CLI: sign in with gh auth login"
    }

    /// The account the picker pins, which decides the default secret name.
    private var pinned: CiAccount? {
        guard case .account(let number) = follow else { return nil }
        return status.accounts.first { $0.number == number }
    }

    private func add() async {
        guard let args = CiArgs.add(repo: repo, environment: environment, secret: secret, follow: follow,
                                    gitlab: isGitlab) else { return }
        error = await store.ciSecrets.add(args)
        if error == nil { repo = ""; environment = ""; secret = ""; follow = .mostQuota }
    }
}

// MARK: - Accounts

private struct CiAccountsSection: View {
    let status: CiStatus

    var body: some View {
        Section("Token accounts") {
            if status.accounts.isEmpty {
                Text("No token accounts. Run `claude setup-token`, then add the token in HaryX from Accounts.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            ForEach(status.accounts) { a in
                HStack {
                    Text(a.email).foregroundStyle(a.disabled ? .secondary : .primary)
                    Spacer(minLength: 16)
                    Text(a.summary).font(.caption).foregroundStyle(.secondary).monospacedDigit()
                }
                .accessibilityElement(children: .combine)
            }
        }
    }
}
