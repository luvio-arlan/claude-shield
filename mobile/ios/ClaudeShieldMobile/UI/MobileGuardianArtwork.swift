import SwiftUI

// MARK: - 三境九品 宋韵卡面目录、像素小 C 与配色 (Pure SwiftUI, 1:1 mirror of macOS ClawdGuardianCard.swift)

public struct MobileGuardianRank: Identifiable, Sendable, Equatable {
    public let level: Int
    public let title: String
    public let editionName: String
    public let realmName: String
    public let gearDescription: String
    public let inscription: String
    public let inscriptionSource: String
    public let lightName: String
    public let sealGlyph: String
    public let minPower: Int

    public var id: Int { level }

    public static let all: [MobileGuardianRank] = [
        MobileGuardianRank(
            level: 1, title: "秉烛巡夜", editionName: "定窑月白", realmName: "初境 · 守一隅",
            gearDescription: "提灯小 C · 一盏暖烛 · 牙白瓷面刻花与金扣芒口",
            inscription: "一灯如豆，长夜可守", inscriptionSource: "卡面自题",
            lightName: "烛影摇红", sealGlyph: "壹", minPower: 0
        ),
        MobileGuardianRank(
            level: 2, title: "听雨司更", editionName: "米家烟雨", realmName: "初境 · 守一隅",
            gearDescription: "斗笠小 C · 招手报更 · 米点云山与斜风细雨",
            inscription: "小楼一夜听春雨", inscriptionSource: "陆游《临安春雨初霁》",
            lightName: "雨丝流光", sealGlyph: "贰", minPower: 40
        ),
        MobileGuardianRank(
            level: 3, title: "寒梅守岁", editionName: "孤山疏影", realmName: "初境 · 守一隅",
            gearDescription: "簪花小 C · 鬓边一朵红梅 · 绢本梅枝横斜",
            inscription: "疏影横斜水清浅", inscriptionSource: "林逋《山园小梅》",
            lightName: "暗香浮动", sealGlyph: "叁", minPower: 100
        ),
        MobileGuardianRank(
            level: 4, title: "天青执盾", editionName: "汝窑天青", realmName: "中境 · 御八方",
            gearDescription: "天青瓷盾小 C · 冰裂开片 · 雨霁云破天光",
            inscription: "雨过天青云破处", inscriptionSource: "古人咏天青釉色",
            lightName: "云破天光", sealGlyph: "肆", minPower: 200
        ),
        MobileGuardianRank(
            level: 5, title: "曜变观星", editionName: "建窑曜变", realmName: "中境 · 御八方",
            gearDescription: "星瞳小 C · 手捧建盏 · 黑釉盏心星斑流转",
            inscription: "人间有味是清欢", inscriptionSource: "苏轼《浣溪沙》",
            lightName: "曜变虹彩", sealGlyph: "伍", minPower: 350
        ),
        MobileGuardianRank(
            level: 6, title: "千仞镇岳", editionName: "溪山行旅", realmName: "中境 · 御八方",
            gearDescription: "展脚幞头小 C · 手持笏板 · 雨点皴巨嶂飞瀑",
            inscription: "千仞壁立，风雨不移", inscriptionSource: "卡面自题 · 致范宽",
            lightName: "山岚出岫", sealGlyph: "陆", minPower: 550
        ),
        MobileGuardianRank(
            level: 7, title: "赤壁横江", editionName: "赤壁夜游", realmName: "上境 · 镇山河",
            gearDescription: "幞头小 C · 振臂朱盾 · 朱崖明月与一叶孤舟",
            inscription: "惟江上之清风，与山间之明月", inscriptionSource: "苏轼《前赤壁赋》",
            lightName: "月涌大江", sealGlyph: "柒", minPower: 800
        ),
        MobileGuardianRank(
            level: 8, title: "坐镇江山", editionName: "千里青绿", realmName: "上境 · 镇山河",
            gearDescription: "金边幞头小 C · 青绿玉盾 · 石青石绿千里江山",
            inscription: "江山如画，一时多少豪杰", inscriptionSource: "苏轼《赤壁怀古》",
            lightName: "泥金闪烁", sealGlyph: "捌", minPower: 1200
        ),
        MobileGuardianRank(
            level: 9, title: "海晏河清", editionName: "瑞鹤祥云", realmName: "上境 · 镇山河",
            gearDescription: "金翅幞头小 C · 仙鹤相随 · 天青瑞鹤泥金描边",
            inscription: "仙禽告瑞忽来仪", inscriptionSource: "宋徽宗《瑞鹤图》题诗",
            lightName: "瑞鹤流金", sealGlyph: "玖", minPower: 1800
        ),
    ]

