import HaryXCore
import SwiftUI

extension View {
    /// Spins the view's SF Symbols while `active`, finishing the current turn when it stops.
    /// Reduce Motion swaps the spin for a gentle pulse.
    func spinning(_ active: Bool) -> some View { modifier(SpinningSymbol(active: active)) }
}

private struct SpinningSymbol: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let active: Bool

    func body(content: Content) -> some View {
        if reduceMotion {
            content.symbolEffect(.pulse, options: .repeat(.continuous), isActive: active)
        } else {
            content.symbolEffect(.rotate.clockwise, options: .repeat(.continuous), isActive: active)
        }
    }
}

extension Color {
    /// Brand cyan → warning → red as a quota fills (flat, no gradients).
    static func usage(_ pct: Double?) -> Color {
        Brand.usageFill(pct.map { UsageWindow(pct: $0) })
    }
}

/// A labelled usage reading: the label and reset above a tide staff, the % at the right.
struct UsageBar: View {
    let label: String
    let window: UsageWindow?
    /// An Off account's reading: grey where it would be cyan.
    var off = false

    var body: some View {
        let pct = window?.pct
        VStack(alignment: .leading, spacing: 2) {
            // A long model label wraps to a second line; the reset is never cut.
            HStack(alignment: .firstTextBaseline) {
                // The tier in words too ("near limit", "at limit"), so it reads without colour.
                Text("\(Text(label).foregroundStyle(.secondary))\(Text(cue.map { " · \($0)" } ?? "").foregroundStyle(Brand.usageTextFill(window)))")
                    .font(.caption.weight(.medium))
                    .lineLimit(2).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 6)
                if let reset = resetText {
                    Text(reset).font(.caption.monospacedDigit()).foregroundStyle(.tertiary).fixedSize()
                }
            }
            HStack(spacing: 8) {
                TideStaff(window: window, height: 5, off: off)
                Text(pct.map { "\(Int($0))%" } ?? "—")
                    .font(.callout.weight(.medium).monospacedDigit())
                    .foregroundStyle(pct == nil ? .tertiary : .primary)
                    .frame(width: 40, alignment: .trailing)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(label) usage \(pct.map { "\(Int($0)) percent" } ?? "unknown")\(cue.map { ", \($0)" } ?? "")\(window?.countdown.map { ", resets in \($0)" } ?? "")")
    }

    private var cue: String? { LimitCopy.cue(pct: window?.pct, aheadOfPace: window?.isAheadOfPace == true) }

    /// "resets in 3h 18m · 03:20"
    private var resetText: String? {
        guard let c = window?.countdown else { return nil }
        return window?.clock.map { "resets in \(c) · \($0)" } ?? "resets in \(c)"
    }
}

struct PlanBadge: View {
    let text: String
    var tint: Color = Brand.cyan

    var body: some View {
        Text(text)
            .font(.system(size: 9, weight: .bold))
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(tint.opacity(0.18), in: Capsule())
            .foregroundStyle(tint)
    }
}

struct RunningBadge: View {
    let count: Int
    var body: some View {
        HStack(spacing: 3) {
            Circle().fill(Brand.cyan).frame(width: 6, height: 6)
            Text(count > 1 ? "\(count) running" : "running")
        }
        .font(.system(size: 9, weight: .semibold))
        .foregroundStyle(.secondary)
    }
}

/// "Shared by Lan · Studio" on a slot that came from a team. Its token and email are the admin's.
struct SharedBadge: View {
    let shared: SharedFrom

    var body: some View {
        Label(shared.badge, systemImage: "person.2.fill")
            .labelStyle(.titleAndIcon)
            .font(.system(size: 9, weight: .semibold))
            .lineLimit(1)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(Brand.cyan.opacity(0.12), in: Capsule())
            .foregroundStyle(Brand.cyanText)
            .help("\(shared.badge). Only the team admin can change its token or email.")
    }
}

/// Account badges shared by rows and cards.
struct AccountBadges: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        HStack(spacing: 4) {
            // The account in use has its own card, and Off leads the name with a pause mark, so
            // neither needs a badge here.
            if let plan = account.plan?.label { PlanBadge(text: plan, tint: .secondary) }
            if let kind = account.credentialLabel {
                PlanBadge(text: kind, tint: Brand.cyan)
                    .help(account.isAPIKey ? "Signs in with an API key" : "Signs in with a claude setup-token token, valid for one year")
            }
            if !account.isDisabled, account.isExhausted { AtLimitBadge() }
            if let shared = account.shared { SharedBadge(shared: shared) }
            if let n = store.sessions[account.number]?.count, n > 0 { RunningBadge(count: n) }
        }
    }
}

struct BannerView: View {
    let banner: Banner
    var body: some View {
        Label(banner.text, systemImage: banner.isError ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
            .font(.caption)
            .foregroundStyle(banner.isError ? Brand.limit : Brand.cyanText)
            .lineLimit(3)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(8)
            .glassEffect(.regular.tint((banner.isError ? Brand.limit : Brand.cyan).opacity(0.12)), in: .rect(cornerRadius: 10))
            .transition(.move(edge: .bottom).combined(with: .opacity))
    }
}

// Share icon lookups across card menus until the dashboard closes. Keep discovering
// installed apps when menus are built so newly installed terminals remain available.
@MainActor
final class TerminalIcons {
    private var icons: [URL: NSImage] = [:]

