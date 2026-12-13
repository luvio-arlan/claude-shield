import SwiftUI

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

            let bodyMain = Color(red: 0.851, green: 0.467, blue: 0.341)
            let bodyTop = Color(red: 0.925, green: 0.604, blue: 0.475)
            let bodyShade = Color(red: 0.729, green: 0.369, blue: 0.247)
            let eyeDark = Color(red: 0.08, green: 0.08, blue: 0.08)
            let jadeCore = Color(red: 0.220, green: 0.835, blue: 0.604)
            let jadeDeep = Color(red: 0.055, green: 0.478, blue: 0.322)
            let goldMain = Color(red: 0.980, green: 0.788, blue: 0.310)
            let goldLight = Color(red: 1.000, green: 0.945, blue: 0.720)
            let goldDark = Color(red: 0.785, green: 0.530, blue: 0.125)
            let lanternRed = Color(red: 0.835, green: 0.255, blue: 0.200)
            let candle = Color(red: 1.000, green: 0.820, blue: 0.450)
            let wood = Color(red: 0.360, green: 0.240, blue: 0.150)
            let straw = Color(red: 0.835, green: 0.690, blue: 0.440)
            let strawDark = Color(red: 0.620, green: 0.470, blue: 0.260)
            let plumRed = Color(red: 0.870, green: 0.215, blue: 0.300)
            let plumPink = Color(red: 0.985, green: 0.700, blue: 0.735)
            let celadon = Color(red: 0.640, green: 0.820, blue: 0.795)
            let celadonDeep = Color(red: 0.330, green: 0.545, blue: 0.560)
            let starBlue = Color(red: 0.420, green: 0.760, blue: 1.000)
            let tenmoku = Color(red: 0.090, green: 0.070, blue: 0.060)
            let futouInk = Color(red: 0.100, green: 0.100, blue: 0.120)
            let ivory = Color(red: 0.960, green: 0.925, blue: 0.835)
            let vermilion = Color(red: 0.860, green: 0.270, blue: 0.190)
            let rainDrop = Color(red: 0.700, green: 0.820, blue: 0.880)

            let ox = 1
            let oy = 4

            if showShadow {
                rect(ox + 2, oy + 8, 10, 1, Color.black.opacity(0.22))
            }

            rect(ox + 2, oy, 10, 1, bodyTop)
            rect(ox + 2, oy + 1, 9, 4, bodyMain)
            rect(ox + 11, oy + 1, 1, 4, bodyShade)
            rect(ox + 2, oy + 5, 10, 1, bodyShade)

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

            for lx in [2, 4, 9, 11] {
                rect(ox + lx, oy + 6, 1, 2, lx >= 9 ? bodyShade : bodyMain)
            }

            switch level {
            case 3, 9:
                px(ox + 4, oy + 2, eyeDark)
                px(ox + 3, oy + 3, eyeDark)
                px(ox + 5, oy + 3, eyeDark)
                px(ox + 9, oy + 2, eyeDark)
                px(ox + 8, oy + 3, eyeDark)
                px(ox + 10, oy + 3, eyeDark)
            case 5:
                rect(ox + 4, oy + 2, 1, 2, starBlue)
                rect(ox + 9, oy + 2, 1, 2, starBlue)
                px(ox + 4, oy + 2, Color.white)
                px(ox + 9, oy + 2, Color.white)
            case 7:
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

            switch level {
            case 2:
                rect(ox + 6, oy - 4, 2, 1, straw)
                rect(ox + 4, oy - 3, 6, 1, straw)
                rect(ox + 2, oy - 2, 10, 1, straw)
                rect(ox, oy - 1, 14, 1, strawDark)
            case 3:
                px(ox + 3, oy - 1, goldLight)
                px(ox + 2, oy - 1, plumRed)
                px(ox + 4, oy - 1, plumRed)
                px(ox + 3, oy - 2, plumRed)
                px(ox + 3, oy, plumRed)
                px(ox + 5, oy - 2, plumPink)
            case 6...9:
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

            switch level {
            case 1:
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
                rect(ox + 14, oy + 2, 4, 1, Color(red: 0.50, green: 0.32, blue: 0.18))
                rect(ox + 14, oy + 3, 4, 1, tenmoku)
                px(ox + 15, oy + 3, starBlue)
                rect(ox + 15, oy + 4, 2, 1, tenmoku)
                px(ox + 16, oy, starBlue)
                px(ox + 15, oy - 1, Color.white)
            case 6:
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

struct GuardianCardFinish {
    let bgGradient: [Color]
    let foilPrimary: Color
    let foilSecondary: Color
    let rimAccent: Color

    static func forLevel(_ level: Int) -> GuardianCardFinish {
        switch level {
        case 1:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.984, green: 0.973, blue: 0.941),
                    Color(red: 0.953, green: 0.925, blue: 0.867),
                    Color(red: 0.910, green: 0.867, blue: 0.776)
                ],
                foilPrimary: Color(red: 0.780, green: 0.450, blue: 0.240),
                foilSecondary: Color(red: 0.360, green: 0.560, blue: 0.500),
                rimAccent: Color(red: 0.780, green: 0.660, blue: 0.480)
            )
        case 2:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.102, green: 0.122, blue: 0.145),
                    Color(red: 0.165, green: 0.196, blue: 0.224),
                    Color(red: 0.235, green: 0.271, blue: 0.298)
                ],
                foilPrimary: Color(red: 0.880, green: 0.910, blue: 0.910),
                foilSecondary: Color(red: 0.860, green: 0.740, blue: 0.550),
                rimAccent: Color(red: 0.640, green: 0.700, blue: 0.720)
            )
        case 3:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.961, green: 0.925, blue: 0.867),
                    Color(red: 0.922, green: 0.867, blue: 0.776),
                    Color(red: 0.867, green: 0.788, blue: 0.671)
                ],
                foilPrimary: Color(red: 0.760, green: 0.200, blue: 0.240),
                foilSecondary: Color(red: 0.320, green: 0.270, blue: 0.240),
                rimAccent: Color(red: 0.740, green: 0.600, blue: 0.440)
            )
        case 4:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.863, green: 0.910, blue: 0.894),
                    Color(red: 0.761, green: 0.847, blue: 0.831),
                    Color(red: 0.655, green: 0.769, blue: 0.757)
                ],
                foilPrimary: Color(red: 0.170, green: 0.420, blue: 0.440),
                foilSecondary: Color(red: 0.560, green: 0.520, blue: 0.440),
                rimAccent: Color(red: 0.520, green: 0.680, blue: 0.680)
            )
        case 5:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.027, green: 0.031, blue: 0.047),
                    Color(red: 0.067, green: 0.078, blue: 0.114),
                    Color(red: 0.020, green: 0.024, blue: 0.031)
                ],
                foilPrimary: Color(red: 0.400, green: 0.740, blue: 1.000),
                foilSecondary: Color(red: 0.720, green: 0.550, blue: 0.980),
                rimAccent: Color(red: 0.440, green: 0.620, blue: 0.920)
            )
        case 6:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.169, green: 0.137, blue: 0.098),
                    Color(red: 0.235, green: 0.192, blue: 0.145),
                    Color(red: 0.118, green: 0.098, blue: 0.071)
                ],
                foilPrimary: Color(red: 0.920, green: 0.820, blue: 0.620),
                foilSecondary: Color(red: 0.800, green: 0.580, blue: 0.380),
                rimAccent: Color(red: 0.760, green: 0.660, blue: 0.480)
            )
        case 7:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.043, green: 0.071, blue: 0.141),
                    Color(red: 0.094, green: 0.102, blue: 0.192),
                    Color(red: 0.169, green: 0.078, blue: 0.094)
                ],
                foilPrimary: Color(red: 0.76, green: 0.88, blue: 1),
                foilSecondary: Color(red: 0.900, green: 0.380, blue: 0.270),
                rimAccent: Color(red: 0.900, green: 0.600, blue: 0.440)
            )
        case 8:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.043, green: 0.165, blue: 0.243),
                    Color(red: 0.071, green: 0.282, blue: 0.357),
                    Color(red: 0.114, green: 0.416, blue: 0.369)
                ],
                foilPrimary: Color(red: 1, green: 0.75, blue: 0.37),
                foilSecondary: Color(red: 0.970, green: 0.810, blue: 0.470),
                rimAccent: Color(red: 0.520, green: 0.820, blue: 0.750)
            )
        default:
            return GuardianCardFinish(
                bgGradient: [
                    Color(red: 0.051, green: 0.227, blue: 0.357),
                    Color(red: 0.122, green: 0.388, blue: 0.533),
                    Color(red: 0.310, green: 0.580, blue: 0.686)
                ],
                foilPrimary: Color(red: 0.73, green: 0.97, blue: 0.96),
                foilSecondary: Color(red: 0.970, green: 0.980, blue: 0.990),
                rimAccent: Color(red: 0.970, green: 0.830, blue: 0.520)
            )
        }
    }

    static func surfaceAccent(forLevel level: Int, palette: ShieldPalette) -> Color {
        switch level {
        case 1, 6: return palette.warnAmber
        case 2, 4, 5: return palette.titaniumAccent
        case 3, 7: return palette.claudeSpark
        case 8: return palette.safeGreen
        default: return palette.warnAmber
        }
    }

    static let sealVermilion = Color(red: 0.745, green: 0.188, blue: 0.145)
}

