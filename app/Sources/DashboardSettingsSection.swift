import SwiftUI

// MARK: - Studio Console Section 3: 防护设置 (BoardUI Monochrome Craft + Shared Completion)

extension ShieldDashboardView {
    private var builtinSummary: String {
        "断线自动保护 · 登录接管 · 终端门禁 · 系统沙盒 · 隐私静音"
    }

    func settingsSectionContent(
        onApplied: @escaping () -> Void,
        onHideToMenuBar: @escaping () -> Void,
        onLaunchClaude: @escaping () -> Void,
        onUninstall: @escaping () -> Void
    ) -> some View {
        VStack(alignment: .leading, spacing: 20) {
            if !state.isFirstRun, shouldShowSettingsUpdateCard {
                settingsUpdateCard
            }

            if let report = state.setupReport {
                DeploymentCompletionView(
                    title: "配置已更新并生效",
                    subtitle: "所有本地防护与出口绑定已同步，放心继续使用 Claude",
                    expectedIP: report.expected_ip,
                    proxyPort: report.proxy_port,
                    targetTZ: report.target_tz,
                    actions: report.actions,
                    pfActive: vm.pfStatus?.active,
                    pfRuleCount: vm.pfStatus?.active_rules_count ?? 0,
                    pfMessage: nil,
                    palette: palette,
                    onOpenAegis: {
                        state.setupReport = nil
                        vm.openAegis(url: "https://claude.ai/")
                    },
                    onLaunchClaude: {
                        state.setupReport = nil
                        onHideToMenuBar()
                        onLaunchClaude()
                    },
                    onPrimaryFinish: {
                        state.setupReport = nil
                        withAnimation(ShieldMotion.snappySpring) {
                            nav.selectedSection = .radar
                        }
                    },
                    primaryFinishTitle: "返回实时雷达",
                    onSecondaryAction: {
                        state.setupReport = nil
                        onHideToMenuBar()
                    },
                    secondaryActionTitle: "收至状态栏"
                )
            } else {
                networkConfigCard
                optionsCard
                if !state.isFirstRun {
                    advancedCard
                    maintenanceCard(onUninstall: onUninstall)
                }

                if let err = state.errorMessage {
                    ShieldAnnouncementBanner(
                        icon: "exclamationmark.triangle.fill",
                        title: "配置需要调整",
                        detail: err,
                        tone: .warn,
                        palette: palette
                    )
                }

                bottomActionRow(onApplied: onApplied, onUninstall: onUninstall)
            }
        }
    }

    var shouldShowSettingsUpdateCard: Bool {
        switch vm.updatePhase {
        case .available, .downloading, .installing, .failed:
            return true
        default:
            return false
        }
    }

    @ViewBuilder
    var settingsUpdateCard: some View {
        if let info = vm.updatePhase.info {
            ShieldCard(palette: palette, padding: 18, radius: 16, tintBorder: titaniumAccent.opacity(0.32)) {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 12) {
                        ZStack {
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .fill(palette.recessedTray)
                                .frame(width: 36, height: 36)
                            Image(systemName: "arrow.down.circle.fill")
                                .font(.system(size: 16, weight: .semibold))
                                .foregroundColor(titaniumAccent)
                        }

                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 8) {
                                Text("发现新版本 \(info.tagName)")
                                    .font(ShieldType.bodyMedium)
                                    .foregroundColor(inkPrimary)
                                Text("当前 \(AppReleaseConfig.shortDisplayVersion)")
                                    .font(ShieldType.monoCaption)
                                    .foregroundColor(subtleLabelColor)
                            }
                            Group {
                                switch vm.updatePhase {
                                case .downloading(_, let p):
                                    Text("正在下载安装包… \(Int(p * 100))%")
                                case .installing(_, let stage):
                                    Text(stage)
                                default:
                                    Text(info.notesSummary)
                                }
                            }
                            .font(ShieldType.captionRegular)
                            .foregroundColor(labelColor)
                            .lineLimit(2)
                        }

                        Spacer(minLength: 10)

                        if vm.updatePhase.isBusy {
                            ProgressView().controlSize(.small)
                        } else {
                            HStack(spacing: 8) {
                                ShieldSecondaryButton(title: "查看更新说明", palette: palette) {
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

                    if case .downloading(_, let progress) = vm.updatePhase {
                        ShieldMeterBar(value: progress, tint: titaniumAccent, palette: palette, height: 5)
                    }
                }
            }
        } else if case .failed(let msg) = vm.updatePhase {
            ShieldAnnouncementBanner(
                icon: "exclamationmark.triangle.fill",
                title: "检查更新失败",
                detail: msg,
                tone: .warn,
                actionTitle: "重试",
                palette: palette,
                onAction: { vm.checkForUpdates(manual: true) },
                onDismiss: { vm.dismissUpdateError() }
            )
        }
    }

