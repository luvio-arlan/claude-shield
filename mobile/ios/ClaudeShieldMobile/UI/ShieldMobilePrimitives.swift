import SwiftUI

// MARK: - BoardUI Shared Primitives & Aegis Emblem (Pure SwiftUI, Zero Button Clipping)

public struct ShieldCard<Content: View>: View {
    let palette: ShieldMobilePalette
    var padding: CGFloat = 18
    var radius: CGFloat = ShieldMobileRadius.card
    var tintBorder: Color? = nil
    var containerColor: Color? = nil
    @ViewBuilder let content: () -> Content

    public init(
        palette: ShieldMobilePalette,
        padding: CGFloat = 18,
        radius: CGFloat = ShieldMobileRadius.card,
        tintBorder: Color? = nil,
        containerColor: Color? = nil,
        @ViewBuilder content: @escaping () -> Content
    ) {
        self.palette = palette
        self.padding = padding
        self.radius = radius
        self.tintBorder = tintBorder
        self.containerColor = containerColor
        self.content = content
    }

    public var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .fill(containerColor ?? palette.cardSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(tintBorder ?? palette.cardBorder, lineWidth: 0.9)
            )
            .shadow(color: palette.cardShadow, radius: 4, y: 1)
    }
}

public struct ShieldPrimaryButton: View {
    let title: String
    var icon: String? = nil
    var trailingIcon: String? = nil
    var height: CGFloat = 46
    var accentFill: Color? = nil
    var foregroundOverride: Color? = nil
    var loading: Bool = false
    let palette: ShieldMobilePalette
    let action: () -> Void

    public init(
        title: String,
        icon: String? = nil,
        trailingIcon: String? = nil,
        height: CGFloat = 46,
        accentFill: Color? = nil,
        foregroundOverride: Color? = nil,
        loading: Bool = false,
        palette: ShieldMobilePalette,
        action: @escaping () -> Void
    ) {
        self.title = title
        self.icon = icon
        self.trailingIcon = trailingIcon
        self.height = height
        self.accentFill = accentFill
        self.foregroundOverride = foregroundOverride
        self.loading = loading
        self.palette = palette
        self.action = action
    }

    public var body: some View {
        let fg = foregroundOverride ?? (accentFill != nil ? .white : palette.primaryCTAForeground)
        Button(action: action) {
            HStack(spacing: 7) {
                if loading {
                    ProgressView().tint(fg)
                } else if let icon {
                    Image(systemName: icon)
                        .font(.system(size: 14, weight: .semibold))
                }
                Text(title)
                    .font(.system(size: 14, weight: .semibold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.85)
                if let trailingIcon, !loading {
                    Image(systemName: trailingIcon)
                        .font(.system(size: 13, weight: .semibold))
                }
            }
            .foregroundColor(fg)
            .padding(.horizontal, 14)
            .frame(maxWidth: .infinity)
            .frame(height: height)
            .background(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                    .fill(accentFill.map { AnyShapeStyle($0) } ?? AnyShapeStyle(palette.primaryCTAFill))
            )
        }
        .buttonStyle(.plain)
        .disabled(loading)
    }
}

public struct ShieldSecondaryButton: View {
    let title: String
    var icon: String? = nil
    var height: CGFloat = 46
    var tint: Color? = nil
    var fillColor: Color? = nil
    var borderColor: Color? = nil
    let palette: ShieldMobilePalette
    let action: () -> Void

    public init(
        title: String,
        icon: String? = nil,
        height: CGFloat = 46,
        tint: Color? = nil,
        fillColor: Color? = nil,
        borderColor: Color? = nil,
        palette: ShieldMobilePalette,
        action: @escaping () -> Void
    ) {
        self.title = title
        self.icon = icon
        self.height = height
        self.tint = tint
        self.fillColor = fillColor
        self.borderColor = borderColor
        self.palette = palette
        self.action = action
    }

