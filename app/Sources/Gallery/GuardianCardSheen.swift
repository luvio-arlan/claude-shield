import SwiftUI

struct GuardianCardSheen: View {
    let level: Int
    let nx: CGFloat
    let ny: CGFloat
    let hovering: Bool
    let animate: Bool

    private var isTimeDriven: Bool {
        level != 4 && level != 7
    }

    var body: some View {
        Group {
            if animate && isTimeDriven {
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
        case 5: starlight(ctx, size, t)
        case 6: mountainMist(ctx, size, t)
        case 7: brushedSilver(ctx, size)
        case 8: goldLeafGlint(ctx, size, t)
        default: jadeRim(ctx, size, t)
        }
    }

    private func candleFlicker(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let h = size.height
        let c = cursor(size)
        let flick = animate ? CGFloat(0.86 + 0.14 * sin(t * 7.3) * sin(t * 3.1 + 1.2)) : 1
        let r = h * 0.95 * (0.96 + 0.04 * flick)
        glow(ctx, at: c, radius: r, color: Color(red: 1.0, green: 0.70, blue: 0.36), opacity: 0.34 * k * flick)
        glow(ctx, at: c, radius: h * 0.22, color: Color(red: 1.0, green: 0.92, blue: 0.70), opacity: 0.30 * k * flick)
        ellipseGlow(ctx, center: CGPoint(x: size.width * (0.5 - nx * 0.32), y: h * (0.20 - ny * 0.08)), rx: size.width * 0.42, ry: h * 0.12, color: .white, opacity: 0.55 * k)
    }

    private func rainSilk(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        let c = cursor(size)
        var g = ctx
        g.blendMode = .plusLighter
        glow(g, at: c, radius: h * 0.85, color: Color(red: 0.72, green: 0.84, blue: 0.96), opacity: 0.16 * k)
        guard hovering else { return }
        var rng = GuardianSeededRNG(seed: 22)
        let sigma = h * 0.42
        let inv2Sigma2 = 1.0 / Double(2 * sigma * sigma)
        var dimBand = Path()
        var midBand = Path()
        var brightBand = Path()
        for _ in 0..<44 {
            let x0 = w * (rng.next() * 1.2 - 0.05)
            let speed = 0.55 + rng.next() * 0.5
            let y0 = rng.next()
            let phase = (Double(y0) + t * Double(speed) * 0.9).truncatingRemainder(dividingBy: 1)
            let y = CGFloat(phase) * (h + 24) - 12
            let x = x0 - (y / h) * 18
            let d2 = Double((x - c.x) * (x - c.x) + (y - c.y) * (y - c.y))
            let lit = 0.06 + 0.55 * exp(-d2 * inv2Sigma2)
            let start = CGPoint(x: x, y: y)
            let end = CGPoint(x: x - 4, y: y + 13)
            if lit < 0.22 {
                dimBand.move(to: start); dimBand.addLine(to: end)
            } else if lit < 0.42 {
                midBand.move(to: start); midBand.addLine(to: end)
            } else {
                brightBand.move(to: start); brightBand.addLine(to: end)
            }
        }
        let rainColor = Color(red: 0.86, green: 0.93, blue: 1.0)
        g.stroke(dimBand, with: .color(rainColor.opacity(0.14)), lineWidth: 0.8)
        g.stroke(midBand, with: .color(rainColor.opacity(0.32)), lineWidth: 0.8)
        g.stroke(brightBand, with: .color(rainColor.opacity(0.54)), lineWidth: 0.8)
    }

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
        glow(ctx, at: c, radius: h * 0.58, color: Color(red: 0.68, green: 1, blue: 0.86), opacity: 0.18 * k)
    }

    private func starlight(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        var rng = GuardianSeededRNG(seed: 55)
        let c = cursor(size)
        glow(ctx, at: c, radius: size.height * 0.65, color: Color(red: 0.54, green: 0.64, blue: 1), opacity: 0.17 * k)
        for i in 0..<80 {
            let x = 0.32 + 0.68 * rng.next()
            let y = (1 - x) * 0.85 + (rng.next() - 0.5) * 0.29
            let point = CGPoint(x: size.width * x, y: size.height * y)
            let twinkle = 0.5 + 0.45 * sin(t * 2.4 + Double(i) * 1.83)
            sparkle(ctx, at: point, r: rng.next() * 1.35, color: .white, opacity: k * twinkle)
        }
    }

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

    private func brushedSilver(_ ctx: GraphicsContext, _ size: CGSize) {
        let c = cursor(size)
        let silver = Color(red: 0.76, green: 0.88, blue: 1)
        var rng = GuardianSeededRNG(seed: 77)
        var streaks = Path()
        for _ in 0..<170 {
            let y = rng.next() * size.height
            let x = c.x + (size.height / 2 - y) * 0.4 + (rng.next() - 0.5) * 56
            let width = rng.next() * 95
            streaks.addRect(CGRect(x: x, y: y, width: width, height: 0.5))
        }
        ctx.fill(streaks, with: .color(silver.opacity(k * 0.13)))
        glow(ctx, at: c, radius: size.height * 0.68, color: silver, opacity: k * 0.24)
    }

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

    private func jadeRim(_ ctx: GraphicsContext, _ size: CGSize, _ t: Double) {
        let w = size.width, h = size.height
        let c = cursor(size)
        var g = ctx
        g.blendMode = .plusLighter
        glow(g, at: c, radius: h * 0.9, color: Color(red: 0.58, green: 1, blue: 0.93), opacity: 0.16 * k)
        let angle = atan2(Double(ny), Double(nx == 0 && ny == 0 ? 1 : nx)) + (animate ? t * 0.25 : 0)
        let rim = Path(roundedRect: CGRect(x: 4.5, y: 4.5, width: w - 9, height: h - 9), cornerRadius: 14, style: .continuous)
        let gold = Color(red: 0.79, green: 1, blue: 0.94)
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

enum GuardianSceneGeometry {
    private static let normalizedGoldFlecks: [(CGFloat, CGFloat)] = {
        var rng = GuardianSeededRNG(seed: 8)
        return (0..<34).map { _ in
            (0.40 + rng.next() * 0.60, 0.16 + rng.next() * 0.66)
        }
    }()

    static func goldFlecks(size: CGSize) -> [CGPoint] {
        normalizedGoldFlecks.map { CGPoint(x: size.width * $0.0, y: size.height * $0.1) }
    }
}
