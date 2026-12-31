import SwiftUI

// MARK: - Studio Console Section: 系统设置 (Instant-Apply Preferences, Zero Duplicate Exit Form)
// Identities & exits live solely in 「身份空间」; every switch here takes effect immediately.

extension ShieldDashboardView {
    func settingsSectionContent(
        onUninstall: @escaping () -> Void
    ) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            if shouldShowSettingsUpdateCard {
                settingsUpdateCard
            }

            protectionOptionsCard
            ShieldGlassSettingsCard(palette: palette)
            UsageGuardSettingsCard(vm: vm, palette: palette)
            nodeFailoverCard
            systemFirewallCard
            maintenanceCard(onUninstall: onUninstall)
        }
    }

    var shouldShowSettingsUpdateCard: Bool {
        switch vm.updatePhase {
        case .checking, .available, .downloading, .installing, .failed:
            return true
        default:
            return false
        }
    }

    @ViewBuilder
    var settingsUpdateCard: some View {
        if let info = vm.updatePhase.info {
            ShieldCard(palette: palette, padding: 18, radius: 16, tintBorder: titaniumAccent.opacity(0.32)) {
                VStack(alignment: .leading, spacing: 12) {
                    HStack(alignment: .center, spacing: 12) {
                        ZStack {
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .fill(palette.recessedTray)
                                .frame(width: 36, height: 36)
                            Image(systemName: "arrow.down.circle.fill")
                                .font(.system(size: 16, weight: .semibold))
                                .foregroundColor(titaniumAccent)
                        }

                        VStack(alignment: .leading, spacing: 4) {
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text("发现新版本 \(info.tagName)")
                                    .font(ShieldType.bodyMedium)
                                    .foregroundColor(inkPrimary)
                                ShieldTitleBadge(
                                    text: "\(AppReleaseConfig.shortDisplayVersion) → \(info.tagName)",
                                    tone: .info,
                                    dot: false,
                                    palette: palette
                                )
                                if let size = info.formattedSize {
                                    Text(size)
                                        .font(ShieldType.caption2Medium)
                                        .foregroundColor(subtleLabelColor)
                                }
                            }
                            if vm.updatePhase.isBusy {
                                Group {
                                    switch vm.updatePhase {
                                    case .downloading:
                                        DashboardDownloadPercentText(progressState: vm.updateProgress, prefix: "正在下载安装包… ")
                                    case .installing(_, let stage):
                                        Text(stage)
                                    default:
                                        Text("正在准备更新…")
                                    }
                                }
                                .font(ShieldType.captionRegular)
                                .foregroundColor(labelColor)
                                .lineLimit(1)
                            } else if info.highlights.isEmpty {
                                Text(info.notesSummary)
                                    .font(ShieldType.captionRegular)
                                    .foregroundColor(labelColor)
                                    .lineLimit(2)
                            }
                        }

                        Spacer(minLength: 10)

                        if vm.updatePhase.isBusy {
                            ShieldSecondaryButton(title: "查看更新进度", icon: "arrow.up.left.and.arrow.down.right", height: 32, palette: palette) {
                                AppUpdateOverlayState.shared.present()
                            }
                        } else {
                            HStack(spacing: 8) {
                                ShieldSecondaryButton(title: "重新检测", icon: "arrow.clockwise", palette: palette) {
                                    vm.checkForUpdates(manual: true)
                                }
                                .help("忽略本地缓存，立即向 GitHub 拉取最新版本")
                                ShieldSecondaryButton(title: "完整日志", palette: palette) {
                                    vm.openReleasePage(info.htmlURL)
                                }
                                ShieldPrimaryButton(
                                    title: info.zipDownloadURL != nil ? "立即更新" : "前往下载",
                                    icon: info.zipDownloadURL != nil ? "arrow.down.to.line" : "safari",
                                    palette: palette
                                ) {
                                    vm.performUpdate(info)
                                }
                            }
                        }
                    }

                    if !vm.updatePhase.isBusy, !info.highlights.isEmpty {
                        VStack(alignment: .leading, spacing: 9) {
                            ForEach(Array(info.highlights.enumerated()), id: \.offset) { _, item in
                                HStack(alignment: .top, spacing: 9) {
                                    Circle()
                                        .fill(titaniumAccent.opacity(0.8))
                                        .frame(width: 5, height: 5)
                                        .padding(.top, 6)
                                    VStack(alignment: .leading, spacing: 2.5) {
                                        Text(item.title)
                                            .font(ShieldType.captionSemibold)
                                            .foregroundColor(inkPrimary)
                                            .fixedSize(horizontal: false, vertical: true)
                                        if let detail = item.detail, !detail.isEmpty {
                                            Text(detail)
                                                .font(ShieldType.captionRegular)
                                                .foregroundColor(labelColor)
                                                .lineSpacing(2)
                                                .lineLimit(2)
                                                .fixedSize(horizontal: false, vertical: true)
                                        }
                                    }
                                }
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 12)
                        .background(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .fill(palette.recessedTray.opacity(isDark ? 0.55 : 0.72))
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                        )
                    }

                    if case .downloading = vm.updatePhase {
                        DashboardDownloadProgressBar(
                            progressState: vm.updateProgress,
                            isActive: vm.isDashboardVisible,
                            palette: palette
                        )
                    } else if case .installing = vm.updatePhase {
                        ShieldMeterBar(
                            value: 1.0,
                            tint: palette.safeGreen,
                            palette: palette,
                            height: 6,
                            trailingTint: palette.titaniumAccent,
                            shimmer: true,
                            glowLeadingEdge: true,
                            isActive: vm.isDashboardVisible
                        )
                    }
                }
            }
        } else if case .checking = vm.updatePhase {
            ShieldCard(palette: palette, padding: 16, radius: 16, tintBorder: titaniumAccent.opacity(0.24)) {
                HStack(spacing: 12) {
                    ProgressView().controlSize(.small)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("正在检测最新版本…")
                            .font(ShieldType.bodyMedium)
                            .foregroundColor(inkPrimary)
                        Text("当前版本 \(AppReleaseConfig.shortDisplayVersion) · 正在从 GitHub 拉取最新正式版")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(subtleLabelColor)
                    }
                    Spacer()
                }
            }
        } else if case .failed(let msg) = vm.updatePhase {
            ShieldAnnouncementBanner(
                icon: "exclamationmark.triangle.fill",
                title: vm.retryableUpdate == nil ? "检查更新失败" : "更新未完成",
                detail: msg,
                tone: .warn,
                actionTitle: "重试",
                palette: palette,
                onAction: {
                    if let retry = vm.retryableUpdate { vm.performUpdate(retry) }
                    else { vm.checkForUpdates(manual: true) }
                },
                onDismiss: { vm.dismissUpdateError() }
            )
            if let latest = URL(string: "https://github.com/\(AppReleaseConfig.githubRepo)/releases/latest") {
                ShieldSecondaryButton(title: "用默认浏览器打开正式版页面", icon: "arrow.up.right.square", palette: palette) {
                    vm.openReleasePage(latest)
                }
                .help("浏览器使用自己的网络设置。下载后请先核验安装包。")
            }
        }
    }

    var updatePillLabel: String {
        switch vm.updatePhase {
        case .checking: return "检查中"
        case .upToDate: return "已是最新"
        case .available(let info): return info.zipDownloadURL == nil ? "下载 \(info.tagName)" : "升级 \(info.tagName)"
        case .downloading: return "下载中"
        case .installing: return "安装中"
        case .idle, .failed: return "检查更新"
        }
    }

    var updatePillForeground: Color {
        switch vm.updatePhase {
        case .upToDate: return safeGreen
        case .available, .downloading, .installing: return titaniumAccent
        default: return updateHover.value ? inkPrimary : labelColor
        }
    }

    var updatePillBackground: Color {
        switch vm.updatePhase {
        case .upToDate:
            return safeGreen.opacity(isDark ? 0.16 : 0.10)
        case .available, .downloading, .installing:
            return titaniumAccent.opacity(updateHover.value ? (isDark ? 0.24 : 0.16) : (isDark ? 0.16 : 0.10))
        default:
            return updateHover.value ? palette.recessedHover : palette.recessedTray
        }
    }

    // MARK: Instant-Apply Protection Switches

    private func policyRow(
        icon: String,
        title: String,
        subtitle: String,
        isOn: Bool,
        onToggle: @escaping () -> Void
    ) -> some View {
        HStack(spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(palette.recessedTray)
                    .frame(width: 34, height: 34)
                Image(systemName: icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(isOn ? safeGreen : subtleLabelColor)
            }

            VStack(alignment: .leading, spacing: 2.5) {
                Text(title)
                    .font(ShieldType.bodyMedium)
                    .foregroundColor(inkPrimary)
                Text(subtitle)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(labelColor)
                    .lineLimit(1)
            }

            Spacer(minLength: 14)

            ShieldSwitch(isOn: isOn, palette: palette, action: onToggle)
                .accessibilityLabel(title)
                .accessibilityValue(isOn ? "已开启" : "已关闭")
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 15)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var dailyPatrolPolicyRow: some View {
        let isOn = state.enableDailyPatrol
        let perm = vm.patrolPermission
        let iconColor: Color = !isOn ? subtleLabelColor : (perm.isFullyVerified ? safeGreen : (perm.needsAttention ? warnAmber : subtleLabelColor))
        let subtitleText: String = {
            if isOn, perm.isFullyVerified, let summary = perm.lastPatrolSummary {
                return "检测出口纯净度与本地防线，异常时发送通知 · \(summary)"
            }
            return "检测出口纯净度与本地防线，异常时发送通知"
        }()

        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 14) {
                ZStack {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill(palette.recessedTray)
                        .frame(width: 34, height: 34)
                    Image(systemName: "sparkle.magnifyingglass")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(iconColor)
                }

                VStack(alignment: .leading, spacing: 3) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("每日 09:30 自动巡检")
                            .font(ShieldType.bodyMedium)
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)

                        if isOn {
                            ShieldTitleBadge(
                                text: perm.badgeText,
                                tone: perm.badgeTone,
                                dot: perm.background != .checking && perm.notifications != .checking,
                                palette: palette
                            )
                        }
                    }

                    Text(subtitleText)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(labelColor)
                        .lineLimit(1)
                }

                Spacer(minLength: 14)

                ShieldSwitch(isOn: isOn, palette: palette) {
                    guard !state.isSavingPreferences else { return }
                    let prev = state.enableDailyPatrol
                    state.enableDailyPatrol.toggle()
                    state.applyPreference(.dailyPatrol, enabled: state.enableDailyPatrol,
                        vm: vm,
                        toast: state.enableDailyPatrol ? "已开启每日 09:30 自动巡检" : "已关闭每日自动巡检"
                    ) {
                        state.enableDailyPatrol = prev
                    }
                }
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 15)

            if isOn, let detail = perm.calloutDetail {
                HStack(alignment: .center, spacing: 10) {
                    Circle()
                        .fill(warnAmber)
                        .frame(width: 6.5, height: 6.5)

                    Text(detail)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineSpacing(1.8)

                    Spacer(minLength: 10)

                    patrolPermissionActions(for: perm)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 11)
                .background(
                    RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                        .fill(palette.amberBannerBg)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                        .strokeBorder(palette.amberBannerBorder, lineWidth: 0.85)
                )
                .padding(.leading, 70)
                .padding(.trailing, 22)
                .padding(.bottom, 14)
                .transition(.opacity.combined(with: .move(edge: .top)))
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(ShieldMotion.decelEase, value: perm)
    }

    @ViewBuilder
    private func patrolPermissionActions(for perm: PatrolPermissionStatus) -> some View {
        switch perm.background {
        case .backgroundDisallowed:
            ShieldGhostButton(title: "重新检查", palette: palette) {
                vm.refreshPatrolPermissionStatus()
            }
            ShieldPrimaryButton(title: "打开登录项设置", icon: "gearshape.fill", height: 30, palette: palette) {
                PatrolPermissionMonitor.openLoginItemsSettings()
            }
        case .scheduleNotLoaded:
            ShieldGhostButton(title: "登录项设置", palette: palette) {
                PatrolPermissionMonitor.openLoginItemsSettings()
            }
            ShieldPrimaryButton(
                title: state.isSavingPreferences ? "注册中…" : "重新注册",
                icon: "arrow.clockwise",
                isLoading: state.isSavingPreferences,
                height: 30,
                palette: palette
            ) {
                state.applyPreference(.dailyPatrol, enabled: true, vm: vm, toast: "已重新注册每日 09:30 自动巡检")
            }
        case .ready:
            if perm.notifications == .notDetermined {
                ShieldGhostButton(title: "通知设置", palette: palette) {
                    PatrolPermissionMonitor.openNotificationSettings()
                }
                ShieldPrimaryButton(
                    title: vm.isRequestingPatrolNotification ? "授权中…" : "一键授权通知",
                    icon: "bell.badge.fill",
                    isLoading: vm.isRequestingPatrolNotification,
                    height: 30,
                    palette: palette
                ) {
                    vm.requestPatrolNotificationPermission()
                }
            } else if perm.notifications == .denied {
                ShieldGhostButton(title: "重新检查", palette: palette) {
                    vm.refreshPatrolPermissionStatus()
                }
                ShieldPrimaryButton(title: "打开通知设置", icon: "bell.badge.fill", height: 30, palette: palette) {
                    PatrolPermissionMonitor.openNotificationSettings()
                }
            }
        case .checking:
            EmptyView()
        }
    }

    private var protectionOptionsCard: some View {
        ShieldCard(palette: palette, padding: 0, radius: 18) {
            VStack(spacing: 0) {
                policyRow(
                    icon: "eye.slash.fill",
                    title: "隐藏原版 Claude.app",
                    subtitle: "防止误点原版应用导致直连，卸载时自动恢复",
                    isOn: state.hideOriginal
                ) {
                    guard !state.isSavingPreferences else { return }
                    let prev = state.hideOriginal
                    state.hideOriginal.toggle()
                    state.applyPreference(.hideOriginal, enabled: state.hideOriginal,
                        vm: vm,
                        toast: state.hideOriginal ? "已开启隐藏原版 Claude.app" : "已关闭自动隐藏原版"
                    ) {
                        state.hideOriginal = prev
                    }
                }

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "bolt.shield.fill",
                    title: "开机自动启动状态栏雷达",
                    subtitle: "登录后自动监测唤醒和网络变化",
                    isOn: vm.loginAutoStart
                ) {
                    let next = !vm.loginAutoStart
                    state.enableAutostart = next
                    vm.setLoginAutoStart(next)
                }

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                dailyPatrolPolicyRow

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "arrow.down.circle",
                    title: "自动检查更新",
                    subtitle: vm.automaticUpdateChecks ? "防护线路就绪后通过闸门检查 GitHub，约每 6 小时一次" : "仅在点击「检查更新」时连接 GitHub",
                    isOn: vm.automaticUpdateChecks
                ) {
                    vm.automaticUpdateChecks.toggle()
                }

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "clock.arrow.circlepath",
                    title: "每周一防护周报",
                    subtitle: "周一首次唤醒时汇总上周拦截次数",
                    isOn: events.weeklyDigestEnabled
                ) {
                    events.weeklyDigestEnabled.toggle()
                }

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "speaker.wave.2.fill",
                    title: "界面交互与卡册音效",
                    subtitle: "按钮反馈和卡册声景",
                    isOn: soundEngine.isEnabled
                ) {
                    soundEngine.toggleEnabled()
                }

                Rectangle().fill(dividerColor).frame(height: 1)

                let defaults = ProtectionReadiness.builtins(vm.snapshot.defenses, exitReady: vm.exitReady, login: vm.loginTakeover)
                HStack(spacing: 10) {
                    Circle().fill(defaults.ready ? safeGreen : warnAmber).frame(width: 7, height: 7)
                    Text(defaults.ready ? "默认防护已就绪" : "仍需核对")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(inkPrimary)
                        .fixedSize()
                    Spacer(minLength: 12)
                    Text(defaults.labels)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(defaults.ready ? subtleLabelColor : labelColor)
                        .multilineTextAlignment(.trailing)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 13)
                .background(palette.recessedTray.opacity(0.45))
            }
            .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
    }

    private var nodeFailoverCard: some View {
        ShieldCard(palette: palette, padding: 0, radius: 18) {
            NodeSwitchSettingsRows(switcher: nodeSwitcher, palette: palette)
                .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
    }

    /// System-level firewall protection: instant toggle with real kernel verification & 1-click restore.
    private var systemFirewallCard: some View {
        let pf = vm.pfStatus
        let pfOn = pf?.isVerified ?? false
        let hasArtifact = pf?.hasAnySystemArtifact ?? false
        let ruleCount = pf?.active_rules_count ?? 0
        let shortTime: String? = pf?.verified_at.map { raw in
            let parts = raw.split(separator: " ")
            return parts.count == 2 ? String(parts[1].prefix(5)) : raw
        }

        return ShieldCard(palette: palette, padding: 22, radius: 18) {
            VStack(alignment: .leading, spacing: 16) {
                HStack(spacing: 14) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(palette.recessedTray)
                            .frame(width: 38, height: 38)
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                            .frame(width: 38, height: 38)
                        Image(systemName: pfOn ? "checkmark.shield.fill" : "network.badge.shield.half.filled")
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundColor(pfOn ? safeGreen : (hasArtifact ? warnAmber : subtleLabelColor))
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 10) {
                            Text("系统级防泄露")
                                .font(ShieldType.bodyMedium)
                                .foregroundColor(inkPrimary)

                            ShieldStatusLine(
                                tone: pfOn ? .good : (hasArtifact ? .warn : .neutral),
                                text: pfOn
                                    ? "已验证 · \(ruleCount) 条规则"
                                    : (hasArtifact ? "尚未验证" : "未开启"),
                                palette: palette
                            )
                        }

                        Text("在 macOS 防火墙层阻断 IPv6、QUIC、WebRTC 与直连 DNS 泄露")
                            .font(ShieldType.body2Regular)
                            .foregroundColor(labelColor)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    Spacer(minLength: 14)

                    if vm.isTogglingPf {
                        ProgressView().controlSize(.small)
                    } else {
                        ShieldSwitch(isOn: pfOn, palette: palette) {
                            vm.togglePfGuard(enable: !pfOn)
                        }
                    }
                }

                if (pf?.loaded_rules.isEmpty == false) || hasArtifact {
                    Rectangle().fill(dividerColor).frame(height: 1)

                    HStack(spacing: 10) {
                        if let pf, !pf.loaded_rules.isEmpty {
                            ShieldSecondaryButton(
                                title: showPfRules.value ? "收起防火墙规则" : "查看防火墙规则",
                                icon: showPfRules.value ? "chevron.up" : "doc.text",
                                palette: palette
                            ) {
                                withAnimation(ShieldMotion.modalEase) { showPfRules.value.toggle() }
                            }
                        }

                        if hasArtifact {
                            ShieldGhostButton(
                                title: "还原系统防火墙",
                                icon: "arrow.uturn.backward",
                                tone: .warn,
                                isEnabled: !vm.isTogglingPf,
                                palette: palette
                            ) {
                                vm.togglePfGuard(enable: false)
                            }
                        }

                        Spacer()

                        if let shortTime, pfOn {
                            Text("本次开机校验 · \(shortTime)")
                                .font(ShieldType.monoCaption)
                                .foregroundColor(subtleLabelColor)
                        }
                    }
                }

                if showPfRules.value, let pf, !pf.loaded_rules.isEmpty {
                    PfRulesInspectorView(
                        status: pf,
                        palette: palette
                    ) { toast in
                        vm.showToast(toast)
                    }
                    .transition(.opacity.combined(with: .scale(scale: 0.985, anchor: .top)))
                }
            }
        }
    }

    private func maintenanceCard(onUninstall: @escaping () -> Void) -> some View {
        ShieldCard(palette: palette, padding: 18, radius: 18) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("向导与卸载")
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(inkPrimary)
                    Text("重新配置当前空间，或卸载并恢复原有设置")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(labelColor)
                }

                Spacer(minLength: 10)

                ShieldSecondaryButton(title: "复制诊断", icon: "doc.on.doc", palette: palette) {
                    vm.copyDiagnostics()
                }
                .help("复制不含 IP、端口与空间名称的诊断摘要，便于反馈问题")

                ShieldSecondaryButton(title: "重新运行向导", icon: "sparkles", isEnabled: !state.isSavingPreferences && !vm.isUninstalling, palette: palette) {
                    withAnimation(ShieldMotion.modalEase) {
                        state.beginWizard(snapshot: vm.snapshot, profile: vm.profileStore?.activeProfile)
                    }
                }

                ShieldGhostButton(
                    title: vm.isUninstalling ? "正在还原…" : "卸载并还原",
                    icon: "arrow.uturn.backward.circle",
                    tone: .danger,
                    isEnabled: !vm.isUninstalling && !state.isSavingPreferences,
                    palette: palette,
                    action: onUninstall
                )
            }
        }
    }
}

private struct DashboardDownloadPercentText: View {
    @ObservedObject var progressState: UpdateProgressState
    let prefix: String
    var body: some View {
        Text("\(prefix)\(Int((progressState.fraction * 100).rounded()))%")
    }
}

private struct DashboardDownloadProgressBar: View {
    @ObservedObject var progressState: UpdateProgressState
    let isActive: Bool
    let palette: ShieldPalette
    var body: some View {
        ShieldMeterBar(
            value: progressState.fraction,
            tint: palette.updateProgressStart,
            palette: palette,
            height: 6,
            trailingTint: palette.updateProgressEnd,
            shimmer: true,
            glowLeadingEdge: true,
            isActive: isActive
        )
    }
}
