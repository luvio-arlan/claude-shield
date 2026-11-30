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
            let lanternRed = Color(red: 0.835, green: 0.255, blue: 0.200)
            let candle = Color(red: 1.000, green: 0.820, blue: 0.450)
            let wood = Color(red: 0.360, green: 0.240, blue: 0.150)
            let straw = Color(red: 0.835, green: 0.690, blue: 0.440)
            let strawDark = Color(red: 0.620, green: 0.470, blue: 0.260)
            let plumRed = Color(red: 0.870, green: 0.215, blue: 0.300)
            let plumPink = Color(red: 0.985, green: 0.700, blue: 0.735)
            let celadon = Color(red: 0.640, green: 0.820, blue: 0.795)    // 汝窑天青
            let celadonDeep = Color(red: 0.330, green: 0.545, blue: 0.560)
            let starBlue = Color(red: 0.420, green: 0.760, blue: 1.000)   // 曜变星斑
            let tenmoku = Color(red: 0.090, green: 0.070, blue: 0.060)
            let futouInk = Color(red: 0.100, green: 0.100, blue: 0.120)   // 幞头乌纱
            let ivory = Color(red: 0.960, green: 0.925, blue: 0.835)
            let vermilion = Color(red: 0.860, green: 0.270, blue: 0.190)
            let rainDrop = Color(red: 0.700, green: 0.820, blue: 0.880)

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

            // Arms by level personality: 2/5 wave, 7+ raise both arms, others rest.
            if level >= 7 {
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
            } else if level == 1 || level == 5 {
                rect(ox, oy + 3, 2, 2, bodyMain)
                rect(ox + 12, oy + 3, 2, 1, bodyMain)
            } else {
                rect(ox, oy + 3, 2, 2, bodyMain)
                rect(ox + 12, oy + 3, 2, 2, bodyShade)
            }

            // Two pairs of legs
            for lx in [2, 4, 9, 11] {
                rect(ox + lx, oy + 6, 1, 2, lx >= 9 ? bodyShade : bodyMain)
            }

            // Eyes
            switch level {
            case 3, 9:
                // 含笑眼 ^ ^
                px(ox + 4, oy + 2, eyeDark)
                px(ox + 3, oy + 3, eyeDark)
                px(ox + 5, oy + 3, eyeDark)
                px(ox + 9, oy + 2, eyeDark)
                px(ox + 8, oy + 3, eyeDark)
                px(ox + 10, oy + 3, eyeDark)
            case 5:
                // 曜变星瞳
                rect(ox + 4, oy + 2, 1, 2, starBlue)
                rect(ox + 9, oy + 2, 1, 2, starBlue)
                px(ox + 4, oy + 2, Color.white)
                px(ox + 9, oy + 2, Color.white)
            case 7:
                // 横眉
                rect(ox + 3, oy + 1, 2, 1, bodyShade)
                rect(ox + 9, oy + 1, 2, 1, bodyShade)
                rect(ox + 4, oy + 2, 1, 2, eyeDark)
                rect(ox + 9, oy + 2, 1, 2, eyeDark)
            case 8:
                rect(ox + 4, oy + 2, 1, 2, jadeCore)
                rect(ox + 9, oy + 2, 1, 2, jadeCore)
                px(ox + 3, oy + 2, Color.white)
                px(ox + 10, oy + 2, Color.white)
            default:
                rect(ox + 4, oy + 2, 1, 2, eyeDark)
                rect(ox + 9, oy + 2, 1, 2, eyeDark)
                if level == 4 {
                    px(ox + 4, oy + 2, Color.white)
                    px(ox + 9, oy + 2, Color.white)
                }
            }

            // Headwear
            switch level {
            case 2:
                // 斗笠
                rect(ox + 6, oy - 4, 2, 1, straw)
                rect(ox + 4, oy - 3, 6, 1, straw)
                rect(ox + 2, oy - 2, 10, 1, straw)
                rect(ox, oy - 1, 14, 1, strawDark)
            case 3:
                // 簪花：鬓边一朵红梅
                px(ox + 3, oy - 1, goldLight)
                px(ox + 2, oy - 1, plumRed)
                px(ox + 4, oy - 1, plumRed)
                px(ox + 3, oy - 2, plumRed)
                px(ox + 3, oy, plumRed)
                px(ox + 5, oy - 2, plumPink)
            case 6...9:
                // 展脚幞头：乌纱帽 + 两侧长翅
                let cap: Color = level == 9 ? goldMain : futouInk
                let wing: Color = level == 9 ? goldDark : futouInk
                rect(ox + 4, oy - 3, 6, 3, cap)
                rect(ox + 5, oy - 4, 4, 1, cap)
                rect(ox - 1, oy - 2, 5, 1, wing)
                rect(ox + 10, oy - 2, 5, 1, wing)
                if level >= 8 {
                    rect(ox + 4, oy - 1, 6, 1, goldMain)
                    px(ox - 1, oy - 2, goldLight)
                    px(ox + 14, oy - 2, goldLight)
                }
                if level == 9 {
                    px(ox + 7, oy - 2, jadeCore)
                    px(ox + 6, oy - 4, goldLight)
                } else {
                    px(ox + 5, oy - 4, Color.white.opacity(0.35))
                }
            default:
                break
            }

            // Right-side level signature prop
            switch level {
            case 1:
                // 提灯：一盏暖烛
                rect(ox + 14, oy + 3, 2, 1, wood)
                px(ox + 15, oy + 4, wood)
                rect(ox + 14, oy + 5, 3, 1, goldDark)
                rect(ox + 14, oy + 6, 3, 2, lanternRed)
                px(ox + 15, oy + 6, candle)
                px(ox + 15, oy + 8, goldDark)
            case 2:
                px(ox + 16, oy, rainDrop)
                px(ox + 15, oy + 2, rainDrop)
                px(ox + 17, oy + 3, rainDrop)
                px(ox + 16, oy + 5, rainDrop)
            case 3:
                // 一枝疏梅
                px(ox + 14, oy + 5, wood)
                px(ox + 15, oy + 4, wood)
                px(ox + 16, oy + 3, wood)
                px(ox + 17, oy + 2, wood)
                px(ox + 15, oy + 3, plumRed)
                px(ox + 17, oy + 1, plumRed)
                px(ox + 16, oy + 4, plumPink)
            case 4:
                drawPixelShield(ox: ox + 13, oy: oy + 1, rim: celadonDeep, core: celadon, glint: .white, px: px)
            case 5:
                // 手捧建盏
                rect(ox + 14, oy + 2, 4, 1, Color(red: 0.50, green: 0.32, blue: 0.18))
                rect(ox + 14, oy + 3, 4, 1, tenmoku)
                px(ox + 15, oy + 3, starBlue)
                rect(ox + 15, oy + 4, 2, 1, tenmoku)
                px(ox + 16, oy, starBlue)
                px(ox + 15, oy - 1, Color.white)
            case 6:
                // 手持笏板
                rect(ox + 14, oy, 1, 5, ivory)
                px(ox + 14, oy + 4, ivory.opacity(0.7))
            case 7:
                drawPixelShield(ox: ox + 13, oy: oy + 1, rim: goldMain, core: vermilion, glint: goldLight, px: px)
            case 8:
                drawPixelShield(ox: ox + 13, oy: oy + 1, rim: goldMain, core: jadeCore, glint: .white, px: px)
                px(ox + 16, oy - 3, goldLight)
            default:
                drawPixelShield(ox: ox + 13, oy: oy + 1, rim: goldMain, core: jadeCore, glint: .white, px: px)
                px(ox + 17, oy - 4, goldLight)
                px(ox, oy - 4, jadeDeep)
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

// MARK: - 九品宋韵卡面配色 (Song Dynasty Glaze & Silk Palettes)

struct GuardianCardFinish {
    let bgGradient: [Color]
    let isLightFace: Bool
    let foilPrimary: Color
    let foilSecondary: Color
    let rimAccent: Color

    static func forLevel(_ level: Int) -> GuardianCardFinish {
        switch level {
        case 1:
            // LV.1 定窑月白 — 牙白瓷面 · 暖烛 · 金扣芒口
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.984, green: 0.973, blue: 0.941),
                    Color(red: 0.953, green: 0.925, blue: 0.867),
                    Color(red: 0.910, green: 0.867, blue: 0.776)
                ],
                isLightFace: true,
                foilPrimary: Color(red: 0.780, green: 0.450, blue: 0.240),
                foilSecondary: Color(red: 0.360, green: 0.560, blue: 0.500),
                rimAccent: Color(red: 0.780, green: 0.660, blue: 0.480)
            )
        case 2:
            // LV.2 米家烟雨 — 水墨云山 · 斜风细雨
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.102, green: 0.122, blue: 0.145),
                    Color(red: 0.165, green: 0.196, blue: 0.224),
                    Color(red: 0.235, green: 0.271, blue: 0.298)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.880, green: 0.910, blue: 0.910),
                foilSecondary: Color(red: 0.860, green: 0.740, blue: 0.550),
                rimAccent: Color(red: 0.640, green: 0.700, blue: 0.720)
            )
        case 3:
            // LV.3 孤山疏影 — 绢本 · 墨梅 · 一点朱红
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.961, green: 0.925, blue: 0.867),
                    Color(red: 0.922, green: 0.867, blue: 0.776),
                    Color(red: 0.867, green: 0.788, blue: 0.671)
                ],
                isLightFace: true,
                foilPrimary: Color(red: 0.760, green: 0.200, blue: 0.240),
                foilSecondary: Color(red: 0.320, green: 0.270, blue: 0.240),
                rimAccent: Color(red: 0.740, green: 0.600, blue: 0.440)
            )
        case 4:
            // LV.4 汝窑天青 — 雨过天青 · 冰裂开片
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.863, green: 0.910, blue: 0.894),
                    Color(red: 0.761, green: 0.847, blue: 0.831),
                    Color(red: 0.655, green: 0.769, blue: 0.757)
                ],
                isLightFace: true,
                foilPrimary: Color(red: 0.170, green: 0.420, blue: 0.440),
                foilSecondary: Color(red: 0.560, green: 0.520, blue: 0.440),
                rimAccent: Color(red: 0.520, green: 0.680, blue: 0.680)
            )
        case 5:
            // LV.5 建窑曜变 — 黑釉盏心 · 蓝紫星斑
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.027, green: 0.031, blue: 0.047),
                    Color(red: 0.067, green: 0.078, blue: 0.114),
                    Color(red: 0.020, green: 0.024, blue: 0.031)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.400, green: 0.740, blue: 1.000),
                foilSecondary: Color(red: 0.720, green: 0.550, blue: 0.980),
                rimAccent: Color(red: 0.440, green: 0.620, blue: 0.920)
            )
        case 6:
            // LV.6 溪山行旅 — 古绢赭色 · 雨点皴巨嶂
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.169, green: 0.137, blue: 0.098),
                    Color(red: 0.235, green: 0.192, blue: 0.145),
                    Color(red: 0.118, green: 0.098, blue: 0.071)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.920, green: 0.820, blue: 0.620),
                foilSecondary: Color(red: 0.800, green: 0.580, blue: 0.380),
                rimAccent: Color(red: 0.760, green: 0.660, blue: 0.480)
            )
        case 7:
            // LV.7 赤壁夜游 — 夜江明月 · 朱崖孤舟
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.043, green: 0.071, blue: 0.141),
                    Color(red: 0.094, green: 0.102, blue: 0.192),
                    Color(red: 0.169, green: 0.078, blue: 0.094)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.980, green: 0.920, blue: 0.760),
                foilSecondary: Color(red: 0.900, green: 0.380, blue: 0.270),
                rimAccent: Color(red: 0.900, green: 0.600, blue: 0.440)
            )
        case 8:
            // LV.8 千里青绿 — 石青石绿 · 赭石山脚
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.043, green: 0.165, blue: 0.243),
                    Color(red: 0.071, green: 0.282, blue: 0.357),
                    Color(red: 0.114, green: 0.416, blue: 0.369)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.480, green: 0.880, blue: 0.740),
                foilSecondary: Color(red: 0.970, green: 0.810, blue: 0.470),
                rimAccent: Color(red: 0.520, green: 0.820, blue: 0.750)
            )
        default:
            // LV.9 瑞鹤祥云 — 天青长空 · 群鹤 · 泥金
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.051, green: 0.227, blue: 0.357),
                    Color(red: 0.122, green: 0.388, blue: 0.533),
                    Color(red: 0.310, green: 0.580, blue: 0.686)
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.990, green: 0.850, blue: 0.490),
                foilSecondary: Color(red: 0.970, green: 0.980, blue: 0.990),
                rimAccent: Color(red: 0.970, green: 0.830, blue: 0.520)
            )
        }
    }

    /// Surface-safe accent for text/progress controls outside the card face (high contrast in Light & Dark Mode).
    static func surfaceAccent(forLevel level: Int, palette: ShieldPalette) -> Color {
        switch level {
        case 1, 6: return palette.warnAmber
        case 2, 4, 5: return palette.titaniumAccent
        case 3, 7: return palette.claudeSpark
        case 8: return palette.safeGreen
        default: return palette.warnAmber
        }
    }

    /// 朱砂印泥：卡面品级印章。
    static let sealVermilion = Color(red: 0.745, green: 0.188, blue: 0.145)
}

