import Cocoa
import SwiftUI

// MARK: - Status Bar Right-Click Context Menu Popover (BoardUI-Aligned · >= 11pt Floor)

struct StatusBarContextMenuView: View {
    @ObservedObject var vm: ShieldViewModel
    let onClose: () -> Void
    let onQuit: () -> Void

    @Environment(\.colorScheme) private var colorScheme

    private var isDark: Bool { colorScheme == .dark }
    private var palette: ShieldPalette { ShieldPalette(isDark: isDark) }
    private var isLoadingInitial: Bool { vm.snapshot.expected_ip == "检测中..." }

    private var statusTitle: String {
        if isLoadingInitial { return "检测中" }
        if vm.snapshot.isSafe { return "守护正常" }
        if vm.isShowingCalmNetworkTransition { return vm.networkPhase == .offline ? "未联网" : "检测中" }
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
        if vm.snapshot.isSafe { return palette.safeGreen }
        if vm.isShowingCalmNetworkTransition { return vm.networkPhase == .settling ? palette.titaniumAccent : palette.warnAmber }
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
        if let apiMs = vm.snapshot.api_latency.warm_rtt_ms, !vm.snapshot.api_latency.isStale { return apiMs }
        return vm.snapshot.proxy.latency_ms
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
        VStack(spacing: 0) {
            statusHeaderCard.padding(.horizontal, 10).padding(.top, 10).padding(.bottom, 8)
            sectionDivider

            VStack(spacing: 2) {
                sectionLabel("快捷入口")
                StatusBarMenuRow(icon: "macwindow", title: "打开控制台", tint: palette.titaniumAccent, palette: palette) {
                    runAfterClose { vm.openDashboard(section: .radar, isFirstRun: false) }
                }
                StatusBarMenuRow(
                    icon: vm.snapshot.desktopRunning ? "arrow.up.forward.app.fill" : "play.circle.fill",
                    title: vm.snapshot.desktopRunning ? "切回 Claude 桌面版" : "安全启动 Claude 桌面版",
                    tint: palette.safeGreen,
                    palette: palette
                ) {
                    runAfterClose { vm.launchClaudeSafe() }
                }
                StatusBarMenuRow(icon: "safari.fill", title: "打开 Aegis 浏览器", tint: palette.titaniumAccent, palette: palette) {
                    runAfterClose { vm.openAegis(url: "https://claude.ai/") }
                }
            }
            .padding(.horizontal, 6).padding(.vertical, 6)

            sectionDivider

            VStack(spacing: 2) {
                sectionLabel("常用运维")
                StatusBarMenuRow(icon: "arrow.clockwise", title: "重新测速与校验", tint: palette.labelColor, palette: palette) {
                    runAfterClose { vm.refresh(force: true, mode: .full, userInitiated: true) }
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
                StatusBarMenuRow(
                    icon: "arrow.down.circle",
                    title: "检查更新",
                    tint: vm.availableUpdate != nil ? palette.safeGreen : palette.labelColor,
                    badge: vm.availableUpdate.map { StatusBarMenuBadge(text: $0.tagName, color: palette.safeGreen, showDot: true) },
                    palette: palette
                ) {
                    runAfterClose { vm.checkForUpdates(manual: true) }
                }
                if vm.snapshot.anyClaudeRunning {
                    StatusBarMenuRow(
                        icon: "hand.raised.fill",
                        title: "急停所有 Claude 进程",
                        tint: palette.dangerRed,
                        prominentDanger: true,
                        palette: palette
                    ) {
                        runAfterClose { vm.emergencyKillClaude(includeCLI: true) }
                    }
                }
            }
            .padding(.horizontal, 6).padding(.vertical, 6)

            sectionDivider

            VStack(spacing: 6) {
                StatusBarMenuRow(icon: "power", title: "退出 Claude Shield", tint: palette.labelColor, dangerOnHover: true, palette: palette) {
                    runAfterClose(onQuit)
                }
                footerStrip.padding(.horizontal, 8)
            }
            .padding(.horizontal, 6).padding(.top, 6).padding(.bottom, 9)
        }
        .frame(width: 256)
        .fixedSize(horizontal: false, vertical: true)
        .background(
            ZStack(alignment: .top) {
                if ShieldSnapshot.isRendering {
                    palette.canvasBg
                } else {
                    VisualEffectView(material: .popover, blendingMode: .behindWindow)
                }
                palette.popoverGlassWash
                palette.topAtmosphereGlow(isSafe: vm.snapshot.isSafe)
                    .frame(height: 112)
                    .allowsHitTesting(false)
            }
        )
    }

    private var statusHeaderCard: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 7) {
                Circle().fill(statusColor).frame(width: 8, height: 8)
                    .shadow(color: statusColor.opacity(0.45), radius: 3)
                Text(statusTitle)
                    .font(.system(size: 13, weight: .bold, design: .rounded))
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if let purity = vm.purity {
                    metricPill("\(purity.grade) · \(purity.purity_score)", color: purityTint(purity.purity_score))
                } else if let ms = bestLatencyMs {
                    metricPill("\(ms)ms", color: latencyTint(ms))
                }
            }

