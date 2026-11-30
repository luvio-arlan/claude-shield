import SwiftUI

// MARK: - 九品卡面 · 独有光效 (Bespoke Per-Card Light)
//
// 壹 烛影摇红  贰 雨丝流光  叁 暗香浮动
// 肆 云破天光  伍 曜变虹彩  陆 山岚出岫
// 柒 月涌大江  捌 泥金闪烁  玖 瑞鹤流金
//
// Idle: one static Canvas (no timeline, 0% CPU). Hover: follows the cursor; the time-driven parts
// (flicker, rain, petals, glitter) run only while hovering and never under Reduce Motion.

struct GuardianCardSheen: View {
    let level: Int
    let nx: CGFloat
    let ny: CGFloat
    let hovering: Bool
    let animate: Bool

    var body: some View {
        Group {
            if animate {
                TimelineView(.animation(minimumInterval: 1.0 / 30.0)) { tl in
                    let t = tl.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600)
                    Canvas { ctx, size in draw(ctx: ctx, size: size, t: t) }
                }
            } else {
                Canvas { ctx, size in draw(ctx: ctx, size: size, t: 0) }
            }
        }
        .allowsHitTesting(false)
    }

    private var k: CGFloat { hovering ? 1.0 : 0.32 }

    private func cursor(_ size: CGSize) -> CGPoint {
        CGPoint(x: size.width * (0.5 + nx * 0.5), y: size.height * (0.5 + ny * 0.5))
    }

    private func draw(ctx: GraphicsContext, size: CGSize, t: Double) {
        switch level {
        case 1: candleFlicker(ctx, size, t)
        case 2: rainSilk(ctx, size, t)
        case 3: driftingFragrance(ctx, size, t)
        case 4: lightThroughClouds(ctx, size)
        case 5: yohenIridescence(ctx, size, t)
        case 6: mountainMist(ctx, size, t)
        case 7: moonOnRiver(ctx, size, t)
        case 8: goldLeafGlint(ctx, size, t)
        default: craneGoldRim(ctx, size, t)
        }
    }

    // MARK: 壹 烛影摇红 — 暖烛光随手而动、微微摇曳；瓷釉一抹高光反向游走

    private func candleFlicker(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let h = size.height
        let c = cursor(size)
        let flick = animate ? CGFloat(0.86 + 0.14 * sin(t * 7.3) * sin(t * 3.1 + 1.2)) : 1
        let r = h * 0.95 * (0.96 + 0.04 * flick)
        glow(ctx, at: c, radius: r, color: Color(red: 1.0, green: 0.70, blue: 0.36), opacity: 0.34 * k * flick)
        glow(ctx, at: c, radius: h * 0.22, color: Color(red: 1.0, green: 0.92, blue: 0.70), opacity: 0.30 * k * flick)
        ellipseGlow(ctx, center: CGPoint(x: size.width * (0.5 - nx * 0.32), y: h * (0.20 - ny * 0.08)), rx: size.width * 0.42, ry: h * 0.12, color: .white, opacity: 0.55 * k)
    }

    // MARK: 贰 雨丝流光 — 斜雨被手边的灯照亮；远处一层冷月光

    private func rainSilk(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        let c = cursor(size)
        var g = ctx
        g.blendMode = .plusLighter
        glow(g, at: c, radius: h * 0.85, color: Color(red: 0.72, green: 0.84, blue: 0.96), opacity: 0.16 * k)
        guard hovering else { return }
        var rng = GuardianSeededRNG(seed: 22)
        let sigma = h * 0.42
        for _ in 0..<44 {
            let x0 = w * (rng.next() * 1.2 - 0.05)
            let speed = 0.55 + rng.next() * 0.5
            let y0 = rng.next()
            let phase = (Double(y0) + t * Double(speed) * 0.9).truncatingRemainder(dividingBy: 1)
            let y = CGFloat(phase) * (h + 24) - 12
            let x = x0 - (y / h) * 18
            let d2 = (x - c.x) * (x - c.x) + (y - c.y) * (y - c.y)
            let lit = 0.06 + 0.55 * CGFloat(exp(-Double(d2 / (2 * sigma * sigma))))
            var p = Path()
            p.move(to: CGPoint(x: x, y: y))
            p.addLine(to: CGPoint(x: x - 4, y: y + 13))
            g.stroke(p, with: .color(Color(red: 0.86, green: 0.93, blue: 1.0).opacity(lit)), lineWidth: 0.8)
        }
    }

    // MARK: 叁 暗香浮动 — 月华随手，几片梅瓣悠悠飘落

    private func driftingFragrance(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        let c = cursor(size)
        glow(ctx, at: c, radius: h * 0.75, color: Color(red: 1.0, green: 0.97, blue: 0.90), opacity: 0.50 * k)
        glow(ctx, at: c, radius: h * 0.40, color: Color(red: 0.98, green: 0.72, blue: 0.74), opacity: 0.14 * k)
        guard hovering else { return }
        var rng = GuardianSeededRNG(seed: 33)
        for i in 0..<8 {
            let x0 = 0.40 + rng.next() * 0.60
            let speed = 0.05 + rng.next() * 0.05
            let phase = (Double(rng.next()) + t * Double(speed)).truncatingRemainder(dividingBy: 1)
            let y = CGFloat(phase) * (h * 1.1) - h * 0.05
            let x = w * x0 - CGFloat(phase) * w * 0.18 + CGFloat(sin(t * 1.3 + Double(i))) * 6
            var g = ctx
            g.translateBy(x: x, y: y)
            g.rotate(by: .radians(t * 1.6 + Double(i)))
            let fade = CGFloat(sin(phase * .pi))
            g.fill(Path(ellipseIn: CGRect(x: -2.6, y: -1.5, width: 5.2, height: 3.0)), with: .color((i % 3 == 0 ? Color.white : Color(red: 0.86, green: 0.26, blue: 0.32)).opacity(0.85 * fade)))
        }
    }

    // MARK: 肆 云破天光 — 一束天光斜照，冰裂开片在光下逐条亮起

    private func lightThroughClouds(_ ctx: GraphicsContext, _ size: CGSize) {
        let w = size.width, h = size.height
        let c = cursor(size)
        var beam = ctx
        beam.translateBy(x: w * (0.5 + nx * 0.42), y: h * 0.5)
        beam.rotate(by: .degrees(-24))
        beam.fill(
            Path(CGRect(x: -w * 0.16, y: -h * 1.2, width: w * 0.32, height: h * 2.4)),
            with: .linearGradient(Gradient(colors: [.clear, Color.white.opacity(0.42 * k), .clear]), startPoint: CGPoint(x: -w * 0.16, y: 0), endPoint: CGPoint(x: w * 0.16, y: 0))
        )
        let shine = GraphicsContext.Shading.radialGradient(
            Gradient(colors: [Color.white.opacity(0.95 * k), Color.white.opacity(0.25 * k), .clear]),
            center: c, startRadius: 0, endRadius: h * 0.55
        )
        for crack in GuardianSceneGeometry.ruCracks(size: size) {
            ctx.stroke(crack.path, with: shine, lineWidth: crack.gold ? 1.0 : 0.8)
        }
    }

    // MARK: 伍 曜变虹彩 — 盏心蓝紫虹光随角度流转，星斑逐一亮起

    private func yohenIridescence(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let bowl = GuardianSceneGeometry.yohenBowl(size: size)
        let c = cursor(size)
        var g = ctx
        g.clip(to: Path(ellipseIn: CGRect(x: bowl.center.x - bowl.radius, y: bowl.center.y - bowl.radius, width: bowl.radius * 2, height: bowl.radius * 2)))
        g.blendMode = .plusLighter
        g.opacity = Double(0.20 * k)
        let spin = Double(nx) * 2.4 + (animate ? t * 0.35 : 0)
        g.fill(
            Path(CGRect(origin: .zero, size: size)),
            with: .conicGradient(
                Gradient(colors: [
                    Color(red: 0.20, green: 0.55, blue: 1.0), Color(red: 0.58, green: 0.36, blue: 1.0),
                    Color(red: 0.16, green: 0.86, blue: 0.84), Color(red: 0.96, green: 0.80, blue: 0.40),
                    Color(red: 0.20, green: 0.55, blue: 1.0)
                ]),
                center: bowl.center, angle: .radians(spin)
            )
        )
        var lit = ctx
        lit.blendMode = .plusLighter
        glow(lit, at: c, radius: bowl.radius * 0.9, color: Color(red: 0.40, green: 0.70, blue: 1.0), opacity: 0.12 * k)
        let sigma = size.height * 0.30
        for (i, spot) in GuardianSceneGeometry.yohenSpots(size: size).enumerated() {
            let d2 = (spot.center.x - c.x) * (spot.center.x - c.x) + (spot.center.y - c.y) * (spot.center.y - c.y)
            let twinkle = animate ? CGFloat(0.7 + 0.3 * sin(t * 2.6 + Double(i) * 1.9)) : 1
            let a = k * twinkle * CGFloat(exp(-Double(d2 / (2 * sigma * sigma))))
            glow(lit, at: spot.center, radius: spot.radius * 1.5, color: Color(red: 0.55, green: 0.85, blue: 1.0), opacity: 0.75 * a)
        }
    }

    // MARK: 陆 山岚出岫 — 两层云气随手横移，飞瀑一点水光自上而下

    private func mountainMist(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        let c = cursor(size)
        glow(ctx, at: c, radius: h * 0.8, color: Color(red: 1.0, green: 0.88, blue: 0.66), opacity: 0.16 * k)
        let drift = animate ? CGFloat(t.truncatingRemainder(dividingBy: 40) / 40) : 0
        for (y, rate, alpha) in [(0.50, 0.10, 0.13), (0.70, 0.18, 0.18)] as [(CGFloat, CGFloat, CGFloat)] {
            let x = w * (0.5 + nx * rate) + (drift - 0.5) * w * rate * 2
            ellipseGlow(ctx, center: CGPoint(x: x, y: h * y), rx: w * 0.55, ry: h * 0.07, color: Color(red: 0.98, green: 0.94, blue: 0.84), opacity: (0.04 + alpha * k))
        }
        guard hovering else { return }
        let fall = CGFloat((t * 0.45).truncatingRemainder(dividingBy: 1))
        let p = CGPoint(x: w * 0.861, y: h * (0.38 + 0.26 * fall))
        var g = ctx
        g.blendMode = .plusLighter
        glow(g, at: p, radius: 5, color: .white, opacity: 0.9 * CGFloat(sin(Double(fall) * .pi)))
    }

    // MARK: 柒 月涌大江 — 明月生辉，江心一道碎金随手游移、粼粼闪动

    private func moonOnRiver(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        var g = ctx
        g.blendMode = .plusLighter
        glow(g, at: CGPoint(x: w * 0.74, y: h * 0.21), radius: h * 0.40, color: Color(red: 1.0, green: 0.90, blue: 0.70), opacity: 0.22 * k)
        let col = w * (0.74 + nx * 0.09)
        var rng = GuardianSeededRNG(seed: 77)
        for i in 0..<26 {
            let y = h * (0.62 + rng.next() * 0.36)
            let spread = (y / h - 0.6) * w * 0.10
            let x = col + (rng.next() - 0.5) * spread * 2
            let shimmer = animate ? CGFloat(abs(sin(t * 3.2 + Double(i) * 1.7))) : 0.6
            let len = 3 + rng.next() * 6
            g.fill(Path(CGRect(x: x - len / 2, y: y, width: len, height: 0.9)), with: .color(Color(red: 1.0, green: 0.90, blue: 0.62).opacity(0.75 * k * shimmer)))
        }
        glow(g, at: cursor(size), radius: h * 0.5, color: Color(red: 0.70, green: 0.78, blue: 1.0), opacity: 0.08 * k)
    }

    // MARK: 捌 泥金闪烁 — 山间泥金随光线逐点闪耀，一道金色斜光扫过青绿

    private func goldLeafGlint(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        let c = cursor(size)
        var g = ctx
        g.blendMode = .plusLighter
        var band = g
        band.translateBy(x: w * (0.5 + nx * 0.45), y: h * 0.5)
        band.rotate(by: .degrees(28))
        band.fill(
            Path(CGRect(x: -w * 0.10, y: -h * 1.2, width: w * 0.20, height: h * 2.4)),
            with: .linearGradient(Gradient(colors: [.clear, Color(red: 1.0, green: 0.84, blue: 0.48).opacity(0.16 * k), .clear]), startPoint: CGPoint(x: -w * 0.10, y: 0), endPoint: CGPoint(x: w * 0.10, y: 0))
        )
        let sigma = h * 0.30
        for (i, p) in GuardianSceneGeometry.goldFlecks(size: size).enumerated() {
            let d2 = (p.x - c.x) * (p.x - c.x) + (p.y - c.y) * (p.y - c.y)
            let twinkle = animate ? CGFloat(0.55 + 0.45 * sin(t * 4.0 + Double(i) * 2.3)) : 0.8
            let a = k * twinkle * CGFloat(exp(-Double(d2 / (2 * sigma * sigma))))
            guard a > 0.04 else { continue }
            sparkle(g, at: p, r: 1.6 + 2.2 * a, color: Color(red: 1.0, green: 0.88, blue: 0.56), opacity: a)
        }
    }

    // MARK: 玖 瑞鹤流金 — 泥金边框一道金光随手绕行，天光自云端洒落

    private func craneGoldRim(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        let c = cursor(size)
        var g = ctx
        g.blendMode = .plusLighter
        glow(g, at: c, radius: h * 0.9, color: Color(red: 1.0, green: 0.86, blue: 0.56), opacity: 0.16 * k)
        let angle = atan2(Double(ny), Double(nx == 0 && ny == 0 ? 1 : nx)) + (animate ? t * 0.25 : 0)
        let rim = Path(roundedRect: CGRect(x: 4.5, y: 4.5, width: w - 9, height: h - 9), cornerRadius: 14, style: .continuous)
        let gold = Color(red: 1.0, green: 0.88, blue: 0.56)
        g.stroke(
            rim,
            with: .conicGradient(
                Gradient(stops: [
                    .init(color: .clear, location: 0), .init(color: gold.opacity(1.0 * k), location: 0.09),
                    .init(color: .clear, location: 0.22), .init(color: .clear, location: 0.5),
                    .init(color: gold.opacity(0.65 * k), location: 0.59), .init(color: .clear, location: 0.72),
                    .init(color: .clear, location: 1)
                ]),
                center: CGPoint(x: w / 2, y: h / 2), angle: .radians(angle)
            ),
            lineWidth: 2.6
        )
    }

    // MARK: Primitives

    private func glow(_ ctx: GraphicsContext, at c: CGPoint, radius r: CGFloat, color: Color, opacity: CGFloat) {
        guard opacity > 0.001 else { return }
        ctx.fill(
            Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2)),
            with: .radialGradient(Gradient(colors: [color.opacity(opacity), color.opacity(opacity * 0.35), .clear]), center: c, startRadius: 0, endRadius: r)
        )
    }

    private func ellipseGlow(_ ctx: GraphicsContext, center: CGPoint, rx: CGFloat, ry: CGFloat, color: Color, opacity: CGFloat) {
        var g = ctx
        g.translateBy(x: center.x, y: center.y)
        g.scaleBy(x: 1, y: ry / max(1, rx))
        glow(g, at: .zero, radius: rx, color: color, opacity: opacity)
    }

    private func sparkle(_ ctx: GraphicsContext, at p: CGPoint, r: CGFloat, color: Color, opacity: CGFloat) {
        var star = Path()
        star.move(to: CGPoint(x: p.x, y: p.y - r * 2))
        star.addQuadCurve(to: CGPoint(x: p.x + r * 2, y: p.y), control: p)
        star.addQuadCurve(to: CGPoint(x: p.x, y: p.y + r * 2), control: p)
        star.addQuadCurve(to: CGPoint(x: p.x - r * 2, y: p.y), control: p)
        star.addQuadCurve(to: CGPoint(x: p.x, y: p.y - r * 2), control: p)
        ctx.fill(star, with: .color(color.opacity(opacity)))
    }
}