    public static func resolve(
        guardedDays: UInt64,
        protections: UInt64,
        telemetryBlocked: UInt64,
        totalEvents: Int = 0
    ) -> (rank: MobileGuardianRank, power: Int, next: MobileGuardianRank?) {
        let dayScore = Int(min(guardedDays, 3650)) * 12
        let protectScore = Int(min(protections, 1000)) * 15
        let telemetryScore = Int(min(telemetryBlocked, 5000)) / 4
        let eventScore = min(totalEvents, 500) * 2
        let power = dayScore + protectScore + telemetryScore + eventScore
        let rank = all.last(where: { power >= $0.minPower }) ?? all[0]
        let next = all.first(where: { $0.level == rank.level + 1 })
        return (rank, power, next)
    }
}

public struct MobileGuardianCardFinish {
    public let bgGradient: [Color]
    public let isLightFace: Bool
    public let foilPrimary: Color
    public let foilSecondary: Color
    public let rimAccent: Color

    public static let sealVermilion = Color(red: 0.745, green: 0.188, blue: 0.145)

    public static func forLevel(_ level: Int) -> MobileGuardianCardFinish {
        switch level {
        case 1:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.984, green: 0.973, blue: 0.941),
                    Color(red: 0.953, green: 0.925, blue: 0.867),
                    Color(red: 0.910, green: 0.867, blue: 0.776),
                ],
                isLightFace: true,
                foilPrimary: Color(red: 0.780, green: 0.450, blue: 0.240),
                foilSecondary: Color(red: 0.360, green: 0.560, blue: 0.500),
                rimAccent: Color(red: 0.780, green: 0.660, blue: 0.480)
            )
        case 2:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.102, green: 0.122, blue: 0.145),
                    Color(red: 0.165, green: 0.196, blue: 0.224),
                    Color(red: 0.235, green: 0.271, blue: 0.298),
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.880, green: 0.910, blue: 0.910),
                foilSecondary: Color(red: 0.860, green: 0.740, blue: 0.550),
                rimAccent: Color(red: 0.640, green: 0.700, blue: 0.720)
            )
        case 3:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.961, green: 0.925, blue: 0.867),
                    Color(red: 0.922, green: 0.867, blue: 0.776),
                    Color(red: 0.867, green: 0.788, blue: 0.671),
                ],
                isLightFace: true,
                foilPrimary: Color(red: 0.760, green: 0.200, blue: 0.240),
                foilSecondary: Color(red: 0.320, green: 0.270, blue: 0.240),
                rimAccent: Color(red: 0.740, green: 0.600, blue: 0.440)
            )
        case 4:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.863, green: 0.910, blue: 0.894),
                    Color(red: 0.761, green: 0.847, blue: 0.831),
                    Color(red: 0.655, green: 0.769, blue: 0.757),
                ],
                isLightFace: true,
                foilPrimary: Color(red: 0.170, green: 0.420, blue: 0.440),
                foilSecondary: Color(red: 0.560, green: 0.520, blue: 0.440),
                rimAccent: Color(red: 0.520, green: 0.680, blue: 0.680)
            )
        case 5:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.027, green: 0.031, blue: 0.047),
                    Color(red: 0.067, green: 0.078, blue: 0.114),
                    Color(red: 0.020, green: 0.024, blue: 0.031),
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.400, green: 0.740, blue: 1.000),
                foilSecondary: Color(red: 0.720, green: 0.550, blue: 0.980),
                rimAccent: Color(red: 0.440, green: 0.620, blue: 0.920)
            )
        case 6:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.169, green: 0.137, blue: 0.098),
                    Color(red: 0.235, green: 0.192, blue: 0.145),
                    Color(red: 0.118, green: 0.098, blue: 0.071),
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.920, green: 0.820, blue: 0.620),
                foilSecondary: Color(red: 0.800, green: 0.580, blue: 0.380),
                rimAccent: Color(red: 0.760, green: 0.660, blue: 0.480)
            )
        case 7:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.043, green: 0.071, blue: 0.141),
                    Color(red: 0.094, green: 0.102, blue: 0.192),
                    Color(red: 0.169, green: 0.078, blue: 0.094),
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.980, green: 0.920, blue: 0.760),
                foilSecondary: Color(red: 0.900, green: 0.380, blue: 0.270),
                rimAccent: Color(red: 0.900, green: 0.600, blue: 0.440)
            )
        case 8:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.043, green: 0.165, blue: 0.243),
                    Color(red: 0.071, green: 0.282, blue: 0.357),
                    Color(red: 0.114, green: 0.416, blue: 0.369),
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.480, green: 0.880, blue: 0.740),
                foilSecondary: Color(red: 0.970, green: 0.810, blue: 0.470),
                rimAccent: Color(red: 0.520, green: 0.820, blue: 0.750)
            )
        default:
            return MobileGuardianCardFinish(
                bgGradient: [
                    Color(red: 0.051, green: 0.227, blue: 0.357),
                    Color(red: 0.122, green: 0.388, blue: 0.533),
                    Color(red: 0.310, green: 0.580, blue: 0.686),
                ],
                isLightFace: false,
                foilPrimary: Color(red: 0.990, green: 0.850, blue: 0.490),
                foilSecondary: Color(red: 0.970, green: 0.980, blue: 0.990),
                rimAccent: Color(red: 0.970, green: 0.830, blue: 0.520)
            )
        }
    }
}

