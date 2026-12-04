import HaryXCore
import SwiftUI

/// `haryx ai doctor` in Maintenance, as on Windows: what HaryX found (Claude Code, the sign-in, the
/// config it read) and each problem with its fix, whether or not anything is wrong. The banner on the
/// dashboard shows only while something is.
struct DoctorSection: View {
    @Environment(AppStore.self) private var store
    @State private var checking = false

    var body: some View {
        Section {
            if let setup = store.claudeSetup {
                LabeledContent("Claude Code") { pathText(setup.claude, missing: "Not found") }
                LabeledContent("Signed in", value: setup.email ?? "No")
                if let config = setup.configPath {
                    LabeledContent("Config") { pathText(config, missing: "") }
                }
                if let download = setup.desktopDownload {
                    LabeledContent("Claude Desktop") {
                        if let desktop = setup.desktop {
                            pathText(desktop, missing: "")
                        } else {
                            HStack {
                                Text("Not found").foregroundStyle(.secondary)
                                Link("Download from Anthropic", destination: URL(string: download) ?? ClaudeDesktop.downloadURL)
                            }
                        }
                    }
                }
                if setup.ready {
                    Label("Ready", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
                }
                ForEach(setup.problems, id: \.code) { problem in
                    VStack(alignment: .leading, spacing: 4) {
                        Label(problem.message, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Brand.warn)
                        // The fix carries commands in backticks: render them as code.
                        Text(LocalizedStringKey(problem.fix)).font(.callout).textSelection(.enabled)
                    }
                }
            } else {
                Text(store.cli?.flavor == .haryx ? "Not checked yet" : "Needs the haryx command")
                    .foregroundStyle(.secondary)
            }
            Button("Run Doctor Again") {
                checking = true
                Task { await store.checkClaudeSetup(); checking = false }
            }
            .disabled(checking || store.cli?.flavor != .haryx)
        } header: { Text("Doctor") } footer: {
            Text("`haryx ai doctor`: whether Claude Code is installed and signed in, and how to fix it. Claude Desktop is optional; Claude Desktop per account needs it.")
        }
    }

    private func pathText(_ path: String?, missing: String) -> some View {
        Text(path.map { ($0 as NSString).abbreviatingWithTildeInPath } ?? missing)
            .lineLimit(1).truncationMode(.head).textSelection(.enabled).help(path ?? "")
    }
}