// MARK: - Scene geometry shared by the painted layer and its light (so light lands exactly on the art)

enum GuardianSceneGeometry {
    struct Crack { let path: Path; let gold: Bool }
    struct Spot { let center: CGPoint; let radius: CGFloat; let hue: Int }

    static func ruCracks(size: CGSize) -> [Crack] {
        let w = size.width, h = size.height
        var rng = GuardianSeededRNG(seed: 4)
        var out: [Crack] = []
        for i in 0..<30 {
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
            out.append(Crack(path: p, gold: i % 4 == 0))
        }
        return out
    }

    static func yohenBowl(size: CGSize) -> (center: CGPoint, radius: CGFloat) {
        (CGPoint(x: size.width * 0.76, y: size.height * 0.54), size.height * 0.62)
    }

    static func yohenSpots(size: CGSize) -> [Spot] {
        let bowl = yohenBowl(size: size)
        var rng = GuardianSeededRNG(seed: 55)
        return (0..<26).map { i in
            let a = Double(rng.next()) * Double.pi * 2
            let d = bowl.radius * 0.78 * CGFloat(sqrt(Double(rng.next())))
            let c = CGPoint(x: bowl.center.x + CGFloat(cos(a)) * d, y: bowl.center.y + CGFloat(sin(a)) * d)
            return Spot(center: c, radius: 3.0 + rng.next() * 5.5, hue: i % 4)
        }
    }

    static func goldFlecks(size: CGSize) -> [CGPoint] {
        var rng = GuardianSeededRNG(seed: 8)
        return (0..<34).map { _ in
            CGPoint(x: size.width * (0.40 + rng.next() * 0.60), y: size.height * (0.16 + rng.next() * 0.66))
        }
    }
}
