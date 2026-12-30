import Cocoa
import SwiftUI

// MARK: - Popover Telemetry, Defense Matrix, Purity & Quick Actions (>= 11pt Floor)

extension ShieldPopoverView {
    var networkTelemetryRow: some View {
        let proxyLoc = (vm.snapshot.claude_edge.loc ?? vm.snapshot.proxy.loc).flatMap { $0.isEmpty ? nil : " · \($0)" } ?? ""
        let proxyColo = (vm.snapshot.claude_edge.colo ?? vm.snapshot.proxy.colo).flatMap { $0.isEmpty ? nil : $0 }
        let tunLoc = vm.snapshot.tun.loc.flatMap { $0.isEmpty ? nil : " · \($0)" } ?? ""
        return HStack(spacing: 8) {
            tunnelCard(
                title: vm.snapshot.proxy_port == 0 ? "系统 VPN 出口" : "代理出口 · \(String(vm.snapshot.proxy_port))",
                ip: vm.snapshot.proxy.ip,
                subtitle: proxyColo.map { "机房 \($0)\(proxyLoc)" } ?? vm.snapshot.proxy.statusHint("检查端口"),
                latency: vm.snapshot.proxy.latency_ms,
                ok: vm.snapshot.proxyOK,
                icon: "arrow.triangle.branch"
            )
            tunnelCard(
                title: "系统全局出口",
                ip: vm.snapshot.tun.ip,
                subtitle: vm.snapshot.tun.colo.flatMap { $0.isEmpty ? nil : "机房 \($0)\(tunLoc)" } ?? vm.snapshot.tun.statusHint("检查全局通道"),
                latency: vm.snapshot.tun.latency_ms,
                ok: vm.snapshot.tunOK,
                icon: "shield.lefthalf.filled"
            )
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    private func tunnelCard(title: String, ip: String, subtitle: String?, latency: Int?, ok: Bool, icon: String) -> some View {
        let dotColor: Color = !ok ? dangerRed : (vm.showsSafe ? safeGreen : warnAmber)
        return VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 5) {
                Circle().fill(dotColor).frame(width: 7, height: 7)
                Text(title)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(labelColor)
                    .lineLimit(1)
            }

            HStack(spacing: 5) {
                Image(systemName: icon)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(dotColor)
                Text(ip)
                    .font(ShieldType.monoBody)
                    .foregroundColor(inkPrimary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }

            HStack(spacing: 4) {
                Text(subtitle ?? "机房未知")
                Spacer(minLength: 0)
                if let ms = latency {
                    Text(verbatim: "\(ms) ms")
                        .monospacedDigit()
                        .foregroundColor(ok && vm.showsSafe ? latencyColor(ms) : labelColor)
                        .contentTransition(.numericText())
                        .layoutPriority(1)
                }
            }
            .font(ShieldType.captionMedium)
            .foregroundColor(labelColor)
            .lineLimit(1)
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .shieldGlassCard(radius: 12, fill: cardSurface, shadowRadius: 5, shadowY: 1.5, palette: palette)
    }

    var defenseMatrixGrid: some View {
        let d = vm.snapshot.defenses
        return VStack(spacing: 8) {
            HStack(spacing: 8) {
                let fp = vm.freshPurity
                let tzKnown = fp?.ip_timezone != nil
                metricTile(
                    icon: "globe.americas.fill",
                    title: "时区与语言",
                    value: tzKnown ? "\(vm.snapshot.region_short) · en-US" : "时区待确认",
                    ok: tzKnown && (fp?.timezone_aligned ?? false),
                    dim: !tzKnown
                )
                let wantsAegisOAuth = vm.aegisStatus?.oauth_takeover ?? true
                let needsRouterAuth = d.oauth_locked && wantsAegisOAuth && !vm.isSystemURLRouterActive
                let loginTile = metricTile(
                    icon: "person.badge.key.fill",
                    title: "Claude 登录",
                    value: !d.oauth_locked
                        ? "未接管"
                        : (wantsAegisOAuth
                            ? (vm.isSystemURLRouterActive ? "在 Aegis 打开" : "点此授权接管")
                            : "仅复制链接"),
                    ok: vm.isDesktopLoginTakeoverVerified
                )
                if needsRouterAuth {
                    Button {
                        vm.enableSystemURLRouter()
                    } label: {
                        loginTile
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                    .help("点击授权 Claude Shield 接管桌面版 Google 登录，其他网页仍在你的默认浏览器打开")
                } else {
                    loginTile
                }
            }
            HStack(spacing: 8) {
                metricTile(
                    icon: "eye.slash.fill",
                    title: "原版防误触",
                    value: d.original_hidden ? "已安全隐藏" : (d.original_app_exposed ? "暴露在应用栏" : "未安装原版"),
                    ok: d.original_hidden || !d.original_app_exposed
                )
                metricTile(
                    icon: "cube.transparent.fill",
                    title: "沙盒与隐私",
                    value: (d.sandbox_enabled && d.telemetry_disabled) ? "已开启" : "部分未启",
                    ok: d.sandbox_enabled && d.telemetry_disabled
                )
            }
            HStack(spacing: 8) {
                metricTile(
                    icon: "desktopcomputer",
                    title: "Claude 桌面版",
                    value: d.desktop_pid.map { vm.snapshot.desktopUnprotected ? "未绑定 · #\($0)" : "保护中 · #\($0)" } ?? "未运行",
                    ok: !vm.snapshot.desktopUnprotected,
                    dim: !vm.snapshot.desktopRunning
                )
                metricTile(
                    icon: "terminal.fill",
                    title: "Claude Code",
                    value: vm.snapshot.hasUnprotectedCLI
                        ? "发现未保护进程"
                        : (vm.snapshot.hasActiveCLI
                            ? "守护中 · \(d.activeCLIPIDs.count) 进程"
                            : (d.cli_ready ? "本地门禁就绪" : "待配置")),
                    ok: d.cli_ready && !vm.snapshot.hasUnprotectedCLI
                )
            }
        }
    }

    private func metricTile(icon: String, title: String, value: String, ok: Bool, dim: Bool = false) -> some View {
        let tint: Color = dim ? labelColor : (ok ? safeGreen : warnAmber)
        return HStack(spacing: 8.5) {
            ZStack {
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(tint.opacity(isDark ? 0.14 : 0.085))
                    .frame(width: 27, height: 27)
                Image(systemName: icon)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(tint)
            }

            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(ShieldType.captionMedium)
                    .foregroundColor(labelColor)
                Text(value)
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(dim ? labelColor : inkPrimary)
                    .lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 9.5)
        .padding(.vertical, 7.5)
        .frame(maxWidth: .infinity, alignment: .leading)
        .shieldGlassCard(radius: 11, fill: cardSurface, shadowRadius: 4, shadowY: 1.5, palette: palette)
    }

    var togglesPanel: some View {
        VStack(spacing: 0) {
            compactToggleRow(
                icon: "bolt.shield.fill",
                title: "异常与唤醒自动保护",
                isOn: vm.autoKillOnBreach
            ) {
                withAnimation(ShieldMotion.snappySpring) {
                    vm.autoKillOnBreach.toggle()
                }
            }

            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)
                .padding(.leading, 48)

            compactToggleRow(
                icon: "sunrise.fill",
                title: "开机自动启动",
                isOn: vm.loginAutoStart
            ) {
                withAnimation(ShieldMotion.snappySpring) {
                    vm.setLoginAutoStart(!vm.loginAutoStart)
                }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .shieldGlassCard(radius: 12, fill: cardSurface, shadowRadius: 4.5, shadowY: 1.5, palette: palette)
    }

    private func compactToggleRow(
        icon: String,
        title: String,
        isOn: Bool,
        action: @escaping () -> Void
    ) -> some View {
        let activeTint = safeGreen
        return HStack(spacing: 10) {
            ZStack {
                RoundedRectangle(cornerRadius: 7.5, style: .continuous)
                    .fill(palette.recessedTray)
                    .frame(width: 26, height: 26)
                Image(systemName: icon)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(isOn ? activeTint : labelColor)
            }
            Text(title)
                .font(ShieldType.body2Medium)
                .foregroundColor(inkPrimary)
                .lineLimit(1)
            Spacer(minLength: 6)

            ShieldSwitch(isOn: isOn, size: .compact, palette: palette, action: action)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8.5)
    }

    var purityPanel: some View {
        VStack(spacing: 8) {
            if let p = vm.purity {
                let pc = purityColor(p.purity_score)
                if !vm.snapshot.expected_ip.isEmpty, vm.snapshot.expected_ip != "检测中...", p.exit_ip != vm.snapshot.expected_ip {
                    HStack(spacing: 6) {
                        Image(systemName: "clock.arrow.circlepath")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(warnAmber)
                        Text("此报告对应旧出口 \(p.exit_ip)，与当前绑定出口不一致")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(warnAmber)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(palette.amberBannerBg))
                    .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.7))
                }
                HStack(spacing: 12) {
                    ZStack {
                        Circle()
                            .stroke(pc.opacity(0.18), lineWidth: 5.5)
                            .frame(width: 58, height: 58)
                        Circle()
                            .trim(from: 0, to: CGFloat(max(0, min(100, p.purity_score))) / 100.0)
                            .stroke(pc, style: StrokeStyle(lineWidth: 5.5, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                            .frame(width: 58, height: 58)
                            .animation(.spring(response: 0.45, dampingFraction: 0.82), value: p.purity_score)
                        VStack(spacing: 0) {
                            Text("\(p.purity_score)")
                                .font(ShieldType.kpiMedium)
                                .foregroundColor(pc)
                                .monospacedDigit()
                            Text("\(p.grade)级")
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(labelColor)
                        }
                    }

                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 5) {
                            Text(p.ip_type)
                                .font(ShieldType.body2Semibold)
                                .foregroundColor(inkPrimary)
                            Text(p.country_code)
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(p.region_supported ? safeGreen : dangerRed)
                                .padding(.horizontal, 5.5)
                                .padding(.vertical, 1)
                                .background(Capsule().fill((p.region_supported ? safeGreen : dangerRed).opacity(0.16)))
                            Spacer(minLength: 4)
                            Text("综合风险 \(p.combined_fraud_score.map(String.init) ?? "—")")
                                .font(ShieldType.captionMedium)
                                .foregroundColor(labelColor)
                                .fixedSize()
                        }
                        Text(p.verdict)
                            .font(ShieldType.body2Semibold)
                            .foregroundColor(pc)
                        Text("\(p.asn) · \(p.isp)")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(labelColor)
                            .lineLimit(1)
                        Text(p.country == p.city || p.city.isEmpty ? p.country : "\(p.country) · \(p.city)")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(labelColor)
                            .lineLimit(1)
                    }
                }
                .padding(10.5)
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(cardSurface))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(pc.opacity(0.32), lineWidth: 0.9))

                HStack(spacing: 6.5) {
                    leakPill(title: "Claude", value: p.claude_edge_match ? (p.claude_colo ?? "一致") : "异常", tone: p.claude_edge_match ? .safe : .danger)
                    leakPill(title: "DNS", value: p.dnsStatus.compactLabel, tone: p.dnsStatus.tone)
                    leakPill(title: "IPv6", value: p.ipv6_leak ? "泄露" : "已封闭", tone: p.ipv6_leak ? .danger : .safe)
                    leakPill(title: "时区", value: p.ip_timezone == nil ? "待确认" : (p.timezone_aligned ? "一致" : "偏移"), tone: p.ip_timezone == nil ? .warn : (p.timezone_aligned ? .safe : .warn))
                }

                ZStack(alignment: .bottom) {
                    ScrollView(.vertical, showsIndicators: true) {
                        VStack(spacing: 7) {
                            ForEach(p.factors) { f in
                                HStack(alignment: .top, spacing: 7) {
                                    Image(systemName: f.severity == "good" ? "checkmark.circle.fill" : (f.severity == "warn" ? "exclamationmark.triangle.fill" : "xmark.octagon.fill"))
                                        .font(ShieldType.body2Semibold)
                                        .frame(width: 16)
                                        .foregroundColor(f.severity == "good" ? safeGreen : (f.severity == "warn" ? warnAmber : dangerRed))
                                        .padding(.top, 1.5)
                                    VStack(alignment: .leading, spacing: 4) {
                                        HStack {
                                            Text(f.title)
                                                .font(ShieldType.body2Semibold)
                                                .foregroundColor(inkPrimary)
                                            Spacer()
                                            if f.penalty < 0 {
                                                Text("\(f.penalty)")
                                                    .font(ShieldType.body2Semibold)
                                                    .monospacedDigit()
                                                    .foregroundColor(f.severity == "good" ? labelColor : (f.severity == "warn" ? warnAmber : dangerRed))
                                            }
                                        }
                                        Text(f.detail)
                                            .font(ShieldType.captionRegular)
                                            .foregroundColor(labelColor)
                                            .lineSpacing(2)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                                .padding(.horizontal, 9.5)
                                .padding(.vertical, 9)
                                .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(cardSurface))
                                .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(cardBorder, lineWidth: 0.65))
                            }
                        }
                        .padding(.top, 1)
                        .padding(.bottom, 12)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)

                    LinearGradient(
                        colors: [Color.clear, palette.popoverGlassWash],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .frame(height: 16)
                    .allowsHitTesting(false)
                }
            } else {
                VStack(spacing: 8) {
                    if vm.isAuditing {
                        ProgressView().controlSize(.small)
                        Text("正在执行多源 IP 纯净度与防泄露体检…")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(labelColor)
                    } else {
                        Image(systemName: "sparkle.magnifyingglass")
                            .font(.system(size: 18, weight: .semibold))
                            .foregroundColor(labelColor)
                        Text("暂未获取体检报告，点击下方按钮立即检测")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(labelColor)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(cardSurface))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(cardBorder, lineWidth: 0.75))
            }

            HStack(spacing: 8) {
                ShieldSecondaryButton(
                    title: vm.isAuditing ? "全面体检中…" : "重新全面体检",
                    icon: "sparkle.magnifyingglass",
                    isLoading: vm.isAuditing,
                    fullWidth: true,
                    height: 34,
                    palette: palette
                ) {
                    vm.runFullCheckup()
                }
                .help("重新检测多源 IP 纯净度、DNS/IPv6 防泄露与本地防线状态")

                if vm.snapshot.defenses.original_app_exposed {
                    ShieldSecondaryButton(
                        title: "隐藏原版",
                        icon: "eye.slash.fill",
                        tone: .warn,
                        fullWidth: true,
                        height: 34,
                        palette: palette
                    ) {
                        vm.hideOriginalAppNow()
                    }
                    .help("立即隐藏暴露在应用程序目录的原版 Claude.app")
                }
            }
        }
    }

    private func leakPill(title: String, value: String, tone: LeakTileTone) -> some View {
        let color: Color
        switch tone {
        case .safe: color = safeGreen
        case .warn: color = warnAmber
        case .danger: color = dangerRed
        }
        return VStack(spacing: 2) {
            Text(title)
                .font(ShieldType.captionMedium)
                .foregroundColor(labelColor)
            Text(value)
                .font(ShieldType.body2Semibold)
                .foregroundColor(color)
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 6)
        .background(
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous).fill(cardSurface)
                RoundedRectangle(cornerRadius: 9, style: .continuous).fill(color.opacity(isDark ? 0.14 : 0.085))
            }
        )
        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(color.opacity(0.28), lineWidth: 0.7))
    }

    var actionButtonsBar: some View {
        VStack(spacing: 8) {
            ShieldPrimaryButton(
                title: vm.isCheckingLaunch
                    ? "正在检测出口与纯净度…"
                    : (vm.snapshot.desktopRunning ? "切回 Claude 桌面版" : "安全启动 Claude 桌面版"),
                icon: vm.snapshot.desktopRunning ? "macwindow.on.rectangle" : "play.fill",
                isLoading: vm.isCheckingLaunch,
                isEnabled: true,
                fullWidth: true,
                height: 38,
                palette: palette
            ) {
                vm.launchClaudeSafe()
            }

            HStack(spacing: 8) {
                ShieldSecondaryButton(
                    title: vm.isOpeningAegis ? "打开中…" : "打开 Aegis",
                    icon: "shield.lefthalf.filled",
                    isLoading: vm.isOpeningAegis,
                    fullWidth: true,
                    height: 34,
                    palette: palette
                ) {
                    vm.openAegis(url: "https://claude.ai/")
                }
                .help("在 Aegis 浏览器中打开 claude.ai（独立身份 · 断线保护）")

                ShieldSecondaryButton(
                    title: vm.isRefreshing ? "测速中" : "重新测速",
                    icon: "arrow.clockwise",
                    isLoading: vm.isRefreshing,
                    fullWidth: true,
                    height: 34,
                    palette: palette
                ) {
                    vm.refresh(force: true, mode: .full, userInitiated: true)
                }
                .help("重新检测出口通道与 Claude API 延迟")

                if vm.snapshot.anyClaudeRunning {
                    ShieldSecondaryButton(
                        title: "急停",
                        icon: "stop.circle.fill",
                        tone: .danger,
                        fullWidth: true,
                        height: 34,
                        palette: palette
                    ) {
                        vm.emergencyKillClaude(includeCLI: true)
                    }
                    .help("立即停止所有运行中的 Claude 桌面版与 CLI 进程")
                }
            }
        }
    }
}
