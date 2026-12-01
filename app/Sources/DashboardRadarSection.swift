import Cocoa
import SwiftUI

// MARK: - Studio Console Section 1: 实时雷达

extension ShieldDashboardView {
    func radarSectionContent(useThreeMatrixCols: Bool) -> some View {
        let twoEqualCols = [
            GridItem(.flexible(), spacing: 14),
            GridItem(.flexible(), spacing: 14)
        ]
        let matrixCols = Array(
            repeating: GridItem(.flexible(), spacing: 14),
            count: useThreeMatrixCols ? 3 : 2
        )

        return VStack(alignment: .leading, spacing: 16) {
            // Hero Status Banner
            HStack(spacing: 16) {
                ShieldStatusBadge(
                    isSafe: vm.snapshot.isSafe,
                    accentColor: accentColor,
                    isDark: isDark,
                    isActive: vm.isDashboardVisible
                )

                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8.5) {
                        let heroHeading: String = {
                            if vm.snapshot.isSafe { return "防护正常运行" }
                            if vm.isShowingCalmNetworkTransition {
                                return vm.networkPhase == .offline ? "等待网络连接" : "正在适应新网络"
                            }
                            if vm.snapshot.regionBanned {
                                if let code = vm.snapshot.bannedRegionCode { return "出口地区受限（\(code)）" }
                                return "出口地区受限"
                            }
                            if !vm.snapshot.anyClaudeRunning && vm.snapshot.defenses.isGateRunning && vm.snapshot.defenses.gateModeValue != "open" {
                                return "已静默暂停 Claude 访问"
                            }
                            return "检测到出口异常"
                        }()
                        let heroChipText: String = {
                            if vm.snapshot.isSafe { return "一切正常" }
                            if vm.isShowingCalmNetworkTransition {
                                return vm.networkPhase == .offline ? "通道已暂停" : "保护中 · 重连"
                            }
                            if !vm.snapshot.anyClaudeRunning && vm.snapshot.defenses.isGateRunning && vm.snapshot.defenses.gateModeValue != "open" {
                                return "等待绑定节点"
                            }
                            return "已自动拦截"
                        }()
                        let heroChipTone: ShieldTone = {
                            if vm.snapshot.isSafe { return .good }
                            if vm.isShowingCalmNetworkTransition && vm.networkPhase == .settling { return .info }
                            return accentColor == dangerRed ? .danger : .warn
                        }()

                        Text(heroHeading)
                            .font(ShieldType.title2)
                            .foregroundColor(inkPrimary)

                        ShieldChip(
                            text: heroChipText,
                            tone: heroChipTone,
                            palette: palette
                        )

                        if let store = vm.profileStore, let prof = store.activeProfile {
                            ShieldSpaceSwitcherButton(
                                active: prof,
                                profiles: store.profiles,
                                verifiedAt: spaceTransition.verifiedAt,
                                isSwitching: spaceTransition.isBusy,
                                style: .heroPill,
                                palette: palette,
                                onSwitch: { target in
                                    if target.id != prof.id { vm.switchProfile(id: target.id) }
                                },
                                onCreateSpace: { beginNewIdentity() },
                                onManageSpaces: {
                                    withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .spaces }
                                }
                            )
                            .help("快速切换或新建身份空间")
                        }
                    }

                    HStack(spacing: 8.5) {
                        Text(vm.snapshot.expected_ip)
                            .font(ShieldType.monoBody)
                            .foregroundColor(inkPrimary.opacity(0.88))
                            .textSelection(.enabled)

                        if let colo = vm.snapshot.claude_edge.colo, !colo.isEmpty {
                            Text("Cloudflare \(colo)\(vm.snapshot.claude_edge.loc.map { " · \($0)" } ?? "")")
                                .font(ShieldType.monoCaption)
                                .foregroundColor(labelColor)
                        }
                    }

                    ShieldLastNodeSwitchLine(store: events, palette: palette)

                    if !vm.snapshot.isSafe, vm.networkPhase == .steady,
                       let active = vm.profileStore?.activeProfile,
                       let boundNode = active.mihomo_node, !boundNode.isEmpty,
                       active.mihomo_group?.isEmpty == false {
                        HStack(spacing: 8) {
                            Text(vm.boundNodeRecoveryHint)
                                .font(ShieldType.captionRegular)
                                .foregroundColor(labelColor)
                            if vm.mihomoProxyState.mode != "direct" {
                                Button {
                                    vm.reconnectBoundNode()
                                } label: {
                                    HStack(spacing: 4) {
                                        Image(systemName: "arrow.triangle.branch")
                                            .font(.system(size: 10.5, weight: .semibold))
                                        Text("切回「\(ShieldNodeRegion.displayNameStrippingLeadingFlag(boundNode))」")
                                            .font(ShieldType.caption2Semibold)
                                            .lineLimit(1)
                                    }
                                    .foregroundColor(titaniumAccent)
                                    .padding(.horizontal, 9)
                                    .frame(height: 24)
                                    .background(Capsule().fill(titaniumAccent.opacity(isDark ? 0.18 : 0.10)))
                                    .overlay(Capsule().strokeBorder(titaniumAccent.opacity(0.32), lineWidth: 0.7))
                                }
                                .buttonStyle(ShieldTonalPressStyle())
                            }
                        }
                    }
                }

