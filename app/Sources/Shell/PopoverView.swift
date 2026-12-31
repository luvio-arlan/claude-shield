import Cocoa
import SwiftUI

// MARK: - SwiftUI Menu Bar Popover Shell (BoardUI-Aligned · >= 11pt Floor)

struct ShieldPopoverView: View {
    @ObservedObject var vm: ShieldViewModel
    @ObservedObject var glass = ShieldGlassAppearance.shared
    @Environment(\.colorScheme) var colorScheme
    @Environment(\.accessibilityReduceMotion) var reduceMotion
    @Environment(\.accessibilityReduceTransparency) var reduceTransparency
    @StateObject var showSpaceSwitcher = LocalState(false)

    var isDark: Bool { colorScheme == .dark }
    var palette: ShieldPalette { glass.palette(isDark: isDark, reduceTransparency: reduceTransparency) }

    var safeGreen: Color { palette.safeGreen }
    var dangerRed: Color { palette.dangerRed }
    var warnAmber: Color { palette.warnAmber }
    var titaniumAccent: Color { palette.titaniumAccent }
    var inkPrimary: Color { palette.inkPrimary }

    var accentColor: Color {
        vm.statusPresentation.accentColor(in: palette)
    }

    var cardSurface: Color { palette.popoverCardSurface }
    var cardBorder: Color { palette.cardBorder }
    var cardShadow: Color { palette.cardShadow }
    var labelColor: Color { palette.labelColor }

    func purityColor(_ score: Int) -> Color {
        ShieldMetricsStyle.purityColor(score, safe: safeGreen, warn: warnAmber, danger: dangerRed)
    }

    func latencyColor(_ ms: Int) -> Color {
        ShieldMetricsStyle.latencyColor(ms, safe: safeGreen, warn: warnAmber, danger: dangerRed)
    }

    func apiLatencyColor(_ ms: Int, jitter: Int?) -> Color {
        ShieldMetricsStyle.apiLatencyColor(ms, jitter: jitter, safe: safeGreen, warn: warnAmber, danger: dangerRed)
    }

    private func selectTab(_ tab: ShieldTab) {
        guard vm.selectedTab != tab else { return }
        withAnimation(reduceMotion ? nil : ShieldMotion.snappySpring) {
            vm.selectedTab = tab
        }
        if tab == .purity && (vm.purity == nil || vm.purity?.needsRecoveryRefresh(against: vm.snapshot) == true) {
            vm.refreshPurity(silent: true)
        }
    }

    @AppStorage("shield.standardPopover") var standardPopover = false

    var body: some View {
        if standardPopover {
            standardContent
        } else {
            compactContent
        }
    }

    @ViewBuilder
    var spaceTray: some View {
        if showSpaceSwitcher.value,
           let store = vm.profileStore,
           store.profiles.count > 1,
           let active = store.activeProfile {
            PopoverSpaceSwitcherTray(
                active: active,
                profiles: store.profiles,
                palette: palette,
                onSwitch: { target in
                    showSpaceSwitcher.value = false
                    vm.onRequestClosePopover?()
                    vm.switchProfile(id: target.id)
                },
                onManage: {
                    showSpaceSwitcher.value = false
                    vm.openDashboard(section: .spaces, isFirstRun: false)
                }
            )
            .padding(.top, 8)
            .transition(.opacity.combined(with: .scale(scale: 0.97, anchor: .top)))
        }
    }

