import HaryXCore
import SwiftUI

/// HaryX › Team: your fingerprint, your teams, joining one, and for the selected team its members,
/// invites and shared accounts. Sits in the sidebar's HaryX heading right after the HaryX account
/// (first entry, before App preferences); the Windows app puts it in the same place.
/// Teams need a signed-in, unlocked HaryX account: shares are sealed with the sync key.
struct TeamPane: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let sync = store.accountSync
        let teams = store.teams
        Form {
            if sync.cli == nil {
                Section { Text("Teams need the haryx command-line backend.").foregroundStyle(.secondary) }
            } else if sync.user == nil {
                Section {
                    Text("Sign in to HaryX to share setup-token and API-key accounts with a team.")
                        .foregroundStyle(.secondary)
                    Button("Account & Sync…") { DashboardRouter.shared.section = .haryxAccount }
                }
            } else if !sync.isUnlocked {
                Section {
                    Label("Unlock sync first. Teams seal every shared token with your sync key.", systemImage: "lock.fill")
                        .fixedSize(horizontal: false, vertical: true)
                    Button("Account & Sync…") { DashboardRouter.shared.section = .haryxAccount }
                }
            } else {
                YourTeamsSection(teams: teams)
                JoinSection(teams: teams)
                if let detail = teams.detail, detail.teamId == teams.selectedTeamId {
                    MembersSection(teams: teams, detail: detail)
                    if detail.isAdmin { InvitesSection(teams: teams, detail: detail) }
                    SharesSection(teams: teams, detail: detail)
                    TeamActionsSection(teams: teams, detail: detail)
                } else if let error = teams.detailError {
                    Section { Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Brand.warn) }
                } else if teams.selectedTeam?.status == .pending {
                    Section {
                        Text("Waiting for an admin of \(teams.selectedTeam?.name ?? "the team") to approve you. Tell them your fingerprint so they know it's you.")
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
        .formStyle(.grouped)
        .paneFrame()
        .task {
            await sync.reload()
            if sync.user != nil { await teams.reload() }
        }
    }
}

/// Your fingerprint and the teams you're in, with the one shown below picked.
private struct YourTeamsSection: View {
    @Bindable var teams: TeamModel
    @State private var creating = false

    var body: some View {
        Section {
            if let fingerprint = teams.fingerprint {
                LabeledContent("Your fingerprint") {
                    Text(fingerprint).font(.body.monospaced()).textSelection(.enabled)
                }
                .help("Admins see this code when they approve you. If theirs differs, don't trust the request.")
            }
            if let error = teams.loadError {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Brand.warn)
            }
            if teams.teams.isEmpty {
                Text(teams.list == nil ? "Loading…" : "You're not in a team yet. Create one, or join with an invite.")
                    .foregroundStyle(.secondary)
            } else {
                Picker("Team", selection: $teams.selectedTeamId) {
                    ForEach(teams.teams) { t in
                        Text(t.status == .pending ? "\(t.name) (waiting for approval)" : "\(t.name) · \(t.role.label)")
                            .tag(String?.some(t.teamId))
                    }
                }
                .onChange(of: teams.selectedTeamId) { Task { await teams.loadDetail() } }
            }
            HStack {
                Spacer()
                if teams.working { ProgressView().controlSize(.small) }
                Button("Refresh") { Task { await teams.reload() } }
                Button("Create Team…") { creating = true }
            }
        } header: {
            Text("Your teams")
        } footer: {
            Text("A team admin can share setup-token and API-key accounts with members. Browser logins never leave this Mac.")
        }
        .sheet(isPresented: $creating) { CreateTeamSheet(teams: teams) }
    }
}

/// Join with a code or link, or accept an email invite addressed to you.
private struct JoinSection: View {
    let teams: TeamModel
    @State private var code = ""
    @State private var joining: JoinRequest?
    @State private var error: String?

    var body: some View {
        Section("Join a team") {
            ForEach(teams.invites) { invite in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(invite.teamName)
                        Text(inviteNote(invite)).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Accept…") { joining = JoinRequest(value: invite.inviteId, teamName: invite.teamName) }
                        .buttonStyle(.glass)
                }
            }
            HStack {
                TextField("Invite code or link", text: $code, prompt: Text("Paste a code or a haryx.wecoap.com link"))
                    .onSubmit(startJoin)
                Button("Join…", action: startJoin)
                    .disabled(code.trimmingCharacters(in: .whitespaces).isEmpty || teams.working)
            }
            if let error { Text(error).foregroundStyle(Brand.limit) }
        }
        .sheet(item: $joining) { request in
            LabelSheet(title: request.teamName.map { "Join \($0)" } ?? "Join Team",
                       message: "Your name in the team, as other members see it. An admin approves you before anything is shared with you.",
                       action: "Join") { label in
                switch await teams.join(request.value, label: label) {
                case .success: code = ""; error = nil; return nil
                case .failure(let f): return f.text
                }
            }
        }
    }

    private func startJoin() {
        let value = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty else { return }
        joining = JoinRequest(value: value, teamName: nil)
    }

    private func inviteNote(_ invite: PendingInvite) -> String {
        var parts: [String] = []
        if let by = invite.invitedBy { parts.append("from \(by)") }
        if let expires = invite.expiresAt { parts.append("expires \(expires.formatted(date: .abbreviated, time: .omitted))") }
        return parts.isEmpty ? "Email invite" : "Email invite " + parts.joined(separator: ", ")
    }
}

private struct JoinRequest: Identifiable {
    let value: String
    let teamName: String?
    var id: String { value }
}

private struct CreateTeamSheet: View {
    let teams: TeamModel
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var label = ""
    @State private var error: String?

    var body: some View {
        Form {
            Section {
                Text("You'll be the team's admin. Invite people, approve them, then share accounts.")
                    .fixedSize(horizontal: false, vertical: true)
                TextField("Team name", text: $name, prompt: Text("e.g. Studio"))
                TextField("Your name in the team", text: $label, prompt: Text("e.g. Hai"))
                if let error { Text(error).foregroundStyle(Brand.limit) }
            }
        }
        .formStyle(.grouped)
        .frame(width: 420)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Create") {
                    Task {
                        error = await teams.create(name: trimmed(name), label: trimmed(label))
                        if error == nil { dismiss() }
                    }
                }
                .disabled(trimmed(name).isEmpty || trimmed(label).isEmpty || teams.working)
            }
        }
    }
}

/// Asks for one line of text (a label, a team name) and runs `submit`, which returns an error or nil.
struct LabelSheet: View {
    let title: String
    let message: String
    let action: String
    var initial = ""
    var field = "Your name in the team"
    let submit: (String) async -> String?
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var error: String?
    @State private var working = false

    var body: some View {
        Form {
            Section {
                Text(title).font(.headline)
                Text(message).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                TextField(field, text: $text).onSubmit(run)
                if let error { Text(error).foregroundStyle(Brand.limit) }
            }
        }
        .formStyle(.grouped)
        .frame(width: 420)
        .onAppear { text = initial }
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button(action, action: run).disabled(trimmed(text).isEmpty || working)
            }
        }
    }

    private func run() {
        let value = trimmed(text)
        guard !value.isEmpty else { return }
        working = true
        Task {
            error = await submit(value)
            working = false
            if error == nil { dismiss() }
        }
    }
}

func trimmed(_ s: String) -> String { s.trimmingCharacters(in: .whitespacesAndNewlines) }