struct GuardianIdCardView: View {
    let edition: GuardianRankEdition
    let serialText: String
    let holderLabel: String
    var isLocked: Bool = false
    var cardWidth: CGFloat = 294
    var nx: CGFloat = -0.25
    var ny: CGFloat = -0.25
    var hovering: Bool = false
    var animateSheen: Bool = false

    private var cardHeight: CGFloat { round(cardWidth * 0.625) }
    private var finish: GuardianCardFinish { GuardianCardFinish.forLevel(edition.level) }
    private var corner: CGFloat { cardWidth >= 320 ? 18 : 16 }

    var body: some View {
        let px = hovering ? nx : 0
        let py = hovering ? ny : 0
        let mutedInk = Color.white.opacity(0.90)

        ZStack {
            RoundedRectangle(cornerRadius: corner, style: .continuous)
                .fill(LinearGradient(colors: finish.bgGradient, startPoint: .topLeading, endPoint: .bottomTrailing))

            // Layer 0: Artwork with subtle counter-parallax depth
            GuardianCardArtworkLayer(level: edition.level)
                .scaleEffect(1.045)
                .offset(x: -px * 4.2, y: -py * 3.0)
                .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
                .allowsHitTesting(false)

            // Layer 1: Bespoke nine-scene optical sheen + diagonal specular foil
            GuardianCardSheen(
                level: edition.level,
                nx: nx,
                ny: ny,
                hovering: hovering,
                animate: animateSheen
            )
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
            .allowsHitTesting(false)

            if edition.level == 9 {
                LinearGradient(colors: [.black.opacity(0.56), .clear],
                               startPoint: UnitPoint(x: 0.27, y: 0.5),
                               endPoint: UnitPoint(x: 0.62, y: 0.5))
            } else {
                LinearGradient(colors: [.black.opacity(0.56), .black.opacity(0.22), .clear],
                               startPoint: .leading, endPoint: .trailing)
            }
            LinearGradient(colors: [.clear, .black.opacity(0.58)],
                           startPoint: UnitPoint(x: 0.5, y: 0.70), endPoint: .bottom)

            // Layer 2: Embossed foreground typography & seal with forward parallax
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 8) {
                    Text(edition.sealGlyph)
                        .font(.custom("Songti SC", size: 12).weight(.heavy))
                        .frame(width: 19, height: 21)
                        .background(GuardianCardFinish.sealVermilion)
                        .overlay(Rectangle().inset(by: 1.5).stroke(.white.opacity(0.62), lineWidth: 0.6))
                    Text("CLAUDE SHIELD")
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .tracking(1.6)
                }
                Spacer()
                Text(edition.title)
                    .font(.custom("Songti SC", size: cardWidth * 0.084).weight(.bold))
                    .tracking(2.2)
                    .foregroundColor(.white)
                Text(edition.realm.name + "   /   " + edition.editionName)
                    .font(.system(size: 12, weight: .medium))
                    .tracking(1)
                    .padding(.top, 5)
                Spacer()
                HStack {
                    Text(serialText).monospaced().fixedSize()
                    Spacer()
                    if isLocked {
                        Label("\(edition.minPower) 分解锁", systemImage: "lock.fill")
                    } else {
                        Text(holderLabel).lineLimit(1)
                    }
                }
                .font(.system(size: 12, weight: .medium))
            }
            .foregroundColor(mutedInk)
            .offset(x: px * 3.4, y: py * 2.4)
            .shadow(color: .black.opacity(0.62), radius: 3.5, x: -px * 2.2, y: 1.2 - py * 1.5)
            .padding(.horizontal, cardWidth >= 320 ? 22 : 19)
            .padding(.vertical, cardWidth >= 320 ? 18 : 16)
        }
        .frame(width: cardWidth, height: cardHeight)
        .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }
}

