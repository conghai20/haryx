import HaryXCore
import SwiftUI

/// AI › Usage with Codex picked: `haryx ai --provider codex usage`, tokens and an estimated cost at
/// OpenAI's API prices by account, model, project or day, read from Codex's session logs. Plans
/// aren't billed per token, so the cost is labelled an estimate.
struct CodexUsagePane: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        @Bindable var codex = store.codex
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                GoogleSectionTitle(title: "Codex",
                                   detail: "Tokens and an estimated cost at OpenAI's API prices, from Codex's session logs. Sessions from before HaryX knew an account show as Unknown.")
                HStack {
                    Picker("Group by", selection: $codex.grouping) {
                        ForEach(CodexStore.Grouping.allCases) { Text($0.title).tag($0) }
                    }
                    .fixedSize()
                    Picker("Range", selection: $codex.range) {
                        ForEach(CodexStore.Range.allCases) { Text($0.title).tag($0) }
                    }
                    .pickerStyle(.segmented).fixedSize()
                    Spacer()
                    if codex.usageLoading { ProgressView().controlSize(.small) }
                    Button { Task { await codex.reloadUsage() } } label: { Image(systemName: "arrow.clockwise") }
                        .help("Read new session lines and refresh")
                }
                if let error = codex.usageError {
                    Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                        .textSelection(.enabled)
                }
                if let report = codex.report {
                    if report.rows.isEmpty {
                        Text("No Codex sessions in this range.").foregroundStyle(.secondary)
                    } else {
                        ProviderUsageContent(report: report, priceNote: "OpenAI's API prices", toolName: "Codex",
                                             name: codex.name)
                    }
                } else if codex.usageLoading {
                    ProgressView().frame(maxWidth: .infinity).padding(.top, 40)
                }
            }
            .padding(20)
        }
        // Re-read when either picker changes; the newer load cancels the older one.
        .task(id: "\(codex.grouping.rawValue)-\(codex.range.rawValue)") {
            if codex.accounts == nil { await codex.reloadList() }
            await codex.reloadUsage()
        }
    }
}
