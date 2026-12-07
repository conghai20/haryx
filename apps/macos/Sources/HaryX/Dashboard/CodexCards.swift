import HaryXCore
import SwiftUI

// A Codex account's pieces, shared by the dashboard's cards and the menu bar panel: its mascot and
// mood, and its 5-hour and weekly limits as bars with their reset and forecast.

extension Codex.Account {
    var mascotKey: String { "codex|\(identity)" }

    /// Signed out → error; then by the tightest window's % left, as Antigravity's.
    var mood: Mood {
        guard signedIn else { return .error }
        guard let left = tightest?.window.percentLeft else { return .idle }
        if left == 0 { return .sleeping }
        if left <= 10 { return .tired }
        return left <= 25 ? .angry : .idle
    }
}

extension Codex.Window {
    /// "18:10" today, else "Mon 18:10".
    var resetClock: String? {
        guard let resetsAt else { return nil }
        return Calendar.current.isDateInToday(resetsAt)
            ? resetsAt.formatted(date: .omitted, time: .shortened)
            : resetsAt.formatted(.dateTime.weekday(.abbreviated).hour().minute())
    }

    /// The forecast in words: when it runs out at this pace, or nil when it lasts to the reset.
    var forecastLine: String? {
        guard runsOutEarly, let runOut = projectedExhaustionAt else { return nil }
        let when = Calendar.current.isDateInToday(runOut)
            ? runOut.formatted(date: .omitted, time: .shortened)
            : runOut.formatted(.dateTime.weekday(.abbreviated).hour().minute())
        return "Runs out about \(when) at this pace"
    }
}

/// The 5-hour and weekly windows, each: name, % left, reset, then the bar and the forecast. Nothing
/// for an API key (no plan limits), "Signed out" for a revoked sign-in, "No reading yet" otherwise.
struct CodexLimitsView: View {
    let account: Codex.Account
    var compact = false

    var body: some View {
        if account.isAPIKey {
            Text("API key: billed per token, no plan limits.")
                .font(compact ? .caption : .callout).foregroundStyle(.secondary)
        } else if !account.signedIn {
            Text("Signed out. Sign in again to read its limits.")
                .font(compact ? .caption : .callout).foregroundStyle(Brand.warn)
        } else if account.usage?.fiveHour == nil, account.usage?.sevenDay == nil {
            Text("No reading yet. Codex reports its limits after a session, or HaryX reads them at the next refresh.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        } else {
            VStack(alignment: .leading, spacing: compact ? 8 : 12) {
                if let w = account.usage?.fiveHour { row("5-hour", w) }
                if let w = account.usage?.sevenDay { row("Weekly", w) }
            }
        }
    }

    private func row(_ title: String, _ w: Codex.Window) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(title).font(.caption.weight(.medium)).foregroundStyle(.secondary)
                Spacer(minLength: 4)
                Text("\(w.percentLeft)% left").font(.callout.monospacedDigit().weight(.medium))
                    .foregroundStyle(w.percentLeft <= 15 ? Color.usage(Double(100 - w.percentLeft)) : .primary)
                if let clock = w.resetClock {
                    Text("resets \(clock)").font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                }
            }
            LeftBar(left: w.percentLeft, height: compact ? 5 : 6)
            if let forecast = w.forecastLine {
                Label(forecast, systemImage: "chart.line.uptrend.xyaxis")
                    .font(.caption).foregroundStyle(Brand.warn)
            }
        }
        .accessibilityElement(children: .combine)
        .help(w.source == "log" ? "Read from Codex's own session log" : "Read from OpenAI's usage service")
    }
}
