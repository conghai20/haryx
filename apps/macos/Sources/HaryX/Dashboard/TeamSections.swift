import AppKit
import HaryXCore
import SwiftUI

// The selected team's sections in the Team pane: members, invites, shared accounts, and the team's
// own actions (rename, leave, delete).

/// Members with role, status and fingerprint. Admins approve, promote, demote and remove.
struct MembersSection: View {
    let teams: TeamModel
    let detail: TeamDetail
    @State private var approving: TeamMember?
    @State private var removing: TeamMember?
    @State private var rotateAfterRemove: String?
    @State private var error: String?

    var body: some View {
        Section {
            ForEach(detail.members) { m in row(m) }
            if let error { Text(error).foregroundStyle(Brand.limit) }
        } header: {
            Text("Members")
        } footer: {
            if detail.isAdmin {
                Text("Approve someone only when the fingerprint they tell you matches the one shown here.")
            }
        }
        .alert("Approve \(approving?.label ?? "member")?", isPresented: present($approving), presenting: approving) { m in
            Button("Approve") { act { await teams.approve(m) } }
            Button("Cancel", role: .cancel) {}
        } message: { m in
            Text("Fingerprint: \(m.shownFingerprint ?? "unknown")\n\nAsk \(m.label) to read you the fingerprint in their Team pane. Approve only if it matches. A different code means the request didn't come from them.")
        }
        .alert("Remove \(removing?.label ?? "member")?", isPresented: present($removing), presenting: removing) { m in
            Button("Remove", role: .destructive) {
                act {
                    let error = await teams.remove(m)
                    if error == nil, !detail.shares.filter({ $0.members.contains(m.userId) || $0.scope == .all }).isEmpty {
                        rotateAfterRemove = m.label
                    }
                    return error
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: { m in
            Text("\(m.label) loses the team's shared accounts on their next sync.")
        }
        .alert("Rotate the accounts \(rotateAfterRemove ?? "they") had?", isPresented: present($rotateAfterRemove)) {
            Button("OK") {}
        } message: {
            Text("A removed member may have copied a token while they held it. To cut them off for good, make a new setup token or API key for each shared account, put it on the account here, revoke the old one at Anthropic, then choose Rotate under Shared accounts.")
        }
    }

    @ViewBuilder private func row(_ m: TeamMember) -> some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(m.label)
                    if m.userId == teams.me?.userId { PlanBadge(text: "You", tint: .secondary) }
                    PlanBadge(text: m.role.label, tint: .secondary)
                    if m.status == .pending { PlanBadge(text: "Pending", tint: Brand.warn) }
                }
                // Yours is at the top of the pane ("Your fingerprint"); once is enough.
                if m.userId != teams.me?.userId { fingerprint(m) }
            }
            Spacer()
            if detail.isAdmin, m.userId != teams.me?.userId { actions(m) }
        }
        .padding(.vertical, 2)
    }

    @ViewBuilder private func fingerprint(_ m: TeamMember) -> some View {
        if !m.fingerprintMatches {
            Label("Fingerprint doesn't match this member's key. Don't approve or share.", systemImage: "exclamationmark.octagon.fill")
                .font(.caption).foregroundStyle(Brand.limit)
        } else if let fp = m.shownFingerprint {
            Text(fp)
                .font(m.status == .pending ? .callout.monospaced().weight(.semibold) : .caption.monospaced())
                .foregroundStyle(m.status == .pending ? .primary : .secondary)
                .textSelection(.enabled)
        }
    }

    @ViewBuilder private func actions(_ m: TeamMember) -> some View {
        HStack(spacing: 6) {
            if m.status == .pending {
                Button("Approve…") { approving = m }
                    .buttonStyle(.glassProminent)
                    .disabled(!m.fingerprintMatches)
            }
            Menu {
                if m.status == .active {
                    if m.role == .admin {
                        Button("Make Member") { act { await teams.setRole(m, .member) } }
                    } else {
                        Button("Make Admin") { act { await teams.setRole(m, .admin) } }
                    }
                    Divider()
                }
                Button("Remove…", role: .destructive) { removing = m }
            } label: { Image(systemName: "ellipsis.circle") }
                .menuStyle(.button).buttonStyle(.borderless).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel("Actions for \(m.label)")
        }
        .controlSize(.small)
        .disabled(teams.working)
    }

    private func act(_ work: @escaping () async -> String?) {
        Task { error = await work() }
    }
}

