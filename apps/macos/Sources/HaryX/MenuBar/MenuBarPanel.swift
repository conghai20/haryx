import HaryXCore
import SwiftUI

/// The menu bar panel: one compact row per shown provider with accounts, the open one expanded into
/// its full reading (Claude: the tide block, Next in line and the footer). One row is open at a time,
/// remembered on this machine; switching never crosses providers.
struct MenuBarPanel: View {
    @Environment(AppStore.self) private var store
    @Bindable private var router = DashboardRouter.shared
    static let width: CGFloat = 380

    var body: some View {
        let rows = store.shownProviders
        let open = store.panelRow
        // Spacing is the distance at which glass shapes melt into one; the panel's button rows sit
        // 8 pt apart, so anything above 0 stitches neighbours (Run + Manage) together.
        GlassEffectContainer(spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                header(open)
                Hairline().padding(.vertical, 10)
                ForEach(Array(rows.enumerated()), id: \.element) { index, id in
                    if id == open {
                        // Names the open reading among the rows; alone, the panel needs no label.
                        if rows.count > 1 { OpenRowTitle(id: id) }
                        if id == "claude" { claude } else { ProviderPanelBody(id: id) }
                    } else {
                        ProviderRow(id: id) { router.openRow = id }
                    }
                    if index + 1 < rows.count {
                        // Compact rows sit close; the open reading keeps the panel's 10 pt either side.
                        Hairline().padding(.vertical, id == open || rows[index + 1] == open ? 10 : 2)
                    }
                }
                // The second brain under the provider rows, once this Mac has a vault.
                if store.brain.status?.configured == true {
                    Hairline().padding(.vertical, 10)
                    SecondBrainLine(brain: store.brain)
                }
                if open != "claude", let banner = store.banner { BannerView(banner: banner).padding(.top, 8) }
            }
            .padding(14)
        }
        .frame(width: Self.width)
        .environment(\.mascotsPaused, !store.panelVisible)
        .animation(.snappy, value: store.banner)
        .onChange(of: store.panelVisible) { _, shown in
            guard shown else { return }
            load(store.panelRow)
        }
        .onChange(of: open) { _, id in if store.panelVisible { load(id) } }
        // The second brain's status: read on open and every 30 s while the panel shows.
        .task(id: store.panelVisible) { if store.panelVisible { await store.brain.poll() } }
    }

    /// Opening refreshes only the open provider; collapsed rows keep their last reading.
    private func load(_ id: String) {
        guard id == "claude" else {
            Task { await store.refresh(provider: id) }
            return
        }
        Task { await store.reloadWake() }
        Task { await store.reloadDesktop() }
        if (store.lastRefresh?.timeIntervalSinceNow ?? -999) < -15 { Task { await store.refresh() } }
    }

    /// Claude's body: the active account's tide, who is next, and the switch.
    @ViewBuilder private var claude: some View {
        if store.claudeSetup?.ready == false { ClaudeSetupBanner(compact: true).padding(.bottom, 8) }
        if let active = store.active {
            ActiveTide(account: active)
        } else if let error = store.refreshError {
            ErrorCard(message: error)
        }
        if let line = store.desktopLine { DesktopStatusLine(line: line).padding(.top, 8) }
        StuckSessionsLine()
        UpdateLine(updates: store.updates)
        let queue = store.nextInLine
        if !queue.isEmpty {
            Hairline().padding(.vertical, 10)
            NextInLine(accounts: queue)
        }
        if let event = store.auto.events.last(where: { $0.severity != .info }) {
            Text("\(event.date.formatted(date: .omitted, time: .shortened))  \(event.summary)")
                .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                .padding(.top, 8)
        }
        if let banner = store.banner { BannerView(banner: banner).padding(.top, 8) }
        QuickActions().padding(.top, 12)
    }

    private func refreshing(_ open: String) -> Bool {
        open == "claude" ? store.isRefreshing : store.feed.isLoading(open) || store.isBusy(open)
    }

    private func header(_ open: String) -> some View {
        HStack(spacing: 8) {
            BrandLockup(size: 18)
            if let busy = store.busy {
                ProgressView().controlSize(.mini)
                Text(busy).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 4)
            autoSwitch(open)
            Group {
                Button {
                    store.feed.retryFeed()
                    Task { await store.refresh(provider: open) }
                } label: {
                    Image(systemName: "arrow.clockwise").spinning(refreshing(open))
                }
                    .disabled(refreshing(open))
                    .help(refreshing(open) ? "Refreshing…" : "Refresh \(store.providerName(open))")
                    .keyboardShortcut("r")
                    .accessibilityLabel("Refresh")
                Menu { ProviderAddActions(id: open) } label: { Image(systemName: "plus") }
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .help("Add a \(store.providerName(open)) account")
                    .accessibilityLabel("Add an account")
                // Beside refresh and add, so the footer's Switch has the room to name its account.
                Menu {
                    ForEach(DashboardGroup.allCases) { group in
                        Section(group.title) {
                            ForEach(group.sections) { section in
                                Button(section.title, systemImage: section.icon) { DashboardRouter.shared.open(section) }
                            }
                        }
                    }
                } label: {
                    Image(systemName: "gauge.with.dots.needle.50percent")
                } primaryAction: {
                    DashboardWindow.shared.show()
                }
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .help("Click: open the dashboard (⌘D). Hold: jump to a section")
                    .accessibilityLabel("Open the dashboard")
                Menu {
                    Button("Open Dashboard") { DashboardWindow.shared.show() }.keyboardShortcut("d")
                    if open == "claude" {
                        Section("Switch") {
                            ForEach(AppStore.SwitchMode.allCases) { mode in
                                Button(mode.title) { Task { await store.switchNext(mode) } }
                            }
                        }
                    }
                    Divider()
                    Button("Quit HaryX") { NSApp.terminate(nil) }.keyboardShortcut("q")
                } label: { Image(systemName: "ellipsis") }
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .accessibilityLabel("More")
            }
            .foregroundStyle(.secondary)
        }
        .buttonStyle(.borderless)
    }

    /// The header's switch follows the open provider. A switch, so it reads as a control and its
    /// state at once. agy has no active account to switch, so its switch is named for what it does;
    /// Gemini keys have none: their default is a choice, not a quota.
    @ViewBuilder private func autoSwitch(_ open: String) -> some View {
        switch open {
        case "claude":
            mini("Auto-switch", Binding(get: { store.auto.isRunning }, set: { _ in store.toggleAuto() }),
                 help: store.auto.isRunning ? "Stop auto-switch" : "Start auto-switch")
        case "codex":
            if let auto = store.codex.auto {
                mini("Auto-switch", Binding(get: { auto.autoSwitch }, set: { on in Task { await store.codex.setAutoSwitch(on) } }),
                     help: "Switch Codex to the ChatGPT account with the most left when the one in use passes \(Int(auto.threshold))%. Checks every 5 minutes, even with HaryX closed.")
            } else {
                hiddenSwitch
            }
        case "antigravity":
            mini("Run picks most quota", Binding(get: { store.antigravity.autoSwitch },
                                                  set: { on in Task { await store.antigravity.setAutoSwitch(on) } }),
                 help: "Run without an account starts as the one with the most quota left")
        case let id where SwapProviders.autoSwitchIds.contains(id):
            let auto = store.swapAuto(id)
            mini("Auto-switch", Binding(get: { auto.on }, set: { on in Task { await store.setSwapAuto(id, on: on) } }),
                 help: SwapProviders.autoSwitchHelp(name: store.providerName(id), threshold: auto.threshold ?? SwapProviders.defaultThreshold))
        default:
            hiddenSwitch
        }
    }

    /// A provider without auto-switch keeps the switch's room, so the header does not shift as rows open.
    private var hiddenSwitch: some View {
        mini("Auto-switch", .constant(false), help: "").hidden().accessibilityHidden(true)
    }

    private func mini(_ title: String, _ isOn: Binding<Bool>, help: String) -> some View {
        Toggle(title, isOn: isOn)
            .toggleStyle(.switch)
            .controlSize(.mini)
            .font(.caption.weight(.medium))
            .foregroundStyle(isOn.wrappedValue ? Brand.cyanText : .secondary)
            .help(help)
    }
}

