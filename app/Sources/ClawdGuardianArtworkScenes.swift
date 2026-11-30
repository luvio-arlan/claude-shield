import SwiftUI

// MARK: - 九品宋韵卡面 · LV.6–LV.9 Scenes (中境末品 + 上境 镇山河)

extension GuardianCardArtworkLayer {
    /// LV.6 溪山行旅 — 古绢赭色，中堂一座巨嶂，雨点皴、山顶密林、一线飞瀑、山腰云气
    func drawTravelersAmidStreams(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        var peak = Path()
        peak.move(to: CGPoint(x: w * 0.36, y: h + 4))
        peak.addCurve(to: CGPoint(x: w * 0.60, y: h * 0.26), control1: CGPoint(x: w * 0.46, y: h * 0.72), control2: CGPoint(x: w * 0.50, y: h * 0.28))
        peak.addCurve(to: CGPoint(x: w * 0.92, y: h * 0.30), control1: CGPoint(x: w * 0.70, y: h * 0.19), control2: CGPoint(x: w * 0.83, y: h * 0.20))
        peak.addCurve(to: CGPoint(x: w + 4, y: h * 0.60), control1: CGPoint(x: w * 0.98, y: h * 0.26), control2: CGPoint(x: w * 0.98, y: h * 0.44))
        peak.addLine(to: CGPoint(x: w + 4, y: h + 4))
        peak.closeSubpath()
        ctx.fill(peak, with: .linearGradient(
            Gradient(colors: [Color(red: 0.13, green: 0.10, blue: 0.07).opacity(0.92), Color(red: 0.20, green: 0.15, blue: 0.10).opacity(0.70)]),
            startPoint: CGPoint(x: 0, y: h * 0.1), endPoint: CGPoint(x: 0, y: h)
        ))
        // 雨点皴
        var rng = GuardianSeededRNG(seed: 6)
        var placed = 0
        var tries = 0
        while placed < 240 && tries < 1200 {
            tries += 1
            let p = CGPoint(x: w * (0.38 + rng.next() * 0.62), y: h * (0.22 + rng.next() * 0.76))
            guard peak.contains(p) else { continue }
            let r = 0.5 + rng.next() * 0.6
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - r, y: p.y - r * 1.3, width: r * 2, height: r * 2.6)), with: .color(Color(red: 0.62, green: 0.50, blue: 0.34).opacity(0.18 + 0.16 * rng.next())))
            placed += 1
        }
        // 山顶密林
        for i in 0..<22 {
            let t = CGFloat(i) / 21
            let x = w * (0.56 + t * 0.36)
            let y = h * (0.27 - 0.05 * sin(t * .pi)) + rng.next() * 3
            ctx.fill(Path(ellipseIn: CGRect(x: x - 1.6, y: y - 2.4, width: 3.2, height: 3.6)), with: .color(Color.black.opacity(0.55)))
        }
        // 一线飞瀑
        strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: 0.86, y: 0.38), c1: CGPoint(x: 0.865, y: 0.40), c2: CGPoint(x: 0.858, y: 0.52), p1: CGPoint(x: 0.862, y: 0.64), color: Color.white.opacity(0.42), width: 1.3)
        // 山腰云气
        ctx.fill(
            Path(CGRect(x: 0, y: h * 0.62, width: w, height: h * 0.16)),
            with: .linearGradient(Gradient(colors: [.clear, Color(red: 0.95, green: 0.88, blue: 0.72).opacity(0.13), .clear]), startPoint: CGPoint(x: 0, y: h * 0.62), endPoint: CGPoint(x: 0, y: h * 0.78))
        )
        fillWave(ctx: ctx, size: size, yLeft: 0.86, c1: CGPoint(x: 0.24, y: 0.78), c2: CGPoint(x: 0.50, y: 0.94), yRight: 0.90, color: Color.black.opacity(0.32))
    }

    /// LV.7 赤壁夜游 — 夜江一轮明月、右岸朱崖、马远《水图》式层层波纹、一叶孤舟
    func drawRedCliffMoonNight(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let moon = CGPoint(x: w * 0.74, y: h * 0.21)
        let mr = h * 0.095
        ctx.fill(Path(ellipseIn: CGRect(x: moon.x - h * 0.36, y: moon.y - h * 0.36, width: h * 0.72, height: h * 0.72)), with: .radialGradient(Gradient(colors: [Color(red: 1.0, green: 0.92, blue: 0.74).opacity(0.24), .clear]), center: moon, startRadius: mr, endRadius: h * 0.36))
        ctx.fill(Path(ellipseIn: CGRect(x: moon.x - mr, y: moon.y - mr, width: mr * 2, height: mr * 2)), with: .color(Color(red: 0.99, green: 0.95, blue: 0.83).opacity(0.94)))
        // 朱崖
        var cliff = Path()
        cliff.move(to: CGPoint(x: w * 0.86, y: h + 4))
        for (x, y) in [(0.87, 0.62), (0.90, 0.50), (0.93, 0.54), (0.95, 0.36), (0.98, 0.40), (1.02, 0.26)] as [(CGFloat, CGFloat)] {
            cliff.addLine(to: CGPoint(x: w * x, y: h * y))
        }
        cliff.addLine(to: CGPoint(x: w + 4, y: h + 4))
        cliff.closeSubpath()
        ctx.fill(cliff, with: .linearGradient(Gradient(colors: [Color(red: 0.62, green: 0.18, blue: 0.13), Color(red: 0.28, green: 0.07, blue: 0.07)]), startPoint: CGPoint(x: 0, y: h * 0.3), endPoint: CGPoint(x: 0, y: h)))
        ctx.stroke(cliff, with: .color(Color(red: 0.95, green: 0.45, blue: 0.30).opacity(0.35)), lineWidth: 0.8)
        // 月影碎金
        var rng = GuardianSeededRNG(seed: 7)
        for i in 0..<9 {
            let y = h * (0.64 + CGFloat(i) * 0.035)
            let half = (8 - CGFloat(i) * 0.5) * (0.6 + rng.next() * 0.6)
            ctx.fill(Path(CGRect(x: moon.x - half, y: y, width: half * 2, height: 0.9)), with: .color(Color(red: 1.0, green: 0.88, blue: 0.60).opacity(0.32)))
        }
        // 水图波纹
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
        // 一叶孤舟
        let b = CGPoint(x: w * 0.56, y: h * 0.70)
        var hull = Path()
        hull.move(to: CGPoint(x: b.x - 11, y: b.y))
        hull.addQuadCurve(to: CGPoint(x: b.x + 11, y: b.y - 1), control: CGPoint(x: b.x, y: b.y + 5))
        hull.closeSubpath()
        ctx.fill(hull, with: .color(Color.black.opacity(0.72)))
        ctx.fill(Path(CGRect(x: b.x - 4, y: b.y - 5, width: 7, height: 4)), with: .color(Color.black.opacity(0.66)))
        ctx.fill(Path(ellipseIn: CGRect(x: b.x + 4, y: b.y - 5, width: 2.2, height: 2.2)), with: .color(Color(red: 1.0, green: 0.78, blue: 0.40).opacity(0.9)))
    }

    /// LV.8 千里青绿 — 石绿峰顶、石青山腰、赭石山脚，层峦起伏，江水千里、泥金点缀
    func drawThousandLiBlueGreen(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        let mineral = Gradient(colors: [
            Color(red: 0.34, green: 0.78, blue: 0.62),
            Color(red: 0.14, green: 0.44, blue: 0.62),
            Color(red: 0.58, green: 0.38, blue: 0.20)
        ])
        let far: [(CGFloat, CGFloat, CGFloat)] = [(0.10, 0.62, 0.12), (0.30, 0.56, 0.10), (0.48, 0.60, 0.12)]
        let near: [(CGFloat, CGFloat, CGFloat)] = [(0.56, 0.40, 0.14), (0.72, 0.18, 0.16), (0.86, 0.30, 0.12), (1.00, 0.22, 0.12)]
        for (layer, opacity) in [(far, 0.45), (near, 0.92)] as [([(CGFloat, CGFloat, CGFloat)], Double)] {
            for (cx, top, bw) in layer {
                var p = Path()
                p.move(to: CGPoint(x: w * (cx - bw * 1.6), y: h * 0.86))
                p.addCurve(to: CGPoint(x: w * cx, y: h * top), control1: CGPoint(x: w * (cx - bw * 0.9), y: h * 0.70), control2: CGPoint(x: w * (cx - bw * 0.4), y: h * top))
                p.addCurve(to: CGPoint(x: w * (cx + bw * 1.6), y: h * 0.86), control1: CGPoint(x: w * (cx + bw * 0.4), y: h * top), control2: CGPoint(x: w * (cx + bw * 0.9), y: h * 0.70))
                p.closeSubpath()
                ctx.fill(p, with: .linearGradient(mineral, startPoint: CGPoint(x: 0, y: h * top), endPoint: CGPoint(x: 0, y: h * 0.86)))
                ctx.fill(p, with: .color(Color(red: 0.04, green: 0.16, blue: 0.24).opacity(1 - opacity)))
                ctx.stroke(p, with: .color(Color(red: 0.70, green: 0.96, blue: 0.84).opacity(0.18 * opacity)), lineWidth: 0.6)
            }
        }
        // 江水千里
        ctx.fill(Path(CGRect(x: 0, y: h * 0.84, width: w, height: h * 0.16)), with: .color(Color(red: 0.10, green: 0.32, blue: 0.40).opacity(0.85)))
        for i in 0..<5 {
            let y = h * (0.87 + CGFloat(i) * 0.028)
            strokeSilkCurve(ctx: ctx, size: size, p0: CGPoint(x: -0.02, y: y / h), c1: CGPoint(x: 0.30, y: y / h - 0.01), c2: CGPoint(x: 0.66, y: y / h + 0.01), p1: CGPoint(x: 1.02, y: y / h), color: Color(red: 0.62, green: 0.90, blue: 0.86).opacity(0.14), width: 0.6)
        }
        // 泥金
        for p in GuardianSceneGeometry.goldFlecks(size: size).prefix(16) {
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - 0.9, y: p.y - 0.9, width: 1.8, height: 1.8)), with: .color(Color(red: 0.98, green: 0.84, blue: 0.48).opacity(0.55)))
        }
    }

    /// LV.9 瑞鹤祥云 — 天青长空，群鹤翔集于宣德门殿脊之上，祥云卷舒，泥金描边
    func drawAuspiciousCranes(ctx: GraphicsContext, size: CGSize) {
        let w = size.width, h = size.height
        // 祥云
        for (cx, cy, s) in [(0.10, 0.92, 1.0), (0.32, 0.98, 0.8), (0.94, 0.70, 0.9)] as [(CGFloat, CGFloat, CGFloat)] {
            let c = CGPoint(x: w * cx, y: h * cy)
            for (dx, dy, r) in [(-14.0, 2.0, 9.0), (0.0, -4.0, 12.0), (15.0, 1.0, 9.0)] as [(CGFloat, CGFloat, CGFloat)] {
                ctx.fill(Path(ellipseIn: CGRect(x: c.x + dx * s - r * s, y: c.y + dy * s - r * s, width: r * 2 * s, height: r * 2 * s)), with: .color(Color.white.opacity(0.16)))
            }
            var curl = Path()
            curl.addArc(center: CGPoint(x: c.x, y: c.y - 4 * s), radius: 5 * s, startAngle: .degrees(200), endAngle: .degrees(520), clockwise: false)
            ctx.stroke(curl, with: .color(Color.white.opacity(0.30)), lineWidth: 0.8)
        }
        // 宣德门殿脊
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
        for x in [0.60, 0.92] as [CGFloat] {
            var ridgeBeast = Path()
            ridgeBeast.move(to: CGPoint(x: w * x, y: h * 0.95))
            ridgeBeast.addQuadCurve(to: CGPoint(x: w * x + (x < 0.7 ? 3 : -3), y: h * 0.905), control: CGPoint(x: w * x + (x < 0.7 ? -2 : 2), y: h * 0.925))
            ctx.stroke(ridgeBeast, with: .color(Color(red: 0.98, green: 0.84, blue: 0.48).opacity(0.75)), lineWidth: 1.4)
        }
        // 群鹤
        let cranes: [(CGFloat, CGFloat, CGFloat)] = [
            (0.56, 0.26, 1.0), (0.66, 0.20, 0.8), (0.76, 0.27, 1.1), (0.88, 0.22, 0.8),
            (0.60, 0.40, 0.7), (0.70, 0.50, 0.65), (0.97, 0.32, 0.7)
        ]
        for (i, (cx, cy, s)) in cranes.enumerated() {
            drawCrane(ctx: ctx, at: CGPoint(x: w * cx, y: h * cy), scale: s, flip: i % 3 == 1)
        }
        // 泥金描边
        let rim = Path(roundedRect: CGRect(x: 4.5, y: 4.5, width: w - 9, height: h - 9), cornerRadius: 14, style: .continuous)
        ctx.stroke(rim, with: .color(Color(red: 0.98, green: 0.84, blue: 0.48).opacity(0.50)), lineWidth: 1.0)
    }

    private func drawCrane(ctx: GraphicsContext, at c: CGPoint, scale s: CGFloat, flip: Bool) {
        let d: CGFloat = flip ? -1 : 1
        var wings = Path()
        wings.move(to: CGPoint(x: c.x - 9 * s, y: c.y - 4 * s))
        wings.addQuadCurve(to: c, control: CGPoint(x: c.x - 4 * s, y: c.y - 5 * s))
        wings.addQuadCurve(to: CGPoint(x: c.x + 9 * s, y: c.y - 5 * s), control: CGPoint(x: c.x + 4 * s, y: c.y - 6 * s))
        ctx.stroke(wings, with: .color(Color.white.opacity(0.92)), style: StrokeStyle(lineWidth: 1.6 * s, lineCap: .round))
        for tip in [CGPoint(x: c.x - 9 * s, y: c.y - 4 * s), CGPoint(x: c.x + 9 * s, y: c.y - 5 * s)] {
            ctx.fill(Path(ellipseIn: CGRect(x: tip.x - 1.1 * s, y: tip.y - 1.1 * s, width: 2.2 * s, height: 2.2 * s)), with: .color(Color.black.opacity(0.75)))
        }
        var neck = Path()
        neck.move(to: c)
        neck.addLine(to: CGPoint(x: c.x + 6 * s * d, y: c.y + 1 * s))
        neck.move(to: c)
        neck.addLine(to: CGPoint(x: c.x - 5 * s * d, y: c.y + 2 * s))
        ctx.stroke(neck, with: .color(Color.white.opacity(0.85)), lineWidth: 0.9 * s)
        ctx.fill(Path(ellipseIn: CGRect(x: c.x + 6 * s * d - 1.1 * s, y: c.y + 1 * s - 1.1 * s, width: 2.2 * s, height: 2.2 * s)), with: .color(Color(red: 0.86, green: 0.18, blue: 0.16)))
    }
}