/// Open invites (admins): new by email or as a code and link, revoke.
struct InvitesSection: View {
    let teams: TeamModel
    let detail: TeamDetail
    @State private var email = ""
    @State private var created: InviteCreated?
    @State private var revoking: TeamInvite?
    @State private var error: String?

    var body: some View {
        Section {
            ForEach(detail.invites) { invite in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(invite.email ?? "Code and link")
                        Text(note(invite)).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Revoke…") { revoking = invite }
                        .controlSize(.small)
                        .disabled(teams.working)
                }
            }
            HStack {
                TextField("Email", text: $email, prompt: Text("name@example.com"))
                    .onSubmit(inviteByEmail)
                Button("Invite by Email", action: inviteByEmail)
                    .disabled(!trimmed(email).contains("@") || teams.working)
            }
            HStack {
                Spacer()
                Button("Create Invite Link") { invite(email: nil) }.disabled(teams.working)
            }
            if let created { CreatedInvite(invite: created) }
            if let error { Text(error).foregroundStyle(Brand.limit) }
        } header: {
            Text("Invites")
        } footer: {
            Text("An email invite works once, for that address. A link works for 7 days, up to 10 people. Everyone who joins waits for your approval.")
        }
        .alert("Revoke the invite for \(revoking.map { $0.email ?? "the code and link" } ?? "this invite")?",
               isPresented: present($revoking), presenting: revoking) { invite in
            Button("Revoke", role: .destructive) { Task { error = await teams.revoke(invite) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("The invite stops working. Anyone who hasn't joined with it yet will need a new one.")
        }
    }

    private func inviteByEmail() {
        let value = trimmed(email)
        guard value.contains("@") else { return }
        invite(email: value)
    }

    private func invite(email: String?) {
        Task {
            switch await teams.invite(email: email) {
            case .success(let r): created = r; error = nil; self.email = ""
            case .failure(let f): error = f.text
            }
        }
    }

    private func note(_ invite: TeamInvite) -> String {
        var parts: [String] = []
        if let uses = invite.uses, let max = invite.maxUses { parts.append("used \(uses) of \(max)") }
        if let expires = invite.expiresAt { parts.append("expires \(expires.formatted(date: .abbreviated, time: .shortened))") }
        return parts.joined(separator: " · ")
    }
}

/// The invite just made: its link (and code) to copy, shown once.
private struct CreatedInvite: View {
    let invite: InviteCreated
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let email = invite.email {
                Text(invite.emailed == true ? "Invite sent to \(email)." : "HaryX couldn't email \(email). Send them this link yourself.")
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Text("Send this link to the people you invite. It isn't shown again.")
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let link = invite.link {
                HStack {
                    Text(link).font(.callout.monospaced()).lineLimit(1).truncationMode(.middle).textSelection(.enabled)
                    Spacer()
                    Button(copied ? "Copied" : "Copy Link") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(link, forType: .string)
                        copied = true
                    }
                }
            }
            if let code = invite.code {
                LabeledContent("Code") { Text(code).font(.callout.monospaced()).textSelection(.enabled) }
            }
        }
        .padding(8)
        .background(Brand.cyan.opacity(0.08), in: .rect(cornerRadius: 8))
    }
}

/// Accounts shared in the team, with who holds them. Admins unshare or rotate.
struct SharesSection: View {
    let teams: TeamModel
    let detail: TeamDetail
    @State private var unsharing: TeamShare?
    @State private var rotating: TeamShare?
    @State private var error: String?

