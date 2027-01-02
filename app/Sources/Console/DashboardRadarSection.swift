import Cocoa
import SwiftUI

// MARK: - Studio Console Section 1: 实时雷达

extension ShieldDashboardView {
    func radarSectionContent(useThreeMatrixCols: Bool) -> some View {
        let twoEqualCols = [
            GridItem(.flexible(), spacing: 14),
            GridItem(.flexible(), spacing: 14)
        ]

        return VStack(alignment: .leading, spacing: 16) {
            // Hero Status Banner
            HStack(spacing: 16) {
                ShieldStatusBadge(
                    isSafe: vm.showsSafe,
                    tone: vm.statusPresentation.tone,
                    accentColor: accentColor,
                    isDark: isDark,
                    isActive: vm.isDashboardVisible
                )

                VStack(alignment: .leading, spacing: 6) {
                    let status = vm.statusPresentation
                    HStack(alignment: .firstTextBaseline, spacing: 8.5) {
                        Text(status.heroTitle)
                            .contentTransition(.opacity)
                            .animation(reduceMotion || status.tone != .good ? nil : ShieldMotion.decelEase, value: status.tone)
                            .font(ShieldType.title2)
                            .foregroundColor(inkPrimary)

                        ShieldTitleBadge(
                            text: status.badge,
                            tone: status.tone,
                            dot: status.dot,
                            palette: palette
                        )
                    }

                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 9) { exitAddresses }
                        VStack(alignment: .leading, spacing: 4) { exitAddresses }
                    }

                    if let process = vm.snapshot.unprotectedProcessName {
                        Text("请先保存工作，退出" + process + "，再从受保护入口启动。")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.dangerRed)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        ShieldLastNodeSwitchLine(store: events, palette: palette)
                    }

                    if vm.gateStatus?.mode != "paused", !vm.snapshot.isSafe, vm.networkPhase == .steady, !vm.isRetryingTransientProbe,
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
                                .disabled(vm.isReconnectingNode)
                            }
                        }
                    }
                }

                Spacer(minLength: 10)

                if vm.adoptableNewExitIP != nil || vm.canManualVerifyGate {
                    VStack(alignment: .trailing, spacing: 7) {
                        if vm.adoptableNewExitIP != nil {
                            ShieldPrimaryButton(
                                title: vm.liveExit.adoptPending ? "正在采用…" : "采用新出口",
                                icon: "checkmark.shield.fill",
                                isLoading: vm.liveExit.adoptPending,
                                isEnabled: !vm.liveExit.manualCheckPending,
                                height: 32,
                                palette: palette
                            ) {
                                vm.adoptCurrentExitNow()
                            }
                        }
                        if vm.canManualVerifyGate {
                            ShieldSecondaryButton(
                                title: vm.manualVerificationTitle,
                                icon: "bolt.fill",
                                isLoading: vm.liveExit.manualCheckPending,
                                isEnabled: !vm.liveExit.adoptPending,
                                height: 30,
                                palette: palette
                            ) {
                                vm.verifyAndReopenGateNow()
                            }
                        }
                    }
                } else if let p = vm.freshPurity {
                    let pc = palette.purityColor(p.purity_score)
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
                        Text("\(vm.defenseProgress)")
                            .font(.system(size: 22, weight: .bold, design: .rounded))
                            .foregroundColor(accentColor)
                        Text("防护项目")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(labelColor)
                    }
                }
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 20)
            .background(
                ZStack(alignment: .top) {
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .fill(cardSurface)
                        .shadow(color: cardShadow, radius: palette.isGlassActive ? 10 : 8, y: palette.isGlassActive ? 3 : 2)
                    if palette.isGlassActive {
                        RoundedRectangle(cornerRadius: 18, style: .continuous)
                            .fill(palette.cardGlassSheen)
                    }
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [accentColor.opacity(isDark ? 0.11 : 0.055), Color.clear],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                }
            )
            .overlay(
                RoundedRectangle(cornerRadius: 18, style: .continuous)
                    .strokeBorder(accentColor.opacity(isDark ? 0.28 : 0.22), lineWidth: 0.9)
            )

            ServiceRouteDetails(snapshot: vm.snapshot, palette: palette, showsSafe: vm.showsSafe,
                                hasCurrentRoute: vm.hasCurrentRoute)

            if vm.exitReady && vm.snapshot.apiOK && vm.snapshot.tunOK && vm.snapshot.edgeOK {
                ShieldLatencyAreaCard(metrics: vm.snapshot.api_latency, palette: palette)
            }

            // Protection checklist: nine items, one tap each, one-tap repair for auto-fixable ones
            ProtectionChecklistCard(
                items: vm.protectionChecklist,
                columns: useThreeMatrixCols ? 3 : 2,
                palette: palette,
                isBusy: vm.isRepairingProtection || vm.isAuditing || vm.isTogglingPf || vm.isHidingOriginalApp,
                onAction: { handleProtectionAction($0) },
                onRepairAll: {
                    vm.runProtectionRepair()
                }
            )

            // Two Core Protection Toggles
            LazyVGrid(columns: twoEqualCols, spacing: 14) {
                dashboardToggleCard(
                    icon: "bolt.shield.fill",
                    title: "唤醒与异常处理",
                    subtitle: "确认出口异常后，自动关闭受影响的 Claude 进程",
                    isOn: vm.autoKillOnBreach
                ) {
                    withAnimation(ShieldMotion.snappySpring) {
                        vm.autoKillOnBreach.toggle()
                    }
                }

                dashboardToggleCard(
                    icon: "sunrise.fill",
                    title: "开机自动启动",
                    subtitle: vm.snapshot.defenses.daily_patrol_enabled ? "登录静默守护 · 每日自动巡检已开启" : "登录自动启动状态栏雷达",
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

    @ViewBuilder private var exitAddresses: some View {
        let observed = vm.showsSafe ? nil : vm.effectiveObservedDriftIP
        Text(verbatim: (observed == nil && vm.hasCurrentRoute ? "" : "绑定  ") + vm.snapshot.expected_ip)
            .font(ShieldType.monoBody).foregroundColor(inkPrimary).textSelection(.enabled)
        if let observed {
            Text(verbatim: "观测  " + observed)
                .font(ShieldType.monoBody).foregroundColor(accentColor).textSelection(.enabled)
        } else if vm.hasCurrentRoute, let location = vm.snapshot.claude_edge.locationLabel {
            Text(location).font(ShieldType.monoCaption).foregroundColor(labelColor)
        }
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
        .shieldGlassCard(radius: 14, shadowRadius: 5, shadowY: 1.5, palette: palette)
    }
}
