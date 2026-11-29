import SwiftUI

// MARK: - Pixel 小 C (Clawd) Mascot Renderer (Faithful to promo/pixel/sprites.js 14×8 silhouette)

struct ClawdPixelMascot: View {
    let level: Int
    var pixelSize: CGFloat = 4.0
    var showShadow: Bool = true

    private let gridW: Int = 19
    private let gridH: Int = 13

    var body: some View {
        Canvas { ctx, _ in
            let s = pixelSize
            func px(_ x: Int, _ y: Int, _ color: Color) {
                ctx.fill(
                    Path(CGRect(x: CGFloat(x) * s, y: CGFloat(y) * s, width: s + 0.25, height: s + 0.25)),
                    with: .color(color)
                )
            }
            func rect(_ x: Int, _ y: Int, _ w: Int, _ h: Int, _ color: Color) {
                ctx.fill(
                    Path(CGRect(x: CGFloat(x) * s, y: CGFloat(y) * s, width: CGFloat(w) * s + 0.2, height: CGFloat(h) * s + 0.2)),
                    with: .color(color)
                )
            }

            let bodyMain = Color(red: 0.851, green: 0.467, blue: 0.341)   // #D97757
            let bodyTop = Color(red: 0.925, green: 0.604, blue: 0.475)    // #EC9A79
            let bodyShade = Color(red: 0.729, green: 0.369, blue: 0.247)  // #BA5E3F
            let eyeDark = Color(red: 0.08, green: 0.08, blue: 0.08)
            let jadeCore = Color(red: 0.220, green: 0.835, blue: 0.604)   // #38D59A
            let jadeDeep = Color(red: 0.055, green: 0.478, blue: 0.322)   // #0E7A52
            let goldMain = Color(red: 0.980, green: 0.788, blue: 0.310)   // #FAC94F
            let goldLight = Color(red: 1.000, green: 0.945, blue: 0.720)
            let goldDark = Color(red: 0.785, green: 0.530, blue: 0.125)
            let tealVisor = Color(red: 0.24, green: 0.82, blue: 0.84)

            let ox = 1
            let oy = 4

            if showShadow {
                rect(ox + 2, oy + 8, 10, 1, Color.black.opacity(0.22))
            }

            // Main 10×6 rectangular torso
            rect(ox + 2, oy, 10, 1, bodyTop)
            rect(ox + 2, oy + 1, 9, 4, bodyMain)
            rect(ox + 11, oy + 1, 1, 4, bodyShade)
            rect(ox + 2, oy + 5, 10, 1, bodyShade)

            // Arms by level personality
            if level >= 5 {
                rect(ox, oy + 1, 2, 1, bodyMain)
                px(ox, oy, bodyTop)
                px(ox + 1, oy + 2, bodyShade)
                rect(ox + 12, oy + 1, 2, 1, bodyMain)
                px(ox + 13, oy, bodyTop)
                px(ox + 12, oy + 2, bodyShade)
            } else if level == 2 {
                rect(ox, oy + 3, 2, 2, bodyMain)
                rect(ox + 12, oy + 1, 2, 1, bodyMain)
                px(ox + 13, oy, bodyTop)
                px(ox + 12, oy + 2, bodyShade)
            } else {
                rect(ox, oy + 3, 2, 2, bodyMain)
                rect(ox + 12, oy + 3, 2, 2, bodyShade)
            }

            // Two pairs of legs
            for lx in [2, 4, 9, 11] {
                rect(ox + lx, oy + 6, 1, 2, lx >= 9 ? bodyShade : bodyMain)
            }

            // Eyes & facial gear
            switch level {
            case 2:
                rect(ox + 2, oy + 1, 10, 1, tealVisor)
                px(ox + 4, oy + 1, Color.white.opacity(0.85))
                rect(ox + 4, oy + 2, 1, 2, eyeDark)
                rect(ox + 9, oy + 2, 1, 2, eyeDark)
            case 3:
                px(ox + 4, oy + 2, eyeDark)
                px(ox + 3, oy + 3, eyeDark)
                px(ox + 5, oy + 3, eyeDark)
                px(ox + 9, oy + 2, eyeDark)
                px(ox + 8, oy + 3, eyeDark)
                px(ox + 10, oy + 3, eyeDark)
            case 4, 5:
                rect(ox + 3, oy + 2, 8, 1, Color.black)
                rect(ox + 3, oy + 3, 2, 1, Color.black)
                rect(ox + 9, oy + 3, 2, 1, Color.black)
                px(ox + 4, oy + 2, Color.white)
                px(ox + 9, oy + 2, Color.white)
            case 6:
                rect(ox + 4, oy + 2, 1, 2, jadeCore)
                rect(ox + 9, oy + 2, 1, 2, jadeCore)
                px(ox + 3, oy + 2, Color.white)
                px(ox + 10, oy + 2, Color.white)
            default:
                rect(ox + 4, oy + 2, 1, 2, eyeDark)
                rect(ox + 9, oy + 2, 1, 2, eyeDark)
            }

            // Golden 3-point Pixel Crown (LV.5 & LV.6)
            if level >= 5 {
                let cy = oy - 3
                px(ox + 3, cy, goldLight)
                px(ox + 6, cy - 1, goldLight)
                px(ox + 7, cy - 1, goldLight)
                px(ox + 10, cy, goldLight)
                rect(ox + 3, cy + 1, 8, 1, goldMain)
                rect(ox + 3, cy + 2, 8, 1, goldDark)
                px(ox + 6, cy + 1, level == 6 ? jadeCore : Color.white)
                px(ox + 7, cy + 1, level == 6 ? jadeCore : goldLight)
            }

            // Right-side level signature prop
            switch level {
            case 1:
                px(ox + 15, oy + 1, jadeCore)
                px(ox + 16, oy + 1, jadeCore.opacity(0.45))
            case 2:
                px(ox + 16, oy - 3, goldLight)
                px(ox + 15, oy - 2, goldMain)
                px(ox + 16, oy - 1, goldMain)
            case 3:
                drawPixelShield(ox: ox + 13, oy: oy + 1, rim: jadeDeep, core: jadeCore, glint: .white, px: px)
            case 4:
                drawPixelShield(ox: ox + 13, oy: oy + 1, rim: goldMain, core: jadeCore, glint: goldLight, px: px)
            case 5:
                px(ox + 15, oy - 1, goldLight)
                px(ox + 16, oy - 2, goldMain)
                px(ox + 16, oy, goldMain)
                px(ox + 17, oy - 1, goldLight)
                px(ox, oy - 2, jadeCore)
            default:
                drawPixelShield(ox: ox + 13, oy: oy + 1, rim: goldMain, core: jadeCore, glint: .white, px: px)
                px(ox, oy - 2, jadeCore)
                px(ox + 16, oy - 2, goldLight)
            }
        }
        .frame(width: CGFloat(gridW) * pixelSize, height: CGFloat(gridH) * pixelSize)
    }

