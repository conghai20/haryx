import HaryXCore
import SwiftUI

enum AntigravitySheet: Identifiable {
    case add, rename(Antigravity.Account)

    var id: String {
        switch self {
        case .add: "add"
        case .rename(let a): "rename-\(a.num)"
        }
    }
}

/// Add Account (an optional name; sign-in happens in the sign-in window after) and Rename. A CLI error stays
/// in the sheet, under the form.
struct AntigravitySheetView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let sheet: AntigravitySheet
    /// Called with the new account after Add, so the pane can open its sign-in.
    let onAdded: (Antigravity.Account) -> Void

    @State private var name = ""
    @State private var failed = false

    init(sheet: AntigravitySheet, onAdded: @escaping (Antigravity.Account) -> Void) {
        self.sheet = sheet
        self.onAdded = onAdded
        if case .rename(let a) = sheet { _name = State(initialValue: a.alias ?? "") }
    }

    private var isAdd: Bool { if case .add = sheet { true } else { false } }

    private var title: String {
        switch sheet {
        case .add: "Add Antigravity Account"
        case .rename(let a): "Rename \(a.displayName)"
        }
    }

    private var blurb: String {
        isAdd
            ? "HaryX creates a separate Antigravity profile, then opens a window where you sign in with Google."
            : "Leave the name empty to remove the alias."
    }

    var body: some View {
        let agy = store.antigravity
        VStack(alignment: .leading, spacing: 14) {
            Text(title).font(.title3.bold())
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Form {
                TextField("Name", text: $name, prompt: Text(isAdd ? "e.g. personal (optional)" : ""))
            }
            .formStyle(.grouped)
            if failed, let error = agy.error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                Button(isAdd ? "Add and Sign In" : "Rename") { Task { await save() } }
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(agy.busy)
            }
        }
        .padding(20)
        .frame(width: 460)
    }

    private func save() async {
        let agy = store.antigravity
        switch sheet {
        case .add:
            guard let account = await agy.add(alias: name) else { failed = true; return }
            dismiss()
            onAdded(account)
        case .rename(let a):
            if await agy.rename(a, to: name) { dismiss() } else { failed = true }
        }
    }
}