/// A 1 pt rule.
/// The open row's provider, above its reading: logo and name in secondary caption.
private struct OpenRowTitle: View {
    @Environment(AppStore.self) private var store
    let id: String

    var body: some View {
        HStack(spacing: 5) {
            ProviderLogo(provider: id, size: 11)
            Text(store.providerName(id)).font(.caption.weight(.semibold))
        }
        .foregroundStyle(.secondary)
        .padding(.bottom, 8)
        .accessibilityAddTraits(.isHeader)
    }
}

private struct Hairline: View {
    var body: some View { Rectangle().fill(.separator).frame(height: 1) }
}

/// The active account read like a tide table: observed use against the predicted pace, the
/// next reset as the next low water. The tightest window leads (`Usage.weekLeads`); the other sits
/// under it.
private struct ActiveTide: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        let five = account.usage?.fiveHour?.withPace(windowSeconds: UsageWindow.fiveHourSeconds)
        let week = account.usage?.sevenDay?.withPace(windowSeconds: UsageWindow.sevenDaySeconds)
        // The tighter limit leads: a week at 99% under a 46% figure read as plenty left.
        let weekLeads = account.usage?.weekLeads ?? false
        let lead = weekLeads ? week : five
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                MascotView(style: store.style(for: account), mood: store.mood(for: account), size: 36,
                           phase: store.phase(for: account), badge: "claude")
                VStack(alignment: .leading, spacing: 2) {
                    Text(account.displayName).font(.headline).lineLimit(1)
                    HStack(spacing: 6) {
                        if let plan = account.plan?.label { Text(plan) }
                        if let n = store.sessions[account.number]?.count, n > 0 {
                            HStack(spacing: 4) {
                                Circle().fill(Brand.cyan).frame(width: 6, height: 6)
                                Text(n == 1 ? "1 running" : "\(n) running")
                            }
                        }
                        if let wake = store.wake?.account(account.number)?.summary() { Text(wake) }
                    }
                    .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            if account.usage != nil {
                HStack(alignment: .lastTextBaseline) {
                    Text(lead?.pct.map { "\(Int($0))%" } ?? "—")
                        .font(Brand.display(44, relativeTo: .largeTitle).monospacedDigit())
                        .foregroundStyle(lead?.pct == nil ? .tertiary : .primary)
                    Text("\(Text(weekLeads ? "of weekly limit" : "of 5-hour window").foregroundStyle(.secondary))\(Text(LimitCopy.cue(pct: lead?.pct, aheadOfPace: false).map { " · \($0)" } ?? "").foregroundStyle(Brand.usageTextFill(lead)))")
                        .font(.callout)
                    Spacer(minLength: 8)
                    VStack(alignment: .trailing, spacing: 0) {
                        if let clock = weekLeads ? week?.resetsAt.map(WeekSection.clock) : five?.clock {
                            Text(clock).font(Brand.display(18, weight: .medium, relativeTo: .title3).monospacedDigit())
                        } else {
                            // A window with no reset has not started; a bare dash read as a minus.
                            Text("starts on first use").font(.caption).foregroundStyle(.secondary)
                        }
                        if let c = lead?.countdown { Text("reset in \(c)").font(.caption).foregroundStyle(.secondary) }
                    }
                }
                .accessibilityElement(children: .combine)
                TideStaff(window: lead)
                paceLine(lead).font(.caption)
                Group {
                    if weekLeads {
                        WeekStaff(window: account.usage?.fiveHour, title: "5-hour", windowSeconds: UsageWindow.fiveHourSeconds)
                    } else {
                        WeekStaff(window: account.usage?.sevenDay)
                    }
                }
                .padding(.top, 8)
            } else if let note = account.statusNote {
                Text(note).font(.callout).foregroundStyle(Brand.warn)
            }
            if account.offersSignIn { SignInAgainButton(account: account).controlSize(.small) }
        }
        .contentShape(.rect)
        .onTapGesture { AccountActionMenu.show(for: account, store: store) }
        .help("\(account.fullIdentity)\nClick for account actions")
        .contextMenu { AccountContextMenu(account: account) }
        .accessibilityAction(named: "Account Actions") { AccountActionMenu.show(for: account, store: store) }
    }

    @ViewBuilder private func paceLine(_ w: UsageWindow?) -> some View {
        if let d = w?.paceDelta, abs(d) >= UsageWindow.paceThreshold {
            Text(d > 0 ? "\(d) pts ahead of pace" : "\(-d) pts under pace")
                .foregroundStyle(d > 0 ? Brand.warn : .secondary)
        } else if let w = account.usage?.sevenDay, w.aheadOfPace == true, w.willLastToReset == false,
                  let end = w.projectedExhaustionAt {
            Text("Weekly runs out \(end.formatted(.relative(presentation: .named)))").foregroundStyle(Brand.warn)
        } else if w?.paceDelta != nil {
            Text("on pace").foregroundStyle(.secondary)
        }
    }
}

