import HaryXCore
import SwiftUI

/// Grok, Copilot, Zed and Kiro's sheets: Grok's API key, and Rename for any of them (`alias`).
enum SwapSheet: Identifiable {
    case addKey(String), rename(Feed.Account)

    var id: String {
        switch self {
        case .addKey(let p): "addKey-\(p)"
        case .rename(let a): "rename-\(a.id)"
        }
    }
}

/// A CLI error stays in the sheet, under the fields, so nothing typed is lost.
struct SwapSheetView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let sheet: SwapSheet

    @State private var key = ""
    @State private var name = ""
    @State private var error: String?
    @State private var working = false

    init(sheet: SwapSheet) {
        self.sheet = sheet
        if case .rename(let a) = sheet { _name = State(initialValue: a.alias ?? "") }
    }

    private var title: String {
        switch sheet {
        case .addKey: "Add xAI API Key"
        case .rename(let a): "Rename \(a.label)"
        }
    }

    private var isAddKey: Bool { if case .addKey = sheet { true } else { false } }

    private var canSave: Bool {
        if case .addKey = sheet { return !key.trimmingCharacters(in: .whitespaces).isEmpty }
        return true
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(title).font(.headline)
            if case .addKey = sheet {
                Text("Grok bills API keys per token. The key is stored encrypted and passed over stdin, never in process arguments.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Form {
                if case .addKey = sheet {
                    SecureField("API key", text: $key)
                    TextField("Name (optional)", text: $name)
                } else {
                    TextField("Name", text: $name)
                }
            }
            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button(isAddKey ? "Add" : "Save") { Task { await save() } }
                    .keyboardShortcut(.defaultAction).disabled(!canSave || working)
            }
        }
        .padding(20)
        .frame(width: 380)
    }

    private func save() async {
        working = true
        defer { working = false }
        switch sheet {
        case .addKey(let p):
            error = await store.addSwapKey(p, key: key.trimmingCharacters(in: .whitespaces), alias: name)
        case .rename(let a):
            let trimmed = name.trimmingCharacters(in: .whitespaces)
            error = await store.feed.run(a.provider, ["alias", String(a.num)] + (trimmed.isEmpty ? ["--unset"] : [trimmed]))
        }
        if error == nil { dismiss() }
    }
}
