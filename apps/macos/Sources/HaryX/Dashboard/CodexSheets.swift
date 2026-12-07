import HaryXCore
import SwiftUI

enum CodexSheet: Identifiable {
    case addKey, rename(Codex.Account)

    var id: String {
        switch self {
        case .addKey: "addKey"
        case .rename(let a): "rename-\(a.num)"
        }
    }
}

/// Add API Key and Rename for Codex, in the chrome of the Gemini sheets. The key goes to the CLI on
/// stdin, never on its command line. A CLI error stays in the sheet, under the form.
struct CodexSheetView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let sheet: CodexSheet

    @State private var alias = ""
    @State private var key = ""
    @State private var failed = false

    init(sheet: CodexSheet) {
        self.sheet = sheet
        if case .rename(let a) = sheet { _alias = State(initialValue: a.alias ?? "") }
    }

    private var trimmedKey: String { key.trimmingCharacters(in: .whitespacesAndNewlines) }

    private var title: String {
        switch sheet {
        case .addKey: "Add OpenAI API Key"
        case .rename(let a): "Rename \(a.displayName)"
        }
    }

    private var blurb: String {
        switch sheet {
        case .addKey: "An OpenAI API key for Codex. It is billed per token, with no plan limits. HaryX stores it encrypted and shows only its last four characters."
        case .rename: "Leave the name empty to remove the alias."
        }
    }

    private var canSave: Bool {
        guard !store.codex.busy else { return false }
        if case .addKey = sheet { return !trimmedKey.isEmpty }
        return true
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(title).font(.title3.bold())
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Form {
                switch sheet {
                case .addKey:
                    TextField("Alias", text: $alias, prompt: Text("e.g. api (optional)"))
                    SecureField("API key", text: $key)
                case .rename:
                    TextField("Name", text: $alias)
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
                Button(sheet.isAdd ? "Add" : "Save") { Task { await save() } }
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canSave)
            }
        }
        .padding(20)
        .frame(width: 460)
    }

    private func save() async {
        let ok = switch sheet {
        case .addKey: await store.codex.addKey(trimmedKey, alias: alias)
        case .rename(let a): await store.codex.rename(a, to: alias)
        }
        if ok { dismiss() } else { failed = true }
    }
}

private extension CodexSheet {
    var isAdd: Bool { if case .addKey = self { true } else { false } }
}
