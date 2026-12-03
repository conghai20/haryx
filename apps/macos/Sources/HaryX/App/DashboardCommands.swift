import SwiftUI

/// The dashboard's keyboard model, shared with the Windows app: ⌘1–⌘9 open the first nine sidebar
/// sections (Accounts to Backup), ⌘] switches to the next account, ⇧⌘] to the one with the most
/// headroom, ⌘R refreshes. The menus show while the dashboard is open (the app is then a regular app).
struct DashboardCommands: Commands {
    let store: AppStore

    /// The sections ⌘1–⌘9 open, in sidebar order.
    static var numbered: [DashboardSection] {
        Array(DashboardHeading.allCases.flatMap(\.sections).prefix(9))
    }

    var body: some Commands {
        CommandMenu("Go") {
            ForEach(Array(Self.numbered.enumerated()), id: \.element) { index, section in
                Button(section.title) { DashboardRouter.shared.open(section) }
                    .keyboardShortcut(KeyEquivalent(Character(String(index + 1))), modifiers: .command)
            }
            Divider()
            Button(DashboardSection.haryxAccount.title) { DashboardRouter.shared.open(.haryxAccount) }
            Button(DashboardSection.team.title) { DashboardRouter.shared.open(.team) }
            Button(DashboardSection.about.title) { DashboardRouter.shared.open(.about) }
        }
        CommandMenu("Account") {
            Button("Switch to Next Account") { Task { await store.switchNext(.next) } }
                .keyboardShortcut("]", modifiers: .command)
            Button("Switch to Most Headroom") { Task { await store.switchNext(.best) } }
                .keyboardShortcut("]", modifiers: [.command, .shift])
            Button("Switch to Next Available") { Task { await store.switchNext(.nextAvailable) } }
            Divider()
            Button("Refresh") { Task { await store.refresh(); await store.loadExtras() } }
                .keyboardShortcut("r", modifiers: .command)
        }
    }
}
