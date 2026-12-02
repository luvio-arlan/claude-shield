import SwiftUI

// MARK: - 九品宋韵矢量卡面场景 (LV.1–LV.9 Pure Vector SwiftUI Canvas)

public struct MobileGuardianSceneLayer: View, Equatable {
    public let level: Int

    public init(level: Int) {
        self.level = level
    }

    public var body: some View {
        Canvas { ctx, size in
            switch level {
            case 1: drawDingWhitePorcelain(ctx: ctx, size: size)
            case 2: drawMiMountainsInRain(ctx: ctx, size: size)
            case 3: drawGushanPlumShadow(ctx: ctx, size: size)
            case 4: drawRuCeladonSky(ctx: ctx, size: size)
            case 5: drawJianYohenBowl(ctx: ctx, size: size)
            case 6: drawTravelersAmidStreams(ctx: ctx, size: size)
            case 7: drawRedCliffMoonNight(ctx: ctx, size: size)
            case 8: drawThousandLiBlueGreen(ctx: ctx, size: size)
            default: drawAuspiciousCranes(ctx: ctx, size: size)
            }
        }
        .drawingGroup()
    }

    private func drawDingWhitePorcelain(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let glow = CGPoint(x: w * 0.78, y: h * 0.54)
        ctx.fill(
            Path(ellipseIn: CGRect(x: glow.x - h * 0.52, y: glow.y - h * 0.52, width: h * 1.04, height: h * 1.04)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 1.0, green: 0.78, blue: 0.48).opacity(0.32), Color(red: 0.98, green: 0.86, blue: 0.66).opacity(0.11), .clear]),
                center: glow, startRadius: 2, endRadius: h * 0.52
            )
        )
        let base = CGPoint(x: w * 0.80, y: h * 1.08)
        let incise = Color(red: 0.62, green: 0.52, blue: 0.38).opacity(0.17)
        for i in 0..<9 {
            let a = (-150.0 + Double(i) * 15.0) * .pi / 180
            let len = h * (0.78 + 0.10 * CGFloat(i % 2))
            let tip = CGPoint(x: base.x + CGFloat(cos(a)) * len, y: base.y + CGFloat(sin(a)) * len)
            var petal = Path()
            petal.move(to: base)
            petal.addQuadCurve(to: tip, control: CGPoint(x: base.x + CGFloat(cos(a - 0.20)) * len * 0.7, y: base.y + CGFloat(sin(a - 0.20)) * len * 0.7))
            petal.addQuadCurve(to: base, control: CGPoint(x: base.x + CGFloat(cos(a + 0.20)) * len * 0.7, y: base.y + CGFloat(sin(a + 0.20)) * len * 0.7))
            ctx.stroke(petal, with: .color(incise), lineWidth: 0.9)
        }
        strokeSilk(ctx, size, CGPoint(x: -0.02, y: 0.80), CGPoint(x: 0.16, y: 0.72), CGPoint(x: 0.30, y: 0.90), CGPoint(x: 0.48, y: 0.80), incise, 0.9)
        strokeSilk(ctx, size, CGPoint(x: -0.02, y: 0.88), CGPoint(x: 0.18, y: 0.80), CGPoint(x: 0.32, y: 0.98), CGPoint(x: 0.52, y: 0.88), incise.opacity(0.8), 0.8)
        let rim = Path(roundedRect: CGRect(x: 4.5, y: 4.5, width: w - 9, height: h - 9), cornerRadius: 14, style: .continuous)
        ctx.stroke(rim, with: .color(Color(red: 0.72, green: 0.54, blue: 0.30).opacity(0.42)), lineWidth: 1.2)
        let inner = Path(roundedRect: CGRect(x: 7.5, y: 7.5, width: w - 15, height: h - 15), cornerRadius: 12, style: .continuous)
        ctx.stroke(inner, with: .color(Color(red: 0.72, green: 0.54, blue: 0.30).opacity(0.14)), lineWidth: 0.6)
    }

    private func drawMiMountainsInRain(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        fillBumps(ctx, size, baseY: 0.70, bumps: [(0.08, 0.30, 0.30), (0.34, 0.34, 0.40), (0.62, 0.30, 0.46), (0.88, 0.34, 0.36)], color: Color(red: 0.55, green: 0.62, blue: 0.66).opacity(0.16))
        ctx.fill(
            Path(CGRect(x: 0, y: h * 0.52, width: w, height: h * 0.20)),
            with: .linearGradient(Gradient(colors: [.clear, Color.white.opacity(0.08), .clear]), startPoint: CGPoint(x: 0, y: h * 0.52), endPoint: CGPoint(x: 0, y: h * 0.72))
        )
        let near: [(CGFloat, CGFloat, CGFloat)] = [(0.20, 0.40, 0.24), (0.52, 0.32, 0.32), (0.80, 0.40, 0.40), (1.04, 0.30, 0.28)]
        fillBumps(ctx, size, baseY: 1.02, bumps: near, color: Color(red: 0.05, green: 0.06, blue: 0.08).opacity(0.55))
        var rng = MobileGuardianSeededRNG(seed: 2)
        for (cx, bw, bh) in near {
            for _ in 0..<24 {
                let t = rng.next() * 2 - 1
                let x = w * (cx + t * bw * 0.42)
                let ridge = h * (1.02 - bh * CGFloat(sqrt(max(0, 1 - Double(t * t)))))
                let y = ridge + h * rng.next() * 0.14
                ctx.fill(Path(ellipseIn: CGRect(x: x - 2.2, y: y - 0.9, width: 4.4, height: 1.8)), with: .color(Color.black.opacity(0.22 + 0.25 * rng.next())))
            }
        }
        for _ in 0..<42 {
            let x = w * (rng.next() * 1.2 - 0.1)
            let y = h * rng.next()
            var p = Path()
            p.move(to: CGPoint(x: x, y: y))
            p.addLine(to: CGPoint(x: x - 3.5, y: y + 11))
            ctx.stroke(p, with: .color(Color.white.opacity(0.05 + 0.07 * rng.next())), lineWidth: 0.6)
        }
    }

    private func drawGushanPlumShadow(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        var y: CGFloat = 2
        while y < h {
            ctx.fill(Path(CGRect(x: 0, y: y, width: w, height: 0.5)), with: .color(Color(red: 0.50, green: 0.38, blue: 0.24).opacity(0.035)))
            y += 3
        }
        let moon = CGPoint(x: w * 0.66, y: h * 0.20)
        ctx.fill(Path(ellipseIn: CGRect(x: moon.x - h * 0.12, y: moon.y - h * 0.12, width: h * 0.24, height: h * 0.24)), with: .color(Color.white.opacity(0.55)))
        let ink = Color(red: 0.20, green: 0.16, blue: 0.14)
        strokeSilk(ctx, size, CGPoint(x: 1.03, y: 0.30), CGPoint(x: 0.88, y: 0.22), CGPoint(x: 0.74, y: 0.40), CGPoint(x: 0.56, y: 0.34), ink.opacity(0.72), 3.2)
        strokeSilk(ctx, size, CGPoint(x: 0.76, y: 0.32), CGPoint(x: 0.73, y: 0.24), CGPoint(x: 0.70, y: 0.20), CGPoint(x: 0.68, y: 0.14), ink.opacity(0.62), 1.6)
        strokeSilk(ctx, size, CGPoint(x: 0.92, y: 0.25), CGPoint(x: 0.94, y: 0.36), CGPoint(x: 0.97, y: 0.44), CGPoint(x: 1.0, y: 0.50), ink.opacity(0.58), 1.4)
        strokeSilk(ctx, size, CGPoint(x: 0.60, y: 0.35), CGPoint(x: 0.56, y: 0.40), CGPoint(x: 0.53, y: 0.42), CGPoint(x: 0.50, y: 0.46), ink.opacity(0.50), 1.0)
        let red: [(CGFloat, CGFloat)] = [(0.66, 0.33), (0.68, 0.15), (0.84, 0.27), (0.95, 0.38), (0.51, 0.45), (0.99, 0.48)]
        let white: [(CGFloat, CGFloat)] = [(0.73, 0.36), (0.71, 0.22), (0.92, 0.29)]
        for (i, pt) in red.enumerated() {
            drawBlossom(ctx, at: CGPoint(x: w * pt.0, y: h * pt.1), r: i % 2 == 0 ? 3.0 : 2.4, fill: Color(red: 0.80, green: 0.18, blue: 0.24).opacity(0.86), outline: nil)
        }
        for pt in white {
            drawBlossom(ctx, at: CGPoint(x: w * pt.0, y: h * pt.1), r: 2.6, fill: Color.white.opacity(0.9), outline: ink.opacity(0.45))
        }
        strokeSilk(ctx, size, CGPoint(x: 0.40, y: 0.78), CGPoint(x: 0.58, y: 0.76), CGPoint(x: 0.78, y: 0.80), CGPoint(x: 1.02, y: 0.77), ink.opacity(0.10), 0.8)
    }

    private func drawRuCeladonSky(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let light = CGPoint(x: w * 0.84, y: h * 0.06)
        ctx.fill(
            Path(ellipseIn: CGRect(x: light.x - h * 0.72, y: light.y - h * 0.72, width: h * 1.44, height: h * 1.44)),
            with: .radialGradient(Gradient(colors: [Color.white.opacity(0.60), Color.white.opacity(0.16), .clear]), center: light, startRadius: 2, endRadius: h * 0.72)
        )
        var rng = MobileGuardianSeededRNG(seed: 4)
        for i in 0..<28 {
            var p = Path()
            var pt = CGPoint(x: w * rng.next(), y: h * rng.next())
            p.move(to: pt)
            var ang = Double(rng.next()) * Double.pi * 2
            for _ in 0..<(3 + i % 3) {
                ang += Double(rng.next() - 0.5) * 1.6
                let len = 9 + rng.next() * 20
                pt = CGPoint(x: pt.x + CGFloat(cos(ang)) * len, y: pt.y + CGFloat(sin(ang)) * len)
                p.addLine(to: pt)
            }
            let gold = i % 4 == 0
            let tone = gold ? Color(red: 0.62, green: 0.54, blue: 0.36).opacity(0.22) : Color(red: 0.24, green: 0.40, blue: 0.42).opacity(0.13)
            ctx.stroke(p, with: .color(tone), lineWidth: gold ? 0.8 : 0.55)
        }
    }

    private func drawJianYohenBowl(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let c = CGPoint(x: w * 0.76, y: h * 0.54)
        let r = h * 0.62
        ctx.fill(Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2)), with: .radialGradient(Gradient(colors: [Color(red: 0.06, green: 0.08, blue: 0.14), Color(red: 0.03, green: 0.03, blue: 0.05)]), center: c, startRadius: 0, endRadius: r))
        ctx.stroke(Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2)), with: .color(Color(red: 0.52, green: 0.34, blue: 0.18).opacity(0.45)), lineWidth: 2.2)
        var rng = MobileGuardianSeededRNG(seed: 5)
        for _ in 0..<64 {
            let a = Double(rng.next()) * .pi * 2
            let r0 = r * (0.55 + rng.next() * 0.25)
            var p = Path()
            p.move(to: CGPoint(x: c.x + CGFloat(cos(a)) * r0, y: c.y + CGFloat(sin(a)) * r0))
            p.addLine(to: CGPoint(x: c.x + CGFloat(cos(a)) * (r - 2), y: c.y + CGFloat(sin(a)) * (r - 2)))
            ctx.stroke(p, with: .color(Color(red: 0.66, green: 0.46, blue: 0.26).opacity(0.10)), lineWidth: 0.6)
        }
        let halos: [Color] = [
            Color(red: 0.30, green: 0.70, blue: 1.0), Color(red: 0.62, green: 0.46, blue: 0.98),
            Color(red: 0.26, green: 0.88, blue: 0.86), Color(red: 0.44, green: 0.58, blue: 1.0),
        ]
        var sRng = MobileGuardianSeededRNG(seed: 55)
        for i in 0..<24 {
            let a = Double(sRng.next()) * .pi * 2
            let d = r * 0.78 * CGFloat(sqrt(Double(sRng.next())))
            let p = CGPoint(x: c.x + CGFloat(cos(a)) * d, y: c.y + CGFloat(sin(a)) * d)
            let sr = 3.0 + sRng.next() * 5.5
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - sr, y: p.y - sr, width: sr * 2, height: sr * 2)), with: .radialGradient(Gradient(colors: [halos[i % 4].opacity(0.55), halos[(i + 1) % 4].opacity(0.18), .clear]), center: p, startRadius: sr * 0.3, endRadius: sr))
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - sr * 0.38, y: p.y - sr * 0.30, width: sr * 0.76, height: sr * 0.60)), with: .color(Color.black.opacity(0.75)))
        }
    }

    private func drawTravelersAmidStreams(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        var peak = Path()
        peak.move(to: CGPoint(x: w * 0.36, y: h + 4))
        peak.addCurve(to: CGPoint(x: w * 0.60, y: h * 0.26), control1: CGPoint(x: w * 0.46, y: h * 0.72), control2: CGPoint(x: w * 0.50, y: h * 0.28))
        peak.addCurve(to: CGPoint(x: w * 0.92, y: h * 0.30), control1: CGPoint(x: w * 0.70, y: h * 0.19), control2: CGPoint(x: w * 0.83, y: h * 0.20))
        peak.addCurve(to: CGPoint(x: w + 4, y: h * 0.60), control1: CGPoint(x: w * 0.98, y: h * 0.26), control2: CGPoint(x: w * 0.98, y: h * 0.44))
        peak.addLine(to: CGPoint(x: w + 4, y: h + 4))
        peak.closeSubpath()
        ctx.fill(peak, with: .linearGradient(Gradient(colors: [Color(red: 0.13, green: 0.10, blue: 0.07).opacity(0.92), Color(red: 0.20, green: 0.15, blue: 0.10).opacity(0.70)]), startPoint: CGPoint(x: 0, y: h * 0.1), endPoint: CGPoint(x: 0, y: h)))
        var rng = MobileGuardianSeededRNG(seed: 6)
        var placed = 0, tries = 0
        while placed < 180 && tries < 900 {
            tries += 1
            let p = CGPoint(x: w * (0.38 + rng.next() * 0.62), y: h * (0.22 + rng.next() * 0.76))
            guard peak.contains(p) else { continue }
            let r = 0.5 + rng.next() * 0.6
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - r, y: p.y - r * 1.3, width: r * 2, height: r * 2.6)), with: .color(Color(red: 0.62, green: 0.50, blue: 0.34).opacity(0.18 + 0.16 * rng.next())))
            placed += 1
        }
        strokeSilk(ctx, size, CGPoint(x: 0.86, y: 0.38), CGPoint(x: 0.865, y: 0.42), CGPoint(x: 0.858, y: 0.52), CGPoint(x: 0.862, y: 0.64), Color.white.opacity(0.42), 1.3)
        ctx.fill(Path(CGRect(x: 0, y: h * 0.62, width: w, height: h * 0.16)), with: .linearGradient(Gradient(colors: [.clear, Color(red: 0.95, green: 0.88, blue: 0.72).opacity(0.13), .clear]), startPoint: CGPoint(x: 0, y: h * 0.62), endPoint: CGPoint(x: 0, y: h * 0.78)))
    }

    private func drawRedCliffMoonNight(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let moon = CGPoint(x: w * 0.74, y: h * 0.21)
        let mr = h * 0.095
        ctx.fill(Path(ellipseIn: CGRect(x: moon.x - h * 0.36, y: moon.y - h * 0.36, width: h * 0.72, height: h * 0.72)), with: .radialGradient(Gradient(colors: [Color(red: 1.0, green: 0.92, blue: 0.74).opacity(0.24), .clear]), center: moon, startRadius: mr, endRadius: h * 0.36))
        ctx.fill(Path(ellipseIn: CGRect(x: moon.x - mr, y: moon.y - mr, width: mr * 2, height: mr * 2)), with: .color(Color(red: 0.99, green: 0.95, blue: 0.83).opacity(0.94)))
        var cliff = Path()
        cliff.move(to: CGPoint(x: w * 0.86, y: h + 4))
        for (x, y) in [(0.87, 0.62), (0.90, 0.50), (0.93, 0.54), (0.95, 0.36), (0.98, 0.40), (1.02, 0.26)] as [(CGFloat, CGFloat)] {
            cliff.addLine(to: CGPoint(x: w * x, y: h * y))
        }
        cliff.addLine(to: CGPoint(x: w + 4, y: h + 4))
        cliff.closeSubpath()
        ctx.fill(cliff, with: .linearGradient(Gradient(colors: [Color(red: 0.62, green: 0.18, blue: 0.13), Color(red: 0.28, green: 0.07, blue: 0.07)]), startPoint: CGPoint(x: 0, y: h * 0.3), endPoint: CGPoint(x: 0, y: h)))
        for row in 0..<5 {
            let y0 = h * (0.66 + CGFloat(row) * 0.075)
            var p = Path()
            p.move(to: CGPoint(x: -4, y: y0))
            var x: CGFloat = -4
            while x < w * 0.88 {
                let seg: CGFloat = 16 + CGFloat(row) * 2
                p.addQuadCurve(to: CGPoint(x: x + seg, y: y0), control: CGPoint(x: x + seg * 0.5, y: y0 - 4.5))
                x += seg
            }
            ctx.stroke(p, with: .color(Color(red: 0.80, green: 0.86, blue: 0.96).opacity(0.10 + CGFloat(row) * 0.03)), lineWidth: 0.7)
        }
        let b = CGPoint(x: w * 0.56, y: h * 0.70)
        var hull = Path()
        hull.move(to: CGPoint(x: b.x - 11, y: b.y))
        hull.addQuadCurve(to: CGPoint(x: b.x + 11, y: b.y - 1), control: CGPoint(x: b.x, y: b.y + 5))
        hull.closeSubpath()
        ctx.fill(hull, with: .color(Color.black.opacity(0.72)))
        ctx.fill(Path(ellipseIn: CGRect(x: b.x + 4, y: b.y - 5, width: 2.2, height: 2.2)), with: .color(Color(red: 1.0, green: 0.78, blue: 0.40).opacity(0.9)))
    }

    private func drawThousandLiBlueGreen(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let mineral = Gradient(colors: [
            Color(red: 0.34, green: 0.78, blue: 0.62),
            Color(red: 0.14, green: 0.44, blue: 0.62),
            Color(red: 0.58, green: 0.38, blue: 0.20),
        ])
        let far: [(CGFloat, CGFloat, CGFloat)] = [(0.10, 0.62, 0.12), (0.30, 0.56, 0.10), (0.48, 0.60, 0.12)]
        let near: [(CGFloat, CGFloat, CGFloat)] = [(0.56, 0.40, 0.14), (0.72, 0.18, 0.16), (0.86, 0.30, 0.12), (1.00, 0.22, 0.12)]
        for (layer, opacity) in [(far, 0.45), (near, 0.92)] {
            for (cx, top, bw) in layer {
                var p = Path()
                p.move(to: CGPoint(x: w * (cx - bw * 1.6), y: h * 0.86))
                p.addCurve(to: CGPoint(x: w * cx, y: h * top), control1: CGPoint(x: w * (cx - bw * 0.9), y: h * 0.70), control2: CGPoint(x: w * (cx - bw * 0.4), y: h * top))
                p.addCurve(to: CGPoint(x: w * (cx + bw * 1.6), y: h * 0.86), control1: CGPoint(x: w * (cx + bw * 0.4), y: h * top), control2: CGPoint(x: w * (cx + bw * 0.9), y: h * 0.70))
                p.closeSubpath()
                ctx.fill(p, with: .linearGradient(mineral, startPoint: CGPoint(x: 0, y: h * top), endPoint: CGPoint(x: 0, y: h * 0.86)))
                ctx.fill(p, with: .color(Color(red: 0.04, green: 0.16, blue: 0.24).opacity(1 - opacity)))
            }
        }
        ctx.fill(Path(CGRect(x: 0, y: h * 0.84, width: w, height: h * 0.16)), with: .color(Color(red: 0.10, green: 0.32, blue: 0.40).opacity(0.85)))
        var rng = MobileGuardianSeededRNG(seed: 8)
        for _ in 0..<16 {
            let x = w * (0.40 + rng.next() * 0.60)
            let y = h * (0.16 + rng.next() * 0.66)
            ctx.fill(Path(ellipseIn: CGRect(x: x - 0.9, y: y - 0.9, width: 1.8, height: 1.8)), with: .color(Color(red: 0.98, green: 0.84, blue: 0.48).opacity(0.55)))
        }
    }

    private func drawAuspiciousCranes(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        for (cx, cy, s) in [(0.10, 0.92, 1.0), (0.32, 0.98, 0.8), (0.94, 0.70, 0.9)] as [(CGFloat, CGFloat, CGFloat)] {
            let c = CGPoint(x: w * cx, y: h * cy)
            for (dx, dy, r) in [(-14.0, 2.0, 9.0), (0.0, -4.0, 12.0), (15.0, 1.0, 9.0)] as [(CGFloat, CGFloat, CGFloat)] {
                ctx.fill(Path(ellipseIn: CGRect(x: c.x + dx * s - r * s, y: c.y + dy * s - r * s, width: r * 2 * s, height: r * 2 * s)), with: .color(Color.white.opacity(0.16)))
            }
        }
        var roof = Path()
        roof.move(to: CGPoint(x: w * 0.50, y: h + 4))
        roof.addLine(to: CGPoint(x: w * 0.50, y: h * 0.98))
        roof.addQuadCurve(to: CGPoint(x: w * 0.60, y: h * 0.95), control: CGPoint(x: w * 0.57, y: h * 0.97))
        roof.addLine(to: CGPoint(x: w * 0.92, y: h * 0.95))
        roof.addQuadCurve(to: CGPoint(x: w * 1.02, y: h * 0.98), control: CGPoint(x: w * 0.95, y: h * 0.97))
        roof.addLine(to: CGPoint(x: w + 4, y: h + 4))
        roof.closeSubpath()
        ctx.fill(roof, with: .color(Color(red: 0.04, green: 0.12, blue: 0.17).opacity(0.86)))
        ctx.fill(Path(CGRect(x: w * 0.60, y: h * 0.945, width: w * 0.32, height: 1.4)), with: .color(Color(red: 0.98, green: 0.84, blue: 0.48).opacity(0.75)))
        let cranes: [(CGFloat, CGFloat, CGFloat)] = [
            (0.56, 0.26, 1.0), (0.66, 0.20, 0.8), (0.76, 0.27, 1.1),
            (0.88, 0.22, 0.8), (0.60, 0.40, 0.7), (0.70, 0.50, 0.65),
        ]
        for (i, (cx, cy, s)) in cranes.enumerated() {
            drawCrane(ctx, at: CGPoint(x: w * cx, y: h * cy), scale: s, flip: i % 3 == 1)
        }
        let rim = Path(roundedRect: CGRect(x: 4.5, y: 4.5, width: w - 9, height: h - 9), cornerRadius: 14, style: .continuous)
        ctx.stroke(rim, with: .color(Color(red: 0.98, green: 0.84, blue: 0.48).opacity(0.50)), lineWidth: 1.0)
    }

    private func drawCrane(_ ctx: GraphicsContext, at c: CGPoint, scale s: CGFloat, flip: Bool) {
        let d: CGFloat = flip ? -1 : 1
        var wings = Path()
        wings.move(to: CGPoint(x: c.x - 9 * s, y: c.y - 4 * s))
        wings.addQuadCurve(to: c, control: CGPoint(x: c.x - 4 * s, y: c.y - 5 * s))
        wings.addQuadCurve(to: CGPoint(x: c.x + 9 * s, y: c.y - 5 * s), control: CGPoint(x: c.x + 4 * s, y: c.y - 6 * s))
        ctx.stroke(wings, with: .color(Color.white.opacity(0.92)), style: StrokeStyle(lineWidth: 1.6 * s, lineCap: .round))
        var neck = Path()
        neck.move(to: c)
        neck.addLine(to: CGPoint(x: c.x + 6 * s * d, y: c.y + 1 * s))
        ctx.stroke(neck, with: .color(Color.white.opacity(0.85)), lineWidth: 0.9 * s)
        ctx.fill(Path(ellipseIn: CGRect(x: c.x + 6 * s * d - 1.1 * s, y: c.y + 1 * s - 1.1 * s, width: 2.2 * s, height: 2.2 * s)), with: .color(Color(red: 0.86, green: 0.18, blue: 0.16)))
    }

    private func strokeSilk(_ ctx: GraphicsContext, _ size: CGSize, _ p0: CGPoint, _ c1: CGPoint, _ c2: CGPoint, _ p1: CGPoint, _ color: Color, _ width: CGFloat) {
        let w = size.width, h = size.height
        var path = Path()
        path.move(to: CGPoint(x: w * p0.x, y: h * p0.y))
        path.addCurve(to: CGPoint(x: w * p1.x, y: h * p1.y), control1: CGPoint(x: w * c1.x, y: h * c1.y), control2: CGPoint(x: w * c2.x, y: h * c2.y))
        ctx.stroke(path, with: .color(color), style: StrokeStyle(lineWidth: width, lineCap: .round))
    }

    private func fillBumps(_ ctx: GraphicsContext, _ size: CGSize, baseY: CGFloat, bumps: [(CGFloat, CGFloat, CGFloat)], color: Color) {
        let w = size.width, h = size.height
        for (cx, bw, bh) in bumps {
            var p = Path()
            p.move(to: CGPoint(x: w * (cx - bw), y: h * baseY))
            p.addCurve(to: CGPoint(x: w * (cx + bw), y: h * baseY), control1: CGPoint(x: w * (cx - bw * 0.7), y: h * (baseY - bh * 1.33)), control2: CGPoint(x: w * (cx + bw * 0.7), y: h * (baseY - bh * 1.33)))
            p.addLine(to: CGPoint(x: w * (cx + bw), y: h + 4))
            p.addLine(to: CGPoint(x: w * (cx - bw), y: h + 4))
            p.closeSubpath()
            ctx.fill(p, with: .color(color))
        }
    }

    private func drawBlossom(_ ctx: GraphicsContext, at c: CGPoint, r: CGFloat, fill: Color, outline: Color?) {
        for k in 0..<5 {
            let a = Double(k) * 2 * .pi / 5 - .pi / 2
            let pc = CGPoint(x: c.x + CGFloat(cos(a)) * r * 0.62, y: c.y + CGFloat(sin(a)) * r * 0.62)
            let petal = Path(ellipseIn: CGRect(x: pc.x - r * 0.52, y: pc.y - r * 0.52, width: r * 1.04, height: r * 1.04))
            ctx.fill(petal, with: .color(fill))
            if let outline { ctx.stroke(petal, with: .color(outline), lineWidth: 0.5) }
        }
        ctx.fill(Path(ellipseIn: CGRect(x: c.x - r * 0.24, y: c.y - r * 0.24, width: r * 0.48, height: r * 0.48)), with: .color(Color(red: 0.96, green: 0.78, blue: 0.30)))
    }
}

struct MobileGuardianSeededRNG {
    private var state: UInt64

    init(seed: UInt64) { state = seed &* 0x9E37_79B9_7F4A_7C15 &+ 1 }

    mutating func next() -> CGFloat {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return CGFloat((state >> 33) % 10_000) / 10_000
    }
}
