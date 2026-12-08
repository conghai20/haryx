import HaryXCore
import SwiftUI

/// Recent Codex sessions under the account cards (`haryx ai --provider codex sessions --json`):
/// where each ran, on which account, and whether it hit a limit. "Continue on Another Account"
/// opens a terminal with `handoff <id> <num>`: Codex switches, then resumes the session.
struct CodexSessionsList: View {
    @Environment(AppStore.self) private var store
    let accounts: [Codex.Account]

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            GoogleSectionTitle(title: "Recent sessions",
                               detail: "Codex sessions on this Mac, newest first. A session that hit its limit can continue on another account.")
            if let sessions = store.codex.sessions {
                if sessions.isEmpty {
                    Text("No Codex sessions yet.").foregroundStyle(.secondary)
                } else {
                    VStack(spacing: 0) {
                        ForEach(sessions) { session in
                            row(session)
                            if session.id != sessions.last?.id { Divider() }
                        }
                    }
                    .padding(.horizontal, 14).padding(.vertical, 4)
                    .glassEffect(.regular, in: .rect(cornerRadius: 16))
                }
            } else {
                ProgressView().controlSize(.small)
            }
        }
        .task { if store.codex.sessions == nil { await store.codex.reloadSessions() } }
    }

    private func row(_ session: Codex.Session) -> some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(session.title).font(.body.weight(.medium)).lineLimit(1)
                    if session.limitReached {
                        Label("Limit reached", systemImage: "exclamationmark.octagon.fill")
                            .font(.caption.weight(.semibold)).foregroundStyle(Brand.warn)
                    }
                }
                Text(detail(session)).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            }
            Spacer(minLength: 8)
            continueMenu(session)
        }
        .padding(.vertical, 8)
        .accessibilityElement(children: .contain)
    }

    /// "home · gpt-5.5-codex · 2 hours ago · ~/code/app".
    private func detail(_ session: Codex.Session) -> String {
        var parts = [session.ownerName]
        if let model = session.model { parts.append(model) }
        if let at = session.updatedAt { parts.append(at.formatted(.relative(presentation: .named))) }
        if let cwd = session.cwd { parts.append((cwd as NSString).abbreviatingWithTildeInPath) }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder private func continueMenu(_ session: Codex.Session) -> some View {
        let targets = session.handoffTargets(accounts)
        Menu {
            ForEach(targets) { account in
                Button(account.displayName) { store.continueCodexSession(session.id, on: account, folder: session.cwd) }
            }
        } label: {
            Text("Continue on Another Account")
        }
        .menuStyle(.button)
        .buttonStyle(.glass)
        .tint(session.limitReached ? Brand.warn : nil)
        .fixedSize()
        .disabled(targets.isEmpty)
        .help(targets.isEmpty ? "Add another signed-in Codex account to continue this session on it"
                              : "Switch Codex to the account you pick, then resume this session in a terminal")
    }
}
