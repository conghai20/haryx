import HaryXCore
import SwiftUI

/// The menu bar panel's Second brain row, only once this Mac has a vault: the state in words,
/// Open in Obsidian, and Sync now. The label opens the dashboard on the page.
struct SecondBrainLine: View {
    let brain: BrainModel

    var body: some View {
        if let s = brain.status, s.configured {
            HStack(spacing: 8) {
                Button { DashboardRouter.shared.open(.secondBrain) } label: {
                    Label(Brain.panelLine(s), systemImage: s.state == "conflict" ? "exclamationmark.triangle.fill" : "brain")
                        .font(.caption.weight(.medium)).foregroundStyle(tint(s.state))
                        .lineLimit(1)
                }
                .buttonStyle(.plain)
                .help("Open Second brain in the dashboard")
                Spacer(minLength: 4)
                Button(s.obsidian == "not-installed" ? "Get Obsidian" : "Open in Obsidian") { Task { await brain.open() } }
                    .buttonStyle(.glass).controlSize(.mini)
                    .disabled(brain.running != nil)
                Button { Task { await brain.syncNow() } } label: {
                    Image(systemName: "arrow.triangle.2.circlepath").spinning(brain.running == .sync || s.isSyncing)
                }
                .buttonStyle(.borderless)
                .foregroundStyle(.secondary)
                .disabled(brain.running != nil || s.isSyncing)
                .help("Sync now")
                .accessibilityLabel("Sync now")
            }
        }
    }

    private func tint(_ state: String) -> Color {
        switch state {
        case "conflict": Brand.warn
        case "error": Brand.limit
        default: .secondary
        }
    }
}
