import SwiftUI

// MARK: - 6 Painterly Art Worlds Rendered in Pure Vector Canvas (Equatable + Rasterized)

struct GuardianCardArtworkLayer: View, Equatable {
    let level: Int

    var body: some View {
        Canvas { ctx, size in
            switch level {
            case 1: drawMorningMistWashi(ctx: ctx, size: size)
            case 2: drawKyotoTwilightMountains(ctx: ctx, size: size)
            case 3: drawEmeraldSilkSanctuary(ctx: ctx, size: size)
            case 4: drawObsidianKintsugiGold(ctx: ctx, size: size)
            case 5: drawClaudeDuskHorizon(ctx: ctx, size: size)
            default: drawAuroraNocturne(ctx: ctx, size: size)
            }
        }
        .drawingGroup()
    }

    /// LV.1 — Warm Washi Paper, Rising Apricot Sun & Layered Sand-Mist Dunes
    private func drawMorningMistWashi(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let sunCenter = CGPoint(x: w * 0.76, y: h * 0.42)
        let sunGrad = Gradient(colors: [
            Color(red: 0.91, green: 0.56, blue: 0.41).opacity(0.30),
            Color(red: 0.96, green: 0.76, blue: 0.62).opacity(0.14),
            Color.clear
        ])
        ctx.fill(
            Path(ellipseIn: CGRect(x: sunCenter.x - 68, y: sunCenter.y - 68, width: 136, height: 136)),
            with: .radialGradient(sunGrad, center: sunCenter, startRadius: 6, endRadius: 68)
        )
        ctx.fill(
            Path(ellipseIn: CGRect(x: sunCenter.x - 28, y: sunCenter.y - 28, width: 56, height: 56)),
            with: .color(Color(red: 0.92, green: 0.60, blue: 0.46).opacity(0.18))
        )
        fillWave(ctx: ctx, size: size, yLeft: 0.72, c1: CGPoint(x: 0.30, y: 0.54), c2: CGPoint(x: 0.66, y: 0.84), yRight: 0.62, color: Color(red: 0.85, green: 0.54, blue: 0.40).opacity(0.08))
        fillWave(ctx: ctx, size: size, yLeft: 0.84, c1: CGPoint(x: 0.28, y: 0.72), c2: CGPoint(x: 0.64, y: 0.62), yRight: 0.76, color: Color(red: 0.72, green: 0.62, blue: 0.52).opacity(0.10))
        fillWave(ctx: ctx, size: size, yLeft: 0.92, c1: CGPoint(x: 0.42, y: 0.80), c2: CGPoint(x: 0.74, y: 0.90), yRight: 0.84, color: Color(red: 0.85, green: 0.47, blue: 0.34).opacity(0.07))
    }

