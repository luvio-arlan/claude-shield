import SwiftUI

struct GuardianHeroBanner: View {
    let snapshot: GuardianBoardSnapshot
    @Binding var scope: EventsTimeScope
    @Binding var activeFilter: EventsCategoryFilter
    let gateState: LiveGateState
    let isVisible: Bool
    let wide: Bool
    let palette: ShieldPalette
    let onOpenGallery: () -> Void

    @StateObject private var tenureHover = LocalState(false)
    @StateObject private var galleryHover = LocalState(false)
    @ObservedObject private var wardrobe = GuardianCardWardrobe.shared

    private var metrics: GuardianScopedMetrics { snapshot.metrics(for: scope) }
    private var deltas: GuardianScopedDeltas { snapshot.deep.deltas(for: scope) }
    private var sparks: GuardianSparklineSet { snapshot.deep.sparklines(for: scope) }
    private var recovery: GuardianRecoveryStats { snapshot.deep.recovery(for: scope) }
    private var wornEdition: GuardianRankEdition { wardrobe.displayEdition(for: snapshot.tier) }
    private var surfaceAccent: Color { GuardianCardFinish.surfaceAccent(forLevel: snapshot.tier.level, palette: palette) }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            commandBar
            kpiGrid
        }
    }

    private var commandBar: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .center, spacing: 10) {
                statusAndTenureBadge
                Spacer(minLength: 8)
                galleryShortcutPill
                scopeToggle
            }
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    statusAndTenureBadge
                    Spacer(minLength: 4)
                    scopeToggle
                }
                galleryShortcutPill
            }
        }
    }

    private var kpiGrid: some View {
        let cols = Array(repeating: GridItem(.flexible(), spacing: 10), count: wide ? 4 : 2)
        let dailyAvg = metrics.protections / UInt64(scope == .week ? 7 : 30)
        let leakShareText: String = {
            guard metrics.protections > 0 else { return "暂无拦截" }
            let pct = Int((Double(metrics.leaksBlocked) / Double(metrics.protections) * 100.0).rounded())
            return "占总防护 \(pct)%"
        }()
        let tripSubText: String = {
            if metrics.telemetryBlocked > 0 { return "同步拦遥测 \(formatNumber(metrics.telemetryBlocked))" }
            return metrics.wakeTrips > 0 ? "另有睡眠暂停 \(formatNumber(metrics.wakeTrips))" : "零误断守护"
        }()
        let recoverySubText: String = {
            if let fast = recovery.fastest { return "最快 \(ShieldTimelineRow.durationText(fast))复原" }
            return "暂无复原样本"
        }()

        return LazyVGrid(columns: cols, spacing: 10) {
            CommercialKpiCard(
                title: "累计防护",
                value: formatNumber(metrics.protections),
                unit: "次",
                subtitle: metrics.protections > 0 ? "日均约 \(formatNumber(max(1, dailyAvg))) 次" : "持续平稳守护",
                delta: deltas.protections,
                deltaPositiveIsGood: false,
                sparkline: sparks.protections,
                tint: palette.claudeSpark,
                selected: false,
                palette: palette
            ) {
                withAnimation(ShieldMotion.snappySpring) { activeFilter = .all }
            }

            CommercialKpiCard(
                title: "自动断流",
                value: formatNumber(metrics.gateTrips),
                unit: "次",
                subtitle: tripSubText,
                delta: deltas.trips,
                deltaPositiveIsGood: false,
                sparkline: sparks.trips,
                tint: palette.warnAmber,
                selected: activeFilter == .trips,
                palette: palette
            ) { toggleFilter(.trips) }

            CommercialKpiCard(
                title: "拦截泄露",
                value: formatNumber(metrics.leaksBlocked),
                unit: "次",
                subtitle: leakShareText,
                delta: deltas.leaks,
                deltaPositiveIsGood: false,
                sparkline: sparks.leaks,
                tint: palette.safeGreen,
                selected: activeFilter == .leaks,
                palette: palette
            ) { toggleFilter(.leaks) }

            CommercialKpiCard(
                title: "平均恢复",
                value: recoveryDisplayValue,
                unit: nil,
                subtitle: recoverySubText,
                delta: nil,
                deltaPositiveIsGood: true,
                sparkline: sparks.restoreAvg,
                tint: palette.titaniumAccent,
                selected: false,
                palette: palette
            ) { toggleFilter(.trips) }
        }
    }

    private var galleryShortcutPill: some View {
        let hovered = galleryHover.value
        return Button {
            ShieldSoundEngine.shared.play(.softTap)
            onOpenGallery()
        } label: {
            HStack(spacing: 8) {
                GuardianCardArtworkLayer(level: wornEdition.level)
                    .frame(width: 28, height: 18)
                    .clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 4, style: .continuous)
                            .strokeBorder(Color.white.opacity(0.28), lineWidth: 0.6)
                    )

                HStack(spacing: 4) {
                    Text(wornEdition.title)
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.inkPrimary)
                    Text("· 第\(snapshot.tier.level)级")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                        .monospacedDigit()
                }
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)

                Image(systemName: "chevron.right")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundColor(hovered ? palette.inkPrimary : palette.subtleLabelColor)
            }
            .padding(.leading, 6)
            .padding(.trailing, 10)
            .frame(height: 30)
            .background(
                Capsule()
                    .fill(hovered ? palette.cardSurfaceHover : palette.cardSurface)
                    .shadow(color: palette.cardShadow, radius: hovered ? 5 : 2.5, y: 1)
            )
            .overlay(
                Capsule()
                    .strokeBorder(hovered ? palette.borderHover : palette.cardBorder, lineWidth: 0.85)
            )
            .contentShape(Capsule())
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { galleryHover.value = h } }
        .help("前往「九景藏馆」查看 3D 身份卡与守护里程碑")
    }

    private var scopeToggle: some View {
        ShieldSegmentedControl(
            items: EventsTimeScope.allCases.map { .init(id: $0, title: $0.title) },
            selection: scope,
            fullWidth: false,
            height: 28,
            palette: palette
        ) { scope = $0 }
        .fixedSize(horizontal: true, vertical: false)
    }

    private var statusAndTenureBadge: some View {
        let (dot, statusText, shouldPulse): (Color, String, Bool) = {
            switch gateState {
            case .open: return (palette.safeGreen, "静默守护中", true)
            case .paused: return (palette.warnAmber, "闸门拦截中", true)
            case .stopped: return (palette.warnAmber, "闸门未运行", false)
            case .unknown: return (palette.subtleLabelColor, "检测闸门中", false)
            }
        }()
        let hasTenure = snapshot.guardedDays > 0
        let hovered = tenureHover.value
        let helpText: String = {
            guard hasTenure else { return statusText }
            if let since = snapshot.guardSinceDateLabel {
                return "自 \(since)起持续守护 · 已累计守护 \(snapshot.guardedDays) 天"
            }
            return "已累计持续守护 \(snapshot.guardedDays) 天"
        }()

        return HStack(spacing: 0) {
            HStack(spacing: 6) {
                ZStack {
                    if shouldPulse {
                        PulsingOpacityView(isActive: isVisible, duration: 2.2, minOpacity: 0.14, maxOpacity: 0.55) {
                            Circle().fill(dot.opacity(0.45))
                        }
                        .frame(width: 12, height: 12)
                    }
                    Circle()
                        .fill(dot)
                        .frame(width: 6.5, height: 6.5)
                }
                .frame(width: 12, height: 12)

                Text(statusText)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(dot)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
            }
            .padding(.leading, 9.5)
            .padding(.trailing, hasTenure ? 9 : 11)

            if hasTenure {
                HStack(spacing: 4.5) {
                    Image(systemName: "checkmark.shield.fill")
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(surfaceAccent)

                    HStack(alignment: .firstTextBaseline, spacing: 3) {
                        Text("已守护")
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundColor(palette.labelColor)
                        Text("\(snapshot.guardedDays)")
                            .font(.system(size: 13.5, weight: .bold, design: .rounded))
                            .foregroundColor(palette.inkPrimary)
                            .monospacedDigit()
                            .contentTransition(.numericText())
                            .animation(ShieldMotion.decelEase, value: snapshot.guardedDays)
                        Text("天")
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundColor(palette.labelColor)
                    }
                }
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
                .padding(.horizontal, 9.5)
                .frame(height: 24)
                .background(
                    Capsule()
                        .fill(palette.activeSegmentFill)
                        .shadow(color: palette.cardShadow, radius: hovered ? 4 : 2.5, y: 1)
                )
                .overlay(
                    Capsule()
                        .strokeBorder(
                            hovered
                                ? surfaceAccent.opacity(palette.isDark ? 0.44 : 0.34)
                                : palette.cardBorder.opacity(palette.isDark ? 1.0 : 0.85),
                            lineWidth: 0.75
                        )
                )
                .padding(.trailing, 3)
            }
        }
        .frame(height: 30)
        .background(
            Capsule().fill(
                LinearGradient(
                    colors: [
                        dot.opacity(palette.isDark ? 0.16 : 0.095),
                        hasTenure
                            ? palette.recessedTray.opacity(palette.isDark ? 0.82 : 0.88)
                            : dot.opacity(palette.isDark ? 0.10 : 0.055)
                    ],
                    startPoint: .leading,
                    endPoint: .trailing
                )
            )
        )
        .overlay(
            Capsule().strokeBorder(
                LinearGradient(
                    colors: [
                        dot.opacity(palette.isDark ? 0.30 : 0.22),
                        hovered ? surfaceAccent.opacity(0.36) : palette.cardBorder
                    ],
                    startPoint: .leading,
                    endPoint: .trailing
                ),
                lineWidth: 0.75
            )
        )
        .animation(ShieldMotion.hoverEase, value: hovered)
        .onHover { h in tenureHover.value = h }
        .help(helpText)
    }

    private var recoveryDisplayValue: String {
        guard let avg = metrics.avgRestoreSeconds else { return "—" }
        return ShieldTimelineRow.durationText(avg)
    }

    private func toggleFilter(_ target: EventsCategoryFilter) {
        withAnimation(ShieldMotion.snappySpring) {
            activeFilter = (activeFilter == target) ? .all : target
        }
    }

    private func formatNumber(_ value: UInt64) -> String {
        Self.numFormatter.string(from: NSNumber(value: value)) ?? "\(value)"
    }

    private static let numFormatter: NumberFormatter = {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        return f
    }()
}

