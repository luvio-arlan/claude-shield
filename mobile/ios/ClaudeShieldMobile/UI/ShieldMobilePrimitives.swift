import SwiftUI

// MARK: - BoardUI Shared Primitives, Aegis Emblem & Guardian Pass (三境九品)

public struct ShieldCard<Content: View>: View {
    let palette: ShieldMobilePalette
    var padding: CGFloat = 18
    var radius: CGFloat = ShieldMobileRadius.card
    var tintBorder: Color? = nil
    @ViewBuilder let content: () -> Content

    public init(
        palette: ShieldMobilePalette,
        padding: CGFloat = 18,
        radius: CGFloat = ShieldMobileRadius.card,
        tintBorder: Color? = nil,
        @ViewBuilder content: @escaping () -> Content
    ) {
        self.palette = palette
        self.padding = padding
        self.radius = radius
        self.tintBorder = tintBorder
        self.content = content
    }

    public var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .fill(palette.cardSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(tintBorder ?? palette.cardBorder, lineWidth: 0.9)
            )
            .shadow(color: palette.cardShadow, radius: 6, y: 2)
    }
}

public struct ShieldChip: View {
    let text: String
    var icon: String? = nil
    var tone: MobileRiskTone = .unknown
    var bold: Bool = false
    let palette: ShieldMobilePalette

    public init(
        text: String,
        icon: String? = nil,
        tone: MobileRiskTone = .unknown,
        bold: Bool = false,
        palette: ShieldMobilePalette
    ) {
        self.text = text
        self.icon = icon
        self.tone = tone
        self.bold = bold
        self.palette = palette
    }

    public var body: some View {
        let color = palette.color(for: tone)
        HStack(spacing: 5) {
            if let icon {
                Image(systemName: icon)
                    .font(.system(size: 11, weight: .semibold))
            }
            Text(text)
                .font(ShieldMobileType.captionSemibold)
                .lineLimit(1)
        }
        .foregroundColor(bold ? (palette.isDark ? palette.primaryCTAForeground : .white) : (tone == .unknown ? palette.labelColor : color))
        .padding(.horizontal, 10)
        .padding(.vertical, 5)
        .background(
            Capsule().fill(
                bold ? color : (tone == .unknown ? palette.recessedTray : color.opacity(palette.isDark ? 0.18 : 0.12))
            )
        )
        .overlay(
            Capsule().strokeBorder(
                bold ? Color.clear : (tone == .unknown ? palette.cardBorder : color.opacity(palette.isDark ? 0.34 : 0.24)),
                lineWidth: 0.75
            )
        )
    }
}

public struct RiskGradeBadge: View {
    let level: MobileRiskLevel
    let palette: ShieldMobilePalette

    public init(level: MobileRiskLevel, palette: ShieldMobilePalette) {
        self.level = level
        self.palette = palette
    }

    public var body: some View {
        ShieldChip(
            text: level.grade == "?" ? level.label : "\(level.grade) 级 · \(level.label)",
            icon: level.tone.iconName,
            tone: level.tone,
            palette: palette
        )
    }
}

public struct PurityScoreRing: View {
    let score: Int?
    let level: MobileRiskLevel
    var size: CGFloat = 94
    let palette: ShieldMobilePalette

    public init(score: Int?, level: MobileRiskLevel, size: CGFloat = 94, palette: ShieldMobilePalette) {
        self.score = score
        self.level = level
        self.size = size
        self.palette = palette
    }

    public var body: some View {
        let tint = palette.color(for: level.tone)
        let strokeWidth = size * 0.085
        let progress = CGFloat(max(0, min(100, score ?? 0))) / 100.0
        ZStack {
            Circle()
                .stroke(tint.opacity(0.16), lineWidth: strokeWidth)
            Circle()
                .trim(from: 0, to: progress)
                .stroke(tint, style: StrokeStyle(lineWidth: strokeWidth, lineCap: .round))
                .rotationEffect(.degrees(-90))
                .animation(.spring(response: 0.45, dampingFraction: 0.84), value: score)
            VStack(spacing: 1) {
                Text(score.map(String.init) ?? "—")
                    .font(.system(size: size * 0.31, weight: .bold, design: .rounded))
                    .foregroundColor(tint)
                    .monospacedDigit()
                Text(level.grade == "?" ? "未评分" : "\(level.grade) 级")
                    .font(.system(size: max(11, size * 0.125), weight: .semibold))
                    .foregroundColor(palette.labelColor)
            }
        }
        .frame(width: size, height: size)
    }
}

