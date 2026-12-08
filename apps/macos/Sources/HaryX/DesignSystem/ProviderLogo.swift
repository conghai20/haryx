import SwiftUI

/// Each provider's mark, drawn in one colour like the text beside it: Claude's starburst, Google's
/// four-point sparkle (Gemini's), Codex's prompt (a chevron and a cursor). Geometry in a 24-unit square, the same paths Windows draws
/// (`Icon.svelte`).
struct ProviderLogo: View {
    let provider: AIProvider
    var size: CGFloat = 16

    var body: some View {
        Group {
            switch provider {
            case .claude:
                Starburst().stroke(style: stroke(2.4))
            case .google:
                Sparkle().fill()
            case .codex:
                Prompt().stroke(style: stroke(2.4))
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