private struct CommercialKpiCard: View {
    let title: String
    let value: String
    let unit: String?
    let subtitle: String
    let delta: GuardianPeriodDelta?
    let deltaPositiveIsGood: Bool
    let sparkline: [Double]
    let tint: Color
    let selected: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .center, spacing: 6) {
                    Circle()
                        .fill(tint)
                        .frame(width: 6, height: 6)
                    Text(title)
                        .font(ShieldType.captionMedium)
                        .foregroundColor(selected ? tint : palette.labelColor)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    if let text = delta?.badgeText {
                        deltaBadge(text: text, delta: delta!)
                    }
                }

                HStack(alignment: .lastTextBaseline, spacing: 4) {
                    Text(value)
                        .font(.system(size: 26, weight: .bold, design: .rounded))
                        .foregroundColor(palette.inkPrimary)
                        .monospacedDigit()
                        .contentTransition(.numericText())
                        .lineLimit(1)
                        .minimumScaleFactor(0.72)
                    if let unit {
                        Text(unit)
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }

                HStack(alignment: .bottom, spacing: 6) {
                    Text(subtitle)
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                        .minimumScaleFactor(0.82)
                    Spacer(minLength: 4)
                    MiniSparklineCanvas(values: sparkline, tint: tint, isDark: palette.isDark)
                        .frame(width: 60, height: 22)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 13)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                ZStack(alignment: .top) {
                    RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                        .fill(selected ? tint.opacity(palette.isDark ? 0.12 : 0.06) : (hover.value ? palette.cardSurfaceHover : palette.cardSurface))
                        .shadow(color: palette.cardShadow, radius: hover.value ? 8 : 5, y: 2)
                    if palette.isGlassActive && !selected {
                        RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                            .fill(palette.cardGlassSheen)
                    }
                }
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                    .strokeBorder(
                        selected
                            ? AnyShapeStyle(tint.opacity(palette.isDark ? 0.55 : 0.45))
                            : (hover.value ? AnyShapeStyle(palette.borderHover) : AnyShapeStyle(palette.cardBorder)),
                        lineWidth: selected ? 1.2 : 0.9
                    )
            )
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.015))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }

    private func deltaBadge(text: String, delta: GuardianPeriodDelta) -> some View {
        let color: Color = {
            if !delta.isUp && !delta.isDown { return palette.subtleLabelColor }
            let good = deltaPositiveIsGood ? delta.isUp : delta.isDown
            return good ? palette.safeGreen : palette.warnAmber
        }()
        return Text(text)
            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
            .foregroundColor(color)
            .padding(.horizontal, 6)
            .frame(height: 18)
            .background(Capsule().fill(color.opacity(palette.isDark ? 0.16 : 0.10)))
            .lineLimit(1)
            .fixedSize(horizontal: true, vertical: false)
    }
}

