import HaryXCore
import SwiftUI

// AI › Usage for every provider but Claude: Gemini's and Codex's tokens and estimated cost, and
// Antigravity's quota left.

enum UsageGrouping: String, CaseIterable, Identifiable {
    case account, model, project, session, day
    var id: String { rawValue }
    /// Gemini's report has no sessions; Codex's has every grouping.
    static let gemini: [UsageGrouping] = [.account, .model, .project, .day]
    var title: String { rawValue.capitalized }
}

enum UsageRange: String, CaseIterable, Identifiable {
    case week = "7d", month = "30d", all = "all"
    var id: String { rawValue }
    var title: String {
        switch self {
        case .week: "7 days"
        case .month: "30 days"
        case .all: "All"
        }
    }
}

/// A store that reads `haryx ai --provider X usage --by … --since …` (Gemini's and Codex's).
@MainActor protocol TokenUsageSource: AnyObject, Observable {
    var grouping: UsageGrouping { get set }
    var range: UsageRange { get set }
    var report: UsageHistory.Report? { get }
    var usageError: String? { get }
    var usageLoading: Bool { get }
    func reloadUsage() async
    /// "1. work" for an account number; nil when the account is gone.
    func name(_ num: Int) -> String?
}

/// Tokens and an estimated cost at the provider's API prices, by account, model, project or day, read
/// from its CLI's session files.
struct TokenUsageSection<Source: TokenUsageSource>: View {
    @Bindable var source: Source
    /// What the numbers are: "Tokens and an estimated cost at OpenAI's API prices, …".
    let detail: String
    let empty: String
    let priceNote: String
    let toolName: String
    var groupings = UsageGrouping.allCases

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text(detail).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack {
                Picker("Group by", selection: $source.grouping) {
                    ForEach(groupings) { Text($0.title).tag($0) }
                }
                .fixedSize()
                Picker("Range", selection: $source.range) {
                    ForEach(UsageRange.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented).fixedSize()
                Spacer()
                if source.usageLoading { ProgressView().controlSize(.small) }
                Button { Task { await source.reloadUsage() } } label: { Image(systemName: "arrow.clockwise") }
                    .help("Read new session lines and refresh")
            }
            if let error = source.usageError {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    .textSelection(.enabled)
            }
            if let report = source.report {
                if report.rows.isEmpty {
                    Text(empty).foregroundStyle(.secondary)
                } else {
                    ProviderUsageContent(report: report, priceNote: priceNote, toolName: toolName, name: source.name)
                }
            } else if source.usageLoading {
                ProgressView().frame(maxWidth: .infinity).padding(.top, 20)
            }
        }
        // Re-read when either picker changes; the newer load cancels the older one.
        .task(id: "\(source.grouping.rawValue)-\(source.range.rawValue)") { await source.reloadUsage() }
    }
}

/// Quota left per account, from the feed's windows (Antigravity's, read from Google; a provider the
/// app does not know). Each account's windows by model group, as Usage Bars.
struct QuotaSection: View {
    @Environment(AppStore.self) private var store
    let id: String

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if id == "antigravity" {
                Text("Antigravity is billed by plan; it reports quota used per model group, read from Google when this page opens.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            ForEach(store.feed.list(id)) { account in
                GroupBox {
                    VStack(alignment: .leading, spacing: 8) {
                        if account.windows.isEmpty, SwapProviders.readsUsage(account.provider) || !account.signedIn {
                            Text(FeedStatusLine.status(account).0 ?? "No reading yet").font(.callout).foregroundStyle(.secondary)
                        }
                        ForEach(Dictionary(grouping: account.windows, by: { $0.group ?? "" }).sorted { $0.key < $1.key }, id: \.key) { group, windows in
                            if !group.isEmpty { Text(group).font(.caption.weight(.medium)).foregroundStyle(.secondary) }
                            ForEach(windows, id: \.label) { UsageBar(label: $0.shortLabel, window: $0.usage()) }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(4)
                } label: {
                    HStack(spacing: 8) {
                        ProviderMascot(provider: id, key: account.mascotKey, mood: account.mood, size: 18)
                        Text(account.label)
                        if let email = account.email, email != account.label { Text(email).foregroundStyle(.secondary) }
                    }
                }
            }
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

    private static func money(_ cost: Double?) -> String { cost.map { String(format: "$%.2f", $0) } ?? "Unknown price" }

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
            Text("Estimated API cost is what the tokens would cost at \(priceNote) as of \(report.pricesAsOf). Models missing from the price table show Unknown price. Read from \(toolName)'s session files on this Mac each time; HaryX keeps no copy.")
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