/// The other accounts as an almanac: each group once, switch order inside it, columns that never
/// move. Accounts held out of rotation are never next, so they fold into one line at the bottom.
private struct NextInLine: View {
    @Environment(AppStore.self) private var store
    let accounts: [Account]
    @State private var showsHeldOut = false
    private static let rowHeight: CGFloat = 30
    /// DESIGN.md's 300 pt cap: about eight rows with group headers before it scrolls. At 140 pt a
    /// grouped list showed two accounts.
    private static let maxListHeight: CGFloat = 300
    static let space = "nextInLine"
    /// Rows sit inside the hover fill, not flush with its edges.
    private static let rowInset: CGFloat = 8
    /// Modifiers on a GridRow apply to each cell, so a per-row hover fill leaves the column gaps
    /// bare. The grid draws one full-width fill instead, from each row's measured band.
    @State private var rowBands: [Int: CGRect] = [:]
    @State private var pointer: CGPoint?
    /// The grid's height, so a hovered row near the bottom shows its email above instead.
    @State private var gridHeight: CGFloat = 0
    /// The row mascot (18 pt) plus its spacing: where a row's name text starts.
    static let nameOffset: CGFloat = 24
    /// The email label's height (caption text plus padding) and its gap from the row.
    private static let labelHeight: CGFloat = 22
    private static let labelGap: CGFloat = 2