    private func drawPixelShield(
        ox: Int,
        oy: Int,
        rim: Color,
        core: Color,
        glint: Color,
        px: (Int, Int, Color) -> Void
    ) {
        let rows = [
            ".RRR.",
            "RGGGR",
            "RGWGR",
            "RGGGR",
            ".RGR.",
            "..R.."
        ]
        for (ry, row) in rows.enumerated() {
            for (rx, ch) in row.enumerated() {
                switch ch {
                case "R": px(ox + rx, oy + ry, rim)
                case "G": px(ox + rx, oy + ry, core)
                case "W": px(ox + rx, oy + ry, glint)
                default: break
                }
            }
        }
    }
}

// MARK: - Artistic Edition Palettes (6 Gallery-Grade Worlds)

struct GuardianCardFinish {
    let bgGradient: [Color]
    let isLightFace: Bool
    let foilPrimary: Color
    let foilSecondary: Color
    let rimAccent: Color

    static func forLevel(_ level: Int) -> GuardianCardFinish {
        switch level {
        case 1:
            // LV.1 晨雾瓷白 — Warm Washi Paper & Apricot Sunrise
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.992, green: 0.980, blue: 0.957),
                    Color(red: 0.961, green: 0.933, blue: 0.890),
                    Color(red: 0.933, green: 0.892, blue: 0.838)
                ],
                isLightFace: true,
                foilPrimary: Color(red: 0.851, green: 0.467, blue: 0.341),
                foilSecondary: Color(red: 0.145, green: 0.640, blue: 0.465),
                rimAccent: Color(red: 0.82, green: 0.74, blue: 0.65)
            )
        case 2:
            // LV.2 岚山夜露 — Misty Kyoto Twilight Teal
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.055, green: 0.118, blue: 0.155),
                    Color(red: 0.088, green: 0.188, blue: 0.232),
                    Color(red: 0.125, green: 0.255, blue: 0.285)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.360, green: 0.875, blue: 0.850),
                foilSecondary: Color(red: 0.960, green: 0.840, blue: 0.560),
                rimAccent: Color(red: 0.400, green: 0.830, blue: 0.815)
            )
        case 3:
            // LV.3 翡翠林岚 — Emerald Jade Silk Sanctuary
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.032, green: 0.165, blue: 0.125),
                    Color(red: 0.062, green: 0.295, blue: 0.215),
                    Color(red: 0.030, green: 0.135, blue: 0.105)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.280, green: 0.900, blue: 0.665),
                foilSecondary: Color(red: 0.720, green: 0.965, blue: 0.855),
                rimAccent: Color(red: 0.320, green: 0.860, blue: 0.640)
            )
        case 4:
            // LV.4 暗夜流金 — Obsidian Urushi Lacquer & Kintsugi Gold
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.072, green: 0.074, blue: 0.088),
                    Color(red: 0.118, green: 0.108, blue: 0.098),
                    Color(red: 0.055, green: 0.058, blue: 0.068)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.960, green: 0.790, blue: 0.425),
                foilSecondary: Color(red: 0.865, green: 0.485, blue: 0.345),
                rimAccent: Color(red: 0.935, green: 0.765, blue: 0.400)
            )
        case 5:
            // LV.5 暮霞赤铜 — Claude Golden-Hour Terracotta Horizon
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.135, green: 0.078, blue: 0.098),
                    Color(red: 0.385, green: 0.165, blue: 0.125),
                    Color(red: 0.620, green: 0.285, blue: 0.185)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.980, green: 0.755, blue: 0.470),
                foilSecondary: Color(red: 0.910, green: 0.510, blue: 0.365),
                rimAccent: Color(red: 0.955, green: 0.665, blue: 0.455)
            )
        default:
            // LV.6 极光星穹 — Cosmic Obsidian & Silk Northern Lights
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.042, green: 0.052, blue: 0.088),
                    Color(red: 0.078, green: 0.108, blue: 0.162),
                    Color(red: 0.040, green: 0.050, blue: 0.078)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.310, green: 0.920, blue: 0.695),
                foilSecondary: Color(red: 0.975, green: 0.790, blue: 0.435),
                rimAccent: Color(red: 0.520, green: 0.895, blue: 0.765)
            )
        }
    }

    /// Surface-safe accent for text/progress controls outside the dark card face (high contrast in Light & Dark Mode).
    static func surfaceAccent(forLevel level: Int, palette: ShieldPalette) -> Color {
        switch level {
        case 1: return palette.claudeSpark
        case 2: return palette.titaniumAccent
        case 3: return palette.safeGreen
        case 4: return palette.warnAmber
        case 5: return palette.claudeSpark
        default: return palette.safeGreen
        }
    }
}