// MARK: - 3D Floating Collector Art Pass (Zero Bank Chip, Zero Hard Stripe, Silky Parallax)

struct GuardianIdCardView: View {
    let edition: GuardianRankEdition
    let serialText: String
    let holderLabel: String
    var isLocked: Bool = false
    /// When set, the chip shows the holder's real level (a worn card never changes the level).
    var holderLevel: Int? = nil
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

            // 3. 每张卡独有的光效（烛影、雨丝、暗香、云破天光、曜变虹彩、山岚、月涌、泥金、流金）
            GuardianCardSheen(
                level: edition.level,
                nx: nx,
                ny: ny,
                hovering: hovering.value,
                animate: hovering.value && !reduceMotion
            )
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

                    Text("LV.\(holderLevel ?? edition.level)")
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
                            HStack(alignment: .center, spacing: 7) {
                                // 宋体标题 + 朱砂品级印
                                Text(edition.title)
                                    .font(.custom("Songti SC", size: cardWidth >= 320 ? 25 : 22).weight(.heavy))
                                    .foregroundColor(primaryInk)
                                    .lineLimit(1)
                                    .fixedSize()
                                Text(edition.sealGlyph)
                                    .font(.custom("Songti SC", size: cardWidth >= 320 ? 13 : 12).weight(.bold))
                                    .foregroundColor(Color(red: 0.99, green: 0.95, blue: 0.90))
                                    .frame(width: cardWidth >= 320 ? 21 : 19, height: cardWidth >= 320 ? 21 : 19)
                                    .background(
                                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                                            .fill(GuardianCardFinish.sealVermilion.opacity(0.92))
                                    )
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                                            .inset(by: 1.5)
                                            .strokeBorder(Color.white.opacity(0.45), lineWidth: 0.6)
                                    )
                                    .rotationEffect(.degrees(-4))
                            }
                            Text("\(edition.editionName) · \(edition.realm.name.components(separatedBy: " · ").first ?? "")")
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