    private var hoveredSlot: Int? {
        guard let pointer else { return nil }
        return rowBands.first { $0.value.minY <= pointer.y && pointer.y < $0.value.maxY }?.key
    }

    var body: some View {
        ScrollView {
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 0) {
                GridRow {
                    Text("Next in line")
                    Text("5h").gridColumnAlignment(.trailing)
                    Text("7d").gridColumnAlignment(.trailing)
                    Text("Resets").gridColumnAlignment(.trailing)
                    Color.clear.frame(width: 1, height: 1)
                }
                .font(.caption2.weight(.medium)).foregroundStyle(.secondary)
                .padding(.bottom, 2)
                .accessibilityHidden(true)
                let grouped = AccountGroups.inUse(store.accounts)
                let showsPlan = AccountNames.plansVary(store.accounts)
                let sections = AccountGroups.listSections(accounts.filter { !$0.isDisabled }, active: store.active)
                ForEach(Array(sections.enumerated()), id: \.element.id) { i, section in
                    // "Ungrouped" right under "Next in line" was two labels before the first row.
                    if grouped, !(i == 0 && section.name == nil) {
                        GridRow {
                            Text(section.name ?? "Ungrouped")
                                .font(.caption2.weight(.medium)).foregroundStyle(.secondary)
                                .gridCellColumns(5)
                                .padding(.top, i == 0 ? 0 : 4)
                                .accessibilityAddTraits(.isHeader)
                        }
                    }
                    ForEach(section.accounts) { a in
                        AccountRow(account: a, showsPlan: showsPlan, isHovered: hoveredSlot == a.number) { band in
                            rowBands[a.number] = band
                        }
                    }
                }
                heldOutRows(showsPlan: showsPlan)
            }
            .padding(.horizontal, Self.rowInset)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { gridHeight = $0 }
            .coordinateSpace(.named(Self.space))
            .background(alignment: .topLeading) { hoverFill }
            .overlay(alignment: .topLeading) { hoveredEmail }
            .contentShape(.rect)
            .onContinuousHover(coordinateSpace: .named(Self.space)) { phase in
                if case .active(let p) = phase { pointer = p } else { pointer = nil }
            }
            .onTapGesture {
                if let slot = hoveredSlot, let a = accounts.first(where: { $0.number == slot }) {
                    AccountActionMenu.show(for: a, store: store)
                }
            }
        }
        .scrollIndicators(.automatic)
        .scrollBounceBehavior(.basedOnSize)
        // Rows are not all one line tall, so size to the measured grid; estimate until measured.
        .frame(height: min(gridHeight > 0 ? gridHeight : CGFloat(accounts.count + 1) * Self.rowHeight,
                           Self.maxListHeight))
    }

    /// "Held out (N)" with a disclosure chevron, then (when open) those accounts in switch order.
    @ViewBuilder private func heldOutRows(showsPlan: Bool) -> some View {
        let heldOut = accounts.filter(\.isDisabled)
        if !heldOut.isEmpty {
            GridRow {
                Button {
                    // Closing drops their bands, so the hover fill never lands where a row used to be.
                    if showsHeldOut { heldOut.forEach { rowBands[$0.number] = nil } }
                    showsHeldOut.toggle()
                } label: {
                    Label("Out of rotation (\(heldOut.count))", systemImage: showsHeldOut ? "chevron.down" : "chevron.right")
                        .labelStyle(.titleAndIcon)
                        .imageScale(.small)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .font(.caption2.weight(.medium)).foregroundStyle(.secondary)
                .padding(.top, 6).padding(.bottom, 2)
                .gridCellColumns(5)
                .help("Auto-switch never moves to these accounts.")
                .accessibilityValue(showsHeldOut ? "expanded" : "collapsed")
            }
            if showsHeldOut {
                ForEach(heldOut) { a in
                    AccountRow(account: a, showsPlan: showsPlan, isHovered: hoveredSlot == a.number) { band in
                        rowBands[a.number] = band
                    }
                }
            }
        }
    }

    @ViewBuilder private var hoverFill: some View {
        if let slot = hoveredSlot, let band = rowBands[slot] {
            RoundedRectangle(cornerRadius: 6)
                .fill(.quaternary.opacity(0.5))
                .frame(maxWidth: .infinity)
                .frame(height: band.height)
                .offset(y: band.minY)
                .allowsHitTesting(false)
        }
    }

    /// The hovered row's full email in a small label just below the row (above it near the
    /// bottom of the list), shown at once instead of after the system tooltip delay.
    @ViewBuilder private var hoveredEmail: some View {
        if let slot = hoveredSlot, let band = rowBands[slot],
           let account = accounts.first(where: { $0.number == slot }), !account.showsSignInRow {
            let fitsBelow = band.maxY + Self.labelGap + Self.labelHeight <= gridHeight
            Text(account.email)
                .font(.caption)
                .lineLimit(1)
                .padding(.horizontal, 8)
                .frame(height: Self.labelHeight)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(.separator))
                .shadow(color: .black.opacity(0.2), radius: 4, y: 1)
                .fixedSize()
                .offset(x: band.minX + Self.nameOffset,
                        y: fitsBelow ? band.maxY + Self.labelGap : band.minY - Self.labelGap - Self.labelHeight)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
    }
}

