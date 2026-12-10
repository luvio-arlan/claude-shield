import Cocoa
import SwiftUI

// MARK: - Status Bar Right-Click Context Menu Popover (Apple Liquid Glass · >= 11pt Floor)

struct StatusBarContextMenuView: View {
    @ObservedObject var vm: ShieldViewModel
    let onClose: () -> Void
    let onQuit: () -> Void

    @ObservedObject private var glass = ShieldGlassAppearance.shared
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var isDark: Bool { colorScheme == .dark }
    private var palette: ShieldPalette { glass.palette(isDark: isDark, reduceTransparency: reduceTransparency) }
    private var isLoadingInitial: Bool { vm.snapshot.expected_ip == "检测中..." }

    private var statusTitle: String {
        if isLoadingInitial { return "检测中" }
        if vm.showsSafe { return "守护正常" }
        if vm.isShowingCalmNetworkTransition {
            if vm.networkPhase == .offline { return "未联网" }
            return vm.isRetryingTransientProbe && !vm.liveExit.verifying ? "复测中" : "检测中"
        }
        if vm.snapshot.regionBanned { return vm.snapshot.bannedRegionCode.map { "地区受限（\($0)）" } ?? "地区受限" }
        if !vm.snapshot.isConfirmedIPDrift && (vm.snapshot.desktopUnprotected || vm.snapshot.hasUnprotectedCLI) {
            return "进程异常"
        }
        if !vm.snapshot.anyClaudeRunning && vm.snapshot.defenses.isGateRunning && vm.snapshot.defenses.gateModeValue != "open" {
            return "已暂停保护"
        }
        return "出口异常"
    }

    private var statusColor: Color {
        if isLoadingInitial { return palette.titaniumAccent }
        if vm.showsSafe { return palette.safeGreen }
        if vm.isShowingCalmNetworkTransition { return vm.isCalmSettling ? palette.titaniumAccent : palette.warnAmber }
        if vm.snapshot.regionBanned || vm.snapshot.desktopUnprotected || vm.snapshot.hasUnprotectedCLI
            || (vm.snapshot.isConfirmedIPDrift && vm.snapshot.anyClaudeRunning) {
            return palette.dangerRed
        }
        return palette.warnAmber
    }

    private var exitLocationText: String {
        if isLoadingInitial { return "正在检测网络出口…" }
        let ip = vm.snapshot.expected_ip
        let region = vm.snapshot.region_short.trimmingCharacters(in: .whitespacesAndNewlines)
        if !region.isEmpty && ip != "未配置" && !ip.isEmpty { return "\(region) · \(ip)" }
        if !ip.isEmpty && ip != "未配置" { return ip }
        return region.isEmpty ? "尚未绑定出口" : region
    }

    private var bestLatencyMs: Int? {
        vm.snapshot.api_latency.warm_rtt_ms
    }

    private var activeSpace: IdentityProfileModel? {
        guard let store = vm.profileStore, store.profiles.count > 1 else { return nil }
        return store.activeProfile
    }

