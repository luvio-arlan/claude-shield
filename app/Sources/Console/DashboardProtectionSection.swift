import SwiftUI

// MARK: - 防护项目 check-list: one source of truth for the console radar matrix

extension ShieldViewModel {
    var protectionChecklist: [ProtectionCheckItem] {
        ProtectionReadiness.build(ProtectionReadiness.Input(
            snapshot: snapshot.withLiveGate(gateStatus),
            hasCurrentRoute: hasCurrentRoute,
            pf: pfStatus,
            aegis: aegisStatus,
            systemURLRouterActive: isSystemURLRouterActive,
            firewallBusy: isTogglingPf,
            hideOriginalBusy: isHidingOriginalApp
        ))
    }

    func runProtectionRepair() {
        guard !isRepairingProtection, !isAuditing, !isHidingOriginalApp, !isTogglingPf else { return }
        let actions = ProtectionReadiness.repairs(protectionChecklist)
        guard !actions.isEmpty else { showToast("暂无可直接修复的项目"); return }
        let revision = launchCheckRevision
        isRepairingProtection = true
        Task { @MainActor in
            defer { isRepairingProtection = false }
            for action in actions {
                guard revision == launchCheckRevision, !spaceTransitionActive else {
                    showToast("空间或线路已变更，请重新检查防护项目")
                    return
                }
                switch action {
                case .hideOriginal:
                    isHidingOriginalApp = true
                    _ = await Task.detached(priority: .userInitiated) { RustCoreBridge.hideOriginalApp() }.value
                    isHidingOriginalApp = false
                    refresh(force: true)
                case .enableFirewall:
                    guard !isTogglingPf, pfStatus?.isVerified != true else { continue }
                    isTogglingPf = true
                    let port = snapshot.proxy_port
                    let result = await Task.detached(priority: .userInitiated) {
                        RustCoreBridge.togglePfGuardPrivileged(enable: true, proxyPort: port)
                    }.value
                    pfStatus = await Task.detached { RustCoreBridge.fetchPfStatus() }.value
                    isTogglingPf = false
                    dismissedPfReminder = false
                    auditDefensesImmediately()
                    if !result.ok { showToast(result.message) }
                case .runCheckup:
                    runFullCheckup()
                default: break
                }
            }
        }
    }
}


extension ShieldViewModel {
    var diagnosticsReport: String {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return DiagnosticsSummary.render(DiagnosticsSummary.Input(
            appVersion: AppReleaseConfig.currentVersion,
            coreVersion: gateStatus?.core_version,
            osVersion: "macOS \(v.majorVersion).\(v.minorVersion).\(v.patchVersion)",
            snapshot: snapshot.withLiveGate(gateStatus),
            hasCurrentRoute: hasCurrentRoute,
            gate: gateStatus,
            pf: pfStatus,
            purity: freshPurity,
            checklist: protectionChecklist
        ))
    }

    func copyDiagnostics() {
        let pb = NSPasteboard.general
        pb.clearContents()
        if pb.setString(diagnosticsReport, forType: .string) {
            showToast("已复制诊断信息（已隐去 IP、端口与空间名称）")
        } else {
            showToast("无法写入剪贴板，请重试")
        }
    }
}

extension ShieldDashboardView {
    func handleProtectionAction(_ item: ProtectionCheckItem) {
        switch item.action {
        case .runCheckup:
            vm.runFullCheckup()
        case .openPurity:
            withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .purity }
        case .openBrowser:
            withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .browser }
        case .openSettings:
            withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .settings }
        case .openSpaces:
            withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .spaces }
        case .hideOriginal:
            vm.hideOriginalAppNow()
        case .launchClaude:
            onLaunchClaude()
        case .enableFirewall:
            vm.togglePfGuard(enable: true)
        case .none:
            break
        }
    }
}

struct ProtectionChecklistCard: View {
    let items: [ProtectionCheckItem]
    let columns: Int
    let palette: ShieldPalette
    let isBusy: Bool
    let onAction: (ProtectionCheckItem) -> Void
    let onRepairAll: () -> Void

    private var okCount: Int { ProtectionReadiness.score(items) }
    private var pending: [ProtectionCheckItem] { ProtectionReadiness.pendingActions(items) }
    private var canRepair: Bool { !ProtectionReadiness.repairs(items).isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("防护项目")
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.labelColor)
                    Text(ProtectionReadiness.headline(items))
                        .font(ShieldType.captionRegular)
                        .foregroundColor(pending.isEmpty ? palette.safeGreen : palette.labelColor)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 10)
                if canRepair {
                    ShieldPrimaryButton(
                        title: isBusy ? "处理中…" : "一键补强",
                        icon: "wrench.and.screwdriver.fill",
                        isLoading: isBusy,
                        height: 30,
                        palette: palette,
                        action: onRepairAll
                    )
                    .help("按顺序处理当前可以直接修复的防护项")
                }
                Text("\(okCount)/\(items.count)")
                    .font(.system(size: 13, weight: .bold, design: .rounded))
                    .foregroundColor(pending.isEmpty ? palette.safeGreen : palette.warnAmber)
                    .monospacedDigit()
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(
                        Capsule().fill((pending.isEmpty ? palette.safeGreen : palette.warnAmber)
                            .opacity(palette.isDark ? 0.16 : 0.10))
                    )
            }

            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: columns), spacing: 12) {
                ForEach(items) { item in
                    ProtectionCheckTile(item: item, palette: palette) { onAction(item) }
                        .disabled(item.changesState && isBusy)
                }
            }
        }
    }
}

private struct ProtectionCheckTile: View {
    let item: ProtectionCheckItem
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    private var tint: Color {
        if item.ok { return palette.safeGreen }
        return item.isPending ? palette.titaniumAccent : palette.warnAmber
    }

    private var icon: String {
        switch item.id {
        case "transport": return "point.3.connected.trianglepath.dotted"
        case "system": return "network"
        case "login": return "person.badge.key.fill"
        case "original": return "eye.slash.fill"
        case "sandbox": return "cube.transparent.fill"
        case "processes": return item.ok ? "checkmark.shield.fill" : "exclamationmark.triangle.fill"
        case "autostart": return "sunrise.fill"
        case "patrol": return "sparkle.magnifyingglass"
        case "firewall": return "network.badge.shield.half.filled"
        default: return "shield.lefthalf.filled"
        }
    }

    var body: some View {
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
                    HStack(spacing: 5) {
                        Text(item.title)
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                        Spacer(minLength: 0)
                        if let actionTitle = item.actionTitle, !item.ok || item.changesState {
                            Text(actionTitle)
                                .font(ShieldType.caption2Semibold)
                                .foregroundColor(tint)
                                .lineLimit(1)
                        } else if hover.value && item.action != .none {
                            Image(systemName: "chevron.right").font(ShieldType.caption2Medium).foregroundColor(tint)
                        }
                    }
                    Text(item.value)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 13)
            .frame(maxWidth: .infinity, alignment: .leading)
            .shieldGlassCard(
                radius: 12,
                fill: hover.value ? palette.cardSurfaceHover : palette.cardSurface,
                border: hover.value ? AnyShapeStyle(palette.borderHover) : nil,
                shadowRadius: 5,
                shadowY: 1.5,
                palette: palette
            )
            .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help("\(item.title)：\(item.detail)")
        .accessibilityLabel("\(item.title)，\(item.value)")
        .accessibilityHint(item.actionHint)
    }
}