struct AccountRow: View {
    @Environment(AppStore.self) private var store
    let account: Account
    /// Off when every account shares one plan: the label then says nothing and takes the name's room.
    var showsPlan = true
    /// The pointer is over the row: its Use shows (the footer's Switch is the one prominent action).
    var isHovered = false
    @FocusState private var useFocused: Bool
    /// Reports the row's vertical band (from its tallest cell) in the grid's coordinate space.
    let onBand: (CGRect) -> Void

    var body: some View {
        Group {
            if account.showsSignInRow { signInRow } else { usageRow }
        }
        .font(.callout.monospacedDigit())
        // Only an account held out of rotation is dimmed; one at its limit keeps its red figure.
        .opacity(account.isDisabled ? 0.5 : 1)
        .contextMenu { AccountContextMenu(account: account) }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .accessibilityHint(account.email)
        // The grid opens the menu from the pointer's row, which VoiceOver never sets.
        .accessibilityAction { AccountActionMenu.show(for: account, store: store) }
        .accessibilityAction(named: "Use") {
            guard store.busy == nil, !account.isResting else { return }
            Task { await store.switchTo(account) }
        }
    }

    private var name: String { AccountNames.rowName(account, among: store.accounts) }

    private var usageRow: some View {
        GridRow {
            VStack(alignment: .leading, spacing: 1) {
                identity
                // No usage: the reason sits under the name. Spanning the usage columns instead let
                // its width set theirs and squeezed every row's name to one letter.
                if account.usage == nil {
                    Text(account.isDisabled ? "disabled" : (account.statusNote ?? "—"))
                        .font(.caption).foregroundStyle(account.needsRelogin ? Brand.warn : .secondary)
                        .lineLimit(1).truncationMode(.tail)
                        .padding(.leading, NextInLine.nameOffset)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 5)
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(NextInLine.space)) } action: { onBand($0) }
            pct(account.usage?.fiveHour)
            pct(account.usage?.sevenDay)
            Text(resetText)
                .foregroundStyle(.secondary)
                .gridColumnAlignment(.trailing)
            trailing
        }
    }

    /// One cell across every column: name over email, then Sign In. It has no usage to show, and
    /// a single spanning cell leaves the column widths to the rows that do.
    private var signInRow: some View {
        GridRow {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 1) {
                    identity
                    // The row name drops the domain (or is the alias); then name the full email too.
                    if name != account.email {
                        Text(account.email)
                            .font(.caption).foregroundStyle(.secondary)
                            .lineLimit(1).truncationMode(.middle)
                            .padding(.leading, NextInLine.nameOffset)
                    }
                    Label(account.signInReason, systemImage: "exclamationmark.triangle.fill")
                        .labelStyle(.titleAndIcon)
                        .imageScale(.small)
                        .font(.caption).foregroundStyle(Brand.warn)
                        .lineLimit(1).truncationMode(.tail)
                        .padding(.leading, NextInLine.nameOffset)
                }
                Spacer(minLength: 0)
                CompactSignInButton(account: account)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 5)
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(NextInLine.space)) } action: { onBand($0) }
            .gridCellColumns(5)
        }
    }

    private var identity: some View {
        HStack(spacing: 6) {
            MascotView(style: store.style(for: account), mood: store.mood(for: account), size: 18,
                       phase: store.phase(for: account), badge: "claude")
            // Middle-cut: local parts often differ only at the end ("…claude03", "…claude04").
            Text(name).lineLimit(1).truncationMode(.middle)
            if showsPlan, let plan = account.plan?.label { Text(plan).font(.caption2).foregroundStyle(.tertiary) }
        }
    }

    /// The 5-hour reset clock; a window a wake started can read 0% with no reset, so the wake's
    /// own reset fills in before falling back to "not started".
    private var resetText: String {
        let five = account.usage?.fiveHour
        if let clock = five?.clock { return clock }
        if let reset = store.wake?.account(account.number)?.windowReset() {
            return reset.formatted(.dateTime.hour(.twoDigits(amPM: .omitted)).minute(.twoDigits))
        }
        return five?.pct == 0 ? "not started" : "—"
    }

    private func pct(_ w: UsageWindow?) -> some View {
        Text(w?.pct.map { "\(Int($0))%" } ?? "—")
            .foregroundStyle(w?.pct.map { $0 >= 85 } == true ? Brand.usageTextFill(w) : .primary)
            .gridColumnAlignment(.trailing)
    }

    private var trailing: some View {
        // Not a glass style: glass draws outside the scroll view's clip, over the panel's buttons.
        // Neutral and shown on hover or focus: four cyan pills competed with Switch, and cyan means live.
        // Hidden by opacity, so the column keeps its width and the button stays in the key loop.
        Button("Use") { Task { await store.switchTo(account) } }
            .buttonStyle(.bordered)
            .controlSize(.mini)
            .focused($useFocused)
            .opacity(isHovered || useFocused ? 1 : 0)
            .font(.caption.weight(.semibold))
            .disabled(store.busy != nil || account.isResting)
            .help(account.isExhausted ? "\(account.displayName): \(LimitCopy.atLimitUntil(account.limitResetsAt).lowercased())" : "Switch to \(account.displayName)")
    }
}

