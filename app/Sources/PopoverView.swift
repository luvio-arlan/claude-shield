import Cocoa
import SwiftUI

// MARK: - SwiftUI Menu Bar Popover Shell (BoardUI-Aligned · >= 11pt Floor)

struct ShieldPopoverView: View {
    @ObservedObject var vm: ShieldViewModel
    @Environment(\.colorScheme) var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var showSpaceSwitcher = LocalState(false)

    var isDark: Bool { colorScheme == .dark }
    var palette: ShieldPalette { ShieldPalette(isDark: isDark) }

    var safeGreen: Color { palette.safeGreen }
    var dangerRed: Color { palette.dangerRed }
    var warnAmber: Color { palette.warnAmber }
    var titaniumAccent: Color { palette.titaniumAccent }
    var inkPrimary: Color { palette.inkPrimary }

    var isLoadingInitial: Bool {
        vm.snapshot.expected_ip == "检测中..."
    }

    var accentColor: Color {
        if isLoadingInitial { return titaniumAccent }
        if vm.showsSafe { return safeGreen }
        if vm.isShowingCalmNetworkTransition { return vm.isCalmSettling ? titaniumAccent : warnAmber }
        if vm.snapshot.regionBanned || vm.snapshot.desktopUnprotected || vm.snapshot.hasUnprotectedCLI
            || (vm.snapshot.isConfirmedIPDrift && vm.snapshot.anyClaudeRunning) {
            return dangerRed
        }
        return warnAmber
    }

    private var headerTitle: String {
        if isLoadingInitial { return "正在检测出口" }
        if vm.showsSafe { return "防护正常运行" }
        if vm.isShowingCalmNetworkTransition {
            return vm.networkPhase == .offline ? "等待网络连接" : "网络切换中"
        }
        if vm.snapshot.regionBanned {
            if let code = vm.snapshot.bannedRegionCode { return "出口地区受限（\(code)）" }
            return "出口地区受限"
        }
        if !vm.snapshot.isConfirmedIPDrift && (vm.snapshot.desktopUnprotected || vm.snapshot.hasUnprotectedCLI) {
            return "发现未保护进程"
        }
        if !vm.snapshot.anyClaudeRunning && vm.snapshot.defenses.isGateRunning && vm.snapshot.defenses.gateModeValue != "open" {
            return "已静默暂停访问"
        }
        return "检测到出口异常"
    }