private struct MiniSparklineCanvas: View {
    let values: [Double]
    let tint: Color
    let isDark: Bool

    var body: some View {
        Canvas { ctx, size in
            let pts = SmoothChartPath.smoothedSparkline(values, targetPoints: 7)
            let maxV = pts.max() ?? 0
            let w = size.width
            let h = size.height
            let padX: CGFloat = 2
            let padY: CGFloat = 3.5
            let usableW = max(2, w - padX * 2)
            let usableH = max(2, h - padY * 2)
            let coords: [CGPoint] = pts.enumerated().map { idx, val in
                let x = padX + usableW * CGFloat(idx) / CGFloat(max(1, pts.count - 1))
                let norm = maxV > 0 ? CGFloat(val / maxV) : 0
                let y = h - padY - usableH * norm
                return CGPoint(x: x, y: y)
            }
            let line = SmoothChartPath.monotoneCurve(through: coords)
            var area = line
            if let last = coords.last, let first = coords.first {
                area.addLine(to: CGPoint(x: last.x, y: h))
                area.addLine(to: CGPoint(x: first.x, y: h))
                area.closeSubpath()
            }
            ctx.fill(
                area,
                with: .linearGradient(
                    Gradient(colors: [tint.opacity(isDark ? 0.28 : 0.20), tint.opacity(0.0)]),
                    startPoint: CGPoint(x: 0, y: 0),
                    endPoint: CGPoint(x: 0, y: h)
                )
            )
            ctx.stroke(
                line,
                with: .color(maxV > 0 ? tint : tint.opacity(0.32)),
                style: StrokeStyle(lineWidth: 1.75, lineCap: .round, lineJoin: .round)
            )
            if maxV > 0, let end = coords.last {
                ctx.fill(Path(ellipseIn: CGRect(x: end.x - 2.2, y: end.y - 2.2, width: 4.4, height: 4.4)), with: .color(tint))
            }
        }
        .allowsHitTesting(false)
    }
}