/// Which account Claude Desktop is on, with one button when it is not on the active account.
private struct DesktopStatusLine: View {
    @Environment(AppStore.self) private var store
    let line: DesktopLine

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "macwindow").accessibilityHidden(true)
            Text(line.text).lineLimit(1).truncationMode(.middle)
            Spacer(minLength: 4)
            if let action = line.action {
                Button(action.title) { Task { await store.openDesktopAsActive() } }
                    .buttonStyle(.glass)
                    .controlSize(.mini)
                    .disabled(store.busy != nil)
                    .help(action == .setUp
                        ? "Open Claude Desktop on a new folder for the active account, to sign in once"
                        : "Open Claude Desktop as the active account")
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }
}

private struct ErrorCard: View {
    let message: String
    var body: some View {
        Label(message, systemImage: "exclamationmark.triangle")
            .font(.callout)
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassEffect(.regular.tint(.red.opacity(0.1)), in: .rect(cornerRadius: 16))
    }
}

/// The footer: Switch (the one prominent action, full width so it names its account) and Terminal.
private struct QuickActions: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        HStack(spacing: 8) {
            // The best account, not the first row: every row already carries its own Use, so the one
            // prominent action names the account with headroom (in the active account's group first).
            let best = store.bestTarget(excluding: store.active?.number)
            Button {
                if let best { Task { await store.switchTo(best) } } else { Task { await store.switchNext(.best) } }
            } label: {
                Text(best.map { "Switch to \($0.shortName)" } ?? "Switch")
                    .lineLimit(1).truncationMode(.tail)
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.glassProminent)
            .disabled(store.busy != nil)
            .help(best.map { "Switch to \($0.email), the account with most headroom" } ?? "Switch to the account with most headroom")