    private func purityTint(_ score: Int) -> Color {
        ShieldMetricsStyle.purityColor(score, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
    }

    private func latencyTint(_ ms: Int) -> Color {
        ShieldMetricsStyle.latencyColor(ms, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
    }

    private func runAfterClose(_ action: @escaping () -> Void) {
        onClose()
        DispatchQueue.main.async(execute: action)
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            VStack(spacing: 0) {
                statusHeaderCard
                    .padding(.horizontal, 10)
                    .padding(.top, 10)
                    .padding(.bottom, 9)

                sectionDivider

                VStack(spacing: 2.5) {
                    sectionLabel("快捷入口")
                    StatusBarMenuRow(icon: "macwindow", title: "打开控制台", tint: palette.titaniumAccent, showsDisclosure: true, palette: palette) {
                        runAfterClose { vm.openDashboard(section: .radar, isFirstRun: false) }
                    }
                    StatusBarMenuRow(
                        icon: vm.snapshot.desktopRunning ? "arrow.up.forward.app.fill" : "play.circle.fill",
                        title: vm.snapshot.desktopRunning ? "切回 Claude 桌面版" : "安全启动 Claude 桌面版",
                        tint: palette.safeGreen,
                        palette: palette
                    ) {
                        vm.launchClaudeSafe()
                        if vm.isCheckingLaunch { onClose() }
                    }
                    StatusBarMenuRow(icon: "safari.fill", title: "打开 Aegis 浏览器", tint: palette.titaniumAccent, palette: palette) {
                        runAfterClose { vm.openAegis(url: "https://claude.ai/") }
                    }
                }
                .padding(.horizontal, 7)
                .padding(.vertical, 7)

                sectionDivider

                VStack(spacing: 2.5) {
                    sectionLabel("常用运维")
                    StatusBarMenuRow(
                        icon: "arrow.clockwise",
                        title: vm.isRefreshing ? "正在测速与校验…" : "重新测速与校验",
                        tint: vm.isRefreshing ? palette.titaniumAccent : palette.labelColor,
                        isLoading: vm.isRefreshing,
                        isDisabled: vm.isRefreshing,
                        palette: palette
                    ) {
                        vm.refresh(force: true, mode: .full, userInitiated: true)
                    }
                    StatusBarMenuRow(
                        icon: "sparkle.magnifyingglass",
                        title: "IP 纯净度体检",
                        tint: palette.labelColor,
                        badge: vm.purity.map { StatusBarMenuBadge(text: "\($0.purity_score)分 · \($0.grade)", color: purityTint($0.purity_score), showDot: false) },
                        palette: palette
                    ) {
                        runAfterClose {
                            vm.openDashboard(section: .purity, isFirstRun: false)
                            if vm.purity == nil || vm.purity?.needsRecoveryRefresh(against: vm.snapshot) == true {
                                vm.refreshPurity(silent: true)
                            }
                        }
                    }
                    updateMenuRow
                    if vm.snapshot.anyClaudeRunning {
                        StatusBarMenuRow(
                            icon: "hand.raised.fill",
                            title: "急停所有 Claude 进程",
                            tint: palette.dangerRed,
                            prominentDanger: true,
                            palette: palette
                        ) {
                            vm.emergencyKillClaude(includeCLI: true)
                        }
                        .transition(.opacity.combined(with: .move(edge: .top)))
                    }
                }
                .padding(.horizontal, 7)
                .padding(.vertical, 7)
                .animation(reduceMotion ? nil : ShieldMotion.decelEase, value: vm.snapshot.anyClaudeRunning)

                sectionDivider

                VStack(spacing: 7) {
                    StatusBarMenuRow(icon: "power", title: "退出 Claude Shield", tint: palette.labelColor, dangerOnHover: true, palette: palette) {
                        runAfterClose(onQuit)
                    }
                    footerStrip.padding(.horizontal, 8)
                }
                .padding(.horizontal, 7)
                .padding(.top, 7)
                .padding(.bottom, 10)
            }

            if let toast = vm.toastMessage {
                let isWarn = toast.contains("失败") || toast.contains("异常") || toast.contains("拦截") || toast.contains("中断") || toast.contains("受限")
                ShieldToastBanner(message: toast, tone: isWarn ? .warn : .good, palette: palette)
                    .padding(.horizontal, 10)
                    .padding(.bottom, 10)
                    .transition(.opacity.combined(with: .scale(scale: 0.94)))
            }
        }
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: vm.toastMessage)
        .frame(width: 268)
        .fixedSize(horizontal: false, vertical: true)
        .background(
            ShieldGlassSurfaceBackground(
                role: .popover,
                palette: palette,
                accentGlow: palette.topAtmosphereGlow(isSafe: vm.showsSafe),
                glowHeight: 112
            )
            .ignoresSafeArea()
        )
    }

    private var updateMenuRow: some View {
        let icon: String
        let title: String
        let tint: Color
        var badge: StatusBarMenuBadge? = nil
        var isLoading = false
        var downloadProgress: Double? = nil
        let action: () -> Void

        switch vm.updatePhase {
        case .checking:
            icon = "arrow.down.circle"; title = "正在检查更新…"; tint = palette.titaniumAccent; isLoading = true; action = {}
        case .downloading(_, let progress):
            icon = "arrow.down.circle"; title = "正在下载更新… \(Int(progress * 100))%"; tint = palette.titaniumAccent
            isLoading = true; downloadProgress = progress; action = {}
        case .installing(_, let stage):
            icon = "arrow.down.circle"; title = stage; tint = palette.titaniumAccent; isLoading = true; action = {}
        default:
            if let info = vm.availableUpdate {
                icon = "arrow.down.circle.fill"; title = "立即更新"; tint = palette.safeGreen
                badge = StatusBarMenuBadge(text: info.tagName, color: palette.safeGreen, showDot: true)
                action = { vm.performUpdate(info) }
            } else if case .upToDate = vm.updatePhase {
                icon = "arrow.down.circle"; title = "检查更新"; tint = palette.labelColor
                badge = StatusBarMenuBadge(text: "已是最新", color: palette.safeGreen, showDot: false)
                action = { vm.checkForUpdates(manual: true) }
            } else if case .failed = vm.updatePhase {
                icon = "arrow.down.circle"; title = "检查更新"; tint = palette.warnAmber
                badge = StatusBarMenuBadge(text: "重试", color: palette.warnAmber, showDot: false)
                action = { vm.checkForUpdates(manual: true) }
            } else {
                icon = "arrow.down.circle"; title = "检查更新"; tint = palette.labelColor
                action = { vm.checkForUpdates(manual: true) }
            }
        }

        return VStack(spacing: 4) {
            StatusBarMenuRow(icon: icon, title: title, tint: tint, badge: badge, isLoading: isLoading, isDisabled: isLoading, palette: palette, action: action)
            if let progress = downloadProgress {
                ShieldMeterBar(value: progress, tint: palette.titaniumAccent, palette: palette, height: 3.5)
                    .padding(.horizontal, 10)
                    .padding(.bottom, 3)
            }
        }
        .animation(reduceMotion ? nil : ShieldMotion.decelEase, value: vm.updatePhase)
    }

