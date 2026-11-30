import SwiftUI

// MARK: - 九品宋韵卡面 · Pure Vector Canvas Scenes (Equatable + Rasterized)
//
// 初境 守一隅：定窑月白 · 米家烟雨 · 孤山疏影
// 中境 御八方：汝窑天青 · 建窑曜变 · 溪山行旅
// 上境 镇山河：赤壁夜游 · 千里青绿 · 瑞鹤祥云
// Scenes 6–9 live in ClawdGuardianArtworkScenes.swift.

struct GuardianCardArtworkLayer: View, Equatable {
    let level: Int

    var body: some View {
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

    /// LV.1 定窑月白 — 牙白瓷面、刻花莲瓣、一盏暖烛，四周一圈金扣芒口
    private func drawDingWhitePorcelain(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let glow = CGPoint(x: w * 0.78, y: h * 0.54)
        ctx.fill(
            Path(ellipseIn: CGRect(x: glow.x - h * 0.52, y: glow.y - h * 0.52, width: h * 1.04, height: h * 1.04)),
            with: .radialGradient(
                Gradient(colors: [Color(red: 1.0, green: 0.78, blue: 0.48).opacity(0.30), Color(red: 0.98, green: 0.86, blue: 0.66).opacity(0.10), .clear]),
                center: glow, startRadius: 2, endRadius: h * 0.52
            )
        )
        // 刻花莲瓣：自底部一点向上舒展
        let base = CGPoint(x: w * 0.80, y: h * 1.08)
        let incise = Color(red: 0.62, green: 0.52, blue: 0.38).opacity(0.17)
        for i in 0..<9 {
            let a = (-150.0 + Double(i) * 15.0) * Double.pi / 180
            let len = h * (0.78 + 0.10 * CGFloat(i % 2))
            let tip = CGPoint(x: base.x + CGFloat(cos(a)) * len, y: base.y + CGFloat(sin(a)) * len)
            let side = CGFloat(0.20)
            var petal = Path()
            petal.move(to: base)
            petal.addQuadCurve(to: tip, control: CGPoint(x: base.x + CGFloat(cos(a - side)) * len * 0.7, y: base.y + CGFloat(sin(a - side)) * len * 0.7))
            petal.addQuadCurve(to: base, control: CGPoint(x: base.x + CGFloat(cos(a + side)) * len * 0.7, y: base.y + CGFloat(sin(a + side)) * len * 0.7))
            ctx.stroke(petal, with: .color(incise), lineWidth: 0.9)
        }
        // 印花水波
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.02, y: 0.80), c1: CGPoint(x: 0.16, y: 0.72), c2: CGPoint(x: 0.30, y: 0.90), p1: CGPoint(x: 0.48, y: 0.80), color: incise, width: 0.9)
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.02, y: 0.88), c1: CGPoint(x: 0.18, y: 0.80), c2: CGPoint(x: 0.32, y: 0.98), p1: CGPoint(x: 0.52, y: 0.88), color: incise.opacity(0.8), width: 0.8)
        // 金扣芒口
        let rim = Path(roundedRect: CGRect(x: 4.5, y: 4.5, width: w - 9, height: h - 9), cornerRadius: 14, style: .continuous)
        ctx.stroke(rim, with: .color(Color(red: 0.72, green: 0.54, blue: 0.30).opacity(0.42)), lineWidth: 1.2)
        let inner = Path(roundedRect: CGRect(x: 7.5, y: 7.5, width: w - 15, height: h - 15), cornerRadius: 12, style: .continuous)
        ctx.stroke(inner, with: .color(Color(red: 0.72, green: 0.54, blue: 0.30).opacity(0.14)), lineWidth: 0.6)
    }

    /// LV.2 米家烟雨 — 米点皴云山、山间留白云气、斜风细雨
    private func drawMiMountainsInRain(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        fillBumps(ctx: ctx, size: size, baseY: 0.70, bumps: [(0.08, 0.30, 0.30), (0.34, 0.34, 0.40), (0.62, 0.30, 0.46), (0.88, 0.34, 0.36)], color: Color(red: 0.55, green: 0.62, blue: 0.66).opacity(0.16))
        ctx.fill(
            Path(CGRect(x: 0, y: h * 0.52, width: w, height: h * 0.20)),
            with: .linearGradient(Gradient(colors: [.clear, Color.white.opacity(0.07), .clear]), startPoint: CGPoint(x: 0, y: h * 0.52), endPoint: CGPoint(x: 0, y: h * 0.72))
        )
        let near: [(CGFloat, CGFloat, CGFloat)] = [(0.20, 0.40, 0.24), (0.52, 0.32, 0.32), (0.80, 0.40, 0.40), (1.04, 0.30, 0.28)]
        fillBumps(ctx: ctx, size: size, baseY: 1.02, bumps: near, color: Color(red: 0.05, green: 0.06, blue: 0.08).opacity(0.55))
        // 米点：沿山脊横落的墨点
        var rng = GuardianSeededRNG(seed: 2)
        for (cx, bw, bh) in near {
            for _ in 0..<26 {
                let t = rng.next() * 2 - 1
                let x = w * (cx + t * bw * 0.42)
                let ridge = h * (1.02 - bh * CGFloat(sqrt(max(0, 1 - Double(t * t)))))
                let y = ridge + h * rng.next() * 0.14
                ctx.fill(Path(ellipseIn: CGRect(x: x - 2.2, y: y - 0.9, width: 4.4, height: 1.8)), with: .color(Color.black.opacity(0.22 + 0.25 * rng.next())))
            }
        }
        // 斜风细雨
        for _ in 0..<46 {
            let x = w * (rng.next() * 1.2 - 0.1)
            let y = h * rng.next()
            var p = Path()
            p.move(to: CGPoint(x: x, y: y))
            p.addLine(to: CGPoint(x: x - 3.5, y: y + 11))
            ctx.stroke(p, with: .color(Color.white.opacity(0.05 + 0.07 * rng.next())), lineWidth: 0.6)
        }
    }

    /// LV.3 孤山疏影 — 绢本底子、淡月、墨梅横斜、水清浅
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
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: 1.03, y: 0.30), c1: CGPoint(x: 0.88, y: 0.22), c2: CGPoint(x: 0.74, y: 0.40), p1: CGPoint(x: 0.56, y: 0.34), color: ink.opacity(0.72), width: 3.2)
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: 0.76, y: 0.32), c1: CGPoint(x: 0.73, y: 0.24), c2: CGPoint(x: 0.70, y: 0.20), p1: CGPoint(x: 0.68, y: 0.14), color: ink.opacity(0.62), width: 1.6)
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: 0.92, y: 0.25), c1: CGPoint(x: 0.94, y: 0.36), c2: CGPoint(x: 0.97, y: 0.44), p1: CGPoint(x: 1.0, y: 0.50), color: ink.opacity(0.58), width: 1.4)
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: 0.60, y: 0.35), c1: CGPoint(x: 0.56, y: 0.40), c2: CGPoint(x: 0.53, y: 0.42), p1: CGPoint(x: 0.50, y: 0.46), color: ink.opacity(0.5), width: 1.0)
        let red: [(CGFloat, CGFloat)] = [(0.66, 0.33), (0.68, 0.15), (0.84, 0.27), (0.95, 0.38), (0.51, 0.45), (0.99, 0.48)]
        let white: [(CGFloat, CGFloat)] = [(0.73, 0.36), (0.71, 0.22), (0.92, 0.29)]
        for (i, pt) in red.enumerated() {
            drawBlossom(ctx: ctx, at: CGPoint(x: w * pt.0, y: h * pt.1), r: i % 2 == 0 ? 3.0 : 2.4, fill: Color(red: 0.80, green: 0.18, blue: 0.24).opacity(0.86), outline: nil)
        }
        for pt in white {
            drawBlossom(ctx: ctx, at: CGPoint(x: w * pt.0, y: h * pt.1), r: 2.6, fill: Color.white.opacity(0.9), outline: ink.opacity(0.45))
        }
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: 0.40, y: 0.78), c1: CGPoint(x: 0.58, y: 0.76), c2: CGPoint(x: 0.78, y: 0.80), p1: CGPoint(x: 1.02, y: 0.77), color: ink.opacity(0.10), width: 0.8)
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: 0.52, y: 0.83), c1: CGPoint(x: 0.66, y: 0.82), c2: CGPoint(x: 0.84, y: 0.85), p1: CGPoint(x: 1.02, y: 0.83), color: ink.opacity(0.07), width: 0.7)
    }

    /// LV.4 汝窑天青 — 雨霁云破处一束天光，釉面细密冰裂开片
    private func drawRuCeladonSky(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let light = CGPoint(x: w * 0.84, y: h * 0.06)
        ctx.fill(
            Path(ellipseIn: CGRect(x: light.x - h * 0.72, y: light.y - h * 0.72, width: h * 1.44, height: h * 1.44)),
            with: .radialGradient(Gradient(colors: [Color.white.opacity(0.60), Color.white.opacity(0.16), .clear]), center: light, startRadius: 2, endRadius: h * 0.72)
        )
        fillRibbon(ctx: ctx, size: size, topY0: 0.20, topC1: CGPoint(x: 0.28, y: 0.10), topC2: CGPoint(x: 0.56, y: 0.30), topY1: 0.16, thickness: 0.06, colors: [Color.white.opacity(0.20), Color.white.opacity(0.04)])
        // 冰裂开片（蟹爪纹）
        for crack in GuardianSceneGeometry.ruCracks(size: size) {
            let tone = crack.gold ? Color(red: 0.62, green: 0.54, blue: 0.36).opacity(0.22) : Color(red: 0.24, green: 0.40, blue: 0.42).opacity(0.13)
            ctx.stroke(crack.path, with: .color(tone), lineWidth: crack.gold ? 0.8 : 0.55)
        }
        ctx.fill(
            Path(CGRect(x: 0, y: h * 0.62, width: w, height: h * 0.38)),
            with: .linearGradient(Gradient(colors: [.clear, Color(red: 0.20, green: 0.38, blue: 0.40).opacity(0.10)]), startPoint: CGPoint(x: 0, y: h * 0.62), endPoint: CGPoint(x: 0, y: h))
        )
    }

    /// LV.5 建窑曜变 — 俯瞰一只黑釉盏：酱色口沿、兔毫丝、蓝紫曜变星斑
    private func drawJianYohenBowl(ctx: GraphicsContext, size: CGSize) {
        let (c, r) = GuardianSceneGeometry.yohenBowl(size: size)
        ctx.fill(Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2)), with: .radialGradient(Gradient(colors: [Color(red: 0.06, green: 0.08, blue: 0.14), Color(red: 0.03, green: 0.03, blue: 0.05)]), center: c, startRadius: 0, endRadius: r))
        ctx.stroke(Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2)), with: .color(Color(red: 0.52, green: 0.34, blue: 0.18).opacity(0.45)), lineWidth: 2.2)
        var rng = GuardianSeededRNG(seed: 5)
        for _ in 0..<70 {
            let a = Double(rng.next()) * Double.pi * 2
            let r0 = r * (0.55 + rng.next() * 0.25)
            var p = Path()
            p.move(to: CGPoint(x: c.x + CGFloat(cos(a)) * r0, y: c.y + CGFloat(sin(a)) * r0))
            p.addLine(to: CGPoint(x: c.x + CGFloat(cos(a)) * (r - 2), y: c.y + CGFloat(sin(a)) * (r - 2)))
            ctx.stroke(p, with: .color(Color(red: 0.66, green: 0.46, blue: 0.26).opacity(0.10)), lineWidth: 0.6)
        }
        let halos: [Color] = [
            Color(red: 0.30, green: 0.70, blue: 1.0), Color(red: 0.62, green: 0.46, blue: 0.98),
            Color(red: 0.26, green: 0.88, blue: 0.86), Color(red: 0.44, green: 0.58, blue: 1.0)
        ]
        for spot in GuardianSceneGeometry.yohenSpots(size: size) {
            let p = spot.center, sr = spot.radius, i = spot.hue
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - sr, y: p.y - sr, width: sr * 2, height: sr * 2)), with: .radialGradient(Gradient(colors: [halos[i % halos.count].opacity(0.55), halos[(i + 1) % halos.count].opacity(0.18), .clear]), center: p, startRadius: sr * 0.3, endRadius: sr))
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - sr * 0.38, y: p.y - sr * 0.30, width: sr * 0.76, height: sr * 0.60)), with: .color(Color.black.opacity(0.75)))
        }
        drawStars(ctx: ctx, size: size, coords: [(0.10, 0.20), (0.22, 0.12), (0.34, 0.24), (0.46, 0.10)], color: Color(red: 0.6, green: 0.8, blue: 1.0).opacity(0.5))
    }

    // MARK: - Painterly Primitives (shared with ClawdGuardianArtworkScenes.swift)

    func fillWave(ctx: GraphicsContext, size: CGSize, yLeft: CGFloat, c1: CGPoint, c2: CGPoint, yRight: CGFloat, color: Color) {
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

    func fillRibbon(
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

    func strokeSilkCurve(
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

    func drawStars(ctx: GraphicsContext, size: CGSize, coords: [(CGFloat, CGFloat)], color: Color) {
        for (i, pt) in coords.enumerated() {
            let r: CGFloat = (i % 3 == 0) ? 1.5 : 1.0
            let cx = size.width * pt.0
            let cy = size.height * pt.1
            ctx.fill(Path(ellipseIn: CGRect(x: cx - r, y: cy - r, width: r * 2, height: r * 2)), with: .color(color))
        }
    }

    /// Rounded "bun" mountains (米家山): each bump is (centerX, halfWidth, height) in unit space.
    func fillBumps(ctx: GraphicsContext, size: CGSize, baseY: CGFloat, bumps: [(CGFloat, CGFloat, CGFloat)], color: Color) {
        let w = size.width, h = size.height
        for (cx, bw, bh) in bumps {
            var p = Path()
            p.move(to: CGPoint(x: w * (cx - bw), y: h * baseY))
            p.addCurve(
                to: CGPoint(x: w * (cx + bw), y: h * baseY),
                control1: CGPoint(x: w * (cx - bw * 0.7), y: h * (baseY - bh * 1.33)),
                control2: CGPoint(x: w * (cx + bw * 0.7), y: h * (baseY - bh * 1.33))
            )
            p.addLine(to: CGPoint(x: w * (cx + bw), y: h + 4))
            p.addLine(to: CGPoint(x: w * (cx - bw), y: h + 4))
            p.closeSubpath()
            ctx.fill(p, with: .color(color))
        }
    }

    func drawBlossom(ctx: GraphicsContext, at c: CGPoint, r: CGFloat, fill: Color, outline: Color?) {
        for k in 0..<5 {
            let a = Double(k) * 2 * Double.pi / 5 - Double.pi / 2
            let pc = CGPoint(x: c.x + CGFloat(cos(a)) * r * 0.62, y: c.y + CGFloat(sin(a)) * r * 0.62)
            let petal = Path(ellipseIn: CGRect(x: pc.x - r * 0.52, y: pc.y - r * 0.52, width: r * 1.04, height: r * 1.04))
            ctx.fill(petal, with: .color(fill))
            if let outline { ctx.stroke(petal, with: .color(outline), lineWidth: 0.5) }
        }
        ctx.fill(Path(ellipseIn: CGRect(x: c.x - r * 0.24, y: c.y - r * 0.24, width: r * 0.48, height: r * 0.48)), with: .color(Color(red: 0.96, green: 0.78, blue: 0.30)))
    }
}

/// Deterministic LCG so every card face paints identically on every launch.
struct GuardianSeededRNG {
    private var state: UInt64

    init(seed: UInt64) { state = seed &* 0x9E37_79B9_7F4A_7C15 &+ 1 }

    mutating func next() -> CGFloat {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return CGFloat((state >> 33) % 10_000) / 10_000
    }
}