            Menu {
                Section("New shell") {
                    TerminalMenuItems { store.openTerminal($0) }
                }
                Section("Claude (active account)") {
                    TerminalMenuItems { store.runClaude(as: nil, app: $0) }
                }
                Menu("Claude as…") {
                    if AccountGroups.inUse(store.accounts) {
                        ForEach(AccountGroups.sections(store.accounts)) { section in
                            Section(section.name ?? "Ungrouped") {
                                ForEach(section.accounts) { a in
                                    Button("\(a.number): \(a.displayName)") { store.runClaude(as: a) }
                                }
                            }
                        }
                    } else {
                        ForEach(store.accounts) { a in
                            Button("\(a.number): \(a.displayName)") { store.runClaude(as: a) }
                        }
                    }
                }
                Button("Claude in Folder…") {
                    if let dir = AppStore.chooseFolder(prompt: "Run Claude Here") { store.runClaude(as: nil, folder: dir) }
                }
                if !store.mappings.isEmpty {
                    Section("Mapped folders") {
                        ForEach(store.mappings) { m in
                            Button((m.path as NSString).abbreviatingWithTildeInPath) { store.runMapped(m) }
                        }
                    }
                }
                SignInMenuSection()
            } label: {
                Label("Terminal", systemImage: "terminal")
            } primaryAction: {
                store.openTerminal()
            }
            .buttonStyle(.glass)
            .labelStyle(.iconOnly)
            .fixedSize()
            .help("Click: new \(TerminalApp.preferred.title) window. Arrow: Claude, folders and sign-in")
            .accessibilityLabel("Terminal")
        }
        .menuStyle(.button)
        .labelStyle(.titleAndIcon)
        .controlSize(.large)
        .frame(maxWidth: .infinity)
    }
}