    private var headerBadge: String {
        if isLoadingInitial { return "检测中" }
        if vm.showsSafe { return "正常" }
        if vm.isShowingCalmNetworkTransition {
            return vm.networkPhase == .offline ? "未联网" : "重连中"
        }
        if !vm.snapshot.isConfirmedIPDrift && !vm.snapshot.regionBanned && (vm.snapshot.desktopUnprotected || vm.snapshot.hasUnprotectedCLI) {
            return "需处理"
        }
        if !vm.snapshot.anyClaudeRunning && vm.snapshot.defenses.isGateRunning && vm.snapshot.defenses.gateModeValue != "open" {
            return "等待节点"
        }
        return "已拦截"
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
        withAnimation(ShieldMotion.snappySpring) {
            vm.selectedTab = tab
        }
        if tab == .purity && (vm.purity == nil || vm.purity?.needsRecoveryRefresh(against: vm.snapshot) == true) {
            vm.refreshPurity(silent: true)
        }
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            VStack(spacing: 0) {
                headerCard
                    .padding(.horizontal, 14)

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
                    .padding(.horizontal, 14)
                    .padding(.top, 8)
                    .transition(.opacity.combined(with: .scale(scale: 0.97, anchor: .top)))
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
                let isWarn = toast.contains("失败") || toast.contains("异常") || toast.contains("拦截") || toast.contains("中断") || toast.contains("受限")
                ShieldToastBanner(
                    message: toast,
                    tone: isWarn ? .warn : .good,
                    palette: palette
                )
                .padding(.horizontal, 14)
                .padding(.bottom, 12)
                .transition(.opacity.combined(with: .scale(scale: 0.94)))
            }
        }
        .animation(ShieldMotion.modalEase, value: vm.toastMessage)
        .frame(width: 420)
        .fixedSize(horizontal: false, vertical: true)
        .background(
            ZStack(alignment: .top) {
                if ShieldSnapshot.isRendering {
                    palette.canvasBg // offscreen README renderer cannot draw NSVisualEffectView
                } else {
                    VisualEffectView(material: .popover, blendingMode: .behindWindow)
                }
                palette.popoverGlassWash
                palette.topAtmosphereGlow(isSafe: vm.showsSafe)
                    .frame(height: 150)
                    .allowsHitTesting(false)
            }
        )
    }

    @ViewBuilder
    private var tabContentDeck: some View {
        let isRadar = vm.selectedTab == .radar
        MatchedHeightTabStack {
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
        HStack(spacing: 11) {
            ShieldStatusBadge(
                isSafe: vm.showsSafe,
                accentColor: accentColor,
                isDark: isDark,
                isActive: vm.isPopoverVisible
            )

            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(headerTitle)
                        .font(.system(size: 15, weight: .bold, design: .rounded))
                        .foregroundColor(inkPrimary)
                        .lineLimit(1)
                        .fixedSize() // the title never wraps; the identity name truncates instead

                    Text(headerBadge)
                        .font(ShieldType.caption2Semibold)
                        .foregroundColor(accentColor)
                        .lineLimit(1)
                        .fixedSize() // the badge never wraps vertically
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(accentColor.opacity(isDark ? 0.18 : 0.10)))
                        .overlay(Capsule().strokeBorder(accentColor.opacity(isDark ? 0.30 : 0.20), lineWidth: 0.6))

                    if let store = vm.profileStore, store.profiles.count > 1, let prof = store.activeProfile {
                        let pColor = palette.profileColor(prof.color)
                        Button {
                            withAnimation(ShieldMotion.snappySpring) {
                                showSpaceSwitcher.value.toggle()
                            }
                        } label: {
                            HStack(spacing: 4) {
                                Circle().fill(pColor).frame(width: 6.5, height: 6.5)
                                Text(prof.name)
                                    .font(ShieldType.caption2Semibold)
                                    .foregroundColor(inkPrimary)
                                    .lineLimit(1)
                                    .truncationMode(.tail)
                                Image(systemName: showSpaceSwitcher.value ? "chevron.up" : "chevron.down")
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(labelColor)
                            }
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(showSpaceSwitcher.value ? pColor.opacity(isDark ? 0.22 : 0.14) : palette.recessedTray))
                            .overlay(Capsule().strokeBorder(showSpaceSwitcher.value ? pColor.opacity(0.42) : palette.cardBorder, lineWidth: 0.6))
                        }
                        .buttonStyle(ShieldTonalPressStyle())
                        .layoutPriority(-1)
                        .help("点击切换身份空间")
                    }
                }

                HStack(spacing: 5) {
                    Text(vm.snapshot.expected_ip)
                        .font(.system(size: 12, weight: .semibold, design: .monospaced))
                        .foregroundColor(inkPrimary.opacity(0.84))
                        .lineLimit(1)
                        .minimumScaleFactor(0.85)
                        .layoutPriority(1) // the IP keeps its full width; the secondary info yields
                    if let apiMs = vm.snapshot.api_latency.warm_rtt_ms {
                        let jitter = vm.snapshot.api_latency.jitter_ms
                        let jitterText = jitter.map { " ±\($0)" } ?? ""
                        Text(verbatim: "· API \(apiMs)ms\(jitterText)")
                            .font(.system(size: 11, weight: .semibold, design: .monospaced))
                            .foregroundColor(apiLatencyColor(apiMs, jitter: jitter))
                            .lineLimit(1)
                            .layoutPriority(-1)
                            .contentTransition(.numericText())
                            .animation(.easeOut(duration: 0.22), value: apiMs)
                            .help("Claude API 日常延迟（已滤除偶发卡顿）± 网络抖动")
                    } else if let colo = vm.snapshot.claude_edge.colo {
                        Text("· 机房 \(colo)")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(labelColor)
                            .lineLimit(1)
                            .layoutPriority(-1)
                    }
                }
            }

            Spacer(minLength: 4)

            if let p = vm.purity {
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
                    Text("\(vm.snapshot.defenseScore)/8")
                        .font(.system(size: 16, weight: .bold, design: .rounded))
                        .foregroundColor(accentColor)
                    Text("防线就绪")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(labelColor)
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 11)
        .background(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(cardSurface)
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [accentColor.opacity(isDark ? 0.12 : 0.06), Color.clear],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                )
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(accentColor.opacity(isDark ? 0.28 : 0.22), lineWidth: 0.85)
        )
        .shadow(color: cardShadow, radius: 8, y: 2.5)
    }

    private var segmentedTabBar: some View {
        ShieldSegmentedControl(
            items: ShieldTab.allCases.map { tab in
                ShieldSegmentItem(
                    id: tab,
                    title: tab.rawValue,
                    icon: tab == .radar ? "shield.checkered" : "sparkle.magnifyingglass",
                    badge: tab == .purity ? vm.purity.map { "\($0.purity_score)分" } : nil,
                    badgeColor: vm.purity.map { purityColor($0.purity_score) }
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

            if vm.pfStatus?.active == true {
                HStack(spacing: 4) {
                    Image(systemName: "checkmark.shield.fill")
                        .font(.system(size: 11, weight: .semibold))
                    Text("防火墙生效")
                        .font(ShieldType.caption2Medium)
                }
                .foregroundColor(safeGreen)
            }

            Spacer(minLength: 4)

            Button(action: {
                let target: ShieldDashboardSection = vm.selectedTab == .purity ? .purity : .radar
                vm.openDashboard(section: target, isFirstRun: false)
            }) {
                HStack(spacing: 4.5) {
                    Image(systemName: "macwindow")
                        .font(.system(size: 11, weight: .semibold))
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