    private var statusHeaderCard: some View {
        let shape = RoundedRectangle(cornerRadius: 13, style: .continuous)
        return VStack(alignment: .leading, spacing: 7) {
            HStack(spacing: 7) {
                Circle()
                    .fill(statusColor)
                    .frame(width: 8, height: 8)
                    .shadow(color: statusColor.opacity(0.50), radius: 3.5)
                Text(statusTitle)
                    .font(.system(size: 13.5, weight: .bold, design: .rounded))
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if let purity = vm.purity {
                    metricPill("\(purity.grade) · \(purity.purity_score)", color: purityTint(purity.purity_score))
                        .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: purity.purity_score)
                } else if let ms = bestLatencyMs {
                    metricPill("\(ms)ms", color: latencyTint(ms))
                        .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: ms)
                }
            }

            HStack(spacing: 6) {
                Text(exitLocationText)
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .contentTransition(.numericText())
                    .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: exitLocationText)
                Spacer(minLength: 4)
                if vm.purity != nil, let ms = bestLatencyMs {
                    Text(verbatim: "\(ms)ms")
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                        .foregroundColor(latencyTint(ms))
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .contentTransition(.numericText())
                        .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: ms)
                }
            }

            if let space = activeSpace {
                HStack(spacing: 5) {
                    Circle().fill(palette.profileColor(space.color)).frame(width: 6.5, height: 6.5)
                    Text(space.name)
                        .font(ShieldType.caption2Semibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 3)
                .background(Capsule().fill(palette.recessedTray))
                .overlay(Capsule().strokeBorder(palette.cardSpecularBorder, lineWidth: 0.65))
            }
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 10)
        .background(
            ZStack(alignment: .top) {
                shape
                    .fill(palette.popoverCardSurface)
                    .shadow(color: palette.cardShadow, radius: 6, y: 2)
                if palette.isGlassActive {
                    shape.fill(palette.cardGlassSheen)
                }
                shape.fill(
                    LinearGradient(
                        colors: [
                            statusColor.opacity(isDark ? 0.13 : 0.07),
                            statusColor.opacity(isDark ? 0.03 : 0.015),
                            .clear
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )
            }
        )
        .overlay(
            shape.strokeBorder(
                LinearGradient(
                    colors: [
                        isDark ? Color.white.opacity(0.24) : Color.white.opacity(palette.isGlassActive ? 0.85 : 0.25),
                        statusColor.opacity(isDark ? 0.28 : 0.22)
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                ),
                lineWidth: 0.85
            )
        )
    }

    private func metricPill(_ text: String, color: Color) -> some View {
        Text(verbatim: text)
            .font(.system(size: 11, weight: .bold))
            .monospacedDigit()
            .foregroundColor(color)
            .contentTransition(.numericText())
            .padding(.horizontal, 7)
            .padding(.vertical, 2.5)
            .background(Capsule().fill(color.opacity(isDark ? 0.20 : 0.12)))
            .overlay(Capsule().strokeBorder(color.opacity(isDark ? 0.30 : 0.20), lineWidth: 0.6))
            .fixedSize(horizontal: true, vertical: false)
    }

    private var sectionDivider: some View {
        Rectangle()
            .fill(palette.dividerColor)
            .frame(height: 0.75)
            .padding(.horizontal, 13)
    }

    private func sectionLabel(_ title: String) -> some View {
        HStack {
            Text(title)
                .font(ShieldType.caption2Semibold)
                .foregroundColor(palette.subtleLabelColor)
                .padding(.horizontal, 9)
                .padding(.vertical, 2)
            Spacer(minLength: 0)
        }
    }

    private var footerStrip: some View {
        let gateKeepAlive = RustCoreBridge.isGateKeepAliveEnabled()
        return HStack(spacing: 6) {
            Text(AppReleaseConfig.shortDisplayVersion)
                .font(.system(size: 11, weight: .medium, design: .monospaced))
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)
            Spacer(minLength: 4)
            if vm.pfStatus?.active == true {
                footerTag(icon: "checkmark.shield.fill", text: "防火墙生效", color: palette.safeGreen)
            } else if gateKeepAlive {
                footerTag(icon: "lock.shield.fill", text: "门禁保持守护", color: palette.titaniumAccent)
            }
        }
    }

    private func footerTag(icon: String, text: String, color: Color) -> some View {
        HStack(spacing: 4) {
            Image(systemName: icon).font(.system(size: 11, weight: .semibold))
            Text(text).font(ShieldType.caption2Semibold)
        }
        .foregroundColor(color)
        .padding(.horizontal, 7)
        .padding(.vertical, 2.5)
        .background(Capsule().fill(color.opacity(isDark ? 0.16 : 0.10)))
        .lineLimit(1)
        .fixedSize(horizontal: true, vertical: false)
    }
}

