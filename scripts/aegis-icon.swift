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

// 1) Ivory porcelain squircle (Big Sur grid: 824pt body, 100pt margin) with a soft drop shadow.
let body = CGRect(x: 100, y: 100, width: 824, height: 824)
let squircle = CGPath(roundedRect: body, cornerWidth: 186, cornerHeight: 186, transform: nil)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 34, color: rgb(0.10, 0.09, 0.06, 0.28))
ctx.addPath(squircle)
ctx.setFillColor(rgb(0.95, 0.94, 0.90))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(squircle)
ctx.clip()
ctx.drawLinearGradient(gradient([rgb(0.975, 0.968, 0.940), rgb(0.925, 0.905, 0.860)]),
                       start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 100), options: [])
ctx.restoreGState()

// 2) Jade shield — same curve as AegisShieldShape (converted from y-down to y-up).
let sw: CGFloat = 440, sh: CGFloat = 512
let sx = (size - sw) / 2, top = (size + sh) / 2 + 6
func pt(_ nx: CGFloat, _ ny: CGFloat) -> CGPoint { CGPoint(x: sx + sw * nx, y: top - sh * ny) }
let shield = CGMutablePath()
shield.move(to: pt(0.5, 0))
shield.addCurve(to: pt(1.0, 0.16), control1: pt(0.72, 0.04), control2: pt(0.90, 0.08))
shield.addCurve(to: pt(0.5, 1.0), control1: pt(1.0, 0.62), control2: pt(0.78, 0.86))
shield.addCurve(to: pt(0.0, 0.16), control1: pt(0.22, 0.86), control2: pt(0.0, 0.62))
shield.addCurve(to: pt(0.5, 0.0), control1: pt(0.10, 0.08), control2: pt(0.28, 0.04))
shield.closeSubpath()

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -16), blur: 30, color: rgb(0.02, 0.26, 0.19, 0.30))
ctx.addPath(shield)
ctx.setFillColor(rgb(0.07, 0.55, 0.40))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(shield)
ctx.clip()
ctx.drawLinearGradient(gradient([rgb(0.16, 0.73, 0.53), rgb(0.03, 0.42, 0.31)]),
                       start: CGPoint(x: 512, y: top), end: CGPoint(x: 512, y: top - sh), options: [])
// Specular sheen across the upper third.
ctx.drawLinearGradient(gradient([rgb(1, 1, 1, 0.22), rgb(1, 1, 1, 0.0)]),
                       start: CGPoint(x: 512, y: top), end: CGPoint(x: 512, y: top - sh * 0.45), options: [])
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(shield)
ctx.setStrokeColor(rgb(1, 1, 1, 0.30))
ctx.setLineWidth(5)
ctx.strokePath()
ctx.restoreGState()

// 3) Ivory globe meridian (the browser) — same proportions as AegisMeridianShape.
let d: CGFloat = 238
let globe = CGRect(x: 512 - d / 2, y: top - sh * 0.47 - d / 2, width: d, height: d)
ctx.saveGState()
ctx.setStrokeColor(rgb(0.975, 0.970, 0.940))
ctx.setLineWidth(21)
ctx.setLineCap(.round)
ctx.strokeEllipse(in: globe)
ctx.strokeEllipse(in: globe.insetBy(dx: d * 0.27, dy: 0))
ctx.move(to: CGPoint(x: globe.minX, y: globe.midY))
ctx.addLine(to: CGPoint(x: globe.maxX, y: globe.midY))
ctx.strokePath()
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