                Spacer(minLength: 10)

                if let p = vm.purity {
                    let pc = purityColor(p.purity_score)
                    let pTone: ShieldTone = p.purity_score >= LaunchGuardContext.safePurityThreshold ? .good : (p.purity_score >= 60 ? .warn : .danger)
                    Button(action: {
                        withAnimation(ShieldMotion.snappySpring) {
                            nav.selectedSection = .purity
                        }
                    }) {
                        VStack(alignment: .trailing, spacing: 3) {
                            HStack(spacing: 6) {
                                Text("\(p.purity_score)")
                                    .font(ShieldType.title1)
                                    .foregroundColor(pc)
                                    .monospacedDigit()
                                    .contentTransition(.numericText())
                                Text(p.grade)
                                    .font(.system(size: 12, weight: .heavy, design: .rounded))
                                    .foregroundColor(palette.solidFillForeground(for: pTone))
                                    .padding(.horizontal, 6.5)
                                    .padding(.vertical, 2)
                                    .background(RoundedRectangle(cornerRadius: 5.5, style: .continuous).fill(pc))
                            }
                            Text("IP 纯净度")
                                .font(ShieldType.captionMedium)
                                .foregroundColor(labelColor)
                        }
                        .padding(.horizontal, 15)
                        .padding(.vertical, 10)
                        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(pc.opacity(isDark ? 0.12 : 0.065)))
                        .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                    .help("查看完整 IP 纯净度与防泄露体检报告")
                } else {
                    VStack(alignment: .trailing, spacing: 3) {
                        Text("\(vm.snapshot.defenseScore)/8")
                            .font(.system(size: 22, weight: .bold, design: .rounded))
                            .foregroundColor(accentColor)
                        Text("防线就绪")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(labelColor)
                    }
                }
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 20)
            .background(
                RoundedRectangle(cornerRadius: 18, style: .continuous)
                    .fill(cardSurface)
                    .overlay(
                        RoundedRectangle(cornerRadius: 18, style: .continuous)
                            .fill(
                                LinearGradient(
                                    colors: [accentColor.opacity(isDark ? 0.11 : 0.055), Color.clear],
                                    startPoint: .topLeading,
                                    endPoint: .bottomTrailing
                                )
                            )
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: 18, style: .continuous)
                    .strokeBorder(accentColor.opacity(isDark ? 0.24 : 0.18), lineWidth: 0.85)
            )
            .shadow(color: cardShadow, radius: 8, y: 2)

            // Dual-Channel Exit Cards
            LazyVGrid(columns: twoEqualCols, spacing: 14) {
                dashboardTunnelCard(
                    title: "代理出口 :\(String(vm.snapshot.proxy_port))",
                    ip: vm.snapshot.proxy.ip,
                    subtitle: vm.snapshot.claude_edge.colo.map { "Cloudflare \($0) · \(vm.snapshot.claude_edge.loc ?? "")" } ?? "检测中…",
                    latency: vm.snapshot.proxy.latency_ms,
                    ok: vm.snapshot.proxyOK,
                    icon: "arrow.triangle.branch"
                )
                dashboardTunnelCard(
                    title: "系统全局出口",
                    ip: vm.snapshot.tun.ip,
                    subtitle: vm.snapshot.tun.colo.map { "Cloudflare \($0) · \(vm.snapshot.tun.loc ?? "")" } ?? "检测中…",
                    latency: vm.snapshot.tun.latency_ms,
                    ok: vm.snapshot.tunOK,
                    icon: "shield.lefthalf.filled"
                )
            }

            // BoardUI Area Chart Card: Claude API Real-Time Latency & 24-Point Sparkline
            ShieldLatencyAreaCard(metrics: vm.snapshot.api_latency, palette: palette)

            // Clickable Local Defense Matrix
            VStack(alignment: .leading, spacing: 11) {
                HStack(alignment: .firstTextBaseline) {
                    Text("安全防线一览")
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(labelColor)
                    Spacer()
                    Text("\(vm.snapshot.defenseScore)/8 项已启用")
                        .font(ShieldType.monoCaption)
                        .foregroundColor(vm.snapshot.isSafe ? safeGreen : warnAmber)
                }

                let d = vm.snapshot.defenses
                // Unknown exit time zone (never audited / lookup failed) is grey, never a green tick.
                let tzKnown = vm.purity?.ip_timezone != nil
                let tzOK = tzKnown && (vm.purity?.timezone_aligned ?? false)
                LazyVGrid(columns: matrixCols, spacing: 14) {
                    DashboardDefenseTile(
                        icon: "globe.americas.fill",
                        title: "时区与语言",
                        value: tzKnown ? "\(vm.snapshot.region_short) · en-US" : "时区待体检确认",
                        ok: tzOK,
                        dim: !tzKnown,
                        palette: palette
                    ) {
                        withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = tzOK ? .purity : .spaces }
                    }

                    let wantsAegisOAuth = vm.aegisStatus?.oauth_takeover ?? true
                    DashboardDefenseTile(
                        icon: "person.badge.key.fill",
                        title: "Claude 登录",
                        value: !d.oauth_locked
                            ? "未接管"
                            : (wantsAegisOAuth
                                ? (vm.isSystemURLRouterActive ? "在 Aegis 中打开" : "待确认默认路由")
                                : "仅复制链接"),
                        ok: vm.isDesktopLoginTakeoverVerified,
                        palette: palette
                    ) {
                        withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .browser }
                    }

                    DashboardDefenseTile(
                        icon: "eye.slash.fill",
                        title: "原版防误触",
                        value: d.original_hidden ? "已安全隐藏" : (d.original_app_exposed ? "暴露在应用栏" : "未安装原版"),
                        ok: d.original_hidden || !d.original_app_exposed,
                        palette: palette
                    ) {
                        if d.original_app_exposed {
                            vm.hideOriginalAppNow()
                        } else {
                            withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .settings }
                        }
                    }

                    DashboardDefenseTile(
                        icon: "cube.transparent.fill",
                        title: "系统沙盒与隐私",
                        value: (d.sandbox_enabled && d.telemetry_disabled) ? "已开启" : "部分未启",
                        ok: d.sandbox_enabled && d.telemetry_disabled,
                        palette: palette
                    ) {
                        withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .settings }
                    }

                    DashboardDefenseTile(
                        icon: "desktopcomputer",
                        title: "Claude 桌面版",
                        value: d.desktop_pid.map { vm.snapshot.desktopUnprotected ? "未绑定 · #\($0)" : "保护中 · #\($0)" } ?? "未运行",
                        ok: !vm.snapshot.desktopUnprotected,
                        dim: !vm.snapshot.desktopRunning,
                        palette: palette
                    ) {
                        onLaunchClaude()
                    }

                    DashboardDefenseTile(
                        icon: "terminal.fill",
                        title: "Claude Code",
                        value: vm.snapshot.hasUnprotectedCLI
                            ? "发现未保护进程"
                            : (vm.snapshot.hasActiveCLI
                                ? "守护中 · \(d.activeCLIPIDs.count) 个进程"
                                : (d.cli_ready ? "本地门禁就绪" : "待配置")),
                        ok: d.cli_ready && !vm.snapshot.hasUnprotectedCLI,
                        palette: palette
                    ) {
                        withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .settings }
                    }
                }
            }

            // Two Core Protection Toggles
            LazyVGrid(columns: twoEqualCols, spacing: 14) {
                dashboardToggleCard(
                    icon: "bolt.shield.fill",
                    title: "异常与唤醒自动保护",
                    subtitle: "出口异常时瞬间断网，并立即关闭 Claude",
                    isOn: vm.autoKillOnBreach
                ) {
                    withAnimation(ShieldMotion.snappySpring) {
                        vm.autoKillOnBreach.toggle()
                    }
                }

                dashboardToggleCard(
                    icon: "sunrise.fill",
                    title: "开机自启与每日体检",
                    subtitle: vm.snapshot.defenses.daily_patrol_enabled ? "登录静默守护 · 每日自动检测" : "登录自动启动状态栏雷达",
                    isOn: vm.loginAutoStart
                ) {
                    withAnimation(ShieldMotion.snappySpring) {
                        vm.setLoginAutoStart(!vm.loginAutoStart)
                    }
                }
            }

            // Quick Actions Bar
            HStack(spacing: 14) {
                ShieldSecondaryButton(
                    title: vm.isOpeningAegis ? "正在打开 Aegis…" : "用 Aegis 打开 Claude",
                    icon: "shield.lefthalf.filled",
                    isLoading: vm.isOpeningAegis,
                    fullWidth: true,
                    height: 44,
                    palette: palette
                ) {
                    vm.openAegis(url: "https://claude.ai/")
                }

                if vm.snapshot.anyClaudeRunning {
                    ShieldSecondaryButton(
                        title: vm.snapshot.hasActiveCLI ? "急停全部 Claude 进程" : "急停 Claude 桌面版",
                        icon: "stop.circle.fill",
                        tone: .danger,
                        fullWidth: true,
                        height: 44,
                        palette: palette
                    ) {
                        vm.emergencyKillClaude(includeCLI: true)
                    }
                }
            }
        }
    }

    private func dashboardTunnelCard(title: String, ip: String, subtitle: String, latency: Int?, ok: Bool, icon: String) -> some View {
        let dotColor = ok ? safeGreen : dangerRed
        return VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 6.5) {
                Circle().fill(dotColor).frame(width: 7.5, height: 7.5)
                Text(title)
                    .font(ShieldType.body2Medium)
                    .foregroundColor(labelColor)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if let ms = latency {
                    let lc = latencyColor(ms)
                    Text(verbatim: "\(ms) ms")
                        .font(ShieldType.monoCaption)
                        .foregroundColor(lc)
                        .monospacedDigit()
                        .padding(.horizontal, 8)
                        .padding(.vertical, 2.5)
                        .background(Capsule().fill(lc.opacity(isDark ? 0.16 : 0.09)))
                }
            }

            HStack(spacing: 7) {
                Image(systemName: icon)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(dotColor)
                Text(ip)
                    .font(.system(size: 16.5, weight: .bold, design: .monospaced))
                    .foregroundColor(inkPrimary)
                    .textSelection(.enabled)
            }

            Text(subtitle)
                .font(ShieldType.monoCaption)
                .foregroundColor(subtleLabelColor)
                .lineLimit(1)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85))
        .shadow(color: cardShadow, radius: 6, y: 2)
    }

    private func dashboardToggleCard(icon: String, title: String, subtitle: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        let activeTint = safeGreen
        return HStack(spacing: 12) {
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill((isOn ? activeTint : subtleLabelColor).opacity(isDark ? 0.15 : 0.09))
                    .frame(width: 36, height: 36)
                Image(systemName: icon)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(isOn ? activeTint : subtleLabelColor)
            }

            VStack(alignment: .leading, spacing: 3) {
                Text(title)
                    .font(ShieldType.bodyMedium)
                    .foregroundColor(inkPrimary)
                    .lineLimit(1)
                Text(subtitle)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(labelColor)
                    .lineLimit(1)
            }

            Spacer(minLength: 8)

            ShieldSwitch(isOn: isOn, palette: palette, action: action)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(cardBorder, lineWidth: 0.85))
        .shadow(color: cardShadow, radius: 4, y: 1.5)
    }
}

private struct DashboardDefenseTile: View {
    let icon: String
    let title: String
    let value: String
    let ok: Bool
    var dim: Bool = false
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        let tint: Color = dim ? palette.subtleLabelColor : (ok ? palette.safeGreen : palette.warnAmber)
        Button(action: action) {
            HStack(spacing: 11) {
                ZStack {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill(tint.opacity(palette.isDark ? 0.15 : 0.09))
                        .frame(width: 36, height: 36)
                    Image(systemName: icon)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(tint)
                }
                VStack(alignment: .leading, spacing: 2.5) {
                    Text(title)
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                    Text(value)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(dim ? palette.labelColor : palette.inkPrimary)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(hover.value ? palette.cardSurfaceHover : palette.cardSurface))
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(hover.value ? AnyShapeStyle(palette.borderHover) : AnyShapeStyle(palette.cardSpecularBorder), lineWidth: 0.8)
            )
            .shadow(color: palette.cardShadow, radius: 5, y: 1.5)
            .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
