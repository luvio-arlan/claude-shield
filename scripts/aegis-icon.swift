// Renders assets/aegis-icon.png (1024×1024) — the Aegis app icon — from code, so the asset is
// reproducible and stays geometrically identical to the in-app emblem (app/Sources/AegisEmblem.swift).
//
//   swift scripts/aegis-icon.swift assets/aegis-icon.png
import AppKit

let outPath = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "assets/aegis-icon.png"
let size: CGFloat = 1024
let cs = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
guard let ctx = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0,
                          space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
    FileHandle.standardError.write("cannot create context\n".data(using: .utf8)!)
    exit(1)
}

func rgb(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: cs, components: [r, g, b, a])!
}

func gradient(_ colors: [CGColor]) -> CGGradient {
    CGGradient(colorsSpace: cs, colors: colors as CFArray, locations: nil)!
}

ctx.setAllowsAntialiasing(true)
ctx.setShouldAntialias(true)
ctx.interpolationQuality = .high

// 1) Ivory porcelain squircle (Big Sur grid: 824pt body, 100pt margin) with crisp border & soft shadow.
let body = CGRect(x: 100, y: 100, width: 824, height: 824)
let squircle = CGPath(roundedRect: body, cornerWidth: 186, cornerHeight: 186, transform: nil)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -14), blur: 36, color: rgb(0.08, 0.10, 0.09, 0.28))
ctx.addPath(squircle)
ctx.setFillColor(rgb(0.96, 0.96, 0.94))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(squircle)
ctx.clip()
ctx.drawLinearGradient(
    gradient([rgb(0.985, 0.984, 0.968), rgb(0.925, 0.930, 0.908)]),
    start: CGPoint(x: 512, y: 924),
    end: CGPoint(x: 512, y: 100),
    options: []
)
// Subtle emerald top ambient glow inside the porcelain tile
ctx.drawRadialGradient(
    gradient([rgb(0.12, 0.70, 0.50, 0.12), rgb(0.12, 0.70, 0.50, 0.0)]),
    startCenter: CGPoint(x: 512, y: 840),
    startRadius: 20,
    endCenter: CGPoint(x: 512, y: 660),
    endRadius: 520,
    options: []
)
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(squircle)
ctx.setStrokeColor(rgb(1, 1, 1, 0.82))
ctx.setLineWidth(4)
ctx.strokePath()
ctx.restoreGState()

// 2) Sculpted Faceted Emerald-Jade Shield — exact curve as AegisShieldShape (y-up).
func makeShieldPath(sw: CGFloat, sh: CGFloat, centerYOffset: CGFloat = 0) -> CGPath {
    let sx = (size - sw) / 2
    let top = (size + sh) / 2 + 8 + centerYOffset
    func pt(_ nx: CGFloat, _ ny: CGFloat) -> CGPoint { CGPoint(x: sx + sw * nx, y: top - sh * ny) }
    let p = CGMutablePath()
    p.move(to: pt(0.50, 0.00))
    p.addCurve(to: pt(0.98, 0.14), control1: pt(0.72, 0.02), control2: pt(0.90, 0.06))
    p.addCurve(to: pt(0.50, 1.00), control1: pt(1.00, 0.60), control2: pt(0.78, 0.87))
    p.addCurve(to: pt(0.02, 0.14), control1: pt(0.22, 0.87), control2: pt(0.00, 0.60))
    p.addCurve(to: pt(0.50, 0.00), control1: pt(0.10, 0.06), control2: pt(0.28, 0.02))
    p.closeSubpath()
    return p
}

