import HaryXCore
import SwiftUI

/// Share with Team: pick a team you admin, then everyone in it or chosen members. A setup token
/// first asks you to accept the risk under Anthropic's terms; the CLI then runs with
/// `--accept-risk`. The Windows app's share sheet asks the same.
struct ShareAccountSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let account: Account

    @State private var teamId: String?
    @State private var detail: TeamDetail?
    @State private var everyone = true
    @State private var chosen: Set<String> = []
    @State private var acceptedRisk = false
    @State private var loading = false
    @State private var error: String?

    private var teams: TeamModel { store.teams }
    /// Members who can receive a copy: active and not you (you already have the account).
    private var recipients: [TeamMember] {
        (detail?.activeMembers ?? []).filter { $0.userId != teams.me?.userId }
    }
    private var canShare: Bool {
        teamId != nil && detail != nil && !teams.working && (everyone || !chosen.isEmpty)
            && (!account.isSetupToken || acceptedRisk)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Share \(account.displayName)").font(.title3.bold())
            Text("Each member gets a copy of the \(account.isAPIKey ? "API key" : "setup token"), sealed to their own key. You can unshare or rotate it from Team.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Form {
                if teams.adminTeams.count > 1 {
                    Picker("Team", selection: $teamId) {
                        ForEach(teams.adminTeams) { Text($0.name).tag(String?.some($0.teamId)) }
                    }
                }
                Section("Share with") {
                    Picker("Share with", selection: $everyone) {
                        Text("Everyone in the team").tag(true)
                        Text("Chosen members").tag(false)
                    }
                    .pickerStyle(.radioGroup)
                    .labelsHidden()
                    if !everyone { memberList }
                }
                if account.isSetupToken { riskSection }
            }
            .formStyle(.grouped)
            .frame(maxHeight: 440)
            if let error {
                Text(error).font(.callout).foregroundStyle(Brand.limit).fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                if loading || teams.working { ProgressView().controlSize(.small) }
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                Button("Share", action: share)
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canShare)
            }
        }
        .padding(20)
        .frame(width: 480)
        .task {
            if teams.list == nil { await teams.reload() }
            teamId = teams.adminTeams.first(where: { $0.teamId == teams.selectedTeamId })?.teamId ?? teams.adminTeams.first?.teamId
        }
        .task(id: teamId) { await loadMembers() }
    }

    @ViewBuilder private var memberList: some View {
        if recipients.isEmpty {
            Text(detail == nil ? "Loading members…" : "No other active members yet. Approve someone in Team first.")
                .foregroundStyle(.secondary)
        }
        ForEach(recipients) { m in
            Toggle(isOn: Binding(get: { chosen.contains(m.userId) },
                                 set: { on in if on { chosen.insert(m.userId) } else { chosen.remove(m.userId) } })) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(m.label)
                    Text(m.role.label).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
    }

    private var riskSection: some View {
        Section {
            Label("Anthropic's Consumer Terms treat Pro and Max accounts as personal. Sharing one can get the account suspended, and the risk is yours.",
                  systemImage: "exclamationmark.triangle.fill")
                .foregroundStyle(Brand.warn)
                .fixedSize(horizontal: false, vertical: true)
            Text("Anyone you share it with could copy the token. Unsharing stops new copies; only Rotate, with a new setup token, cuts off old ones.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Toggle("I understand and accept the risk", isOn: $acceptedRisk)
        } header: {
            Text("Before you share a setup token")
        }
    }

    private func loadMembers() async {
        guard let teamId else { detail = nil; return }
        loading = true
        defer { loading = false }
        chosen = []
        switch await teams.members(of: teamId) {
        case .success(let d): detail = d; error = nil
        case .failure(let f): detail = nil; error = TeamError.message(f)
        }
    }

    private func share() {
        guard let teamId else { return }
        let members = everyone ? nil : Array(chosen)
        Task {
            if let message = await teams.share(account: store.ref(account), teamId: teamId, members: members,
                                               acceptRisk: account.isSetupToken && acceptedRisk) {
                error = message
            } else {
                store.flash("Shared \(account.displayName) with \(everyone ? "everyone in the team" : "\(chosen.count) member\(chosen.count == 1 ? "" : "s")").")
                dismiss()
            }
        }
    }
}
