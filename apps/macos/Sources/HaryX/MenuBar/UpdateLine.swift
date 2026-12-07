import HaryXCore
import SwiftUI

/// The menu bar panel's "Update to vX" row: shown while a release is available (and not skipped)
/// or downloaded and waiting. Installs it in place (Details opens HaryX › About & Updates), or
/// restarts into a ready update.
struct UpdateLine: View {
    let updates: UpdateController

    var body: some View {
        switch updates.phase {
        case .ready(let version):
            row("HaryX \(version) is ready", systemImage: "checkmark.circle.fill", action: "Restart") {
                updates.restartNow()
            }
        case .downloading:
            Label("Downloading the HaryX update…", systemImage: "arrow.down.circle")
                .font(.caption).foregroundStyle(.secondary).padding(.top, 8)
        default:
            if let release = updates.available, let version = release.latest {
                HStack {
                    Label("HaryX \(version) is available", systemImage: "arrow.down.circle.fill")
                        .font(.caption.weight(.medium)).foregroundStyle(.tint)
                    Spacer()
                    Button("Details") { DashboardRouter.shared.open(.about) }
                        .buttonStyle(.glass).controlSize(.mini)
                    // Only HaryX.app can replace itself; a `swift run` build keeps Details alone.
                    if updates.isAppBundle {
                        Button("Install") { Task { await updates.download() } }
                            .buttonStyle(.glassProminent).controlSize(.mini)
                    }
                }
                .padding(.top, 8)
            }
        }
    }

    private func row(_ title: String, systemImage: String, action: String,
                     perform: @escaping () -> Void) -> some View {
        HStack {
            Label(title, systemImage: systemImage).font(.caption.weight(.medium)).foregroundStyle(.tint)
            Spacer()
            // The panel's one inline-action style, as on the Desktop line.
            Button(action, action: perform).buttonStyle(.glass).controlSize(.mini)
        }
        .padding(.top, 8)
    }
}