/// Sign-in entries for a dropdown: accounts that need a re-login first, then every other
/// account that has a login to renew, then a new account.
struct SignInMenuSection: View {
    @Environment(AppStore.self) private var store
    /// Off where the menu already offers its own "Sign In New Account…" (the dashboard's add menu).
    var showsNewAccount = true

    var body: some View {
        let renewable = store.accounts.filter(\.canRelogin)
        let needed = renewable.filter(\.offersSignIn)
        Section("Sign in") {
            ForEach(needed) { a in
                Button("Sign In Again: \(a.number): \(a.displayName)\(a.needsRelogin ? " — re-login needed" : " — login expiring")") {
                    store.signInAgain(a)
                }
                .disabled(store.loginPending(for: a))
            }
            Menu("Sign In Again…") {
                ForEach(renewable) { a in
                    Button("\(a.number): \(a.displayName)") { store.signInAgain(a) }
                        .disabled(store.loginPending(for: a))
                }
            }
            .disabled(renewable.isEmpty)
            if showsNewAccount {
                Button("Sign In New Account…") { store.signInNew() }
                    .disabled(store.addLoginPending)
            }
        }
    }
}

private extension Account {
    /// The alias and email together (or just the email), for hover help where names are cut short.
    var fullIdentity: String { alias.map { "\($0) — \(email)" } ?? email }
}

/// "Sign In" sized like the row's "Use" button, so it does not widen the last column; a bare
/// spinner while that account's sign-in is open.
private struct CompactSignInButton: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        if store.loginPending(for: account) {
            ProgressView()
                .controlSize(.mini)
                .help("Waiting for sign-in: finish it in its window and your browser")
                .accessibilityLabel("Waiting for sign-in")
        } else {
            Button("Sign In") { store.signInAgain(account) }
                .buttonStyle(.borderedProminent).tint(.orange)
                .controlSize(.mini)
                .font(.caption.weight(.semibold))
                .help("Sign in again as \(account.email)")
        }
    }
}

extension Account {
    /// The menu bar row shows email and Sign In in place of usage.
    fileprivate var showsSignInRow: Bool { needsRelogin && canRelogin }

    /// Why the row asks for a sign-in, short enough for one line under the name.
    fileprivate var signInReason: String {
        switch usageStatus {
        case "no_credentials": "No saved login: sign in again"
        case "foreign_credential": "Saved login is another account's: sign in again"
        default: "Login expired: sign in again"
        }
    }
}