public struct AegisEmblemShape: Shape {
    var insetFactor: CGFloat = 1.0

    public init(insetFactor: CGFloat = 1.0) {
        self.insetFactor = insetFactor
    }

    public func path(in r: CGRect) -> Path {
        let w = r.width * insetFactor
        let h = r.height * insetFactor
        let x = r.midX - w / 2
        let y = r.midY - h / 2
        var p = Path()
        p.move(to: CGPoint(x: x + w * 0.50, y: y))
        p.addCurve(
            to: CGPoint(x: x + w * 0.98, y: y + h * 0.14),
            control1: CGPoint(x: x + w * 0.72, y: y + h * 0.02),
            control2: CGPoint(x: x + w * 0.90, y: y + h * 0.06)
        )
        p.addCurve(
            to: CGPoint(x: x + w * 0.50, y: y + h),
            control1: CGPoint(x: x + w * 1.00, y: y + h * 0.60),
            control2: CGPoint(x: x + w * 0.78, y: y + h * 0.87)
        )
        p.addCurve(
            to: CGPoint(x: x + w * 0.02, y: y + h * 0.14),
            control1: CGPoint(x: x + w * 0.22, y: y + h * 0.87),
            control2: CGPoint(x: x + w * 0.00, y: y + h * 0.60)
        )
        p.addCurve(
            to: CGPoint(x: x + w * 0.50, y: y),
            control1: CGPoint(x: x + w * 0.10, y: y + h * 0.06),
            control2: CGPoint(x: x + w * 0.28, y: y + h * 0.02)
        )
        p.closeSubpath()
        return p
    }
}

public struct AegisEmblemBadge: View {
    var size: CGFloat = 44

    public init(size: CGFloat = 44) {
        self.size = size
    }

    public var body: some View {
        ZStack {
            AegisEmblemShape()
                .fill(
                    LinearGradient(
                        colors: [
                            Color(red: 0.145, green: 0.745, blue: 0.525),
                            Color(red: 0.055, green: 0.505, blue: 0.365),
                            Color(red: 0.025, green: 0.355, blue: 0.265),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )
            AegisEmblemShape(insetFactor: 0.89)
                .stroke(Color.white.opacity(0.28), lineWidth: max(0.8, size * 0.02))
            Image(systemName: "safari.fill")
                .font(.system(size: size * 0.38, weight: .semibold))
                .foregroundColor(Color(red: 0.985, green: 0.985, blue: 0.960))
        }
        .frame(width: size * 0.88, height: size)
        .shadow(color: Color(red: 0.02, green: 0.28, blue: 0.20).opacity(0.24), radius: 5, y: 2)
    }
}

public struct NetworkOnlyNoticeCard: View {
    var notice: String = MobileRiskScale.networkOnlyNotice
    let palette: ShieldMobilePalette

    public init(notice: String = MobileRiskScale.networkOnlyNotice, palette: ShieldMobilePalette) {
        self.notice = notice
        self.palette = palette
    }

    public var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "info.circle.fill")
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(palette.claudeCoral)
                .padding(.top, 1)
            Text(notice)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.labelColor)
                .fixedSize(horizontal: false, vertical: true)
                .lineSpacing(2)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .fill(palette.recessedTray)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
        )
    }
}

// MARK: - 三境九品 Guardian Pass Catalog (Aligned with app/Sources/GuardianRankCatalog.swift)

public struct MobileGuardianRank: Identifiable, Sendable, Equatable {
    public let level: Int
    public let title: String
    public let editionName: String
    public let realmName: String
    public let inscription: String
    public let sealGlyph: String
    public let minPower: Int

    public var id: Int { level }

