import HaryXCore
import SwiftUI

// Pieces the Gemini and Antigravity accounts share with Claude's look, in the menu bar panel and the
// dashboard: a mascot per account, a cyan lead label, and Antigravity's quota as a big figure over a bar.

/// A Gemini or Antigravity account's mascot: the species Claude's default would give the same key.
struct ProviderMascot: View {
    let key: String
    var mood: Mood = .idle
    var size: CGFloat = 36

    var body: some View {
        MascotView(style: MascotStyle(species: Species.defaultFor(key: key)), mood: mood, size: size,
                   phase: Int(stableHash(key) % 13))
    }
}

extension Antigravity.Account {
    var mascotKey: String { "antigravity|\(email ?? String(num))" }

    /// Signed out → error; then by the quota left in the tightest window, as Claude's by use.
    func mood(_ quota: [Antigravity.Quota]?) -> Mood {
        guard signedIn else { return .error }
        guard let left = quota.flatMap(Antigravity.tightest)?.percentLeft else { return .idle }
        if left == 0 { return .sleeping }
        if left <= 10 { return .tired }
        return left <= 25 ? .angry : .idle
    }
}

extension Gemini.Account {
    var mascotKey: String { "gemini|\(num)" }
}

extension Antigravity.Quota {
    /// "18:10" today, else "Mon 18:10".
    var resetClock: String? {
        guard let resetTime else { return nil }
        return Calendar.current.isDateInToday(resetTime)
            ? resetTime.formatted(date: .omitted, time: .shortened)
            : resetTime.formatted(.dateTime.weekday(.abbreviated).hour().minute())
    }

    /// One line for a window under the lead figure: "Claude and GPT models, weekly 80% left".
    var line: String { "\(group), \(windowTitle.lowercased()) \(percentLeft)% left" }
}

/// The live marker: a cyan dot and label ("Next run", "Default"). Cyan is the live colour.
struct LeadLabel: View {
    let text: String
    var body: some View {
        HStack(spacing: 5) {
            Circle().fill(Brand.cyan).frame(width: 7, height: 7)
            Text(text).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.cyanText)
        }
        .accessibilityElement(children: .combine)
    }
}

/// What is left of a window, filled from the left: cyan, amber when low, red when spent.
struct LeftBar: View {
    let left: Int
    var height: CGFloat = 6

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(.quaternary)
                Capsule().fill(Color.usage(Double(100 - left)))
                    .frame(width: geo.size.width * CGFloat(min(max(left, 0), 100)) / 100)
            }
        }
        .frame(height: height)
        .accessibilityHidden(true)
    }
}

/// An Antigravity account's quota read like Claude's tide: the tightest window's % left large, its
/// reset at the right, the bar, then the other windows one line each (`showsOthers`).
struct AntigravityFigure: View {
    @Environment(AppStore.self) private var store
    let account: Antigravity.Account
    var figureSize: CGFloat = 28
    var showsOthers = true

    var body: some View {
        let agy = store.antigravity
        if let quota = agy.quota[account.num], let tight = Antigravity.tightest(quota) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .lastTextBaseline, spacing: 6) {
                    Text("\(tight.percentLeft)%")
                        .font(Brand.display(figureSize, relativeTo: .title).monospacedDigit())
                        .lineLimit(1).fixedSize()
                    Text("left of \(tight.windowTitle.lowercased()) window").font(.callout).foregroundStyle(.secondary)
                        .lineLimit(1)
                    Spacer(minLength: 8)
                    if let reset = tight.resetTime {
                        VStack(alignment: .trailing, spacing: 0) {
                            if figureSize > 30, let clock = tight.resetClock {
                                Text(clock).font(Brand.display(18, weight: .medium, relativeTo: .title3).monospacedDigit())
                            }
                            Text("resets \(reset, format: .relative(presentation: .named))")
                                .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                        .help(reset.formatted(date: .abbreviated, time: .shortened))
                    }
                }
                LeftBar(left: tight.percentLeft, height: figureSize > 30 ? 6 : 5)
                if showsOthers {
                    ForEach(quota.filter { $0 != tight }, id: \.line) { q in
                        Text(q.line).font(.caption.monospacedDigit()).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
            }
            .accessibilityElement(children: .combine)
            .help("\(tight.group): the window with least left")
        } else if !account.signedIn {
            Text("Not signed in").font(.callout).foregroundStyle(Brand.warn)
        } else if let error = agy.quotaErrors[account.num] {
            Label(error, systemImage: "exclamationmark.circle").font(.caption).foregroundStyle(Brand.warn)
                .lineLimit(2).help(error)
        } else if agy.usageLoading {
            HStack(spacing: 6) {
                ProgressView().controlSize(.mini)
                Text("Reading quota…").font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

/// A Gemini or Antigravity account as Claude's cards draw one. `hero` is the wide card above the grid
/// (Claude's In use card): a larger mascot, the reading beside the name, the buttons under it.
/// Otherwise a grid card: mascot and name, the reading, the buttons at the bottom.
struct ProviderAccountCard<Reading: View, Actions: View>: View {
    let key: String
    var mood: Mood = .idle
    let name: String
    var label: String?
    var detail: String?
    var hero = false
    @ViewBuilder let reading: () -> Reading
    @ViewBuilder let actions: () -> Actions

    var body: some View {
        Group {
            if hero {
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .top, spacing: 24) {
                        identity.frame(minWidth: 260, maxWidth: 420, alignment: .leading)
                        reading().frame(minWidth: 280, maxWidth: .infinity)
                    }
                    VStack(alignment: .leading, spacing: 14) {
                        identity
                        reading()
                    }
                }
                .padding(18)
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    identity
                    reading()
                    Spacer(minLength: 0)
                    HStack(spacing: 6) { actions() }.controlSize(.small)
                }
                .padding(14)
                .frame(maxHeight: .infinity, alignment: .top)
            }
        }
        .background(.fill.quaternary, in: .rect(cornerRadius: 16))
        .contentShape(.rect(cornerRadius: 16))
    }

    private var identity: some View {
        HStack(alignment: .top, spacing: hero ? 14 : 12) {
            ProviderMascot(key: key, mood: mood, size: hero ? 96 : 72)
            VStack(alignment: .leading, spacing: hero ? 4 : 3) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(name).font(hero ? .title3.weight(.semibold) : .headline)
                        .lineLimit(1).truncationMode(.middle)
                    if let label { LeadLabel(text: label) }
                }
                if let detail {
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                        .help(detail)
                }
                if hero {
                    Spacer(minLength: 10)
                    HStack(spacing: 8) { actions() }.controlSize(.small)
                }
            }
            Spacer(minLength: 0)
        }
    }
}

/// "⋯" with an account's actions, as on Claude's cards.
struct CardMenu<Items: View>: View {
    let name: String
    @ViewBuilder let items: () -> Items

    var body: some View {
        Menu { items() } label: { Image(systemName: "ellipsis") }
            .menuStyle(.button).buttonStyle(.glass).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel("\(name) actions")
    }
}
