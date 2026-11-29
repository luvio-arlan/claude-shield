import SwiftUI

// Shared by Claude Shield (app/Sources) and Aegis (browser/Sources): keep SwiftUI-only.

// MARK: - Aegis Brand Constants (Single Source of Truth)

enum AegisBrand {
    static let name = "Aegis"
    static let slogan = "一盾一身份，静默护航每一次访问"
    static let englishSubtitle = "Fixed Identity · Zero-Leak Native Browser"
}

// MARK: - Aegis Emblem (Faceted Emerald-Jade Shield + Precision Meridian Compass)
// Geometrically identical to scripts/aegis-icon.swift (1024px macOS app icon generator).

struct AegisEmblem: View {
    var size: CGFloat = 64

    var body: some View {
        ZStack {
            // Base emerald-jade sculpted shield
            AegisShieldShape()
                .fill(
                    LinearGradient(
                        colors: [
                            Color(red: 0.145, green: 0.745, blue: 0.525),
                            Color(red: 0.055, green: 0.505, blue: 0.365),
                            Color(red: 0.025, green: 0.355, blue: 0.265)
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )

            // Left skylight facet (precision-milled architectural plane)
            AegisLeftFacetShape()
                .fill(
                    LinearGradient(
                        colors: [Color.white.opacity(0.22), Color.white.opacity(0.03)],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )
                .clipShape(AegisShieldShape())

            // Inner chamfered hairline bevel
            AegisShieldShape()
                .insetByScale(0.915)
                .stroke(Color.white.opacity(0.24), lineWidth: max(0.6, size * 0.012))

            // Outer specular edge
            AegisShieldShape()
                .stroke(
                    LinearGradient(
                        colors: [Color.white.opacity(0.45), Color.white.opacity(0.10)],
                        startPoint: .top,
                        endPoint: .bottom
                    ),
                    lineWidth: max(0.8, size * 0.015)
                )

            // Precision meridian compass + luminous center star
            AegisCompassMarkShape()
                .stroke(
                    Color(red: 0.975, green: 0.975, blue: 0.945),
                    style: StrokeStyle(
                        lineWidth: max(1.15, size * 0.044),
                        lineCap: .round,
                        lineJoin: .round
                    )
                )
                .padding(size * 0.235)
                .offset(y: -size * 0.025)

            AegisCompassDiamondShape()
                .fill(Color(red: 0.985, green: 0.985, blue: 0.960))
                .frame(width: size * 0.21, height: size * 0.21)
                .offset(y: -size * 0.025)
                .shadow(color: Color.black.opacity(0.16), radius: size * 0.02, y: size * 0.01)
        }
        .frame(width: size * 0.88, height: size)
        .shadow(color: Color(red: 0.02, green: 0.28, blue: 0.20).opacity(0.28), radius: size * 0.09, y: size * 0.045)
    }
}

struct AegisShieldShape: Shape {
    var insetFactor: CGFloat = 1.0

    func insetByScale(_ scale: CGFloat) -> AegisShieldShape {
        AegisShieldShape(insetFactor: scale)
    }

    func path(in r: CGRect) -> Path {
        let w = r.width * insetFactor
        let h = r.height * insetFactor
        let x = r.midX - w / 2
        let y = r.midY - h / 2
        var p = Path()
        p.move(to: CGPoint(x: x + w * 0.50, y: y))
        p.addCurve(
            to: CGPoint(x: x + w * 0.98, y: y + h * 0.14),
            control1: CGPoint(x: x + w * 0.72, y: y + h * 0.02),
            control2: CGPoint(x: x + w * 0.90, y: y + h * 0.06)
        )
        p.addCurve(
            to: CGPoint(x: x + w * 0.50, y: y + h),
            control1: CGPoint(x: x + w * 1.00, y: y + h * 0.60),
            control2: CGPoint(x: x + w * 0.78, y: y + h * 0.87)
        )
        p.addCurve(
            to: CGPoint(x: x + w * 0.02, y: y + h * 0.14),
            control1: CGPoint(x: x + w * 0.22, y: y + h * 0.87),
            control2: CGPoint(x: x + w * 0.00, y: y + h * 0.60)
        )
        p.addCurve(
            to: CGPoint(x: x + w * 0.50, y: y),
            control1: CGPoint(x: x + w * 0.10, y: y + h * 0.06),
            control2: CGPoint(x: x + w * 0.28, y: y + h * 0.02)
        )
        p.closeSubpath()
        return p
    }
}

struct AegisLeftFacetShape: Shape {
    func path(in r: CGRect) -> Path {
        var p = Path()
        p.move(to: CGPoint(x: r.minX, y: r.minY))
        p.addLine(to: CGPoint(x: r.midX, y: r.minY))
        p.addLine(to: CGPoint(x: r.midX, y: r.maxY))
        p.addLine(to: CGPoint(x: r.minX, y: r.maxY))
        p.closeSubpath()
        return p
    }
}

/// Precision meridian ring + subtle cardinal ticks (fixed coordinate browsing inside the shield).
struct AegisCompassMarkShape: Shape {
    func path(in r: CGRect) -> Path {
        var p = Path()
        let d = min(r.width, r.height)
        let c = CGRect(x: r.midX - d / 2, y: r.midY - d / 2, width: d, height: d)
        p.addEllipse(in: c)
        // Subtle inner meridian arc
        p.addEllipse(in: c.insetBy(dx: d * 0.26, dy: 0))
        // Clean cardinal crosshair ticks extending from the outer ring inward
        let tick = d * 0.14
        p.move(to: CGPoint(x: c.midX, y: c.minY))
        p.addLine(to: CGPoint(x: c.midX, y: c.minY + tick))
        p.move(to: CGPoint(x: c.midX, y: c.maxY))
        p.addLine(to: CGPoint(x: c.midX, y: c.maxY - tick))
        p.move(to: CGPoint(x: c.minX, y: c.midY))
        p.addLine(to: CGPoint(x: c.minX + tick * 1.4, y: c.midY))
        p.move(to: CGPoint(x: c.maxX, y: c.midY))
        p.addLine(to: CGPoint(x: c.maxX - tick * 1.4, y: c.midY))
        return p
    }
}

/// Four-point precision compass core inside the meridian ring.
struct AegisCompassDiamondShape: Shape {
    func path(in r: CGRect) -> Path {
        var p = Path()
        let cx = r.midX, cy = r.midY
        let rx = r.width * 0.5, ry = r.height * 0.5
        let waist = 0.28
        p.move(to: CGPoint(x: cx, y: cy - ry))
        p.addQuadCurve(to: CGPoint(x: cx + rx, y: cy), control: CGPoint(x: cx + rx * waist, y: cy - ry * waist))
        p.addQuadCurve(to: CGPoint(x: cx, y: cy + ry), control: CGPoint(x: cx + rx * waist, y: cy + ry * waist))
        p.addQuadCurve(to: CGPoint(x: cx - rx, y: cy), control: CGPoint(x: cx - rx * waist, y: cy + ry * waist))
        p.addQuadCurve(to: CGPoint(x: cx, y: cy - ry), control: CGPoint(x: cx - rx * waist, y: cy - ry * waist))
        p.closeSubpath()
        return p
    }
}