// MARK: - 3D Floating Collector Art Pass (Zero Bank Chip, Zero Hard Stripe, Silky Parallax)

struct GuardianIdCardView: View {
    let edition: GuardianRankEdition
    let serialText: String
    let holderLabel: String
    var isLocked: Bool = false
    var cardWidth: CGFloat = 294
    var onTap: (() -> Void)? = nil

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var hoverNorm = LocalState<CGPoint>(.zero)
    @StateObject private var hovering = LocalState(false)

    private var cardHeight: CGFloat { round(cardWidth * 0.625) }
    private var finish: GuardianCardFinish { GuardianCardFinish.forLevel(edition.level) }

    var body: some View {
        Group {
            if let onTap {
                Button(action: onTap) { cardVisual }
                    .buttonStyle(.plain)
            } else {
                cardVisual
            }
        }
    }

    private var cardVisual: some View {
        let nx = hovering.value ? hoverNorm.value.x : -0.25
        let ny = hovering.value ? hoverNorm.value.y : -0.25
        let primaryInk: Color = finish.isLightFace ? Color(red: 0.12, green: 0.11, blue: 0.10) : Color.white
        let mutedInk: Color = finish.isLightFace ? Color(red: 0.44, green: 0.40, blue: 0.36) : Color.white.opacity(0.66)
        let corner: CGFloat = cardWidth >= 320 ? 20 : 18
        let pxScale: CGFloat = cardWidth >= 320 ? 4.4 : 3.8

        return ZStack {
            // 1. Base painterly gradient sky
            RoundedRectangle(cornerRadius: corner, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: finish.bgGradient,
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )

            // 2. Bespoke artistic scenery per level (Silk hills, Kintsugi gold rivers, Dusk clouds, Aurora)
            GuardianCardArtworkLayer(level: edition.level)
                .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
                .allowsHitTesting(false)

            // 3. Seamless liquid-silk interactive light (ZERO hard seams or stripes)
            GeometryReader { geo in
                let w = geo.size.width
                let h = geo.size.height
                ZStack {
                    RadialGradient(
                        colors: [
                            finish.foilPrimary.opacity(hovering.value ? (finish.isLightFace ? 0.24 : 0.28) : (finish.isLightFace ? 0.10 : 0.12)),
                            finish.foilSecondary.opacity(hovering.value ? (finish.isLightFace ? 0.10 : 0.12) : 0.03),
                            Color.clear
                        ],
                        center: UnitPoint(x: 0.5 + nx * 0.44, y: 0.5 + ny * 0.44),
                        startRadius: 0,
                        endRadius: w * 0.78
                    )

                    if hovering.value {
                        RadialGradient(
                            colors: [
                                Color.white.opacity(finish.isLightFace ? 0.34 : 0.14),
                                Color.clear
                            ],
                            center: UnitPoint(x: 0.5 + nx * 0.48, y: 0.5 + ny * 0.48),
                            startRadius: 0,
                            endRadius: w * 0.44
                        )
                    }
                }
                .frame(width: w, height: h)
            }
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
            .allowsHitTesting(false)

            // 4. Editorial Collector Pass Layout (Zero Bank-Card Chip)
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .center) {
                    Text("CLAUDE SHIELD")
                        .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                        .tracking(1.8)
                        .foregroundColor(mutedInk)

                    Spacer(minLength: 6)

                    Text("LV.\(edition.level)")
                        .font(.system(size: 11, weight: .heavy, design: .monospaced))
                        .foregroundColor(finish.isLightFace ? primaryInk : finish.foilPrimary)
                        .padding(.horizontal, 8.5)
                        .frame(height: 20)
                        .background(
                            Capsule().fill(
                                finish.isLightFace
                                    ? Color.black.opacity(0.055)
                                    : Color.black.opacity(0.28)
                            )
                        )
                        .overlay(
                            Capsule().strokeBorder(finish.rimAccent.opacity(0.48), lineWidth: 0.75)
                        )
                }

                Spacer(minLength: 8)

                // Center Art Composition: Editorial Title (Left) + Parallax Pixel 小 C (Right)
                HStack(alignment: .center, spacing: 10) {
                    VStack(alignment: .leading, spacing: 7) {
                        Capsule()
                            .fill(
                                LinearGradient(
                                    colors: [finish.foilPrimary, finish.foilSecondary],
                                    startPoint: .leading,
                                    endPoint: .trailing
                                )
                            )
                            .frame(width: 22, height: 2.5)

                        VStack(alignment: .leading, spacing: 3) {
                            Text(edition.title)
                                .font(.system(size: cardWidth >= 320 ? 24 : 21, weight: .bold, design: .rounded))
                                .foregroundColor(primaryInk)
                            Text(edition.editionName)
                                .font(.system(size: 12, weight: .medium))
                                .foregroundColor(mutedInk)
                                .lineLimit(1)
                        }
                    }

                    Spacer(minLength: 4)

                    // Pixel 小 C floating gently with 3D depth parallax on hover
                    ZStack {
                        Circle()
                            .fill(
                                RadialGradient(
                                    colors: [
                                        finish.foilPrimary.opacity(finish.isLightFace ? 0.20 : 0.26),
                                        Color.clear
                                    ],
                                    center: .center,
                                    startRadius: 2,
                                    endRadius: 46
                                )
                            )
                            .frame(width: 88, height: 88)

                        ClawdPixelMascot(level: edition.level, pixelSize: pxScale, showShadow: true)
                            .offset(
                                x: (hovering.value && !reduceMotion) ? CGFloat(nx) * 4.5 : 0,
                                y: (hovering.value && !reduceMotion) ? CGFloat(ny) * 3.0 : 0
                            )
                    }
                    .frame(width: CGFloat(19) * pxScale, height: CGFloat(13) * pxScale)
                }

                Spacer(minLength: 8)

                // Bottom Collector Serial & Identity Line
                HStack(alignment: .center) {
                    Text(serialText)
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .tracking(1.3)
                        .foregroundColor(mutedInk)

                    Spacer(minLength: 6)

                    if isLocked {
                        HStack(spacing: 4) {
                            Image(systemName: "lock.fill")
                                .font(.system(size: 10, weight: .semibold))
                            Text("战力 \(edition.minPower) 解锁")
                                .font(.system(size: 11, weight: .semibold))
                        }
                        .foregroundColor(mutedInk)
                    } else {
                        Text(holderLabel)
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(mutedInk)
                            .lineLimit(1)
                    }
                }
            }
            .padding(.horizontal, cardWidth >= 320 ? 22 : 19)
            .padding(.vertical, cardWidth >= 320 ? 18 : 16)
        }
        .frame(width: cardWidth, height: cardHeight)
        .overlay(
            RoundedRectangle(cornerRadius: corner, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            Color.white.opacity(finish.isLightFace ? 0.88 : (hovering.value ? 0.52 : 0.24)),
                            finish.rimAccent.opacity(hovering.value ? 0.65 : 0.34),
                            Color.white.opacity(finish.isLightFace ? 0.30 : 0.08)
                        ],
                        startPoint: UnitPoint(x: 0.5 + nx * 0.5, y: 0.0),
                        endPoint: UnitPoint(x: 0.5 - nx * 0.5, y: 1.0)
                    ),
                    lineWidth: hovering.value ? 1.3 : 0.95
                )
        )
        .background(
            RoundedRectangle(cornerRadius: corner, style: .continuous)
                .fill(finish.bgGradient.first ?? .black)
                .shadow(
                    color: (hovering.value ? finish.foilPrimary : Color.black).opacity(hovering.value ? 0.28 : 0.18),
                    radius: hovering.value ? 24 : 13,
                    x: CGFloat(nx) * -6,
                    y: hovering.value ? 13 : 7
                )
        )
        .scaleEffect((hovering.value && !reduceMotion) ? 1.022 : 1.0)
        .rotation3DEffect(.degrees((hovering.value && !reduceMotion) ? Double(-ny) * 6.5 : 0), axis: (x: 1, y: 0, z: 0), perspective: 0.48)
        .rotation3DEffect(.degrees((hovering.value && !reduceMotion) ? Double(nx) * 8.5 : 0), axis: (x: 0, y: 1, z: 0), perspective: 0.48)
        .animation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.78), value: hovering.value)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: hoverNorm.value)
        .contentShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
        .onContinuousHover { phase in
            switch phase {
            case .active(let loc):
                guard !reduceMotion else {
                    if !hovering.value { hovering.value = true }
                    return
                }
                let x = max(-1, min(1, (loc.x / max(1, cardWidth)) * 2 - 1))
                let y = max(-1, min(1, (loc.y / max(1, cardHeight)) * 2 - 1))
                if abs(x - hoverNorm.value.x) > 0.018 || abs(y - hoverNorm.value.y) > 0.018 {
                    hoverNorm.value = CGPoint(x: x, y: y)
                }
                if !hovering.value { hovering.value = true }
            case .ended:
                hovering.value = false
                hoverNorm.value = .zero
            }
        }
    }
}