private struct StatusBarMenuBadge {
    let text: String
    let color: Color
    let showDot: Bool
}

private struct StatusBarMenuRow: View {
    let icon: String
    let title: String
    let tint: Color
    var badge: StatusBarMenuBadge? = nil
    var showsDisclosure: Bool = false
    var prominentDanger: Bool = false
    var dangerOnHover: Bool = false
    var isLoading: Bool = false
    var isDisabled: Bool = false
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        let isHovered = hover.value && !isDisabled
        let isDanger = prominentDanger || (dangerOnHover && isHovered)
        let activeTint = tint == palette.labelColor ? palette.inkPrimary : tint
        let iconColor = isDanger ? palette.dangerRed : (isHovered ? activeTint : tint)
        let titleColor = isDanger ? palette.dangerRed : (isDisabled ? palette.labelColor : palette.inkPrimary)
        let iconBg: Color = isDanger
            ? palette.dangerRed.opacity(palette.isDark ? 0.22 : 0.12)
            : (isHovered ? activeTint.opacity(palette.isDark ? 0.22 : 0.13) : palette.recessedTray)
        let rowBg: Color = !isHovered ? .clear : (
            isDanger
                ? palette.dangerRed.opacity(palette.isDark ? 0.18 : 0.10)
                : palette.glassHoverFill
        )
        let rowBorder: Color = !isHovered ? .clear : (
            isDanger
                ? palette.dangerRed.opacity(palette.isDark ? 0.28 : 0.20)
                : palette.glassHoverBorder
        )

        Button {
            guard !isDisabled else { return }
            ShieldHapticSound.play?(.softTap)
            action()
        } label: {
            HStack(spacing: 9) {
                ZStack {
                    RoundedRectangle(cornerRadius: 7.5, style: .continuous)
                        .fill(iconBg)
                        .frame(width: 24, height: 24)
                    if isLoading {
                        ProgressView().controlSize(.mini).scaleEffect(0.75)
                    } else {
                        Image(systemName: icon)
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(iconColor)
                    }
                }
                Text(title)
                    .font(.system(size: 13, weight: prominentDanger ? .semibold : .medium))
                    .foregroundColor(titleColor)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .contentTransition(.numericText())
                Spacer(minLength: 4)
                if let badge, !isLoading {
                    HStack(spacing: 4) {
                        if badge.showDot { Circle().fill(badge.color).frame(width: 5.5, height: 5.5) }
                        Text(badge.text)
                            .font(.system(size: 11, weight: .semibold))
                            .monospacedDigit()
                            .foregroundColor(badge.color)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                    }
                    .fixedSize(horizontal: true, vertical: false)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2.5)
                    .background(Capsule().fill(badge.color.opacity(palette.isDark ? 0.20 : 0.12)))
                } else if showsDisclosure && !isLoading {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor.opacity(isHovered ? 0.95 : 0.65))
                }
            }
            .padding(.horizontal, 8.5)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 9.5, style: .continuous).fill(rowBg))
            .overlay(RoundedRectangle(cornerRadius: 9.5, style: .continuous).strokeBorder(rowBorder, lineWidth: 0.65))
            .contentShape(RoundedRectangle(cornerRadius: 9.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.025))
        .disabled(isDisabled)
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
