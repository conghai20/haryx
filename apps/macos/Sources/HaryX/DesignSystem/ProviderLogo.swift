import HaryXCore
import SwiftUI

/// Each provider's mark, drawn in one colour like the text beside it: Claude's starburst, Gemini's
/// four-point sparkle, Antigravity's arch (both are Google's, so they need marks of their own to read
/// apart at badge size), Codex's prompt (a chevron and a cursor),
/// Grok's slashed ring, Copilot's goggles, Zed's Z, Kiro's ghost,
/// and a plain ring for a provider this build does not know. Geometry in a 24-unit square, the same
/// paths Windows draws (`Icon.svelte`). `provider` is the feed's id.
struct ProviderLogo: View {
    let provider: String
    var size: CGFloat = 16

    var body: some View {
        Group {
            switch provider {
            case "claude": Starburst().stroke(style: stroke(2.4))
            case "gemini": Sparkle().fill()
            case "antigravity": Arch().stroke(style: stroke(2.4))
            case "codex": Prompt().stroke(style: stroke(2.4))
            case "grok": Slash().stroke(style: stroke(2.4))
            case "copilot": Goggles().stroke(style: stroke(2.4))
            case "zed": Zee().stroke(style: stroke(2.4))
            case "kiro": Ghost().stroke(style: stroke(2.4))
            default: Circle().inset(by: 4 * size / 24).stroke(style: stroke(2.4))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    private func stroke(_ width: CGFloat) -> StrokeStyle {
        StrokeStyle(lineWidth: width * size / 24, lineCap: .round, lineJoin: .round)
    }
}

/// Twelve rays from the centre, long and short in turn.
private struct Starburst: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        let centre = CGPoint(x: rect.midX, y: rect.midY)
        var path = Path()
        for i in 0..<12 {
            let angle = Double(i) * .pi / 6 - .pi / 2
            let length = (i.isMultiple(of: 2) ? 10 : 7.5) * u
            path.move(to: centre)
            path.addLine(to: CGPoint(x: centre.x + length * cos(angle), y: centre.y + length * sin(angle)))
        }
        return path
    }
}

/// A terminal prompt: `>` and `_`.
private struct Prompt: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * u, y: rect.minY + y * u) }
        var path = Path()
        path.move(to: p(4, 6))
        path.addLine(to: p(11, 12))
        path.addLine(to: p(4, 18))
        path.move(to: p(13, 19))
        path.addLine(to: p(20, 19))
        return path
    }
}

/// An arch: two legs joined by a half circle (`M5 20V12A7 7 0 0 1 19 12V20`).
private struct Arch: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * u, y: rect.minY + y * u) }
        var path = Path()
        path.move(to: p(5, 20))
        path.addLine(to: p(5, 12))
        path.addArc(center: p(12, 12), radius: 7 * u, startAngle: .degrees(180), endAngle: .degrees(360), clockwise: false)
        path.addLine(to: p(19, 20))
        return path
    }
}

/// Four curved points meeting at the centre.
private struct Sparkle: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * u, y: rect.minY + y * u) }
        var path = Path()
        path.move(to: p(12, 2))
        path.addCurve(to: p(22, 12), control1: p(12, 7.5), control2: p(16.5, 12))
        path.addCurve(to: p(12, 22), control1: p(16.5, 12), control2: p(12, 16.5))
        path.addCurve(to: p(2, 12), control1: p(12, 16.5), control2: p(7.5, 12))
        path.addCurve(to: p(12, 2), control1: p(7.5, 12), control2: p(12, 7.5))
        path.closeSubpath()
        return path
    }
}

/// A provider's logo in a circle at a mascot's bottom-right (DESIGN.md, Provider Badge): identity,
/// never state, so it takes the text colour and no reading colour. The ring is the surface beneath,
/// so the badge reads as cut out of the mascot.
private struct ProviderBadge: ViewModifier {
    let provider: String?
    let size: CGFloat
    @Environment(\.badgeRing) private var ring

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottomTrailing) {
            if let provider {
                // Scales with the mascot, but never under 10 pt: the 18 pt panel mascots' badge stays legible.
                let d = max(10, (size * 0.42).rounded())
                ProviderLogo(provider: provider, size: d * 0.7)
                    .foregroundStyle(.secondary)
                    .frame(width: d, height: d)
                    .background(Color(nsColor: .windowBackgroundColor), in: Circle())
                    .padding(1.5)
                    .background { ZStack { Circle().fill(Color(nsColor: .windowBackgroundColor)); Circle().fill(ring) } }
                    .offset(x: 1.5, y: 1.5)
            }
        }
    }
}

extension View {
    /// The provider badge for a mascot of `size` points; nil draws none.
    func providerBadge(_ provider: String?, size: CGFloat) -> some View {
        modifier(ProviderBadge(provider: provider, size: size))
    }

    /// The surface the badges below sit on, for their ring (a card's fill, a selected card's accent).
    func badgeRing(_ style: some ShapeStyle) -> some View {
        environment(\.badgeRing, AnyShapeStyle(style))
    }
}

extension EnvironmentValues {
    @Entry var badgeRing = AnyShapeStyle(Color.clear)
}

/// The provider table: names for ids the feed has not named yet (the Claude ones never come from it).
enum ProviderNames {
    static func name(_ id: String) -> String {
        switch id {
        case "claude": "Claude"
        case "gemini": "Gemini"
        case "antigravity": "Antigravity"
        case "codex": "Codex"
        default: SwapProviders.name(id) ?? id.capitalized
        }
    }
}

/// Grok: a ring cut by a long diagonal.
private struct Slash: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * u, y: rect.minY + y * u) }
        var path = Path()
        path.addEllipse(in: CGRect(x: rect.minX + 5 * u, y: rect.minY + 5 * u, width: 14 * u, height: 14 * u))
        path.move(to: p(4, 20))
        path.addLine(to: p(20, 4))
        return path
    }
}

/// Copilot: two round lenses joined by a bridge.
private struct Goggles: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * u, y: rect.minY + y * u) }
        var path = Path()
        path.addEllipse(in: CGRect(x: rect.minX + 2.5 * u, y: rect.minY + 8 * u, width: 8 * u, height: 8 * u))
        path.addEllipse(in: CGRect(x: rect.minX + 13.5 * u, y: rect.minY + 8 * u, width: 8 * u, height: 8 * u))
        path.move(to: p(10.5, 12))
        path.addLine(to: p(13.5, 12))
        return path
    }
}

/// Zed: a plain Z.
private struct Zee: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * u, y: rect.minY + y * u) }
        var path = Path()
        path.move(to: p(5, 5))
        path.addLine(to: p(19, 5))
        path.addLine(to: p(5, 19))
        path.addLine(to: p(19, 19))
        return path
    }
}

/// Kiro: a ghost, a dome on a zigzag hem, with two eyes.
private struct Ghost: Shape {
    func path(in rect: CGRect) -> Path {
        let u = rect.width / 24
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * u, y: rect.minY + y * u) }
        var path = Path()
        path.move(to: p(6, 20))
        path.addLine(to: p(6, 11))
        path.addArc(center: p(12, 11), radius: 6 * u, startAngle: .degrees(180), endAngle: .degrees(360), clockwise: false)
        path.addLine(to: p(18, 20))
        for (i, x) in stride(from: 16.5, through: 6, by: -1.5).enumerated() {
            path.addLine(to: p(x, i.isMultiple(of: 2) ? 18 : 20))
        }
        for x in [10.0, 14.0] {
            path.move(to: p(x, 10.5))
            path.addLine(to: p(x, 12.5))
        }
        return path
    }
}
