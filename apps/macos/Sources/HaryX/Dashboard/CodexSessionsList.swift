import HaryXCore
import SwiftUI

/// One recent Codex session (`haryx ai --provider codex sessions --json`): where it ran, on which
/// account, and whether it hit a limit. "Continue on Another Account" opens a terminal with
/// `handoff <id> <num>`: Codex switches, then resumes the session. In Sessions and Codex's side panel.
struct CodexSessionRow: View {
    @Environment(AppStore.self) private var store
    let session: Codex.Session
    var showsOwner = true

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(session.title).fontWeight(.medium).lineLimit(1)
                    if session.limitReached {
                        Label("Limit reached", systemImage: "exclamationmark.octagon.fill")
                            .font(.caption.weight(.semibold)).foregroundStyle(Brand.warn)
                    }
                }
                Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            }
            Spacer(minLength: 8)
            continueMenu
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .contain)
    }

    /// "home · gpt-5.5-codex · 2 hours ago · ~/code/app".
    private var detail: String {
        var parts = showsOwner ? [session.ownerName] : []
        if let model = session.model { parts.append(model) }
        if let at = session.updatedAt { parts.append(at.formatted(.relative(presentation: .named))) }
        if let cwd = session.cwd { parts.append((cwd as NSString).abbreviatingWithTildeInPath) }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder private var continueMenu: some View {
        let targets = session.handoffTargets(store.codex.accounts ?? [])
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
        .controlSize(.small)
        .fixedSize()
        .disabled(targets.isEmpty)
        .help(targets.isEmpty ? "Add another signed-in Codex account to continue this session on it"
                              : "Switch Codex to the account you pick, then resume this session in a terminal")
    }
}