    public static let all: [MobileGuardianRank] = [
        MobileGuardianRank(level: 1, title: "秉烛巡夜", editionName: "定窑月白", realmName: "初境 · 守一隅", inscription: "一灯如豆，长夜可守", sealGlyph: "壹", minPower: 0),
        MobileGuardianRank(level: 2, title: "听雨司更", editionName: "米家烟雨", realmName: "初境 · 守一隅", inscription: "小楼一夜听春雨", sealGlyph: "贰", minPower: 40),
        MobileGuardianRank(level: 3, title: "寒梅守岁", editionName: "孤山疏影", realmName: "初境 · 守一隅", inscription: "疏影横斜水清浅", sealGlyph: "叁", minPower: 100),
        MobileGuardianRank(level: 4, title: "天青执盾", editionName: "汝窑天青", realmName: "中境 · 御八方", inscription: "雨过天青云破处", sealGlyph: "肆", minPower: 200),
        MobileGuardianRank(level: 5, title: "曜变观星", editionName: "建窑曜变", realmName: "中境 · 御八方", inscription: "人间有味是清欢", sealGlyph: "伍", minPower: 350),
        MobileGuardianRank(level: 6, title: "千仞镇岳", editionName: "溪山行旅", realmName: "中境 · 御八方", inscription: "千仞壁立，风雨不移", sealGlyph: "陆", minPower: 550),
        MobileGuardianRank(level: 7, title: "赤壁横江", editionName: "赤壁夜游", realmName: "上境 · 镇山河", inscription: "惟江上之清风，与山间之明月", sealGlyph: "柒", minPower: 800),
        MobileGuardianRank(level: 8, title: "坐镇江山", editionName: "千里青绿", realmName: "上境 · 镇山河", inscription: "江山如画，一时多少豪杰", sealGlyph: "捌", minPower: 1200),
        MobileGuardianRank(level: 9, title: "海晏河清", editionName: "瑞鹤祥云", realmName: "上境 · 镇山河", inscription: "仙禽告瑞忽来仪", sealGlyph: "玖", minPower: 1800),
    ]

    public static func resolve(guardedDays: UInt64, protections: UInt64, telemetryBlocked: UInt64) -> (rank: MobileGuardianRank, power: Int, next: MobileGuardianRank?) {
        let power = Int(guardedDays) * 12 + Int(protections) * 15 + Int(min(telemetryBlocked, 500))
        let rank = all.last(where: { power >= $0.minPower }) ?? all[0]
        let next = all.first(where: { $0.level == rank.level + 1 })
        return (rank, power, next)
    }
}

public struct GuardianPassCard: View {
    let summary: ShieldEventsWeeklySummaryModel
    let palette: ShieldMobilePalette

    public init(summary: ShieldEventsWeeklySummaryModel, palette: ShieldMobilePalette) {
        self.summary = summary
        self.palette = palette
    }

    public var body: some View {
        let resolved = MobileGuardianRank.resolve(
            guardedDays: summary.guarded_days,
            protections: summary.protections,
            telemetryBlocked: summary.telemetry_blocked
        )
        let rank = resolved.rank
        let progress: Double = {
            guard let next = resolved.next else { return 1.0 }
            let span = max(1, next.minPower - rank.minPower)
            return min(1.0, max(0.0, Double(resolved.power - rank.minPower) / Double(span)))
        }()

        ShieldCard(palette: palette, padding: 18, tintBorder: palette.claudeCoral.opacity(0.32)) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .center, spacing: 12) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(
                                LinearGradient(
                                    colors: [palette.claudeCoral.opacity(0.95), palette.warnAmber.opacity(0.85)],
                                    startPoint: .topLeading,
                                    endPoint: .bottomTrailing
                                )
                            )
                            .frame(width: 46, height: 46)
                        Text(rank.sealGlyph)
                            .font(.system(size: 22, weight: .bold, design: .serif))
                            .foregroundColor(.white)
                    }

                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text("守护者通行证 · \(rank.title)")
                                .font(ShieldMobileType.headline)
                                .foregroundColor(palette.inkPrimary)
                            ShieldChip(text: rank.editionName, tone: .good, palette: palette)
                        }
                        Text("\(rank.realmName) · 「\(rank.inscription)」")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                    }
                    Spacer(minLength: 0)
                }

                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("已护航 \(summary.guarded_days) 天 · 守护值 \(resolved.power)")
                            .font(ShieldMobileType.captionSemibold)
                            .foregroundColor(palette.inkPrimary)
                        Spacer()
                        if let next = resolved.next {
                            Text("下一品：\(next.title)（需 \(next.minPower)）")
                                .font(ShieldMobileType.captionRegular)
                                .foregroundColor(palette.subtleLabelColor)
                        } else {
                            Text("已臻九品圆满")
                                .font(ShieldMobileType.captionSemibold)
                                .foregroundColor(palette.safeGreen)
                        }
                    }
                    GeometryReader { geo in
                        ZStack(alignment: .leading) {
                            Capsule().fill(palette.recessedTray)
                            Capsule()
                                .fill(palette.claudeCoral)
                                .frame(width: max(8, geo.size.width * CGFloat(progress)))
                        }
                    }
                    .frame(height: 6)
                }
            }
        }
    }
}
