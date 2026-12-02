import SwiftUI

// MARK: - 防护记录 Luxury Hero Showcase (Floating 3D Clawd ID Card + Minimalist Stats + Promotion Road)

struct GuardianHeroBanner: View {
    let snapshot: GuardianBoardSnapshot
    @Binding var scope: EventsTimeScope
    @Binding var activeFilter: EventsCategoryFilter
    let serialText: String
    let holderLabel: String
    let gateState: LiveGateState
    let isVisible: Bool
    let wide: Bool
    let palette: ShieldPalette
    let onOpenPromotion: (Int) -> Void

    @StateObject private var roadHover = LocalState(false)
    @StateObject private var cardHover = LocalState(false)
    @StateObject private var tenureHover = LocalState(false)
    @ObservedObject private var wardrobe = GuardianCardWardrobe.shared

    private var metrics: GuardianScopedMetrics { snapshot.metrics(for: scope) }
    /// The worn card face (cosmetic only); level, power and the road always use `snapshot.tier`.
    private var wornEdition: GuardianRankEdition { wardrobe.displayEdition(for: snapshot.tier) }
    private var finish: GuardianCardFinish { GuardianCardFinish.forLevel(wornEdition.level) }
    private var surfaceAccent: Color { GuardianCardFinish.surfaceAccent(forLevel: snapshot.tier.level, palette: palette) }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            // Top Stage: Floating 3D Clawd ID Card + Quiet Editorial Summary
            if wide {
                HStack(alignment: .center, spacing: 26) {
                    cardStage
                    summaryStage
                }
            } else {
                VStack(alignment: .leading, spacing: 18) {
                    cardStage
                    summaryStage
                }
            }

            Rectangle().fill(palette.dividerColor).frame(height: 1)

