import AppKit
import HaryXCore
import SwiftUI

struct MascotStyle: Codable, Hashable, Sendable {
    var species: Species
    /// nil = the species' own colour.
    var hue: Double?

    var palette: Palette { Palette(species: species, hue: hue) }
}

/// Per-account mascot choices, keyed by cswap identity (email|org) so they survive slot moves.
@MainActor @Observable
final class MascotStyles {
    private var overrides: [String: MascotStyle]

    init() { overrides = Self.saved() }

    /// Re-read the saved styles (sync changed them).
    func reload() { overrides = Self.saved() }

    private static func saved() -> [String: MascotStyle] {
        let data = Prefs.d.data(forKey: Prefs.mascotStyles) ?? Data()
        return (try? JSONDecoder().decode([String: MascotStyle].self, from: data)) ?? [:]
    }

    /// Unset accounts get a hash-chosen species, probing past ones already in use so a
    /// handful of accounts all look different.
    func resolve(_ accounts: [Account]) -> [String: MascotStyle] {
        var result: [String: MascotStyle] = [:]
        var used = Set(overrides.values.map(\.species))
        for a in accounts {
            if let o = overrides[a.identityKey] { result[a.identityKey] = o }
        }
        for a in accounts.sorted(by: { $0.identityKey < $1.identityKey }) where result[a.identityKey] == nil {
            let all = Species.allCases
            let start = all.firstIndex(of: Species.defaultFor(key: a.identityKey)) ?? 0
            let species = (0..<all.count).map { all[(start + $0) % all.count] }.first { !used.contains($0) }
                ?? all[start]
            used.insert(species)
            result[a.identityKey] = MascotStyle(species: species, hue: nil)
        }
        return result
    }

    /// The style set for `key`, or the species its key hashes to: what a provider's account looks like
    /// (Claude's accounts go through `resolve`, which also keeps their species apart).
    func style(for key: String) -> MascotStyle {
        overrides[key] ?? MascotStyle(species: Species.defaultFor(key: key))
    }

    func set(_ style: MascotStyle?, for key: String) {
        var next = overrides
        next[key] = style
        overrides = next
        if let data = try? JSONEncoder().encode(next) { Prefs.d.set(data, forKey: Prefs.mascotStyles) }
    }
}

/// Frames are tiny and few (species × colour × pose); cache them all.
@MainActor
enum MascotCache {
    private static let cache: NSCache<NSString, CGImage> = {
        let c = NSCache<NSString, CGImage>()
        c.countLimit = 2_000
        return c
    }()

    static func image(_ style: MascotStyle, pose: Pose, scale: Int = 1) -> CGImage? {
        let key = "\(style.species.rawValue)|\(style.hue ?? -1)|\(pose.hashValue)|\(scale)" as NSString
        if let hit = cache.object(forKey: key) { return hit }
        guard let img = PixelArt.image(style.species, palette: style.palette, pose: pose, scale: scale) else { return nil }
        cache.setObject(img, forKey: key)
        return img
    }

    /// Menu bar glyph: 18 pt drawn at 2× so pixels stay crisp.
    /// The same NSImage instance comes back per frame, so AppKit can skip redrawing an unchanged glyph.
    static func menuBarImage(_ style: MascotStyle, pose: Pose) -> NSImage {
        let key = "\(style.species.rawValue)|\(style.hue ?? -1)|\(pose.hashValue)" as NSString
        if let hit = menuBarImages.object(forKey: key) { return hit }
        guard let cg = image(style, pose: pose, scale: 2) else { return NSImage() }
        let img = NSImage(cgImage: cg, size: NSSize(width: 18, height: 18))
        menuBarImages.setObject(img, forKey: key)
        return img
    }
    private static let menuBarImages = NSCache<NSString, NSImage>()
}

struct MascotsPausedKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    var mascotsPaused: Bool {
        get { self[MascotsPausedKey.self] }
        set { self[MascotsPausedKey.self] = newValue }
    }
}

struct MascotView: View {
    let style: MascotStyle
    let mood: Mood
    var size: CGFloat = 40
    var phase = 0
    /// The provider whose logo sits at its bottom-right (DESIGN.md, Provider Badge); nil for none.
    var badge: String?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.mascotsPaused) private var paused

    var body: some View {
        MascotSprite(style: style, mood: mood, phase: phase, still: reduceMotion, paused: paused)
            .frame(width: size, height: size)
            .providerBadge(badge, size: size)
            .accessibilityElement()
            .accessibilityLabel("\(style.species.title) mascot, \(mood.rawValue)")
    }
}

/// The sprite animates in its own layer on a timer. A SwiftUI `TimelineView` re-laid out the whole
/// surrounding reading every frame (the open panel sat near 40% CPU); a layer swap costs no layout.
private struct MascotSprite: NSViewRepresentable {
    let style: MascotStyle
    let mood: Mood
    let phase: Int
    /// Reduce Motion: the mood's still pose.
    let still: Bool
    /// Hidden: the current frame, held.
    let paused: Bool

    func makeNSView(context: Context) -> MascotSpriteView { MascotSpriteView() }

    func updateNSView(_ view: MascotSpriteView, context: Context) {
        view.configure(style: style, mood: mood, phase: phase, still: still, paused: paused)
    }
}

final class MascotSpriteView: NSView {
    private var style = MascotStyle(species: .critter, hue: nil)
    private var mood = Mood.idle
    private var phase = 0
    private var still = false
    private var paused = false
    private var timer: Timer?

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.magnificationFilter = .nearest
        layer?.contentsGravity = .resize
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    func configure(style: MascotStyle, mood: Mood, phase: Int, still: Bool, paused: Bool) {
        let timing = mood != self.mood || still != self.still || paused != self.paused
        (self.style, self.mood, self.phase, self.still, self.paused) = (style, mood, phase, still, paused)
        draw()
        if timing || timer == nil { schedule() }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        schedule()
    }

    private var animates: Bool { !still && !paused && window != nil }

    private func schedule() {
        timer?.invalidate()
        timer = nil
        guard animates else { return }
        let interval = 1 / Pose.fps(for: mood)
        let t = Timer(timeInterval: interval, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.draw() }
        }
        t.tolerance = interval / 10
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    private func draw() {
        let pose = still ? Pose(mood: mood) : Pose.at(Date().timeIntervalSinceReferenceDate, mood: mood, phase: phase)
        guard let image = MascotCache.image(style, pose: pose) else { return }
        if (layer?.contents as AnyObject?) !== image { layer?.contents = image }
    }
}