    /// LV.2 — Misty Kyoto Twilight Mountains & Quiet Starlight
    private func drawKyotoTwilightMountains(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let moonGlow = CGPoint(x: w * 0.80, y: h * 0.28)
        ctx.fill(
            Path(ellipseIn: CGRect(x: moonGlow.x - 90, y: moonGlow.y - 90, width: 180, height: 180)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 0.42, green: 0.88, blue: 0.86).opacity(0.24), Color.clear]),
                center: moonGlow, startRadius: 4, endRadius: 90
            )
        )
        drawStars(ctx: ctx, size: size, coords: [(0.14, 0.22), (0.32, 0.16), (0.48, 0.28), (0.58, 0.14), (0.68, 0.24), (0.88, 0.18), (0.42, 0.38)], color: Color.white.opacity(0.55))
        fillWave(ctx: ctx, size: size, yLeft: 0.68, c1: CGPoint(x: 0.26, y: 0.46), c2: CGPoint(x: 0.56, y: 0.72), yRight: 0.54, color: Color(red: 0.18, green: 0.38, blue: 0.42).opacity(0.42))
        fillWave(ctx: ctx, size: size, yLeft: 0.78, c1: CGPoint(x: 0.34, y: 0.62), c2: CGPoint(x: 0.68, y: 0.54), yRight: 0.70, color: Color(red: 0.08, green: 0.20, blue: 0.25).opacity(0.68))
        fillWave(ctx: ctx, size: size, yLeft: 0.90, c1: CGPoint(x: 0.38, y: 0.76), c2: CGPoint(x: 0.72, y: 0.86), yRight: 0.82, color: Color(red: 0.04, green: 0.10, blue: 0.14).opacity(0.75))
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.05, y: 0.76), c1: CGPoint(x: 0.32, y: 0.60), c2: CGPoint(x: 0.68, y: 0.54), p1: CGPoint(x: 1.05, y: 0.70), color: Color(red: 0.50, green: 0.92, blue: 0.88).opacity(0.24), width: 1.0)
    }

    /// LV.3 — Sculpted Emerald Jade Silk Ribbons & Dappled Sanctuary Light
    private func drawEmeraldSilkSanctuary(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let orb = CGPoint(x: w * 0.76, y: h * 0.48)
        ctx.fill(
            Path(ellipseIn: CGRect(x: orb.x - 105, y: orb.y - 105, width: 210, height: 210)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 0.25, green: 0.88, blue: 0.64).opacity(0.28), Color.clear]),
                center: orb, startRadius: 8, endRadius: 105
            )
        )
        fillRibbon(ctx: ctx, size: size, topY0: 0.82, topC1: CGPoint(x: 0.30, y: 0.32), topC2: CGPoint(x: 0.68, y: 0.64), topY1: 0.18, thickness: 0.28, colors: [Color(red: 0.24, green: 0.88, blue: 0.64).opacity(0.20), Color(red: 0.12, green: 0.62, blue: 0.45).opacity(0.03)])
        fillRibbon(ctx: ctx, size: size, topY0: 0.96, topC1: CGPoint(x: 0.36, y: 0.62), topC2: CGPoint(x: 0.72, y: 0.80), topY1: 0.46, thickness: 0.22, colors: [Color(red: 0.52, green: 0.96, blue: 0.78).opacity(0.14), Color.clear])
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.05, y: 0.82), c1: CGPoint(x: 0.30, y: 0.32), c2: CGPoint(x: 0.68, y: 0.64), p1: CGPoint(x: 1.05, y: 0.18), color: Color(red: 0.62, green: 0.98, blue: 0.84).opacity(0.28), width: 1.0)
        drawStars(ctx: ctx, size: size, coords: [(0.22, 0.24), (0.56, 0.22), (0.64, 0.76), (0.88, 0.26), (0.44, 0.82)], color: Color(red: 0.70, green: 0.98, blue: 0.86).opacity(0.45))
    }

    /// LV.4 — Obsidian Urushi Lacquer & Flowing Kintsugi Gold Rivers
    private func drawObsidianKintsugiGold(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let c1 = CGPoint(x: w * 0.76, y: h * 0.50)
        ctx.fill(
            Path(ellipseIn: CGRect(x: c1.x - 110, y: c1.y - 110, width: 220, height: 220)),
            with: .radialGradient(
                Gradient(colors: [
                    Color(red: 0.95, green: 0.74, blue: 0.36).opacity(0.22),
                    Color(red: 0.85, green: 0.47, blue: 0.34).opacity(0.08),
                    Color.clear
                ]),
                center: c1, startRadius: 6, endRadius: 110
            )
        )
        let c2 = CGPoint(x: w * 0.18, y: h * 0.20)
        ctx.fill(
            Path(ellipseIn: CGRect(x: c2.x - 95, y: c2.y - 95, width: 190, height: 190)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 0.95, green: 0.78, blue: 0.42).opacity(0.11), Color.clear]),
                center: c2, startRadius: 4, endRadius: 95
            )
        )
        fillRibbon(ctx: ctx, size: size, topY0: 0.88, topC1: CGPoint(x: 0.28, y: 0.46), topC2: CGPoint(x: 0.64, y: 0.78), topY1: 0.26, thickness: 0.22, colors: [Color(red: 0.95, green: 0.76, blue: 0.38).opacity(0.15), Color.clear])
        fillRibbon(ctx: ctx, size: size, topY0: 0.62, topC1: CGPoint(x: 0.34, y: 0.84), topC2: CGPoint(x: 0.68, y: 0.28), topY1: 0.66, thickness: 0.16, colors: [Color(red: 0.86, green: 0.49, blue: 0.34).opacity(0.11), Color.clear])
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.05, y: 0.88), c1: CGPoint(x: 0.28, y: 0.46), c2: CGPoint(x: 0.64, y: 0.78), p1: CGPoint(x: 1.05, y: 0.26), color: Color(red: 0.98, green: 0.82, blue: 0.46).opacity(0.46), width: 1.25)
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.05, y: 0.94), c1: CGPoint(x: 0.32, y: 0.56), c2: CGPoint(x: 0.68, y: 0.84), p1: CGPoint(x: 1.05, y: 0.36), color: Color(red: 0.96, green: 0.78, blue: 0.40).opacity(0.20), width: 0.8)
        drawStars(ctx: ctx, size: size, coords: [(0.26, 0.56), (0.38, 0.48), (0.50, 0.64), (0.62, 0.52), (0.72, 0.26), (0.86, 0.34), (0.58, 0.80)], color: Color(red: 0.99, green: 0.86, blue: 0.54).opacity(0.58))
    }

    /// LV.5 — Anthropic Golden-Hour Terracotta Dusk & Layered Canyon Clouds
    private func drawClaudeDuskHorizon(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let sun = CGPoint(x: w * 0.76, y: h * 0.54)
        ctx.fill(
            Path(ellipseIn: CGRect(x: sun.x - 115, y: sun.y - 115, width: 230, height: 230)),
            with: .radialGradient(
                Gradient(colors: [
                    Color(red: 1.00, green: 0.82, blue: 0.52).opacity(0.36),
                    Color(red: 0.88, green: 0.48, blue: 0.34).opacity(0.18),
                    Color.clear
                ]),
                center: sun, startRadius: 6, endRadius: 115
            )
        )
        fillWave(ctx: ctx, size: size, yLeft: 0.66, c1: CGPoint(x: 0.28, y: 0.54), c2: CGPoint(x: 0.62, y: 0.76), yRight: 0.60, color: Color(red: 0.96, green: 0.66, blue: 0.44).opacity(0.16))
        fillWave(ctx: ctx, size: size, yLeft: 0.80, c1: CGPoint(x: 0.32, y: 0.70), c2: CGPoint(x: 0.70, y: 0.66), yRight: 0.76, color: Color(red: 0.19, green: 0.09, blue: 0.09).opacity(0.54))
        fillWave(ctx: ctx, size: size, yLeft: 0.91, c1: CGPoint(x: 0.40, y: 0.82), c2: CGPoint(x: 0.74, y: 0.88), yRight: 0.85, color: Color(red: 0.10, green: 0.05, blue: 0.06).opacity(0.70))
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.05, y: 0.80), c1: CGPoint(x: 0.32, y: 0.70), c2: CGPoint(x: 0.70, y: 0.66), p1: CGPoint(x: 1.05, y: 0.76), color: Color(red: 1.0, green: 0.82, blue: 0.56).opacity(0.34), width: 1.0)
        drawStars(ctx: ctx, size: size, coords: [(0.16, 0.22), (0.36, 0.18), (0.52, 0.26), (0.64, 0.14)], color: Color(red: 1.0, green: 0.92, blue: 0.76).opacity(0.55))
    }

    /// LV.6 — Collector Cosmic Obsidian & Silky Northern Lights Aurora
    private func drawAuroraNocturne(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let p1 = CGPoint(x: w * 0.72, y: h * 0.38)
        ctx.fill(
            Path(ellipseIn: CGRect(x: p1.x - 120, y: p1.y - 100, width: 240, height: 200)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 0.24, green: 0.90, blue: 0.66).opacity(0.30), Color.clear]),
                center: p1, startRadius: 6, endRadius: 120
            )
        )
        let p2 = CGPoint(x: w * 0.32, y: h * 0.66)
        ctx.fill(
            Path(ellipseIn: CGRect(x: p2.x - 110, y: p2.y - 90, width: 220, height: 180)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 0.96, green: 0.74, blue: 0.40).opacity(0.20), Color.clear]),
                center: p2, startRadius: 6, endRadius: 110
            )
        )
        let p3 = CGPoint(x: w * 0.88, y: h * 0.78)
        ctx.fill(
            Path(ellipseIn: CGRect(x: p3.x - 95, y: p3.y - 80, width: 190, height: 160)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 0.90, green: 0.48, blue: 0.38).opacity(0.18), Color.clear]),
                center: p3, startRadius: 4, endRadius: 95
            )
        )
        fillRibbon(ctx: ctx, size: size, topY0: 0.76, topC1: CGPoint(x: 0.28, y: 0.16), topC2: CGPoint(x: 0.66, y: 0.56), topY1: 0.12, thickness: 0.28, colors: [Color(red: 0.26, green: 0.92, blue: 0.68).opacity(0.24), Color.clear])
        fillRibbon(ctx: ctx, size: size, topY0: 0.94, topC1: CGPoint(x: 0.34, y: 0.52), topC2: CGPoint(x: 0.70, y: 0.72), topY1: 0.34, thickness: 0.24, colors: [Color(red: 0.98, green: 0.78, blue: 0.42).opacity(0.18), Color.clear])
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.05, y: 0.76), c1: CGPoint(x: 0.28, y: 0.16), c2: CGPoint(x: 0.66, y: 0.56), p1: CGPoint(x: 1.05, y: 0.12), color: Color(red: 0.58, green: 0.98, blue: 0.84).opacity(0.42), width: 1.1)
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.05, y: 0.94), c1: CGPoint(x: 0.34, y: 0.52), c2: CGPoint(x: 0.70, y: 0.72), p1: CGPoint(x: 1.05, y: 0.34), color: Color(red: 0.99, green: 0.84, blue: 0.52).opacity(0.32), width: 0.9)
        drawStars(ctx: ctx, size: size, coords: [(0.12, 0.28), (0.44, 0.16), (0.38, 0.24), (0.50, 0.12), (0.60, 0.26), (0.72, 0.16), (0.86, 0.24), (0.54, 0.74), (0.66, 0.82), (0.90, 0.76)], color: Color.white.opacity(0.68))
    }

    // MARK: - Painterly Primitives

    private func fillWave(ctx: GraphicsContext, size: CGSize, yLeft: CGFloat, c1: CGPoint, c2: CGPoint, yRight: CGFloat, color: Color) {
        let w = size.width, h = size.height
        var p = Path()
        p.move(to: CGPoint(x: -4, y: h * yLeft))
        p.addCurve(
            to: CGPoint(x: w + 4, y: h * yRight),
            control1: CGPoint(x: w * c1.x, y: h * c1.y),
            control2: CGPoint(x: w * c2.x, y: h * c2.y)
        )
        p.addLine(to: CGPoint(x: w + 4, y: h + 4))
        p.addLine(to: CGPoint(x: -4, y: h + 4))
        p.closeSubpath()
        ctx.fill(p, with: .color(color))
    }

    private func fillRibbon(
        ctx: GraphicsContext,
        size: CGSize,
        topY0: CGFloat,
        topC1: CGPoint,
        topC2: CGPoint,
        topY1: CGFloat,
        thickness: CGFloat,
        colors: [Color]
    ) {
        let w = size.width, h = size.height
        var p = Path()
        p.move(to: CGPoint(x: -6, y: h * topY0))
        p.addCurve(
            to: CGPoint(x: w + 6, y: h * topY1),
            control1: CGPoint(x: w * topC1.x, y: h * topC1.y),
            control2: CGPoint(x: w * topC2.x, y: h * topC2.y)
        )
        p.addLine(to: CGPoint(x: w + 6, y: h * (topY1 + thickness)))
        p.addCurve(
            to: CGPoint(x: -6, y: h * (topY0 + thickness)),
            control1: CGPoint(x: w * topC2.x, y: h * (topC2.y + thickness)),
            control2: CGPoint(x: w * topC1.x, y: h * (topC1.y + thickness))
        )
        p.closeSubpath()
        ctx.fill(
            p,
            with: .linearGradient(
                Gradient(colors: colors),
                startPoint: CGPoint(x: w * 0.5, y: 0),
                endPoint: CGPoint(x: w * 0.5, y: h)
            )
        )
    }

    private func strokeSilkCurve(
        ctx: GraphicsContext,
        size: CGSize,
        p0: CGPoint,
        c1: CGPoint,
        c2: CGPoint,
        p1: CGPoint,
        color: Color,
        width: CGFloat
    ) {
        let w = size.width, h = size.height
        var path = Path()
        path.move(to: CGPoint(x: w * p0.x, y: h * p0.y))
        path.addCurve(
            to: CGPoint(x: w * p1.x, y: h * p1.y),
            control1: CGPoint(x: w * c1.x, y: h * c1.y),
            control2: CGPoint(x: w * c2.x, y: h * c2.y)
        )
        ctx.stroke(path, with: .color(color), style: StrokeStyle(lineWidth: width, lineCap: .round))
    }

    private func drawStars(ctx: GraphicsContext, size: CGSize, coords: [(CGFloat, CGFloat)], color: Color) {
        for (i, pt) in coords.enumerated() {
            let r: CGFloat = (i % 3 == 0) ? 1.5 : 1.0
            let cx = size.width * pt.0
            let cy = size.height * pt.1
            ctx.fill(Path(ellipseIn: CGRect(x: cx - r, y: cy - r, width: r * 2, height: r * 2)), with: .color(color))
        }
    }
}
