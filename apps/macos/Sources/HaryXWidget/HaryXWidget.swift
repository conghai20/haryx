import HaryXCore
import SwiftUI
import WidgetKit

// The HaryX desktop / Notification Center widget: each account's 5-hour and weekly usage, read from
// the snapshot the app writes (`WidgetSnapshot`). The app reloads the timelines after each write.

struct UsageEntry: TimelineEntry {
    let date: Date
    let snapshot: WidgetSnapshot?
}

struct UsageProvider: TimelineProvider {
    /// The real home: inside the sandbox `NSHomeDirectory()` is the extension's container.
    private static var home: String {
        guard let pw = getpwuid(getuid()), let dir = pw.pointee.pw_dir else { return NSHomeDirectory() }
        return String(cString: dir)
    }

    private func read() -> WidgetSnapshot? {
        FileManager.default.contents(atPath: WidgetSnapshot.path(home: Self.home)).flatMap(WidgetSnapshot.decode)
    }

    func placeholder(in context: Context) -> UsageEntry {
        UsageEntry(date: .now, snapshot: WidgetSnapshot(rows: [
            .init(number: 1, name: "Account", isActive: true, fivePct: 35, fiveResetsAt: nil, weekPct: 60, weekResetsAt: nil),
        ]))
    }

    func getSnapshot(in context: Context, completion: @escaping (UsageEntry) -> Void) {
        completion(UsageEntry(date: .now, snapshot: read() ?? placeholder(in: context).snapshot))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<UsageEntry>) -> Void) {
        // The app reloads on every new reading; this only keeps reset countdowns from going stale.
        let entry = UsageEntry(date: .now, snapshot: read())
        completion(Timeline(entries: [entry], policy: .after(.now.addingTimeInterval(15 * 60))))
    }
}

struct UsageBar: View {
    let label: String
    let pct: Double?
    let resetsAt: Date?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 4) {
                Text(label).foregroundStyle(.secondary)
                Spacer(minLength: 0)
                Text(pct.map { "\(Int($0.rounded()))%" } ?? "—").monospacedDigit()
            }
            .font(.caption)
            ProgressView(value: min(max((pct ?? 0) / 100, 0), 1))
                .tint((pct ?? 0) >= 95 ? .red : (pct ?? 0) >= 80 ? .orange : .accentColor)
            if let resetsAt, resetsAt > .now {
                Text("resets \(resetsAt, style: .relative)").font(.caption2).foregroundStyle(.tertiary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

struct AccountUsage: View {
    let row: WidgetSnapshot.Row
    var compact = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 4) {
                if row.isActive { Image(systemName: "circle.fill").font(.system(size: 6)).foregroundStyle(.green) }
                Text(row.name).font(.caption.weight(.semibold)).lineLimit(1).truncationMode(.middle)
            }
            if row.isMonthly {
                UsageBar(label: "Month", pct: row.monthPct, resetsAt: compact ? nil : row.monthResetsAt)
            } else {
                UsageBar(label: "5-hour", pct: row.fivePct, resetsAt: compact ? nil : row.fiveResetsAt)
                UsageBar(label: "Week", pct: row.weekPct, resetsAt: compact ? nil : row.weekResetsAt)
            }
        }
    }
}

struct HaryXWidgetView: View {
    @Environment(\.widgetFamily) private var family
    let entry: UsageEntry
    static let largeRows = 6

    var body: some View {
        Group {
            if let rows = entry.snapshot?.rows, !rows.isEmpty {
                switch family {
                case .systemSmall:
                    AccountUsage(row: rows[0])
                case .systemLarge:
                    // Room for Grok's and Copilot's rows after the Claude ones.
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 12), GridItem(.flexible())], alignment: .leading, spacing: 12) {
                        ForEach(rows.prefix(Self.largeRows)) { AccountUsage(row: $0, compact: true) }
                    }
                default:
                    HStack(alignment: .top, spacing: 12) {
                        ForEach(rows.prefix(2)) { AccountUsage(row: $0, compact: true) }
                    }
                }
            } else {
                Text("Open HaryX to show your accounts' usage here.")
                    .font(.caption).foregroundStyle(.secondary).multilineTextAlignment(.center)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .containerBackground(.fill.tertiary, for: .widget)
    }
}

struct HaryXUsageWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "dev.haryx.usage", provider: UsageProvider()) { HaryXWidgetView(entry: $0) }
            .configurationDisplayName("Claude usage")
            .description("5-hour and weekly usage of your Claude accounts, then Grok's and GitHub Copilot's monthly usage.")
            .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
    }
}

@main
struct HaryXWidgets: WidgetBundle {
    var body: some Widget { HaryXUsageWidget() }
}
