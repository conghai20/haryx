import HaryXCore
import SwiftUI

/// The account in use, above the grid: wider, a larger mascot and figure, and the IN USE pill next to
/// its name, as every other card has (cyan is the live colour). The grid below holds only accounts you can switch to.
struct ActiveAccountCard: View {
    @Environment(AppStore.self) private var store
    let account: Account
    let selected: Bool

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .top, spacing: 24) {
                identity.frame(minWidth: 260, maxWidth: 420, alignment: .leading)
                reading.frame(minWidth: 280, maxWidth: .infinity)
            }
            VStack(alignment: .leading, spacing: 14) {
                identity
                reading
            }
        }
        .padding(18)
        .background(selected ? AnyShapeStyle(Color.accentColor.opacity(0.18)) : AnyShapeStyle(.fill.quaternary),
                    in: .rect(cornerRadius: 16))
        .badgeRing(selected ? AnyShapeStyle(Color.accentColor.opacity(0.18)) : AnyShapeStyle(.fill.quaternary))
        .contentShape(.rect(cornerRadius: 16))
        .contextMenu { AccountContextMenu(account: account) }
    }

    private var identity: some View {
        HStack(alignment: .top, spacing: 14) {
            MascotView(style: store.style(for: account), mood: store.mood(for: account), size: 96, phase: store.phase(for: account), badge: "claude")
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .center, spacing: 8) {
                    Text(account.displayName).font(.title3.weight(.semibold)).lineLimit(1).truncationMode(.middle)
                    PlanBadge(text: "In use", tint: Brand.cyanText)
                }
                CardMeta(account: account)
                AccountBadges(account: account)
                GroupChips(account: account)
                Spacer(minLength: 10)
                HStack(spacing: 8) {
                    if account.offersSignIn { SignInAgainButton(account: account) }
                    if account.needsRelogin { SetupTokenButton(account: account) }
                    DesktopButton(account: account, showsTitle: true)
                    ShareButton(account: account, showsTitle: true)
                    TerminalButton(account: account)
                }
                .controlSize(.small)
            }
        }
    }

    private var reading: some View {
        VStack(alignment: .leading, spacing: 6) {
            CardTide(account: account, figureSize: 44)
            CardNote(account: account)
        }
    }
}

/// The in-use account's groups, or "Ungrouped": the grid's sections say which group a card is in,
/// but the In use card sits above them. Hidden while no account has a group.
private struct GroupChips: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        if AccountGroups.inUse(store.accounts) {
            HStack(spacing: 4) {
                ForEach(account.groupNames.isEmpty ? ["Ungrouped"] : account.groupNames, id: \.self) { name in
                    Label(name, systemImage: "folder")
                        .font(.caption2.weight(.semibold)).lineLimit(1)
                        .padding(.horizontal, 6).padding(.vertical, 2)
                        .background(.fill.tertiary, in: Capsule())
                        .foregroundStyle(.secondary)
                }
            }
            .help("Group: \(account.groupLabel). Automatic switching picks from this group first")
            .accessibilityElement(children: .combine)
            .accessibilityLabel("Group: \(account.groupLabel)")
        }
    }
}

/// An account you can switch to. An Off account (out of rotation) steps back: a lighter fill,
/// a pause mark before its name, a dimmed mascot and Turn On in place of Switch. Its usage is still
/// tracked, so it keeps the full tide reading; "Off: out of rotation" takes the note line.
struct AccountCard: View {
    @Environment(AppStore.self) private var store
    let account: Account
    let selected: Bool

    private var isOff: Bool { account.isDisabled }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 12) {
                MascotView(style: store.style(for: account), mood: store.mood(for: account), size: 72, phase: store.phase(for: account), badge: "claude")
                    .opacity(account.isResting ? 0.55 : 1)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 5) {
                        if isOff {
                            Image(systemName: "pause.circle.fill").foregroundStyle(.secondary)
                                .accessibilityLabel("Off")
                        }
                        Text(account.displayName).font(.headline).lineLimit(1).truncationMode(.middle)
                            .foregroundStyle(isOff ? .secondary : .primary)
                    }
                    CardMeta(account: account)
                    AccountBadges(account: account)
                }
                Spacer(minLength: 0)
            }
            CardTide(account: account)
            CardNote(account: account)
            HStack {
                if account.offersSignIn {
                    SignInAgainButton(account: account)
                    // Icon only: a 264 pt card has no room for a second titled button.
                    if account.needsRelogin { SetupTokenButton(account: account, showsTitle: false) }
                } else if isOff {
                    Button("Turn On") { Task { await store.setDisabled(account, false) } }
                        .buttonStyle(.glass)
                        .help("Put this account back in rotation")
                } else if account.isExhausted {
                    // Still switchable, but the card says why it would not help.
                    Button("Switch") { Task { await store.switchTo(account) } }
                        .buttonStyle(.borderless).foregroundStyle(.secondary)
                        .help("\(LimitCopy.atLimitUntil(account.limitResetsAt)): switching to it gives no headroom")
                } else {
                    Button("Switch") { Task { await store.switchTo(account) } }.buttonStyle(.glass)
                }
                Spacer()
                ShareButton(account: account, showsTitle: false)
                DesktopButton(account: account, showsTitle: false)
                TerminalButton(account: account)
            }
            .controlSize(.small)
        }
        .padding(14)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(background, in: .rect(cornerRadius: 16))
        .badgeRing(background)
        // The whole rounded card is clickable, padding and empty space included (not only its views).
        .contentShape(.rect(cornerRadius: 16))
        .contextMenu { AccountContextMenu(account: account) }
    }

    private var background: AnyShapeStyle {
        if selected { return AnyShapeStyle(Color.accentColor.opacity(0.18)) }
        return isOff ? AnyShapeStyle(.fill.quinary) : AnyShapeStyle(.fill.quaternary)
    }
}

