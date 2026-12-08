import HaryXCore
import SwiftUI

enum CodexSheet: Identifiable {
    case addKey, rename(Codex.Account), handoff(Codex.Account)

    var id: String {
        switch self {
        case .addKey: "addKey"
        case .rename(let a): "rename-\(a.num)"
        case .handoff(let a): "handoff-\(a.num)"
        }
    }
}

/// Add API Key, Rename and Continue a Session for Codex, in the chrome of the Gemini sheets. The key
/// goes to the CLI on stdin, never on its command line. A CLI error stays in the sheet, under the form.
struct CodexSheetView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let sheet: CodexSheet

    @State private var alias = ""
    @State private var key = ""
    @State private var failed = false
    @State private var session = ""

    init(sheet: CodexSheet) {
        self.sheet = sheet
        if case .rename(let a) = sheet { _alias = State(initialValue: a.alias ?? "") }
    }

    private var trimmedKey: String { key.trimmingCharacters(in: .whitespacesAndNewlines) }

    private var title: String {
        switch sheet {
        case .addKey: "Add OpenAI API Key"
        case .rename(let a): "Rename \(a.displayName)"
        case .handoff(let a): "Continue a Session on \(a.displayName)"
        }
    }

    private var blurb: String {
        switch sheet {
        case .addKey: "An OpenAI API key for Codex. It is billed per token, with no plan limits. HaryX stores it encrypted and shows only its last four characters."
        case .rename: "Leave the name empty to remove the alias."
        case .handoff: "Switches Codex to this account, then opens `codex resume` with the session in a terminal. Copy the id from the session's first line or from `codex resume`'s list."
        }
    }

    private var canSave: Bool {
        guard !store.codex.busy else { return false }
        switch sheet {
        case .addKey: return !trimmedKey.isEmpty
        case .handoff: return Codex.isSessionId(session)
        case .rename: return true
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(title).font(.title3.bold())
            Text(LocalizedStringKey(blurb)).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Form {
                switch sheet {
                case .addKey:
                    TextField("Alias", text: $alias, prompt: Text("e.g. api (optional)"))
                    SecureField("API key", text: $key)
                case .rename:
                    TextField("Name", text: $alias)
                case .handoff:
                    TextField("Session id", text: $session, prompt: Text("0199a1b2-…"))
                        .autocorrectionDisabled()
                }
            }
            .formStyle(.grouped)
            if failed, let error = store.codex.error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                Button(sheet.submitLabel) { Task { await save() } }
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canSave)
            }
        }
        .padding(20)
        .frame(width: 460)
    }

    private func save() async {
        let ok: Bool
        switch sheet {
        case .addKey: ok = await store.codex.addKey(trimmedKey, alias: alias)
        case .rename(let a): ok = await store.codex.rename(a, to: alias)
        case .handoff(let a):
            store.continueCodexSession(session, on: a)
            ok = true
        }
        if ok { dismiss() } else { failed = true }
    }
}

private extension CodexSheet {
    var submitLabel: String {
        switch self {
        case .addKey: "Add"
        case .rename: "Save"
        case .handoff: "Continue"
        }
    }
}