            // Bottom Strip: Interactive 9-Rank Promotion Road (晋升之路)
            promotionRoadStrip
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 22)
        .background(
            ZStack {
                RoundedRectangle(cornerRadius: 20, style: .continuous).fill(palette.cardSurface)
                LinearGradient(
                    colors: [
                        finish.foilPrimary.opacity(palette.isDark ? 0.08 : 0.045),
                        Color.clear
                    ],
                    startPoint: .topLeading,
                    endPoint: .center
                )
                .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
            }
            .shadow(color: palette.cardShadow, radius: 10, y: 3)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 20, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.9)
        )
    }

    private var cardStage: some View {
        let hovered = cardHover.value
        return VStack(alignment: .center, spacing: 9) {
            GuardianIdCardView(
                edition: wornEdition,
                serialText: serialText,
                holderLabel: holderLabel,
                isLocked: false,
                holderLevel: snapshot.tier.level,
                cardWidth: wide ? 292 : 280
            ) {
                ShieldSoundEngine.shared.play(.softTap)
                onOpenPromotion(wornEdition.level)
            }

            // Dedicated clickable gallery plaque directly below the card (zero overlap, zero layout shift)
            Button {
                ShieldSoundEngine.shared.play(.softTap)
                onOpenPromotion(wornEdition.level)
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "sparkles")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundColor(hovered ? surfaceAccent : palette.subtleLabelColor)
                    Text("\(wornEdition.lightName) · 点击打开卡册")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(hovered ? palette.inkPrimary : palette.labelColor)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundColor(hovered ? surfaceAccent.opacity(0.85) : palette.subtleLabelColor.opacity(0.8))
                }
                .padding(.horizontal, 11)
                .frame(height: 24)
                .background(
                    Capsule()
                        .fill(
                            hovered
                                ? surfaceAccent.opacity(palette.isDark ? 0.22 : 0.12)
                                : palette.recessedTray.opacity(palette.isDark ? 0.65 : 0.72)
                        )
                        .shadow(
                            color: hovered
                                ? (palette.isDark ? Color.black.opacity(0.24) : surfaceAccent.opacity(0.14))
                                : Color.clear,
                            radius: hovered ? 6 : 0,
                            y: hovered ? 2 : 0
                        )
                )
                .overlay(
                    Capsule()
                        .strokeBorder(
                            hovered
                                ? surfaceAccent.opacity(0.42)
                                : palette.cardBorder.opacity(0.7),
                            lineWidth: 0.75
                        )
                )
                .contentShape(Capsule())
                .animation(ShieldMotion.hoverEase, value: hovered)
            }
            .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        }
        .onHover { h in cardHover.value = h }
    }

    private var summaryStage: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Unified Living Status + Guarded-Days Porcelain-Inlay Capsule + Time Scope toggle
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .center, spacing: 10) {
                    statusAndTenureBadge
                    Spacer(minLength: 8)
                    scopeToggle
                }
                VStack(alignment: .leading, spacing: 8) {
                    statusAndTenureBadge
                    scopeToggle
                }
            }

            // Hero Big Number + Single Crisp Sentence
            VStack(alignment: .leading, spacing: 6) {
                if metrics.protections > 0 {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("\(metrics.protections)")
                            .font(.system(size: 40, weight: .bold, design: .rounded))
                            .foregroundColor(palette.inkPrimary)
                            .monospacedDigit()
                            .contentTransition(.numericText())
                            .animation(ShieldMotion.decelEase, value: metrics.protections)
                        Text(scope == .week ? "次风险本周已挡下" : "次风险近 30 天已挡下")
                            .font(.system(size: 16, weight: .semibold, design: .rounded))
                            .foregroundColor(palette.labelColor)
                    }
                } else if gateState == .open {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("稳如磐石")
                            .font(.system(size: 28, weight: .bold, design: .rounded))
                            .foregroundColor(palette.inkPrimary)
                        Text(scope == .week ? "本周 0 次突发险情" : "近 30 天 0 次险情")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(palette.safeGreen)
                    }
                } else {
                    // Zero records while the gate is stopped / paused / unread is not "safe" — say so plainly.
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(gateState == .stopped ? "保护未运行" : (gateState == .paused ? "正在核验" : "读取中"))
                            .font(.system(size: 28, weight: .bold, design: .rounded))
                            .foregroundColor(palette.inkPrimary)
                        Text(scope == .week ? "本周暂无防护记录" : "近 30 天暂无防护记录")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }

                Text(conciseStoryline)
                    .font(ShieldType.body2Regular)
                    .foregroundColor(palette.labelColor)
                    .lineSpacing(2.5)
                    .fixedSize(horizontal: false, vertical: true)
            }

            // Clean 4-Column Typographic Stat Strip (Zero Box Clutter)
            HStack(spacing: 0) {
                inlineStatButton(
                    value: "\(metrics.gateTrips)",
                    label: "自动断流",
                    selected: activeFilter == .trips
                ) { toggleFilter(.trips) }

                statDivider

                inlineStatButton(
                    value: "\(metrics.leaksBlocked)",
                    label: "拦截泄露",
                    selected: activeFilter == .leaks
                ) { toggleFilter(.leaks) }

                statDivider

                inlineStatButton(
                    value: recoveryDisplayValue,
                    label: metrics.avgRestoreSeconds != nil ? "平均复原" : "断流响应",
                    selected: false
                ) { toggleFilter(.trips) }

                statDivider

                if metrics.telemetryBlocked > 0 {
                    inlineStatButton(
                        value: "\(metrics.telemetryBlocked)",
                        label: "拦截遥测",
                        selected: false
                    ) { toggleFilter(.leaks) }
                } else {
                    inlineStatButton(
                        value: "\(metrics.purityChanges)",
                        label: "纯净变化",
                        selected: activeFilter == .env
                    ) { toggleFilter(.env) }
                }
            }
            .padding(.top, 2)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var scopeToggle: some View {
        ShieldSegmentedControl(
            items: EventsTimeScope.allCases.map { .init(id: $0, title: $0.title) },
            selection: scope,
            fullWidth: false,
            height: 26,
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
            // Left chamber: live gate state with soft concentric radar beacon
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

            // Right chamber: elevated porcelain inlay displaying honest cumulative guarded days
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

    private var conciseStoryline: String {
        switch gateState {
        case .paused:
            return "出口正在核验中，本地闸门已暂停放行，待安全确认后自动恢复。"
        case .stopped:
            return "本地断线保护闸门当前未运行，请重启状态栏雷达或前往「系统设置」恢复守护。"
        case .unknown:
            return "正在读取本地断线保护闸门实时状态，历史防护统计仍可随时查阅。"
        case .open:
            break
        }
        if metrics.gateTrips > 0 && metrics.leaksBlocked > 0 {
            let avg = metrics.avgRestoreSeconds.map { "，平均 \(ShieldTimelineRow.durationText($0))复原" } ?? ""
            return "\(metrics.gateTrips) 次网络波动全部瞬间切流\(avg)，暂停期挡下 \(metrics.leaksBlocked) 次后台重连。"
        }
        if metrics.gateTrips > 0 {
            let avg = metrics.avgRestoreSeconds.map { "，平均 \(ShieldTimelineRow.durationText($0))恢复" } ?? ""
            return "\(metrics.gateTrips) 次网络突变均已自动断流\(avg)，全程静默护航。"
        }
        if metrics.leaksBlocked > 0 {
            return "在暂停保护窗口挡下 \(metrics.leaksBlocked) 次后台连接尝试，严守固定出口边界。"
        }
        return "0ms 闸门已就位，睡眠、断网或出口漂移的瞬间将自动为你切流护航。"
    }

    private var recoveryDisplayValue: String {
        switch gateState {
        case .paused: return "锁定"
        case .stopped: return "未开启"
        case .unknown: return "—"
        case .open:
            if let avg = metrics.avgRestoreSeconds {
                return ShieldTimelineRow.durationText(avg)
            }
            return "0ms"
        }
    }

    private func toggleFilter(_ target: EventsCategoryFilter) {
        withAnimation(ShieldMotion.snappySpring) {
            activeFilter = (activeFilter == target) ? .all : target
        }
    }

    private var statDivider: some View {
        Rectangle()
            .fill(palette.dividerColor)
            .frame(width: 1, height: 28)
            .padding(.horizontal, 12)
    }

    private func inlineStatButton(value: String, label: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 3) {
                Text(value)
                    .font(ShieldType.kpiMedium)
                    .foregroundColor(selected ? palette.claudeSpark : palette.inkPrimary)
                    .monospacedDigit()
                    .contentTransition(.numericText())
                Text(label)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(selected ? palette.claudeSpark : palette.subtleLabelColor)
                    .lineLimit(1)
            }
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
    }

    // MARK: - Interactive 9-Node Promotion Road Strip

    private var promotionRoadStrip: some View {
        let curLevel = snapshot.tier.level
        let progressText: String = {
            if let rem = snapshot.tier.remaining, let next = snapshot.tier.nextTitle {
                return "战力 \(snapshot.tier.power) · 距 LV.\(curLevel + 1) \(next) 还差 \(rem)"
            }
            return "战力 \(snapshot.tier.power) · 已达满级段位"
        }()

        return VStack(alignment: .leading, spacing: 11) {
            HStack(alignment: .center) {
                Text("晋升之路")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.inkPrimary)

                Text(progressText)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()

                Spacer(minLength: 8)

                Button {
                    onOpenPromotion(curLevel)
                } label: {
                    HStack(spacing: 4) {
                        Text("查看全部卡面")
                            .font(ShieldType.captionSemibold)
                        Image(systemName: "chevron.right")
                            .font(.system(size: 10.5, weight: .semibold))
                    }
                    .foregroundColor(roadHover.value ? palette.inkPrimary : palette.labelColor)
                    .padding(.horizontal, 10)
                    .frame(height: 26)
                    .background(
                        Capsule().fill(roadHover.value ? palette.recessedHover : palette.recessedTray)
                    )
                    .contentShape(Capsule())
                }
                .buttonStyle(ShieldTonalPressStyle())
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { roadHover.value = h } }
            }

            // 9-Node Equal-Width Centered Progression Rail (Zero Truncation)
            ZStack(alignment: .top) {
                // Continuous baseline rail passing cleanly through node centers
                GeometryReader { geo in
                    let count = CGFloat(GuardianRankEdition.all.count)
                    let step = geo.size.width / count
                    let startX = step * 0.5
                    let spanW = max(1, geo.size.width - step)
                    let completedFrac = CGFloat(max(0, min(GuardianRankEdition.all.count - 1, curLevel - 1))) / max(1, count - 1)
                    let partialFrac = CGFloat(snapshot.tier.progress) / max(1, count - 1)
                    let fillFrac = min(1.0, completedFrac + (curLevel < GuardianRankEdition.all.count ? partialFrac : 0))

                    ZStack(alignment: .leading) {
                        Capsule()
                            .fill(palette.dividerColor)
                            .frame(width: spanW, height: 2)
                        Capsule()
                            .fill(
                                LinearGradient(
                                    colors: [palette.safeGreen, surfaceAccent],
                                    startPoint: .leading,
                                    endPoint: .trailing
                                )
                            )
                            .frame(width: max(2, spanW * fillFrac), height: 2)
                    }
                    .offset(x: startX, y: 11)
                }
                .frame(height: 24)

                HStack(spacing: 0) {
                    ForEach(GuardianRankEdition.all) { ed in
                        let reached = snapshot.tier.power >= ed.minPower
                        let isCurrent = curLevel == ed.level
                        let nodeAccent = GuardianCardFinish.surfaceAccent(forLevel: ed.level, palette: palette)

                        Button {
                            onOpenPromotion(ed.level)
                        } label: {
                            VStack(spacing: 6) {
                                ZStack {
                                    Circle()
                                        .fill(palette.cardSurface)
                                        .frame(width: 24, height: 24)

                                    Circle()
                                        .fill(
                                            isCurrent
                                                ? nodeAccent
                                                : (reached ? palette.safeGreen.opacity(palette.isDark ? 0.26 : 0.16) : palette.recessedTray)
                                        )
                                        .frame(width: isCurrent ? 22 : 18, height: isCurrent ? 22 : 18)

                                    if isCurrent {
                                        Circle()
                                            .fill(Color.white)
                                            .frame(width: 7, height: 7)
                                    } else if reached {
                                        Image(systemName: "checkmark")
                                            .font(.system(size: 10, weight: .bold))
                                            .foregroundColor(palette.safeGreen)
                                    } else {
                                        Text("\(ed.level)")
                                            .font(.system(size: 10, weight: .semibold, design: .monospaced))
                                            .foregroundColor(palette.subtleLabelColor)
                                    }
                                }

                                VStack(spacing: 1.5) {
                                    Text("LV.\(ed.level)")
                                        .font(.system(size: 10.5, weight: isCurrent ? .bold : .semibold, design: .monospaced))
                                        .foregroundColor(isCurrent ? palette.inkPrimary : (reached ? palette.labelColor : palette.subtleLabelColor))
                                    Text(ed.title)
                                        .font(ShieldType.caption2Medium)
                                        .foregroundColor(isCurrent ? palette.inkPrimary : palette.subtleLabelColor)
                                        .lineLimit(1)
                                }
                            }
                            .frame(maxWidth: .infinity)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(ShieldTonalPressStyle())
                    }
                }
            }
        }
    }
}