            HStack(spacing: 6) {
                Text(exitLocationText)
                    .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: 4)
                if vm.purity != nil, let ms = bestLatencyMs {
                    Text(verbatim: "\(ms)ms")
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .foregroundColor(latencyTint(ms))
                        .lineLimit(1)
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
                .padding(.horizontal, 7).padding(.vertical, 2.5)
                .background(Capsule().fill(palette.recessedTray))
                .overlay(Capsule().strokeBorder(palette.cardBorder, lineWidth: 0.6))
            }
        }
        .padding(.horizontal, 10).padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(palette.popoverCardSurface)
                .overlay(
                    RoundedRectangle(cornerRadius: 11, style: .continuous).fill(
                        LinearGradient(colors: [statusColor.opacity(isDark ? 0.11 : 0.06), .clear], startPoint: .topLeading, endPoint: .bottomTrailing)
                    )
                )
        )
        .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(statusColor.opacity(isDark ? 0.26 : 0.20), lineWidth: 0.8))
        .shadow(color: palette.cardShadow, radius: 5, y: 1.5)
    }

    private func metricPill(_ text: String, color: Color) -> some View {
        Text(verbatim: text)
            .font(.system(size: 11, weight: .bold, design: .monospaced))
            .foregroundColor(color)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(Capsule().fill(color.opacity(isDark ? 0.18 : 0.11)))
    }

    private var sectionDivider: some View {
        Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.horizontal, 12)
    }

    private func sectionLabel(_ title: String) -> some View {
        HStack {
            Text(title).font(ShieldType.caption2Semibold).foregroundColor(palette.subtleLabelColor)
                .padding(.horizontal, 8).padding(.vertical, 2)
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
        HStack(spacing: 3.5) {
            Image(systemName: icon).font(.system(size: 11, weight: .semibold))
            Text(text).font(ShieldType.caption2Medium)
        }
        .foregroundColor(color).lineLimit(1)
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
    var prominentDanger: Bool = false
    var dangerOnHover: Bool = false
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        let isDanger = prominentDanger || (dangerOnHover && hover.value)
        let activeTint = tint == palette.labelColor ? palette.inkPrimary : tint
        let iconColor = isDanger ? palette.dangerRed : (hover.value ? activeTint : tint)
        let titleColor = isDanger ? palette.dangerRed : palette.inkPrimary
        let iconBg: Color = isDanger
            ? palette.dangerRed.opacity(palette.isDark ? 0.20 : 0.11)
            : (hover.value ? activeTint.opacity(palette.isDark ? 0.18 : 0.11) : palette.recessedTray)
        let rowBg: Color = !hover.value ? .clear : (
            isDanger
                ? palette.dangerRed.opacity(palette.isDark ? 0.16 : 0.09)
                : (palette.isDark ? Color.white.opacity(0.085) : Color.black.opacity(0.055))
        )

        Button {
            ShieldHapticSound.play?(.softTap)
            action()
        } label: {
            HStack(spacing: 8.5) {
                ZStack {
                    RoundedRectangle(cornerRadius: 6.5, style: .continuous).fill(iconBg).frame(width: 22, height: 22)
                    Image(systemName: icon).font(.system(size: 11.5, weight: .semibold)).foregroundColor(iconColor)
                }
                Text(title)
                    .font(.system(size: 12.5, weight: prominentDanger ? .semibold : .medium))
                    .foregroundColor(titleColor)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if let badge {
                    HStack(spacing: 4) {
                        if badge.showDot { Circle().fill(badge.color).frame(width: 6, height: 6) }
                        Text(badge.text)
                            .font(.system(size: 11, weight: .semibold, design: .monospaced))
                            .foregroundColor(badge.color)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 6.5).padding(.vertical, 2)
                    .background(Capsule().fill(badge.color.opacity(palette.isDark ? 0.18 : 0.11)))
                }
            }
            .padding(.horizontal, 8).padding(.vertical, 5.5)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(rowBg))
            .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.025))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
