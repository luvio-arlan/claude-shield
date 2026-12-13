import SwiftUI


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
    @StateObject private var tenureHover = LocalState(false)
    @ObservedObject private var wardrobe = GuardianCardWardrobe.shared

    private var metrics: GuardianScopedMetrics { snapshot.metrics(for: scope) }
    /// The worn card face (cosmetic only); level, power and the road always use `snapshot.tier`.
    private var wornEdition: GuardianRankEdition { wardrobe.displayEdition(for: snapshot.tier) }
    private var finish: GuardianCardFinish { GuardianCardFinish.forLevel(wornEdition.level) }
    private var surfaceAccent: Color { GuardianCardFinish.surfaceAccent(forLevel: snapshot.tier.level, palette: palette) }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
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
        GuardianIdCardView(
            edition: wornEdition, serialText: serialText, holderLabel: holderLabel,
            cardWidth: wide ? 292 : 280
        ) {
            ShieldSoundEngine.shared.play(.softTap)
            onOpenPromotion(wornEdition.level)
        }
        .help("打开九景卡册")
    }

    private var summaryStage: some View {
        VStack(alignment: .leading, spacing: 14) {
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

            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text("\(metrics.protections)")
                        .font(.system(size: 42, weight: .medium, design: .rounded))
                        .monospacedDigit()
                        .foregroundColor(palette.inkPrimary)
                    Text("次防护")
                        .font(ShieldType.body2Medium)
                        .foregroundColor(palette.labelColor)
                }
            }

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
                    label: "平均恢复",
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

    private var recoveryDisplayValue: String {
        guard let avg = metrics.avgRestoreSeconds else { return "—" }
        return ShieldTimelineRow.durationText(avg)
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
            .padding(.horizontal, 6)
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
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 4)
            .contentShape(Rectangle())
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
    }


    private var promotionRoadStrip: some View {
        let curLevel = snapshot.tier.level
        let progressText: String = {
            if let rem = snapshot.tier.remaining, let next = snapshot.tier.nextTitle {
                return "\(snapshot.tier.power) 分 · 再得 \(rem) 分解锁「\(next)」"
            }
            return "\(snapshot.tier.power) 分 · 已集齐"
        }()

        return VStack(alignment: .leading, spacing: 11) {
            HStack(alignment: .center) {
                Text("九景 · 第 \(curLevel) 级")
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
                        Text("打开卡册")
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

            HStack(spacing: 7) {
                ForEach(GuardianRankEdition.all) { item in
                    let unlocked = item.level <= curLevel
                    Button {
                        onOpenPromotion(item.level)
                    } label: {
                        GuardianCardArtworkLayer(level: item.level)
                            .aspectRatio(1.6, contentMode: .fit)
                            .saturation(unlocked ? 1 : 0.25)
                            .overlay {
                                if !unlocked {
                                    ZStack {
                                        Color.black.opacity(0.36)
                                        Image(systemName: "lock.fill").foregroundColor(.white)
                                    }
                                }
                            }
                            .clipShape(RoundedRectangle(cornerRadius: 7))
                            .overlay(RoundedRectangle(cornerRadius: 7)
                                .strokeBorder(item.level == wornEdition.level ? palette.inkPrimary : .clear, lineWidth: 2))
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                    .accessibilityLabel(item.title + (unlocked ? "，已解锁" : "，未解锁"))
                    .help(item.title + (unlocked ? "" : " · \(item.minPower) 分解锁"))
                }
            }
        }
    }
}