    public var body: some View {
        let fg = tint ?? palette.inkPrimary
        Button(action: action) {
            HStack(spacing: 6) {
                if let icon {
                    Image(systemName: icon)
                        .font(.system(size: 13.5, weight: .semibold))
                }
                Text(title)
                    .font(.system(size: 13.5, weight: .semibold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.85)
            }
            .foregroundColor(fg)
            .padding(.horizontal, 12)
            .frame(maxWidth: .infinity)
            .frame(height: height)
            .background(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                    .fill(fillColor ?? palette.cardSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                    .strokeBorder(borderColor ?? palette.cardBorderStrong, lineWidth: 0.9)
            )
        }
        .buttonStyle(.plain)
    }
}

public struct ShieldPillButton: View {
    let title: String
    var icon: String? = nil
    var trailingIcon: String? = nil
    var filled: Bool = false
    var tone: MobileRiskTone = .unknown
    let palette: ShieldMobilePalette
    let action: () -> Void

    public init(
        title: String,
        icon: String? = nil,
        trailingIcon: String? = nil,
        filled: Bool = false,
        tone: MobileRiskTone = .unknown,
        palette: ShieldMobilePalette,
        action: @escaping () -> Void
    ) {
        self.title = title
        self.icon = icon
        self.trailingIcon = trailingIcon
        self.filled = filled
        self.tone = tone
        self.palette = palette
        self.action = action
    }

    public var body: some View {
        let fg = filled ? palette.primaryCTAForeground : (tone == .unknown ? palette.inkPrimary : palette.color(for: tone))
        Button(action: action) {
            HStack(spacing: 4.5) {
                if let icon {
                    Image(systemName: icon)
                        .font(.system(size: 11, weight: .semibold))
                }
                Text(title)
                    .font(.system(size: 12, weight: .semibold))
                    .lineLimit(1)
                if let trailingIcon {
                    Image(systemName: trailingIcon)
                        .font(.system(size: 10.5, weight: .bold))
                }
            }
            .foregroundColor(fg)
            .padding(.horizontal, 11)
            .frame(height: 30)
            .background(
                Capsule().fill(
                    filled ? AnyShapeStyle(palette.primaryCTAFill) :
                        AnyShapeStyle(tone == .unknown ? palette.recessedTray : palette.color(for: tone).opacity(palette.isDark ? 0.18 : 0.12))
                )
            )
            .overlay(
                Capsule().strokeBorder(
                    filled ? Color.clear : palette.cardBorder,
                    lineWidth: 0.75
                )
            )
        }
        .buttonStyle(.plain)
    }
}

public struct ShieldProgressBar: View {
    let progress: Double
    var height: CGFloat = 6
    var tint: Color? = nil
    let palette: ShieldMobilePalette

    public init(progress: Double, height: CGFloat = 6, tint: Color? = nil, palette: ShieldMobilePalette) {
        self.progress = progress
        self.height = height
        self.tint = tint
        self.palette = palette
    }

    public var body: some View {
        let clamped = max(0.0, min(1.0, progress))
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(palette.progressTrack)
                if clamped > 0 {
                    Capsule()
                        .fill(
                            tint.map { AnyShapeStyle($0) }
                                ?? AnyShapeStyle(LinearGradient(colors: [palette.claudeCoral, palette.safeGreen], startPoint: .leading, endPoint: .trailing))
                        )
                        .frame(width: max(height, geo.size.width * CGFloat(clamped)))
                }
            }
        }
        .frame(height: height)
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
    var size: CGFloat = 92
    let palette: ShieldMobilePalette

    public init(score: Int?, level: MobileRiskLevel, size: CGFloat = 92, palette: ShieldMobilePalette) {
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
                .fill(tint.opacity(palette.isDark ? 0.09 : 0.055))
                .padding(strokeWidth * 0.9)
            Circle()
                .stroke(palette.progressTrack, lineWidth: strokeWidth)
            Circle()
                .trim(from: 0, to: progress)
                .stroke(tint, style: StrokeStyle(lineWidth: strokeWidth, lineCap: .round))
                .rotationEffect(.degrees(-90))
                .animation(ShieldMobileMotion.easeOut, value: score)
            VStack(spacing: 1) {
                Text(score.map(String.init) ?? "—")
                    .font(.system(size: size * 0.30, weight: .bold, design: .monospaced))
                    .foregroundColor(palette.inkPrimary)
                    .monospacedDigit()
                Text(level.grade == "?" ? "待检测" : "\(level.grade) 级")
                    .font(.system(size: max(10.5, size * 0.125), weight: .semibold))
                    .foregroundColor(tint)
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
        p.addCurve(to: CGPoint(x: x + w * 0.98, y: y + h * 0.14), control1: CGPoint(x: x + w * 0.72, y: y + h * 0.02), control2: CGPoint(x: x + w * 0.90, y: y + h * 0.06))
        p.addCurve(to: CGPoint(x: x + w * 0.50, y: y + h), control1: CGPoint(x: x + w * 1.00, y: y + h * 0.60), control2: CGPoint(x: x + w * 0.78, y: y + h * 0.87))
        p.addCurve(to: CGPoint(x: x + w * 0.02, y: y + h * 0.14), control1: CGPoint(x: x + w * 0.22, y: y + h * 0.87), control2: CGPoint(x: x + w * 0.00, y: y + h * 0.60))
        p.addCurve(to: CGPoint(x: x + w * 0.50, y: y), control1: CGPoint(x: x + w * 0.10, y: y + h * 0.06), control2: CGPoint(x: x + w * 0.28, y: y + h * 0.02))
        p.closeSubpath()
        return p
    }
}

public struct AegisEmblemBadge: View {
    var size: CGFloat = 42

    public init(size: CGFloat = 42) {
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
            Image(systemName: "checkmark")
                .font(.system(size: size * 0.36, weight: .bold))
                .foregroundColor(Color(red: 0.985, green: 0.985, blue: 0.960))
        }
        .frame(width: size * 0.88, height: size)
        .shadow(color: Color(red: 0.02, green: 0.28, blue: 0.20).opacity(0.22), radius: 5, y: 2)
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
