import SwiftUI

// MARK: - Studio Console Section: 系统设置 (Instant-Apply Preferences, Zero Duplicate Exit Form)
// Identities & exits live solely in 「身份空间」; every switch here takes effect immediately.

extension ShieldDashboardView {
    private var builtinSummary: String {
        "断线保护 · 登录接管 · 终端门禁 · 系统沙盒 · 隐私静音"
    }

    func settingsSectionContent(
        onUninstall: @escaping () -> Void
    ) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            protectionOptionsCard
            UsageGuardSettingsCard(vm: vm, palette: palette)
            nodeFailoverCard
            systemFirewallCard
            maintenanceCard(onUninstall: onUninstall)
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
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 15)
        .frame(maxWidth: .infinity, alignment: .leading)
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
                    state.applyPreferences(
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
                    subtitle: "登录后在后台静默守护休眠唤醒与网络变动",
                    isOn: vm.loginAutoStart
                ) {
                    let next = !vm.loginAutoStart
                    state.enableAutostart = next
                    vm.setLoginAutoStart(next)
                }

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "sparkle.magnifyingglass",
                    title: "每日 09:30 自动巡检",
                    subtitle: "检测出口纯净度与本地防线，异常时发送通知",
                    isOn: state.enableDailyPatrol
                ) {
                    guard !state.isSavingPreferences else { return }
                    let prev = state.enableDailyPatrol
                    state.enableDailyPatrol.toggle()
                    state.applyPreferences(
                        vm: vm,
                        toast: state.enableDailyPatrol ? "已开启每日 09:30 自动巡检" : "已关闭每日自动巡检"
                    ) {
                        state.enableDailyPatrol = prev
                    }
                }

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "clock.arrow.circlepath",
                    title: "每周一防护周报",
                    subtitle: "每周一首次唤醒时汇总上周自动拦截次数",
                    isOn: events.weeklyDigestEnabled
                ) {
                    events.weeklyDigestEnabled.toggle()
                }

                Rectangle().fill(dividerColor).frame(height: 1).padding(.leading, 70)

                policyRow(
                    icon: "speaker.wave.2.fill",
                    title: "界面交互与卡册音效",
                    subtitle: "微动触感与九品宋韵卡册专属声景，闲置自动释放零内存",
                    isOn: soundEngine.isEnabled
                ) {
                    soundEngine.toggleEnabled()
                }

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
                    Text("重新运行初始化向导，或一键还原全部系统改动")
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
}