public struct MobileClawdPixelMascot: View {
    public let level: Int
    public var pixelSize: CGFloat = 4.0
    public var showShadow: Bool = true

    public init(level: Int, pixelSize: CGFloat = 4.0, showShadow: Bool = true) {
        self.level = level
        self.pixelSize = pixelSize
        self.showShadow = showShadow
    }

    public var body: some View {
        Canvas { ctx, _ in
            let s = pixelSize
            func px(_ x: Int, _ y: Int, _ color: Color) {
                ctx.fill(Path(CGRect(x: CGFloat(x) * s, y: CGFloat(y) * s, width: s + 0.25, height: s + 0.25)), with: .color(color))
            }
            func rect(_ x: Int, _ y: Int, _ w: Int, _ h: Int, _ color: Color) {
                ctx.fill(Path(CGRect(x: CGFloat(x) * s, y: CGFloat(y) * s, width: CGFloat(w) * s + 0.2, height: CGFloat(h) * s + 0.2)), with: .color(color))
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
                px(ox + 4, oy + 2, eyeDark); px(ox + 3, oy + 3, eyeDark); px(ox + 5, oy + 3, eyeDark)
                px(ox + 9, oy + 2, eyeDark); px(ox + 8, oy + 3, eyeDark); px(ox + 10, oy + 3, eyeDark)
            case 5:
                rect(ox + 4, oy + 2, 1, 2, starBlue); rect(ox + 9, oy + 2, 1, 2, starBlue)
                px(ox + 4, oy + 2, .white); px(ox + 9, oy + 2, .white)
            case 7:
                rect(ox + 3, oy + 1, 2, 1, bodyShade); rect(ox + 9, oy + 1, 2, 1, bodyShade)
                rect(ox + 4, oy + 2, 1, 2, eyeDark); rect(ox + 9, oy + 2, 1, 2, eyeDark)
            case 8:
                rect(ox + 4, oy + 2, 1, 2, jadeCore); rect(ox + 9, oy + 2, 1, 2, jadeCore)
                px(ox + 3, oy + 2, .white); px(ox + 10, oy + 2, .white)
            default:
                rect(ox + 4, oy + 2, 1, 2, eyeDark); rect(ox + 9, oy + 2, 1, 2, eyeDark)
                if level == 4 { px(ox + 4, oy + 2, .white); px(ox + 9, oy + 2, .white) }
            }

            switch level {
            case 2:
                rect(ox + 6, oy - 4, 2, 1, straw)
                rect(ox + 4, oy - 3, 6, 1, straw)
                rect(ox + 2, oy - 2, 10, 1, straw)
                rect(ox, oy - 1, 14, 1, strawDark)
            case 3:
                px(ox + 3, oy - 1, goldLight); px(ox + 2, oy - 1, plumRed); px(ox + 4, oy - 1, plumRed)
                px(ox + 3, oy - 2, plumRed); px(ox + 3, oy, plumRed); px(ox + 5, oy - 2, plumPink)
            case 6...9:
                let cap: Color = level == 9 ? goldMain : futouInk
                let wing: Color = level == 9 ? goldDark : futouInk
                rect(ox + 4, oy - 3, 6, 3, cap); rect(ox + 5, oy - 4, 4, 1, cap)
                rect(ox - 1, oy - 2, 5, 1, wing); rect(ox + 10, oy - 2, 5, 1, wing)
                if level >= 8 {
                    rect(ox + 4, oy - 1, 6, 1, goldMain)
                    px(ox - 1, oy - 2, goldLight); px(ox + 14, oy - 2, goldLight)
                }
                if level == 9 {
                    px(ox + 7, oy - 2, jadeCore); px(ox + 6, oy - 4, goldLight)
                } else {
                    px(ox + 5, oy - 4, Color.white.opacity(0.35))
                }
            default:
                break
            }

            func drawShield(_ sx: Int, _ sy: Int, rim: Color, core: Color, glint: Color) {
                let rows = [".RRR.", "RGGGR", "RGWGR", "RGGGR", ".RGR.", "..R.."]
                for (ry, row) in rows.enumerated() {
                    for (rx, ch) in row.enumerated() {
                        if ch == "R" { px(sx + rx, sy + ry, rim) }
                        else if ch == "G" { px(sx + rx, sy + ry, core) }
                        else if ch == "W" { px(sx + rx, sy + ry, glint) }
                    }
                }
            }

            switch level {
            case 1:
                rect(ox + 14, oy + 3, 2, 1, wood); px(ox + 15, oy + 4, wood)
                rect(ox + 14, oy + 5, 3, 1, goldDark); rect(ox + 14, oy + 6, 3, 2, lanternRed)
                px(ox + 15, oy + 6, candle); px(ox + 15, oy + 8, goldDark)
            case 2:
                px(ox + 16, oy, rainDrop); px(ox + 15, oy + 2, rainDrop)
                px(ox + 17, oy + 3, rainDrop); px(ox + 16, oy + 5, rainDrop)
            case 3:
                px(ox + 14, oy + 5, wood); px(ox + 15, oy + 4, wood); px(ox + 16, oy + 3, wood); px(ox + 17, oy + 2, wood)
                px(ox + 15, oy + 3, plumRed); px(ox + 17, oy + 1, plumRed); px(ox + 16, oy + 4, plumPink)
            case 4:
                drawShield(ox + 13, oy + 1, rim: celadonDeep, core: celadon, glint: .white)
            case 5:
                rect(ox + 14, oy + 2, 4, 1, Color(red: 0.50, green: 0.32, blue: 0.18))
                rect(ox + 14, oy + 3, 4, 1, tenmoku); px(ox + 15, oy + 3, starBlue)
                rect(ox + 15, oy + 4, 2, 1, tenmoku); px(ox + 16, oy, starBlue); px(ox + 15, oy - 1, .white)
            case 6:
                rect(ox + 14, oy, 1, 5, ivory); px(ox + 14, oy + 4, ivory.opacity(0.7))
            case 7:
                drawShield(ox + 13, oy + 1, rim: goldMain, core: vermilion, glint: goldLight)
            case 8:
                drawShield(ox + 13, oy + 1, rim: goldMain, core: jadeCore, glint: .white)
                px(ox + 16, oy - 3, goldLight)
            default:
                drawShield(ox + 13, oy + 1, rim: goldMain, core: jadeCore, glint: .white)
                px(ox + 17, oy - 4, goldLight); px(ox, oy - 4, jadeDeep)
            }
        }
        .frame(width: 19 * pixelSize, height: 13 * pixelSize)
    }
}
