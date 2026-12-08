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

/// "AT LIMIT": a window is used up. In the limit colour, never grey: it is the reason the account
/// does not work right now.
struct AtLimitBadge: View {
    var body: some View {
        PlanBadge(text: "At limit", tint: Brand.limit)
            .help("This window is used up. The account works again after its reset.")
    }
}

extension View {
    /// A card that opens its details: a click anywhere on it, and for VoiceOver and the keyboard one
    /// button-like element (Tab reaches it with keyboard navigation on; Space or Return opens it)
    /// labelled with its reading. Its own buttons stay reachable inside it.
    func opensDetails(_ label: String, action: @escaping () -> Void) -> some View {
        modifier(OpensDetails(label: label, action: action))
    }
}

private struct OpensDetails: ViewModifier {
    let label: String
    let action: () -> Void
    /// The card itself has focus, not one of its buttons: a key press on a focused Switch or "…" can
    /// reach this handler on its way up, and must not open the details instead.
    @FocusState private var focused: Bool

    func body(content: Content) -> some View {
        content
            .onTapGesture(perform: action)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(label)
            .accessibilityAddTraits(.isButton)
            .accessibilityHint("Shows its details")
            .accessibilityAction(.default, action)
            .focusable(interactions: .activate)
            .focused($focused)
            .onKeyPress(keys: [.space, .return]) { _ in
                guard focused else { return .ignored }
                action()
                return .handled
            }
    }
}
