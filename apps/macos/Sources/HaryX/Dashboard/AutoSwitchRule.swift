import HaryXCore
import SwiftUI

// The auto-switch rule (DESIGN.md "Auto-switch rule"): one block every provider uses, in the same
// words and controls. An "Auto-switch" switch, "Switch away at" with a stepper and "%", a Tide Staff
// preview with the line where it switches, and the less-used options behind an "Advanced" disclosure
// that is closed by default and remembered per provider. Wake's weekly cap reuses the row and preview.

/// One provider's rule block, as a Form section.
struct AutoSwitchRule<Status: View, Extra: View, Advanced: View>: View {
    let provider: String
    let isOn: Binding<Bool>
    let caption: String
    /// The threshold and its rule; nil where the provider has none (Antigravity).
    var threshold: Binding<Double>?
    var rule: ThresholdRule = .claude
    var footer: String
    @ViewBuilder var status: Status
    @ViewBuilder var extra: Extra
    @ViewBuilder var advanced: Advanced
    @AppStorage private var showAdvanced: Bool

    init(provider: String, isOn: Binding<Bool>, caption: String, threshold: Binding<Double>? = nil,
         rule: ThresholdRule = .claude, footer: String,
         @ViewBuilder status: () -> Status, @ViewBuilder extra: () -> Extra, @ViewBuilder advanced: () -> Advanced) {
        self.provider = provider
        self.isOn = isOn
        self.caption = caption
        self.threshold = threshold
        self.rule = rule
        self.footer = footer
        self.status = status()
        self.extra = extra()
        self.advanced = advanced()
        _showAdvanced = AppStorage(wrappedValue: false, Prefs.autoAdvancedShown(provider))
    }

    var body: some View {
        Section {
            Toggle(isOn: isOn) {
                Text("Auto-switch")
                Text(caption)
            }
            status
            if let threshold {
                ThresholdRow(title: "Switch away at",
                             caption: "When the account in use reaches this much of its 5-hour or weekly window. \(rule.rangeText).",
                             value: threshold, rule: rule)
                ThresholdPreview(provider: provider, line: threshold.wrappedValue, verb: "switches")
            }
            extra
            if Advanced.self != EmptyView.self {
                Fold("Advanced", isExpanded: $showAdvanced) { advanced }
            }
        } header: {
            ProviderSectionHeader(id: provider)
        } footer: {
            Text(footer)
        }
    }
}

extension AutoSwitchRule where Status == EmptyView, Extra == EmptyView, Advanced == EmptyView {
    init(provider: String, isOn: Binding<Bool>, caption: String, footer: String) {
        self.init(provider: provider, isOn: isOn, caption: caption, footer: footer,
                  status: { EmptyView() }, extra: { EmptyView() }, advanced: { EmptyView() })
    }
}

/// "Switch away at  [− 90% +]": a percent inside the rule's range, set with a stepper.
struct ThresholdRow: View {
    let title: String
    let caption: String
    @Binding var value: Double
    let rule: ThresholdRule

    var body: some View {
        SettingRow(title, caption: caption) {
            Stepper(value: $value, in: rule.range, step: rule.step) {
                Text("\(ThresholdRule.figure(value))%").monospacedDigit().frame(minWidth: 44, alignment: .trailing)
            }
            .accessibilityValue("\(ThresholdRule.figure(value)) percent")
        }
    }
}

/// A Tide Staff from 0 to 100% with the account in use's reading as its fill and a 1 pt line, with
/// "switches here", at the threshold. `window` picks which reading fills it.
struct ThresholdPreview: View {
    @Environment(AppStore.self) private var store
    let provider: String
    let line: Double
    let verb: String
    var window = "fiveHour"

    private var account: Feed.Account? { store.feed.inUse(provider) }
    private var pct: Double? { account?.windows.first { $0.kind == window }?.pct }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ThresholdStaff(pct: pct, line: line, verb: verb)
            Text(ThresholdRule.caption(pct: pct, account: account?.label, line: line, verb: verb))
                .font(.caption).foregroundStyle(.secondary).monospacedDigit()
        }
        .accessibilityElement(children: .combine)
    }
}

/// The staff itself: quaternary track, flat fill coloured by the tier against the line, the line in
/// primary text with its words above it.
struct ThresholdStaff: View {
    let pct: Double?
    let line: Double
    let verb: String

    private var fill: Color {
        guard let pct else { return .clear }
        switch ThresholdRule.tier(pct: pct, line: line) {
        case .onPace: return Brand.cyan
        case .near: return Brand.warnFill
        case .limit: return Brand.limitFill
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            GeometryReader { geo in
                let x = geo.size.width * ThresholdRule.fraction(line)
                Text("\(verb) here")
                    .font(.caption2.weight(.medium))
                    .foregroundStyle(.primary)
                    .fixedSize()
                    .position(x: min(max(x, 32), geo.size.width - 32), y: geo.size.height / 2)
            }
            .frame(height: 12)
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    ZStack(alignment: .leading) {
                        Rectangle().fill(.quaternary)
                        Rectangle().fill(fill).frame(width: geo.size.width * ThresholdRule.fraction(pct ?? 0))
                    }
                    .clipShape(.rect(cornerRadius: 1.5))
                    // The line runs past the staff on both sides, so it reads over any fill.
                    Rectangle().fill(.primary).frame(width: 1, height: geo.size.height + 6)
                        .offset(x: geo.size.width * ThresholdRule.fraction(line) - 0.5)
                }
            }
            .frame(height: 6)
        }
        .accessibilityHidden(true)
    }
}