    func icon(for url: URL) -> NSImage {
        if let icon = icons[url] { return icon }
        let icon = NSWorkspace.shared.icon(forFile: url.path)
        icons[url] = icon
        return icon
    }
}

extension EnvironmentValues {
    @Entry var terminalIcons: TerminalIcons?
}

/// Terminal picker used by menus: "Run in ▸ Terminal / Warp / …".
struct TerminalMenuItems: View {
    @Environment(\.terminalIcons) private var icons
    let action: (TerminalApp) -> Void
    var body: some View {
        ForEach(TerminalApp.installed) { app in
            Button {
                action(app)
            } label: {
                if let url = app.appURL {
                    Label { Text(app.title) } icon: {
                        Image(nsImage: icons?.icon(for: url) ?? NSWorkspace.shared.icon(forFile: url.path))
                    }
                } else {
                    Text(app.title)
                }
            }
        }
    }
}

/// Per-account context menu, shared by the menu bar rows and dashboard cards.
/// "Sign In Again" for an account that needs it, or a spinner while its sign-in is pending.
/// Always the prominent style: wherever it shows, signing in is the thing to do.
struct SignInAgainButton: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        if store.loginPending(for: account) {
            HStack(spacing: 6) {
                ProgressView().controlSize(.mini)
                Text("Waiting for sign-in…").font(.caption).foregroundStyle(.secondary)
            }
            .help("Finish the sign-in in its window and your browser")
        } else {
            Button("Sign In Again") { store.signInAgain(account) }
                .buttonStyle(.glassProminent).tint(.orange)
                .help(account.needsRelogin
                    ? "Open Claude Code's sign-in for \(account.email)"
                    : "Renew \(account.email)'s login before it expires")
        }
    }
}

/// "Set Setup Token" beside Sign In Again for an account that needs signing in: on a machine with
/// no browser login for it (one synced from another machine), a setup token works without one.
/// Share with Team: on setup-token and API-key accounts of your own, while you admin a team.
struct ShareButton: View {
    @Environment(AppStore.self) private var store
    let account: Account
    var showsTitle = false

    var body: some View {
        if store.offersShare(account) {
            Button { DashboardRouter.shared.share(account.number) } label: {
                if showsTitle { Label("Share", systemImage: "person.2") } else { Image(systemName: "person.2") }
            }
            .buttonStyle(.glass)
            .help("Share this account with your team")
            .accessibilityLabel("Share with Team")
        }
    }
}

/// Opens the Replace with Setup Token sheet, which keeps the account's settings.
struct SetupTokenButton: View {
    @Environment(AppStore.self) private var store
    let account: Account
    var showsTitle = true

    var body: some View {
        Button { DashboardRouter.shared.replaceWithToken(account.number) } label: {
            if showsTitle { Label("Set Setup Token", systemImage: "key") } else { Image(systemName: "key") }
        }
        .buttonStyle(.glass)
        .disabled(store.busy != nil || account.isShared)
        .accessibilityLabel("Set Setup Token")
        .help("Use a claude setup-token token for \(account.email) instead of a browser login. Its alias, groups, priority and folder mappings are kept.")
    }
}

extension Account {
    /// The alias, else the email's local part: enough to tell accounts apart on a button.
    var shortName: String { alias ?? String(email.split(separator: "@").first ?? Substring(email)) }

    /// Whether the UI should offer "Sign In Again" now.
    var offersSignIn: Bool { canRelogin && (needsRelogin || loginDue()) }
}

struct AccountContextMenu: View {
    @Environment(AppStore.self) private var store
    let account: Account

    var body: some View {
        if !account.active {
            Button("Switch to \(account.displayName)") { Task { await store.switchTo(account) } }
        }
        Menu("Run Claude as this account") {
            TerminalMenuItems { store.runClaude(as: account, app: $0) }
        }
        Button("Run Claude in Folder…") {
            if let dir = AppStore.chooseFolder(prompt: "Run Claude Here") { store.runClaude(as: account, folder: dir) }
        }
        if account.canRelogin {
            Button("Sign In Again…") { store.signInAgain(account) }
                .disabled(store.loginPending(for: account))
        }
        if store.offersDesktopSetUp(account) {
            Button("Set Up Claude Desktop…") { Task { await store.openDesktop(as: account) } }
                .disabled(store.busy != nil)
        }
        Divider()
        GroupMenu(account: account)
        Button(account.isDisabled ? "Enable in Rotation" : "Disable in Rotation") {
            Task { await store.setDisabled(account, !account.isDisabled) }
        }
        Button("Copy Email") {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(account.email, forType: .string)
        }
        Button("Export…") { DashboardRouter.shared.export([account.number]) }
        if store.offersShare(account) {
            Button("Share with Team…") { DashboardRouter.shared.share(account.number) }
        }
        Divider()
        Button("Show in Dashboard") { DashboardRouter.shared.reveal(account.number) }
    }
}

/// A collapsible list. Unlike `DisclosureGroup` on macOS, the whole label row toggles it, not only the
/// chevron, and the rows it reveals sit flush with the label instead of indented. Inside a Form section
/// each revealed view is a row of that section.
struct Fold<Label: View, Content: View>: View {
    @Binding var isExpanded: Bool
    @ViewBuilder let label: () -> Label
    @ViewBuilder let content: () -> Content
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Button {
            withAnimation(reduceMotion ? nil : .snappy(duration: 0.2)) { isExpanded.toggle() }
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .rotationEffect(.degrees(isExpanded ? 90 : 0))
                label()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(isExpanded ? "Expanded" : "Collapsed")
        if isExpanded { content() }
    }
}

extension Fold where Label == Text {
    init(_ title: String, isExpanded: Binding<Bool>, @ViewBuilder content: @escaping () -> Content) {
        self.init(isExpanded: isExpanded, label: { Text(title) }, content: content)
    }
}