struct GuardianFlipCard3D: View {
    let edition: GuardianRankEdition
    let serialText: String
    let holderLabel: String
    let unlocked: Bool
    let guardedDays: Int
    let power30d: Int
    @Binding var isFlipped: Bool
    var cardWidth: CGFloat = 388

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var hoverNorm = LocalState<CGPoint>(.zero)
    @StateObject private var hovering = LocalState(false)
    @StateObject private var dragAngle = LocalState<CGSize>(.zero)
    @StateObject private var dragging = LocalState(false)
    @StateObject private var flipAngle = LocalState<Double>(0)

    private var cardHeight: CGFloat { round(cardWidth * 0.625) }
    private var finish: GuardianCardFinish { GuardianCardFinish.forLevel(edition.level) }
    private var corner: CGFloat { cardWidth >= 320 ? 18 : 16 }

    var body: some View {
        let baseNx = hovering.value ? hoverNorm.value.x : -0.22
        let baseNy = hovering.value ? hoverNorm.value.y : -0.22
        let dragNx = max(-1, min(1, dragAngle.value.width / 22.0))
        let dragNy = max(-1, min(1, dragAngle.value.height / 18.0))
        let effNx = dragging.value ? dragNx : baseNx
        let effNy = dragging.value ? dragNy : baseNy
        let activeInteract = hovering.value || dragging.value
        let pitch: Double = reduceMotion ? 0 : (dragging.value ? Double(-dragAngle.value.height) : (hovering.value ? Double(-baseNy) * 10.0 : 0))
        let yaw: Double = reduceMotion ? 0 : (dragging.value ? Double(dragAngle.value.width) : (hovering.value ? Double(baseNx) * 11.0 : 0))

        Card3DFlipStage(
            flipAngle: reduceMotion ? (isFlipped ? 180 : 0) : flipAngle.value,
            edition: edition,
            serialText: serialText,
            holderLabel: holderLabel,
            unlocked: unlocked,
            guardedDays: guardedDays,
            power30d: power30d,
            cardWidth: cardWidth,
            cardHeight: cardHeight,
            corner: corner,
            finish: finish,
            nx: effNx,
            ny: effNy,
            hovering: activeInteract,
            animateSheen: activeInteract && !reduceMotion,
            reduceMotion: reduceMotion
        )
        .rotation3DEffect(.degrees(pitch), axis: (x: 1, y: 0, z: 0), perspective: 0.42)
        .rotation3DEffect(.degrees(yaw), axis: (x: 0, y: 1, z: 0), perspective: 0.42)
        .scaleEffect((activeInteract && !reduceMotion) ? (dragging.value ? 1.032 : 1.022) : 1.0)
        .animation(reduceMotion ? nil : .spring(response: 0.34, dampingFraction: 0.78), value: hovering.value)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.11), value: hoverNorm.value)
        .animation(reduceMotion ? nil : .spring(response: 0.42, dampingFraction: 0.72), value: dragging.value)
        .animation(reduceMotion ? nil : .interactiveSpring(response: 0.22, dampingFraction: 0.80), value: dragAngle.value)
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
                if abs(x - hoverNorm.value.x) > 0.015 || abs(y - hoverNorm.value.y) > 0.015 {
                    hoverNorm.value = CGPoint(x: x, y: y)
                }
                if !hovering.value { hovering.value = true }
            case .ended:
                hovering.value = false
                hoverNorm.value = .zero
            }
        }
        // Combined click-to-flip and free 3D drag inspection.
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { val in
                    let dist = hypot(val.translation.width, val.translation.height)
                    if dist > 6, !reduceMotion {
                        dragging.value = true
                        let clampedW = max(-24, min(24, val.translation.width * 0.20))
                        let clampedH = max(-18, min(18, val.translation.height * 0.18))
                        dragAngle.value = CGSize(width: clampedW, height: clampedH)
                    }
                }
                .onEnded { val in
                    let dist = hypot(val.translation.width, val.translation.height)
                    if dragging.value {
                        dragging.value = false
                        dragAngle.value = .zero
                    } else if dist <= 6 {
                        ShieldSoundEngine.shared.play(.softTap)
                        isFlipped.toggle()
                    }
                }
        )
        .onAppear {
            flipAngle.value = isFlipped ? 180 : 0
        }
        .onChange(of: isFlipped) { flipped in
            if reduceMotion {
                flipAngle.value = flipped ? 180 : 0
            } else {
                withAnimation(.spring(response: 0.56, dampingFraction: 0.78)) {
                    flipAngle.value = flipped ? 180 : 0
                }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(isFlipped ? "\(edition.title) 卡背" : "\(edition.title) 正面")
        .accessibilityHint("点击翻面，拖动可 3D 旋转检视")
    }
}