    var body: some View {
        Section {
            if detail.shares.isEmpty {
                Text(detail.isAdmin ? "Nothing shared yet. Use Share on a setup-token or API-key account."
                                    : "Nothing is shared with you in this team yet.")
                    .foregroundStyle(.secondary)
            }
            ForEach(detail.shares) { share in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(share.email)
                        Text("\(share.kind.label) · \(detail.holderNames(share))").font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    if detail.isAdmin {
                        Button("Rotate…") { rotating = share }
                        Button("Unshare…") { unsharing = share }
                    }
                }
                .controlSize(.small)
                .disabled(teams.working)
            }
            if let error { Text(error).foregroundStyle(Brand.limit) }
        } header: {
            Text("Shared accounts")
        } footer: {
            // A member now sees the shares they hold, with no Unshare or Rotate to explain.
            if detail.isAdmin {
                Text("Anyone who held a token could have copied it. Unshare stops new copies; Rotate after a new token cuts off old ones.")
            }
        }
        .alert("Unshare \(unsharing?.email ?? "this account")?", isPresented: present($unsharing), presenting: unsharing) { share in
            Button("Unshare", role: .destructive) { Task { error = await teams.unshare(share) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Members lose it on their next sync. They may have copied the token, so rotate it too if that matters.")
        }
        .alert("Rotate \(rotating?.email ?? "this account")?", isPresented: present($rotating), presenting: rotating) { share in
            Button("Rotate") { Task { error = await teams.rotate(share) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Sends the token this Mac has now to everyone who holds the account. First make a new setup token or API key, put it on the account here, and revoke the old one at Anthropic.")
        }
    }
}

/// Rename and delete (admins), leave (anyone).
struct TeamActionsSection: View {
    let teams: TeamModel
    let detail: TeamDetail
    @State private var renaming = false
    @State private var confirmLeave = false
    @State private var confirmDelete = false
    @State private var error: String?

    private var soleAdmin: Bool { teams.me.map { detail.isLastAdmin($0.userId) } ?? false }

    var body: some View {
        Section("Team") {
            // Neutral actions first; leave and delete apart, in red, each behind a confirm.
            SettingActions {
                if detail.isAdmin { Button("Rename…") { renaming = true } }
            } destructive: {
                Button("Leave Team…") { confirmLeave = true }.buttonStyle(.destructive).disabled(soleAdmin)
                if detail.isAdmin { Button("Delete Team…") { confirmDelete = true }.buttonStyle(.destructive) }
            }
            .disabled(teams.working)
            if soleAdmin {
                Text("You're the only admin, so you can't leave yet: make someone else admin first, or delete the team.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            if let error { Text(error).foregroundStyle(Brand.limit) }
        }
        .sheet(isPresented: $renaming) {
            LabelSheet(title: "Rename \(detail.name)", message: "Every member sees the new name.", action: "Rename",
                       initial: detail.name, field: "Team name") { await teams.rename($0) }
        }
        .confirmationDialog("Leave \(detail.name)?", isPresented: $confirmLeave) {
            Button("Leave", role: .destructive) { Task { error = await teams.leave() } }
        } message: {
            Text("Accounts shared with you in this team are removed from your machines on their next sync.")
        }
        .confirmationDialog("Delete \(detail.name)?", isPresented: $confirmDelete) {
            Button("Delete Team", role: .destructive) { Task { error = await teams.delete() } }
        } message: {
            Text("Removes every member, invite and share. Members lose the shared accounts on their next sync. This can't be undone.")
        }
    }
}

/// An `isPresented` binding for an optional item: shown while set, cleared on dismiss.
@MainActor func present<T>(_ item: Binding<T?>) -> Binding<Bool> {
    Binding(get: { item.wrappedValue != nil }, set: { if !$0 { item.wrappedValue = nil } })
}