    private var standardContent: some View {
        ZStack(alignment: .bottom) {
            VStack(spacing: 0) {
                headerCard
                    .padding(.horizontal, 14)

                spaceTray.padding(.horizontal, 14)

                if vm.shouldShowPopoverUpdateBanner, let info = vm.availableUpdate {
                    updateBannerCard(info)
                        .padding(.horizontal, 14)
                        .padding(.top, 9)
                        .transition(.move(edge: .top).combined(with: .opacity))
                }

                segmentedTabBar
                    .padding(.horizontal, 14)
                    .padding(.top, 10)

                tabContentDeck
                    .padding(.top, 10)

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)
                    .padding(.horizontal, 14)
                    .padding(.top, 10)

                footerBar
                    .padding(.horizontal, 14)
                    .padding(.top, 8)
            }
            .padding(.top, 14)
            .padding(.bottom, 11)

            if let toast = vm.toastMessage {
                ShieldToastBanner(
                    message: toast,
                    tone: ShieldToastBanner.toastTone(for: toast),
                    palette: palette
                )
                .padding(.horizontal, 14)
                .padding(.bottom, 12)
                .transition(.opacity.combined(with: .scale(scale: 0.94)))
            }
        }
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: vm.toastMessage)
        .frame(width: 420)
        .fixedSize(horizontal: false, vertical: true)
        .background(
            ShieldGlassSurfaceBackground(
                role: .popover,
                palette: palette,
                accentGlow: palette.topAtmosphereGlow(isSafe: vm.showsSafe),
                glowHeight: 150
            )
            .ignoresSafeArea()
        )
    }

    @ViewBuilder
    private var tabContentDeck: some View {
        let isRadar = vm.selectedTab == .radar
        MatchedHeightTabStack(compactReport: !isRadar && vm.measuredPurity == nil) {
            radarTabContent
                .padding(.horizontal, 14)
                .padding(.vertical, 6)
                .opacity(isRadar ? 1 : 0)
                .offset(x: isRadar ? 0 : -16)
                .allowsHitTesting(isRadar)
                .accessibilityHidden(!isRadar)

            purityPanel
                .padding(.horizontal, 14)
                .padding(.vertical, 6)
                .opacity(isRadar ? 0 : 1)
                .offset(x: isRadar ? 16 : 0)
                .allowsHitTesting(!isRadar)
                .accessibilityHidden(isRadar)
        }
        .clipped()
        .padding(.vertical, -6)
    }

    private var radarTabContent: some View {
        VStack(spacing: 9) {
            networkTelemetryRow
            defenseMatrixGrid
            UsageGuardAlertCard(vm: vm, palette: palette)
                .animation(reduceMotion ? nil : ShieldMotion.decelEase, value: vm.visibleUsageFindings.map(\.id))
            ShieldWeeklyProtectionLine(store: ShieldEventsStore.shared, palette: palette)
            togglesPanel
            actionButtonsBar
                .padding(.top, 1)
        }
    }

    var headerCard: some View {
        let status = vm.statusPresentation
        let activeSpace: IdentityProfileModel? = {
            guard let store = vm.profileStore, store.profiles.count > 1 else { return nil }
            return store.activeProfile
        }()
        return VStack(spacing: 0) {
            HStack(spacing: 10) {
                ShieldStatusBadge(
                    isSafe: vm.showsSafe,
                    tone: status.tone,
                    accentColor: accentColor,
                    isDark: isDark,
                    isActive: vm.isPopoverVisible
                )

                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(status.title)
                            .contentTransition(.opacity)
                            .animation(reduceMotion || status.tone != .good ? nil : ShieldMotion.decelEase, value: status.tone)
                            .font(.system(size: 15, weight: .bold, design: .rounded))
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.9)
                            .layoutPriority(1)

                        ShieldTitleBadge(
                            text: status.badge,
                            tone: status.tone,
                            dot: status.dot,
                            palette: palette
                        )
                    }

                    if let obs = vm.effectiveObservedDriftIP, !vm.showsSafe {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(verbatim: "绑定  \(vm.snapshot.expected_ip)")
                                .foregroundColor(labelColor)
                            Text(verbatim: "观测  \(obs)")
                                .foregroundColor(accentColor)
                        }
                        .font(ShieldType.monoBody)
                        .fixedSize(horizontal: false, vertical: true)
                    } else {
                        HStack(alignment: .firstTextBaseline, spacing: 5) {
                            Text(vm.snapshot.expected_ip)
                                .font(ShieldType.monoCaption)
                                .foregroundColor(inkPrimary)
                                .layoutPriority(1)
                            if vm.showsSafe, let apiMs = vm.snapshot.api_latency.warm_rtt_ms {
                                let jitter = vm.snapshot.api_latency.jitter_ms
                                let jitterText = jitter.map { " ±\($0)" } ?? ""
                                Text(verbatim: "· API \(apiMs)ms\(jitterText)")
                                    .font(ShieldType.captionSemibold)
                                    .foregroundColor(apiLatencyColor(apiMs, jitter: jitter))
                                    .contentTransition(.numericText())
                                    .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: apiMs)
                                    .help("Claude API 日常延迟（已滤除偶发卡顿）± 网络抖动")
                            } else if let colo = vm.snapshot.claude_edge.colo {
                                Text("· 机房 \(colo)")
                                    .font(ShieldType.captionMedium)
                                    .foregroundColor(labelColor)
                            }
                        }
                        .lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                if vm.adoptableNewExitIP != nil || vm.canManualVerifyGate {
                    VStack(alignment: .trailing, spacing: 4) {
                        if vm.adoptableNewExitIP != nil {
                            Button {
                                vm.adoptCurrentExitNow()
                            } label: {
                                HStack(spacing: 3.5) {
                                    Image(systemName: "checkmark.shield.fill")
                                        .font(.system(size: 11, weight: .semibold))
                                    Text(vm.liveExit.adoptPending ? "采用中…" : "采用新出口")
                                        .font(ShieldType.captionSemibold)
                                }
                                .foregroundColor(palette.primaryCTAForeground)
                                .padding(.horizontal, 8.5)
                                .padding(.vertical, 4.5)
                                .background(Capsule().fill(palette.primaryCTAGradient))
                            }
                            .buttonStyle(ShieldTonalPressStyle())
                            .disabled(vm.liveExit.adoptPending || vm.liveExit.manualCheckPending)
                            .help("采用前重新检测网页与系统通道，绑定后还需核验 API 出口才能放行")
                        }
                        if vm.canManualVerifyGate {
                            Button {
                                vm.verifyAndReopenGateNow()
                            } label: {
                                HStack(spacing: 3.5) {
                                    Image(systemName: "bolt.fill")
                                        .font(.system(size: 11, weight: .semibold))
                                    Text(vm.liveExit.manualCheckPending ? "核验中…" : "立即核验")
                                        .font(ShieldType.captionSemibold)
                                }
                                .foregroundColor(accentColor)
                                .padding(.horizontal, 8.5)
                                .padding(.vertical, 4.5)
                                .background(Capsule().fill(accentColor.opacity(isDark ? 0.16 : 0.10)))
                                .overlay(Capsule().strokeBorder(accentColor.opacity(0.32), lineWidth: 0.7))
                            }
                            .buttonStyle(ShieldTonalPressStyle())
                            .disabled(vm.liveExit.manualCheckPending || vm.liveExit.adoptPending)
                            .help("重新核验当前出口，确认与绑定 IP 一致后恢复通道")
                        }
                    }
                } else if let p = vm.freshPurity {
                    let pc = purityColor(p.purity_score)
                    let pTone: ShieldTone = p.purity_score >= LaunchGuardContext.safePurityThreshold ? .good : (p.purity_score >= 60 ? .warn : .danger)
                    Button(action: {
                        selectTab(vm.selectedTab == .radar ? .purity : .radar)
                    }) {
                        VStack(alignment: .trailing, spacing: 2) {
                            HStack(spacing: 4) {
                                Text("\(p.purity_score)")
                                    .font(.system(size: 16, weight: .bold, design: .rounded))
                                    .foregroundColor(pc)
                                    .monospacedDigit()
                                Text(p.grade)
                                    .font(.system(size: 11, weight: .heavy, design: .rounded))
                                    .foregroundColor(palette.solidFillForeground(for: pTone))
                                    .padding(.horizontal, 5)
                                    .padding(.vertical, 1)
                                    .background(RoundedRectangle(cornerRadius: 4.5, style: .continuous).fill(pc))
                            }
                            Text("IP 纯净度")
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(labelColor)
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 5)
                        .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(pc.opacity(isDark ? 0.13 : 0.08)))
                        .contentShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                    .help("切换到 IP 纯净度深度体检面板")
                } else {
                    VStack(alignment: .trailing, spacing: 1) {
                        Text("\(vm.defenseProgress)")
                            .font(.system(size: 16, weight: .bold, design: .rounded))
                            .foregroundColor(accentColor)
                        Text("防护项目")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(labelColor)
                    }
                }
            }
            .padding(.horizontal, 12)
            .padding(.top, 11)
            .padding(.bottom, activeSpace == nil ? 11 : 9)

            if let prof = activeSpace {
                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 0.75)
                    .padding(.horizontal, 10)

                PopoverHeaderSpaceBar(
                    profile: prof,
                    isExpanded: showSpaceSwitcher.value,
                    palette: palette
                ) {
                    withAnimation(reduceMotion ? nil : ShieldMotion.snappySpring) {
                        showSpaceSwitcher.value.toggle()
                    }
                }
                .padding(.horizontal, 5)
                .padding(.vertical, 4)
            }
        }
        .background(
            ZStack(alignment: .top) {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(cardSurface)
                    .shadow(color: cardShadow, radius: 7, y: 2)
                if palette.isGlassActive {
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .fill(palette.cardGlassSheen)
                }
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(
                        LinearGradient(
                            colors: [accentColor.opacity(isDark ? 0.12 : 0.06), Color.clear],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                    )
            }
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            isDark ? Color.white.opacity(0.24) : Color.white.opacity(palette.isGlassActive ? 0.85 : 0.25),
                            accentColor.opacity(isDark ? 0.30 : 0.24)
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    ),
                    lineWidth: 0.85
                )
        )
    }

    private func updateBannerCard(_ info: AppUpdateInfo) -> some View {
        let accent = titaniumAccent
        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                ZStack {
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(accent.opacity(isDark ? 0.20 : 0.12))
                        .frame(width: 24, height: 24)
                    Image(systemName: "arrow.down.circle.fill")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(accent)
                }

                VStack(alignment: .leading, spacing: 1.5) {
                    HStack(spacing: 5) {
                        Text("发现新版本 \(info.tagName)")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(inkPrimary)
                        Text("更新")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(accent)
                            .padding(.horizontal, 5.5)
                            .padding(.vertical, 1)
                            .background(Capsule().fill(accent.opacity(isDark ? 0.18 : 0.10)))
                    }
                    if vm.updatePhase.isBusy {
                        Group {
                            switch vm.updatePhase {
                            case .downloading(_, let progress):
                                Text("正在下载安装包… \(Int(progress * 100))%")
                            case .installing(_, let stage):
                                Text(stage)
                            default:
                                Text("正在准备更新…")
                            }
                        }
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(labelColor)
                        .lineLimit(1)
                    } else if let size = info.formattedSize {
                        Text("当前 \(AppReleaseConfig.shortDisplayVersion) · \(size)")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                            .lineLimit(1)
                    }
                }

                Spacer(minLength: 4)

                if vm.updatePhase.isBusy {
                    Button(action: {
                        AppUpdateOverlayState.shared.present()
                        vm.openDashboard(section: .settings, isFirstRun: false)
                    }) {
                        Text("查看进度")
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(palette.updateProgressStart)
                            .padding(.horizontal, 8.5)
                            .padding(.vertical, 4)
                            .background(Capsule().fill(palette.updateProgressStart.opacity(isDark ? 0.18 : 0.10)))
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                } else {
                    Button(action: {
                        vm.checkForUpdates(manual: true)
                    }) {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(labelColor)
                            .frame(width: 22, height: 22)
                            .background(Circle().fill(palette.recessedTray))
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                    .help("重新检测最新版本")

                    Button(action: {
                        if info.zipDownloadURL != nil {
                            vm.openDashboard(section: .settings, isFirstRun: false)
                        }
                        vm.performUpdate(info)
                    }) {
                        Text(info.zipDownloadURL != nil ? "立即更新" : "前往下载")
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(palette.primaryCTAForeground)
                            .padding(.horizontal, 9)
                            .padding(.vertical, 4.5)
                            .background(Capsule().fill(palette.primaryCTAGradient))
                    }
                    .buttonStyle(ShieldTonalPressStyle())

                    ShieldCloseButton(size: 22, helpText: "暂不提示此版本", palette: palette) {
                        vm.dismissUpdateBanner(info.version)
                    }
                }
            }

            if !vm.updatePhase.isBusy {
                let items = Array(info.highlights.prefix(2))
                if !items.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                            HStack(alignment: .top, spacing: 6) {
                                Circle()
                                    .fill(accent.opacity(0.75))
                                    .frame(width: 4.5, height: 4.5)
                                    .padding(.top, 5)
                                Text(item.title)
                                    .font(ShieldType.caption2Medium)
                                    .foregroundColor(labelColor)
                                    .lineLimit(1)
                                    .truncationMode(.tail)
                            }
                        }
                    }
                    .padding(.leading, 2)
                } else {
                    Text(info.notesSummary)
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(labelColor)
                        .lineLimit(2)
                        .padding(.leading, 2)
                }
            }

            if case .downloading(_, let progress) = vm.updatePhase {
                ShieldMeterBar(
                    value: progress,
                    tint: palette.updateProgressStart,
                    palette: palette,
                    height: 4.5,
                    trailingTint: palette.updateProgressEnd,
                    shimmer: true,
                    glowLeadingEdge: true,
                    isActive: vm.isPopoverVisible
                )
            } else if case .installing = vm.updatePhase {
                ShieldMeterBar(
                    value: 1.0,
                    tint: palette.safeGreen,
                    palette: palette,
                    height: 4.5,
                    trailingTint: palette.titaniumAccent,
                    shimmer: true,
                    glowLeadingEdge: true,
                    isActive: vm.isPopoverVisible
                )
            }
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 8.5)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(cardSurface)
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(accent.opacity(isDark ? 0.08 : 0.045)))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(accent.opacity(isDark ? 0.30 : 0.22), lineWidth: 0.85)
        )
    }

    private var segmentedTabBar: some View {
        ShieldSegmentedControl(
            items: ShieldTab.allCases.map { tab in
                ShieldSegmentItem(
                    id: tab,
                    title: tab.rawValue,
                    icon: tab == .radar ? "shield.checkered" : "sparkle.magnifyingglass",
                    badge: tab == .purity ? (vm.isAuditing ? nil : vm.freshPurity.map { "\($0.purity_score)分" }) : nil,
                    badgeColor: vm.isAuditing ? titaniumAccent : vm.freshPurity.map { purityColor($0.purity_score) }
                )
            },
            selection: vm.selectedTab,
            fullWidth: true,
            height: 30,
            palette: palette
        ) { tab in
            selectTab(tab)
        }
    }

    private var footerBar: some View {
        HStack(spacing: 8) {
            Text(AppReleaseConfig.shortDisplayVersion)
                .font(.system(size: 11, weight: .medium, design: .monospaced))
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)

            if vm.pfStatus?.isVerified == true {
                HStack(spacing: 4) {
                    Image(systemName: "checkmark.shield.fill")
                        .font(.system(size: 11, weight: .semibold))
                    Text("防火墙已验证")
                        .font(ShieldType.caption2Medium)
                }
                .foregroundColor(vm.showsSafe ? safeGreen : labelColor)
            }

            Spacer(minLength: 4)

            Button("清爽版") {
                showSpaceSwitcher.value = false
                standardPopover = false
            }
            .buttonStyle(.plain)
            .foregroundColor(titaniumAccent)
            .font(ShieldType.caption2Semibold)

            Button(action: {
                let target: ShieldDashboardSection = vm.selectedTab == .purity ? .purity : .radar
                vm.openDashboard(section: target, isFirstRun: false)
            }) {
                HStack(spacing: 4.5) {
                    ZStack(alignment: .topTrailing) {
                        Image(systemName: "macwindow")
                            .font(.system(size: 11, weight: .semibold))
                        if vm.availableUpdate != nil {
                            Circle()
                                .fill(safeGreen)
                                .frame(width: 5, height: 5)
                                .offset(x: 2.5, y: -2)
                        }
                    }
                    Text("控制台")
                        .font(ShieldType.caption2Semibold)
                }
                .foregroundColor(titaniumAccent)
                .padding(.horizontal, 10)
                .frame(height: 26)
                .background(Capsule().fill(palette.jadePillFill))
                .overlay(Capsule().strokeBorder(palette.jadePillBorder, lineWidth: 0.7))
            }
            .buttonStyle(ShieldTonalPressStyle())
            .help("打开控制台（查看延迟曲线、纯净度报告与全部设置）")
        }
    }
}
