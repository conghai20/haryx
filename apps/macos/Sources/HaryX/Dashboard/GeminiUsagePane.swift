import HaryXCore
import SwiftUI

/// The Google tab's API keys and Vertex projects in AI › Usage: `haryx ai --provider gemini usage`,
/// tokens and an estimated cost at Google's API prices, by account, model, project or day. Read from
/// Gemini CLI's session files.
struct GeminiUsageSection: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        @Bindable var gemini = store.gemini
        VStack(alignment: .leading, spacing: 20) {
            GoogleSectionTitle(title: "API keys and Vertex projects",
                               detail: "Tokens and an estimated cost at Google's API prices, from Gemini CLI's sessions.")
            HStack {
                Picker("Group by", selection: $gemini.grouping) {
                    ForEach(GeminiStore.Grouping.allCases) { Text($0.title).tag($0) }
                }
                .fixedSize()
                Picker("Range", selection: $gemini.range) {
                    ForEach(GeminiStore.Range.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented).fixedSize()
                Spacer()
                if gemini.usageLoading { ProgressView().controlSize(.small) }
                Button { Task { await gemini.reloadUsage() } } label: { Image(systemName: "arrow.clockwise") }
                    .help("Read new session lines and refresh")
            }
            if let error = gemini.usageError {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .textSelection(.enabled)
            }
            if let report = gemini.report {
                if report.rows.isEmpty {
                    Text("No API key or Vertex usage in this range.").foregroundStyle(.secondary)
                } else {
                    ProviderUsageContent(report: report, priceNote: "Google's Gemini API prices",
                                         toolName: "Gemini CLI", name: store.gemini.name)
                }
            } else if gemini.usageLoading {
                ProgressView().frame(maxWidth: .infinity).padding(.top, 40)
            }
        }
        // Re-read when either picker changes; the newer load cancels the older one.
        .task(id: "\(gemini.grouping.rawValue)-\(gemini.range.rawValue)") {
            if gemini.accounts == nil { await gemini.reloadList() }
            await gemini.reloadUsage()
        }
    }
}

/// A provider's usage report: totals, then a row per account, model, project or day. Shared by the
/// Gemini and Codex sections; Codex adds its cached-input and reasoning totals.
struct ProviderUsageContent: View {
    let report: UsageHistory.Report
    /// Whose prices the estimate uses: "Google's Gemini API prices".
    let priceNote: String
    /// Whose session files these are: "Gemini CLI".
    let toolName: String
    /// An account number's name, for rows grouped by account.
    let name: (Int) -> String?

    private static func money(_ cost: Double?) -> String { cost.map { String(format: "$%.2f", $0) } ?? "—" }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            HStack(spacing: 28) {
                stat("Tokens", UsageHistory.shortTokens(report.total.tokens))
                stat("Estimated API cost", Self.money(report.total.cost))
                stat("Replies", "\(report.total.replies)")
                stat("Output tokens", UsageHistory.shortTokens(report.total.output))
                if let cached = report.total.cachedInput { stat("Cached input", UsageHistory.shortTokens(cached)) }
                if let reasoning = report.total.reasoning { stat("Reasoning", UsageHistory.shortTokens(reasoning)) }
            }
            GroupBox("By \(report.by)") {
                VStack(spacing: 6) {
                    HStack {
                        Spacer()
                        Text("Tokens").frame(width: 80, alignment: .trailing)
                        Text("Estimated API cost").frame(width: 130, alignment: .trailing)
                        Text("Share").frame(width: 56, alignment: .trailing)
                    }
                    .font(.caption).foregroundStyle(.secondary)
                    ForEach(report.rows) { row in
                        HStack {
                            Text(label(row)).lineLimit(1).truncationMode(report.by == "project" ? .head : .middle)
                                .help(row.key ?? "")
                            Spacer()
                            Text(UsageHistory.shortTokens(row.tokens)).monospacedDigit().frame(width: 80, alignment: .trailing)
                            Text(Self.money(row.cost)).monospacedDigit().frame(width: 130, alignment: .trailing)
                            Text(String(format: "%.1f%%", row.share)).monospacedDigit().foregroundStyle(.secondary)
                                .frame(width: 56, alignment: .trailing)
                        }
                    }
                }
                .padding(4)
            }
            Text("Estimated API cost is what the tokens would cost at \(priceNote) as of \(report.pricesAsOf). Models missing from the price table show —. Read from \(toolName)'s session files on this Mac each time; HaryX keeps no copy.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func stat(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(value).font(.title2.weight(.semibold)).monospacedDigit()
            Text(title).font(.caption).foregroundStyle(.secondary)
        }
    }

    private func label(_ row: UsageHistory.Row) -> String {
        guard let key = row.key, !key.isEmpty, key != "unknown" else { return "Unknown" }
        switch report.by {
        case "account": return Int(key).flatMap(name) ?? "Account \(key)"
        case "project": return (key as NSString).abbreviatingWithTildeInPath
        default: return key
        }
    }
}
