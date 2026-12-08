import HaryXCore
import SwiftUI

/// Another provider's account's mascot: the species Claude's default would give the same key, with
/// its provider's badge.
struct ProviderMascot: View {
    @Environment(AppStore.self) private var store
    let provider: String
    let key: String
    var mood: Mood = .idle
    var size: CGFloat = 36

    var body: some View {
        MascotView(style: store.styles.style(for: key), mood: mood, size: size,
                   phase: Int(stableHash(key) % 13), badge: provider)
    }
}

/// "⋯" with an account's actions, as on Claude's cards.
struct CardMenu<Items: View>: View {
    let name: String
    @ViewBuilder let items: () -> Items

    var body: some View {
        Menu { items() } label: { Image(systemName: "ellipsis") }
            .menuStyle(.button).buttonStyle(.glass).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel("\(name) actions")
    }
}