    var updatePillLabel: String {
        switch vm.updatePhase {
        case .checking: return "检查中"
        case .upToDate: return "已是最新"
        case .available(let info): return "升级 \(info.tagName)"
        case .downloading(_, let p): return "下载 \(Int(p * 100))%"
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

    var networkConfigCard: some View {
        ShieldCard(palette: palette, padding: 24, radius: 18) {
            VStack(alignment: .leading, spacing: 18) {
                HStack(alignment: .center) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(state.isFirstRun ? "出口节点与时区" : "出口与身份空间")
                            .font(ShieldType.title3)
                            .foregroundColor(inkPrimary)
                        Text(state.isFirstRun ? "修改后点击底部「保存并应用」生效" : "下面的出口、端口和时区属于当前身份，修改后点击底部「保存并应用」生效")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(subtleLabelColor)
                    }

                    Spacer()

                    ShieldSecondaryButton(
                        title: state.isDetecting ? "检测中…" : "自动检测节点",
                        icon: "wand.and.stars",
                        isLoading: state.isDetecting,
                        palette: palette
                    ) {
                        state.runAutoDetect()
                    }
                }

                if !state.isFirstRun {
                    identityStrip
                }

                if let info = state.detectedInfo, !info.exit_ip.isEmpty {
                    HStack(spacing: 10) {
                        Circle()
                            .fill(info.tun_matches ? safeGreen : warnAmber)
                            .frame(width: 7.5, height: 7.5)
                        Text("\(info.country_code.isEmpty ? "US" : info.country_code)\(info.city.isEmpty ? "" : " · \(info.city)")\(info.isp.isEmpty ? "" : " · \(info.isp)")")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)
                        Spacer()
                        Text(info.tun_matches ? "代理与全局出口一致" : "建议在代理客户端开启 TUN 模式")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(info.tun_matches ? safeGreen : warnAmber)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(palette.recessedTray))
                }

                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 7) {
                        Text(state.isFirstRun ? "已绑定出口 IP" : "「\(activeIdentity?.name ?? "当前身份")」的出口 IP")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(labelColor)
                        ShieldTextField(placeholder: "例如 45.77.12.34", text: $state.expectedIP, palette: palette)
                    }

                    VStack(alignment: .leading, spacing: 7) {
                        Text("本地代理端口")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(labelColor)
                        ShieldTextField(placeholder: "7897", text: $state.proxyPortText, palette: palette)
                            .frame(width: 140)
                    }
                }

                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("目标时区")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(labelColor)
                        Spacer()
                        Text("语言自动锁定 en-US")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(subtleLabelColor)
                    }

                    ShieldTextField(placeholder: "America/Los_Angeles", text: $state.targetTZ, palette: palette)
                    ShieldTimezonePicker(selectedTZ: $state.targetTZ, palette: palette)
                }

                if !state.isFirstRun {
                    nodeBindingRow
                }
            }
        }
    }

    private func policyRow(
        icon: String,
        title: String,
        subtitle: String,
        isOn: Binding<Bool>
    ) -> some View {
        HStack(spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(palette.recessedTray)
                    .frame(width: 34, height: 34)
                Image(systemName: icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(isOn.wrappedValue ? safeGreen : subtleLabelColor)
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

            ShieldSwitch(isOn: isOn.wrappedValue, palette: palette) {
                isOn.wrappedValue.toggle()
            }
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 15)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var optionsCard: some View {
        ShieldCard(palette: palette, padding: 0, radius: 18) {
            VStack(spacing: 0) {
                policyRow(
                    icon: "eye.slash.fill",
                    title: "隐藏原版 Claude.app",
                    subtitle: "防止误点原版应用导致直连，卸载时自动恢复原位",
                    isOn: $state.hideOriginal
                )

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "bolt.shield.fill",
                    title: "开机自动启动状态栏雷达",
                    subtitle: "登录后在后台静默守护休眠唤醒与网络变动",
                    isOn: $state.enableAutostart
                )

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "sparkle.magnifyingglass",
                    title: "每日 09:30 自动安全巡检",
                    subtitle: "自动检测出口纯净度与本地防护，异常时发送通知",
                    isOn: $state.enableDailyPatrol
                )

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "clock.arrow.circlepath",
                    title: "每周一发送防护报告通知",
                    subtitle: "每周一首次唤醒时，告诉你上周 Shield 自动拦截了多少次风险",
                    isOn: $events.weeklyDigestEnabled
                )

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                NodeSwitchSettingsRows(switcher: nodeSwitcher, palette: palette)

                Rectangle().fill(dividerColor).frame(height: 1)

                HStack(spacing: 10) {
                    Circle().fill(safeGreen).frame(width: 7, height: 7)
                    Text("默认防线自动开启")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(inkPrimary)
                    Spacer(minLength: 12)
                    Text(builtinSummary)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(subtleLabelColor)
                        .lineLimit(1)
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 14)
                .background(palette.recessedTray.opacity(0.45))
            }
            .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
    }

    /// System-level firewall protection: instant toggle with real kernel verification & 1-click restore.
    private var advancedCard: some View {
        let pf = vm.pfStatus
        let pfOn = pf?.active ?? false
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
                                tone: pfOn ? .good : .warn,
                                text: pfOn
                                    ? "实时生效 · \(ruleCount) 条规则"
                                    : (hasArtifact ? "本次开机未激活" : "未开启"),
                                palette: palette
                            )
                        }

                        Text("在 macOS 防火墙层自动拦截 IPv6、QUIC、WebRTC 与直连 DNS 泄露，开关即时生效")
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
                    Text("引导与维护")
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(inkPrimary)
                    Text("随时重新运行初始化向导，或完整还原所有系统改动")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(labelColor)
                }

                Spacer(minLength: 10)

                ShieldSecondaryButton(title: "重新运行向导", icon: "sparkles", palette: palette) {
                    withAnimation(ShieldMotion.modalEase) {
                        state.onboardingStep = 0
                        state.setupReport = nil
                        state.showOnboarding = true
                    }
                }

                ShieldGhostButton(
                    title: "卸载并还原",
                    icon: "arrow.uturn.backward.circle",
                    tone: .danger,
                    palette: palette,
                    action: onUninstall
                )
            }
        }
    }

    private func bottomActionRow(onApplied: @escaping () -> Void, onUninstall: @escaping () -> Void) -> some View {
        HStack(spacing: 12) {
            if state.isFirstRun {
                Spacer(minLength: 12)
            } else {
                Text("更改节点、端口、时区或上方选项后点击保存")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(subtleLabelColor)
                Spacer(minLength: 12)
            }

            ShieldPrimaryButton(
                title: state.isApplying ? "正在应用…" : (state.isFirstRun ? "一键开启防护" : "保存并应用"),
                icon: "checkmark.shield.fill",
                isLoading: state.isApplying,
                palette: palette
            ) {
                let ip = state.expectedIP.trimmingCharacters(in: .whitespacesAndNewlines)
                if let clash = vm.profileStore?.profiles.first(where: { $0.id != vm.profileStore?.active_profile_id && $0.expected_ip == ip }) {
                    state.errorMessage = "身份「\(clash.name)」已经在用出口 \(ip)。两个身份共用同一个出口，账号之间会产生关联，请换一个出口 IP，或直接切换到「\(clash.name)」。"
                    return
                }
                state.applySetup(onSuccess: onApplied)
            }
        }
        .padding(.top, 4)
    }
}