private struct Card3DFlipStage: View, Animatable {
    var flipAngle: Double
    let edition: GuardianRankEdition
    let serialText: String
    let holderLabel: String
    let unlocked: Bool
    let guardedDays: Int
    let power30d: Int
    let cardWidth: CGFloat
    let cardHeight: CGFloat
    let corner: CGFloat
    let finish: GuardianCardFinish
    let nx: CGFloat
    let ny: CGFloat
    let hovering: Bool
    let animateSheen: Bool
    let reduceMotion: Bool

    var animatableData: Double {
        get { flipAngle }
        set { flipAngle = newValue }
    }

    var body: some View {
        let clamped = max(0, min(180, flipAngle))
        let showBack = clamped >= 90
        let faceRotation = showBack ? (clamped - 180) : clamped
        let flipMidIntensity = sin(clamped * .pi / 180.0)
        let sweepOffset = CGFloat((clamped / 180.0) * 2.0 - 1.0)
        let glareShift = hovering ? nx * 0.48 : sweepOffset * 0.75

        ZStack {
            if showBack {
                GuardianCardReverse(
                    edition: edition,
                    unlocked: unlocked,
                    serial: serialText,
                    guardedDays: guardedDays,
                    power30d: power30d,
                    nx: nx,
                    ny: ny,
                    hovering: hovering,
                    cardWidth: cardWidth
                )
            } else {
                GuardianIdCardView(
                    edition: edition,
                    serialText: serialText,
                    holderLabel: holderLabel,
                    isLocked: !unlocked,
                    cardWidth: cardWidth,
                    nx: nx,
                    ny: ny,
                    hovering: hovering,
                    animateSheen: animateSheen
                )
            }

            // Holographic diagonal specular glare band (responds to tilt & mid-flip flash)
            if !reduceMotion {
                LinearGradient(
                    stops: [
                        .init(color: .clear, location: 0.0),
                        .init(color: Color.white.opacity((hovering ? 0.14 : 0.0) + flipMidIntensity * 0.28), location: 0.44),
                        .init(color: finish.foilPrimary.opacity((hovering ? 0.22 : 0.0) + flipMidIntensity * 0.34), location: 0.50),
                        .init(color: Color.white.opacity((hovering ? 0.10 : 0.0) + flipMidIntensity * 0.22), location: 0.56),
                        .init(color: .clear, location: 1.0)
                    ],
                    startPoint: UnitPoint(x: 0.1 + glareShift, y: 0.0),
                    endPoint: UnitPoint(x: 0.9 + glareShift, y: 1.0)
                )
                .blendMode(.plusLighter)
                .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
                .allowsHitTesting(false)
            }

            // Machined metallic / jade double beveled edge
            RoundedRectangle(cornerRadius: corner, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            Color.white.opacity(hovering ? 0.65 : 0.30),
                            finish.rimAccent.opacity(hovering ? 0.85 : 0.45),
                            finish.foilPrimary.opacity(hovering ? 0.50 : 0.22),
                            Color.white.opacity(0.12)
                        ],
                        startPoint: UnitPoint(x: 0.5 + nx * 0.55, y: 0.0),
                        endPoint: UnitPoint(x: 0.5 - nx * 0.55, y: 1.0)
                    ),
                    lineWidth: hovering ? 1.5 : 1.1
                )
                .allowsHitTesting(false)

            RoundedRectangle(cornerRadius: max(10, corner - 1.5), style: .continuous)
                .inset(by: 1.5)
                .strokeBorder(Color.white.opacity(hovering ? 0.22 : 0.08), lineWidth: 0.55)
                .allowsHitTesting(false)
        }
        .frame(width: cardWidth, height: cardHeight)
        .background(
            RoundedRectangle(cornerRadius: corner, style: .continuous)
                .fill(Color.black.opacity(0.45))
                .shadow(
                    color: finish.foilPrimary.opacity(hovering ? 0.34 : 0.18),
                    radius: hovering ? 32 : 18,
                    x: CGFloat(-nx) * 10,
                    y: hovering ? 16 : 10
                )
                .shadow(
                    color: Color.black.opacity(0.55),
                    radius: 22 + CGFloat(flipMidIntensity) * 14,
                    x: CGFloat(-nx) * 6,
                    y: 14 + CGFloat(flipMidIntensity) * 8
                )
        )
        .rotation3DEffect(
            .degrees(reduceMotion ? 0 : faceRotation),
            axis: (x: 0, y: 1, z: 0),
            perspective: 0.42
        )
    }
}
