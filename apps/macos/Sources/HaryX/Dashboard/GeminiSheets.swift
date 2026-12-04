import HaryXCore
import SwiftUI

enum GeminiSheet: Identifiable {
    case addKey, addVertex, rename(Gemini.Account)

    var id: String {
        switch self {
        case .addKey: "addKey"
        case .addVertex: "addVertex"
        case .rename(let a): "rename-\(a.num)"
        }
    }
}

/// Add API Key, Add Vertex Project and Rename, in the chrome of the other dashboard sheets. Keys go
/// to the CLI on stdin, never on its command line. A CLI error stays in the sheet, under the form.
struct GeminiSheetView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let sheet: GeminiSheet

    @State private var alias = ""
    @State private var key = ""
    @State private var project = ""
    @State private var location = "us-central1"
    @State private var failed = false

    init(sheet: GeminiSheet) {
        self.sheet = sheet
        if case .rename(let a) = sheet { _alias = State(initialValue: a.alias ?? "") }
    }

    private func trimmed(_ s: String) -> String { s.trimmingCharacters(in: .whitespacesAndNewlines) }

    private var title: String {
        switch sheet {
        case .addKey: "Add API Key"
        case .addVertex: "Add Vertex Project"
        case .rename(let a): "Rename \(a.displayName)"
        }
    }

    private var blurb: String {
        switch sheet {
        case .addKey: "A Gemini API key from Google AI Studio. HaryX stores it encrypted and shows only its last four characters."
        case .addVertex: "A Google Cloud project with Vertex AI. Leave the key empty to use Application Default Credentials, or paste a Vertex express key."
        case .rename: "Leave the name empty to remove the alias."
        }
    }

    private var canSave: Bool {
        guard !store.gemini.busy else { return false }
        switch sheet {
        case .addKey: return !trimmed(key).isEmpty
        case .addVertex: return !trimmed(project).isEmpty && !trimmed(location).isEmpty
        case .rename: return true
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(title).font(.title3.bold())
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Form {
                switch sheet {
                case .addKey:
                    TextField("Alias", text: $alias, prompt: Text("e.g. work (optional)"))
                    SecureField("API key", text: $key)
                case .addVertex:
                    TextField("Project", text: $project, prompt: Text("my-gcp-project"))
                    TextField("Location", text: $location)
                    SecureField("Express key", text: $key, prompt: Text("Optional"))
                    TextField("Alias", text: $alias, prompt: Text("Optional"))
                case .rename:
                    TextField("Name", text: $alias)
                }
            }
            .formStyle(.grouped)
            if failed, let error = store.gemini.error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                Button(sheetAction) { Task { await save() } }
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canSave)
            }
        }
        .padding(20)
        .frame(width: 460)
    }

    private var sheetAction: String {
        if case .rename = sheet { return "Rename" }
        return "Add"
    }

    private func save() async {
        let gemini = store.gemini
        let ok = switch sheet {
        case .addKey: await gemini.addKey(trimmed(key), alias: alias)
        case .addVertex: await gemini.addVertex(project: trimmed(project), location: trimmed(location), key: key, alias: alias)
        case .rename(let a): await gemini.rename(a, to: alias)
        }
        if ok { dismiss() } else { failed = true }
    }
}
