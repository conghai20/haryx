import HaryXCore
import SwiftUI

/// What a provider has to say above its accounts: its CLI missing or too old (with the install),
/// Codex's running-session warning and a sign-in HaryX doesn't know, Gemini's switch warnings, and the
/// last failed action. `compact` is the menu bar panel's: caption lines with their one button (Check
/// Again, Save as New Account), no banners.
struct ProviderNotices: View {
    @Environment(AppStore.self) private var store
    let id: String
    var compact = false

    var body: some View {
        VStack(alignment: .leading, spacing: compact ? 6 : 10) {
            if let problem {
                if compact {
                    HStack(spacing: 8) {
                        line(problem, "exclamationmark.triangle.fill")
                        Button("Check Again") { Task { await recheck() } }
                            .buttonStyle(.glass).controlSize(.mini)
                    }
                } else {
                    InstallBanner(problem: problem, command: command, tool: tool) { await recheck() }
                }
            }
            switch id {
            case "codex": codex
            case "gemini":
                ForEach(store.gemini.warnings, id: \.self) { line($0, "exclamationmark.circle") }
            case let id where SwapProviders.contains(id):
                ForEach(store.swapWarnings(id), id: \.self) { line($0, "exclamationmark.circle") }
            default: EmptyView()
            }
            if let error { line(error, "exclamationmark.circle") }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private var codex: some View {
        let codex = store.codex
        if let warning = codex.warning {
            HStack(spacing: 8) {
                line(warning, "terminal")
                if !compact { Button("OK") { codex.dismissWarning() }.controlSize(.small) }
            }
        }
        if let unknown = codex.unknownSignIn {
            HStack(spacing: 8) {
                line(unknown, "person.crop.circle.badge.questionmark")
                Button("Save as New Account") { Task { _ = await codex.importCurrent() } }
                    .buttonStyle(.glassProminent).controlSize(compact ? .mini : .small)
            }
        }
    }

    private func line(_ text: String, _ symbol: String) -> some View {
        Label(text, systemImage: symbol)
            .font(compact ? .caption : .callout).foregroundStyle(Brand.warn)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
    }

    private var problem: String? {
        switch id {
        case "codex": store.codex.doctor?.problem
        case "gemini": store.gemini.doctor?.problem
        case "antigravity": store.antigravity.doctor?.problem
        default: nil
        }
    }

    private var command: String {
        switch id {
        case "codex": Codex.installCommand
        case "gemini": store.gemini.doctor?.install ?? ""
        default: store.antigravity.doctor?.install ?? ""
        }
    }

    /// The install window HaryX runs; Codex is installed by hand.
    private var tool: ToolInstall? {
        switch id {
        case "gemini": .gemini
        case "antigravity": .antigravity
        default: nil
        }
    }

    private func recheck() async {
        switch id {
        case "codex": await store.codex.checkInstall()
        case "gemini": await store.gemini.checkInstall()
        default: await store.antigravity.checkInstall()
        }
    }

    /// The last failed action; a failed read is the section header's caption instead.
    private var error: String? {
        let error = switch id {
        case "codex": store.codex.error
        case "gemini": store.gemini.error
        case "antigravity": store.antigravity.error
        default: String?.none
        }
        return error == store.feed.providers[id]?.error ? nil : error
    }
}

/// A CLI is missing or too old: say so, and install or update it in the install window.
private struct InstallBanner: View {
    @Environment(AppStore.self) private var store
    let problem: String
    let command: String
    let tool: ToolInstall?
    let recheck: () async -> Void
    @State private var checking = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(problem, systemImage: "exclamationmark.triangle.fill")
                .font(.headline).foregroundStyle(Brand.warn)
            if !command.isEmpty { Text(command).font(.callout.monospaced()).textSelection(.enabled) }
            HStack {
                if let tool {
                    Button(tool.title) { store.install(tool) }
                        .buttonStyle(.glassProminent)
                        .disabled(store.cli == nil)
                }
                Button("Check Again") {
                    checking = true
                    Task { await recheck(); checking = false }
                }
                .buttonStyle(.glass)
                .disabled(checking)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular.tint(Brand.warn.opacity(0.1)), in: .rect(cornerRadius: 16))
    }
}