/// Email (when an alias is shown), slot and organization.
private struct CardMeta: View {
    let account: Account

    var body: some View {
        Text(([account.alias != nil ? account.email : nil, "Slot \(account.number)", account.organizationName]
            .compactMap { $0 }).joined(separator: " · "))
            .font(.caption).foregroundStyle(.secondary).lineLimit(1)
    }
}

/// The status note, else "Off" for an account out of rotation, else the wake summary. A reserved
/// line either way, so cards in a row stay level.
private struct CardNote: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        let fallback = account.isDisabled
            ? "Off: out of rotation"
            : account.isExhausted ? LimitCopy.atLimitUntil(account.limitResetsAt)
            : store.wake?.account(account.number)?.summary()
        Text(account.statusNote ?? fallback ?? " ")
            .font(.caption).foregroundStyle(account.statusNote != nil ? Brand.warn : .secondary)
            .lineLimit(1).truncationMode(.tail)
            .help(account.statusNote ?? "")
    }
}

/// Claude Desktop for this account. On grid cards an icon (the title is in its tooltip and the
/// right-click menu); on the In use card, with its title.
private struct DesktopButton: View {
    @Environment(AppStore.self) private var store
    let account: Account
    let showsTitle: Bool

    var body: some View {
        if let desktop = store.desktopAction(for: account) {
            Button { Task { await store.openDesktop(as: account) } } label: {
                if showsTitle { Label(desktop.title, systemImage: "macwindow") } else { Image(systemName: "macwindow") }
            }
            .buttonStyle(.glass)
            .disabled(store.busy != nil)
            .accessibilityLabel(desktop.title)
            .help(desktop == .setUp
                ? "Set up Claude Desktop: opens it on \(account.email)'s own folder, to sign in once"
                : "Open Claude Desktop as \(account.email)")
        }
    }
}

private struct TerminalButton: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        Menu {
            TerminalMenuItems { store.runClaude(as: account, app: $0) }
        } label: { Image(systemName: "terminal") } primaryAction: {
            store.runClaude(as: account)
        }
        .menuStyle(.button).buttonStyle(.glass).fixedSize()
        .accessibilityLabel("Run Claude as this account")
        .help("Run Claude as this account in a new terminal")
    }
}

/// The card's tide reading: the tightest window's % large (the 5-hour, or the week once it has used
/// more), its reset and staff, then the other window under it; the weekly pace line either way.
struct CardTide: View {
    @Environment(AppStore.self) private var store
    let account: Account
    var figureSize: CGFloat = 28

    var body: some View {
        let five = account.usage?.fiveHour?.withPace(windowSeconds: UsageWindow.fiveHourSeconds)
        let week = account.usage?.sevenDay
        if account.usage?.weekLeads == true {
            CardReading(lead: week?.withPace(windowSeconds: UsageWindow.sevenDaySeconds), leadLabel: "Week",
                        other: five, otherTitle: "5-hour", otherSeconds: UsageWindow.fiveHourSeconds,
                        readings: nil, weekPace: week, off: account.isDisabled, figureSize: figureSize)
        } else {
            CardReading(lead: five, leadLabel: "5-hour", other: week, readings: store.weekReadings[account.number] ?? [],
                        weekPace: week, off: account.isDisabled, figureSize: figureSize)
        }
    }
}

/// Any account's tide reading, laid out the same for every provider so cards stay one size: the lead
/// window's % in the Display Card face with its label and reset, its Tide Staff, the off-pace line
/// (reserved), the other window as the Week Staff line, then the weekly pace line (reserved).
struct CardReading: View {
    let lead: UsageWindow?
    let leadLabel: String
    let other: UsageWindow?
    var otherTitle = "Week"
    var otherSeconds = UsageWindow.sevenDaySeconds
    /// The week's readings for its Week Tide; nil draws the thin staff (a window that is not a week).
    var readings: [(at: Date, pct: Double)]?
    /// The weekly window whose pace the last line reads; nil leaves the line empty.
    var weekPace: UsageWindow?
    var off = false
    var figureSize: CGFloat = 28

