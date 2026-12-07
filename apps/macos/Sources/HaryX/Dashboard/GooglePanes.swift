import HaryXCore
import SwiftUI

/// AI › Accounts with Google picked: the two kinds of Google account in one scroll. Google sign-ins
/// run in Antigravity CLI; API keys and Vertex AI projects run in Gemini CLI, because Antigravity CLI
/// signs in with Google only and has no way to use a key.
struct GoogleAccountsPane: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let busy = store.antigravity.busy || store.antigravity.usageLoading || store.gemini.busy
        ScrollView {
            VStack(alignment: .leading, spacing: 36) {
                AntigravityAccountsSection()
                GeminiAccountsSection()
            }
            .padding(20)
        }
        .toolbar {
            ToolbarItem {
                Button { Task { await load() } } label: {
                    Label("Refresh", systemImage: "arrow.clockwise").spinning(busy)
                }
                .help("Refresh")
                .disabled(busy)
            }
        }
        .task { await load() }
    }

    private func load() async {
        async let agy: Void = store.antigravity.load()
        async let gemini: Void = store.gemini.load()
        _ = await (agy, gemini)
    }
}

/// AI › Usage with Google picked: the sign-ins' quota left, then the keys' tokens and cost.
struct GoogleUsagePane: View {
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 36) {
                AntigravityUsageSection()
                GeminiUsageSection()
            }
            .padding(20)
        }
    }
}

/// A Google or Codex pane section's heading: what the accounts are, and which CLI runs them.
struct GoogleSectionTitle: View {
    let title: String
    let detail: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.title3.bold())
            Text(detail).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}
