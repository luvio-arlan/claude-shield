import SwiftUI

// Shared by Claude Shield (app/Sources) and Aegis (browser/Sources): keep SwiftUI-only.

// MARK: - Aegis emblem (vector; same geometry as the app icon generator)

struct AegisEmblem: View {
    var size: CGFloat = 64

    var body: some View {
        ZStack {
            AegisShieldShape()
                .fill(LinearGradient(colors: [Color(red: 0.13, green: 0.70, blue: 0.50), Color(red: 0.03, green: 0.42, blue: 0.31)],
                                     startPoint: .top, endPoint: .bottom))
            AegisShieldShape()
                .stroke(Color.white.opacity(0.35), lineWidth: max(0.6, size * 0.012))
            AegisMeridianShape()
                .stroke(Color(red: 0.97, green: 0.97, blue: 0.94), style: StrokeStyle(lineWidth: max(1.2, size * 0.055), lineCap: .round, lineJoin: .round))
                .padding(size * 0.25)
                .offset(y: -size * 0.02)
        }
        .frame(width: size * 0.86, height: size)
        .shadow(color: Color(red: 0.03, green: 0.30, blue: 0.22).opacity(0.25), radius: size * 0.08, y: size * 0.04)
    }
}

struct AegisShieldShape: Shape {
    func path(in r: CGRect) -> Path {
        var p = Path()
        let w = r.width, h = r.height, x = r.minX, y = r.minY
        p.move(to: CGPoint(x: x + w * 0.5, y: y))
        p.addCurve(to: CGPoint(x: x + w, y: y + h * 0.16), control1: CGPoint(x: x + w * 0.72, y: y + h * 0.04), control2: CGPoint(x: x + w * 0.9, y: y + h * 0.08))
        p.addCurve(to: CGPoint(x: x + w * 0.5, y: y + h), control1: CGPoint(x: x + w * 1.0, y: y + h * 0.62), control2: CGPoint(x: x + w * 0.78, y: y + h * 0.86))
        p.addCurve(to: CGPoint(x: x, y: y + h * 0.16), control1: CGPoint(x: x + w * 0.22, y: y + h * 0.86), control2: CGPoint(x: x, y: y + h * 0.62))
        p.addCurve(to: CGPoint(x: x + w * 0.5, y: y), control1: CGPoint(x: x + w * 0.1, y: y + h * 0.08), control2: CGPoint(x: x + w * 0.28, y: y + h * 0.04))
        p.closeSubpath()
        return p
    }
}

/// A globe meridian (browser) inside the shield: an ellipse + equator.
struct AegisMeridianShape: Shape {
    func path(in r: CGRect) -> Path {
        var p = Path()
        let d = min(r.width, r.height)
        let c = CGRect(x: r.midX - d / 2, y: r.midY - d / 2, width: d, height: d)
        p.addEllipse(in: c)
        p.addEllipse(in: c.insetBy(dx: d * 0.27, dy: 0))
        p.move(to: CGPoint(x: c.minX, y: c.midY))
        p.addLine(to: CGPoint(x: c.maxX, y: c.midY))
        return p
    }
}