    /// Ahead of pace has its own line under the staff; the cue names the figure's tier.
    private var leadCue: String? { LimitCopy.cue(pct: lead?.pct, aheadOfPace: false) }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .lastTextBaseline) {
                Text(lead?.pct.map { "\(Int($0))%" } ?? "—")
                    .font(Brand.display(figureSize, relativeTo: .title).monospacedDigit())
                    .foregroundStyle(lead?.pct == nil ? .tertiary : .primary)
                // "near limit" / "at limit" in words too, so the tier reads without colour.
                Text("\(Text(leadLabel).foregroundStyle(.secondary))\(Text(leadCue.map { " · \($0)" } ?? "").foregroundStyle(Brand.usageTextFill(lead)))")
                    .font(.caption).lineLimit(2)
                Spacer(minLength: 4)
                if let clock = lead?.clock {
                    Text("resets \(clock)").font(.caption.monospacedDigit()).foregroundStyle(.secondary).fixedSize()
                }
            }
            TideStaff(window: lead, height: 5, off: off)
            // A reserved line, so cards in a row stay level when one has no pace to name.
            HStack {
                if let d = lead?.paceDelta, abs(d) >= UsageWindow.paceThreshold {
                    Text(d > 0 ? "\(d) pts ahead of pace" : "\(-d) pts under pace")
                        .foregroundStyle(d > 0 ? Brand.warn : .secondary)
                } else {
                    Text(verbatim: " ").accessibilityHidden(true)
                }
                Spacer()
            }
            .font(.caption)
            WeekStaff(window: other, title: otherTitle, windowSeconds: otherSeconds, off: off, readings: readings)
            CardWeeklyPace(window: weekPace)
        }
        .accessibilityElement(children: .combine)
    }
}

/// The week's pace under its staff: "N pts ahead of pace · runs out Sat 10:15" in amber, else
/// "N pts under pace" or "on pace" in secondary. A reserved line, so cards in a row stay level
/// while the CLI has no weekly pace yet (the first day after a reset).
private struct CardWeeklyPace: View {
    let window: UsageWindow?

    var body: some View {
        let pace = WeeklyPace(window)
        Text(pace?.text(runOut: Self.runOut) ?? " ")
            .font(.caption.monospacedDigit())
            .foregroundStyle(pace?.isAhead == true ? Brand.warn : .secondary)
            .lineLimit(1).truncationMode(.tail)
            .accessibilityLabel(pace.map { "Weekly pace: \($0.text(runOut: Self.runOut))" } ?? "")
    }

    private static func runOut(_ date: Date) -> String {
        date.formatted(.dateTime.weekday(.abbreviated).hour(.twoDigits(amPM: .omitted)).minute(.twoDigits))
    }
}

/// Account cards in rows of fixed-width cards. The width never changes with the window or the
/// details panel: only how many fit in a row does, so opening the panel moves cards to the next
/// row (animated with it) instead of stretching them. Cards in a row share the tallest one's height.
struct CardFlow: Layout {
    static let cardWidth: CGFloat = 264
    var spacing: CGFloat = 16

    private func columns(for width: CGFloat?) -> Int {
        guard let width, width.isFinite else { return 3 }
        return max(1, Int((width + spacing) / (Self.cardWidth + spacing)))
    }

    private func cardWidth(for width: CGFloat?) -> CGFloat {
        guard let width, width.isFinite else { return Self.cardWidth }
        return min(Self.cardWidth, width)
    }

    /// Each row's height: its tallest card at the card width.
    private func rowHeights(_ subviews: Subviews, columns: Int, cardWidth: CGFloat) -> [CGFloat] {
        stride(from: 0, to: subviews.count, by: columns).map { start in
            subviews[start..<min(start + columns, subviews.count)]
                .map { $0.sizeThatFits(ProposedViewSize(width: cardWidth, height: nil)).height }
                .max() ?? 0
        }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let cols = columns(for: proposal.width), w = cardWidth(for: proposal.width)
        let heights = rowHeights(subviews, columns: cols, cardWidth: w)
        let height = heights.reduce(0, +) + spacing * CGFloat(max(0, heights.count - 1))
        let used = CGFloat(min(cols, subviews.count)) * (w + spacing) - spacing
        return CGSize(width: proposal.width ?? max(0, used), height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let cols = columns(for: bounds.width), w = cardWidth(for: bounds.width)
        let heights = rowHeights(subviews, columns: cols, cardWidth: w)
        var y = bounds.minY
        for (row, height) in heights.enumerated() {
            for col in 0..<cols {
                let i = row * cols + col
                guard i < subviews.count else { break }
                let x = bounds.minX + CGFloat(col) * (w + spacing)
                subviews[i].place(at: CGPoint(x: x, y: y), anchor: .topLeading,
                                  proposal: ProposedViewSize(width: w, height: height))
            }
            y += height + spacing
        }
    }
}