let sw: CGFloat = 468, sh: CGFloat = 532
let shieldTop = (size + sh) / 2 + 8
let shield = makeShieldPath(sw: sw, sh: sh)
let innerShield = makeShieldPath(sw: sw * 0.915, sh: sh * 0.915, centerYOffset: -sh * 0.004)

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -18), blur: 34, color: rgb(0.02, 0.28, 0.20, 0.34))
ctx.addPath(shield)
ctx.setFillColor(rgb(0.06, 0.52, 0.38))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(shield)
ctx.clip()
ctx.drawLinearGradient(
    gradient([rgb(0.145, 0.745, 0.525), rgb(0.055, 0.505, 0.365), rgb(0.025, 0.355, 0.265)]),
    start: CGPoint(x: 280, y: shieldTop),
    end: CGPoint(x: 740, y: shieldTop - sh),
    options: []
)
// Left architectural skylight facet
ctx.saveGState()
ctx.clip(to: CGRect(x: 0, y: 0, width: size / 2, height: size))
ctx.drawLinearGradient(
    gradient([rgb(1, 1, 1, 0.24), rgb(1, 1, 1, 0.03)]),
    start: CGPoint(x: 512, y: shieldTop),
    end: CGPoint(x: 512, y: shieldTop - sh),
    options: []
)
ctx.restoreGState()
ctx.restoreGState()

// Inner chamfered bevel + outer rim
ctx.saveGState()
ctx.addPath(innerShield)
ctx.setStrokeColor(rgb(1, 1, 1, 0.24))
ctx.setLineWidth(5)
ctx.strokePath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(shield)
ctx.setStrokeColor(rgb(1, 1, 1, 0.38))
ctx.setLineWidth(6)
ctx.strokePath()
ctx.restoreGState()

// 3) Precision Meridian Compass + Luminous 4-Point Core
let markCenterY = shieldTop - sh * 0.475
let d: CGFloat = 248
let globe = CGRect(x: 512 - d / 2, y: markCenterY - d / 2, width: d, height: d)
ctx.saveGState()
ctx.setStrokeColor(rgb(0.978, 0.978, 0.950))
ctx.setLineWidth(20)
ctx.setLineCap(.round)
ctx.setLineJoin(.round)
ctx.strokeEllipse(in: globe)
ctx.strokeEllipse(in: globe.insetBy(dx: d * 0.26, dy: 0))
let tick = d * 0.14
ctx.move(to: CGPoint(x: globe.midX, y: globe.maxY))
ctx.addLine(to: CGPoint(x: globe.midX, y: globe.maxY - tick))
ctx.move(to: CGPoint(x: globe.midX, y: globe.minY))
ctx.addLine(to: CGPoint(x: globe.midX, y: globe.minY + tick))
ctx.move(to: CGPoint(x: globe.minX, y: globe.midY))
ctx.addLine(to: CGPoint(x: globe.minX + tick * 1.4, y: globe.midY))
ctx.move(to: CGPoint(x: globe.maxX, y: globe.midY))
ctx.addLine(to: CGPoint(x: globe.maxX - tick * 1.4, y: globe.midY))
ctx.strokePath()
ctx.restoreGState()

// Luminous 4-point center star/diamond
let rx: CGFloat = 56, ry: CGFloat = 56, waist: CGFloat = 0.28
let diamond = CGMutablePath()
diamond.move(to: CGPoint(x: 512, y: markCenterY + ry))
diamond.addQuadCurve(to: CGPoint(x: 512 + rx, y: markCenterY), control: CGPoint(x: 512 + rx * waist, y: markCenterY + ry * waist))
diamond.addQuadCurve(to: CGPoint(x: 512, y: markCenterY - ry), control: CGPoint(x: 512 + rx * waist, y: markCenterY - ry * waist))
diamond.addQuadCurve(to: CGPoint(x: 512 - rx, y: markCenterY), control: CGPoint(x: 512 - rx * waist, y: markCenterY - ry * waist))
diamond.addQuadCurve(to: CGPoint(x: 512, y: markCenterY + ry), control: CGPoint(x: 512 - rx * waist, y: markCenterY + ry * waist))
diamond.closeSubpath()

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -5), blur: 12, color: rgb(0.02, 0.24, 0.17, 0.30))
ctx.addPath(diamond)
ctx.setFillColor(rgb(0.985, 0.985, 0.960))
ctx.fillPath()
ctx.restoreGState()

guard let image = ctx.makeImage() else { exit(1) }
let rep = NSBitmapImageRep(cgImage: image)
guard let png = rep.representation(using: .png, properties: [:]) else { exit(1) }
do {
    try png.write(to: URL(fileURLWithPath: outPath))
    print("wrote \(outPath)")
} catch {
    FileHandle.standardError.write("write failed: \(error)\n".data(using: .utf8)!)
    exit(1)
}
