import SwiftUI

// MARK: - Studio Console Shell (Sidebar + Main Canvas Chrome)

struct ShieldDashboardView: View {
    @ObservedObject var nav: ShieldDashboardNavState
    @ObservedObject var state: SetupWizardState
    @ObservedObject var vm: ShieldViewModel
    @ObservedObject var events = ShieldEventsStore.shared
    @ObservedObject var serialStore = GuardianSerialStore.shared
    @ObservedObject var nodeSwitcher = MihomoNodeSwitcher.shared
    @ObservedObject var soundEngine = ShieldSoundEngine.shared
    let onHideToMenuBar: () -> Void
    let onLaunchClaude: () -> Void
    let onUninstall: () -> Void
    let onApplied: () -> Void

    @Environment(\.colorScheme) private var colorScheme
    @Namespace private var navNamespace
    @StateObject var updateHover = LocalState(false)
    @StateObject private var hideBarHover = LocalState(false)
    @StateObject private var launchHover = LocalState(false)
    @StateObject var showPfRules = LocalState(false)
    @StateObject var phoneCheckOpen = LocalState(false)
    @StateObject var promotionRoadLevel = LocalState<Int?>(nil)
    @StateObject var purityFilter = LocalState<String>("all")
    @StateObject var spaceEditorMode = LocalState<SpaceEditorMode?>(nil)
    @StateObject var purifyingProfile = LocalState<IdentityProfileModel?>(nil)
    @StateObject var confirmingDeleteProfileID = LocalState<String?>(nil)
    @ObservedObject var spaceTransition = SpaceTransition.shared
    @ObservedObject var spaceLaunchers = SpaceLaunchers.shared
    @ObservedObject var updateOverlay = AppUpdateOverlayState.shared

    var isDark: Bool { colorScheme == .dark }
    var palette: ShieldPalette { ShieldPalette(isDark: isDark) }

    var canvasBg: Color { palette.canvasBg }
    var sidebarBg: Color { palette.sidebarBg }
    var titaniumAccent: Color { palette.titaniumAccent }
    var safeGreen: Color { palette.safeGreen }
    var dangerRed: Color { palette.dangerRed }
    var warnAmber: Color { palette.warnAmber }
    var accentColor: Color {
        if vm.snapshot.isSafe { return safeGreen }
        if vm.isShowingCalmNetworkTransition { return vm.networkPhase == .settling ? titaniumAccent : warnAmber }
        if vm.snapshot.regionBanned || vm.snapshot.desktopUnprotected || vm.snapshot.hasUnprotectedCLI
            || (vm.snapshot.isConfirmedIPDrift && vm.snapshot.anyClaudeRunning) {
            return dangerRed
        }
        return warnAmber
    }
    var cardSurface: Color { palette.cardSurface }
    var cardBorder: Color { palette.cardBorder }
    var cardShadow: Color { palette.cardShadow }
    var dividerColor: Color { palette.dividerColor }
    var inkPrimary: Color { palette.inkPrimary }
    var labelColor: Color { palette.labelColor }
    var subtleLabelColor: Color { palette.subtleLabelColor }

    func purityColor(_ score: Int) -> Color {
        ShieldMetricsStyle.purityColor(score, safe: safeGreen, warn: warnAmber, danger: dangerRed)
    }

    func latencyColor(_ ms: Int) -> Color {
        ShieldMetricsStyle.latencyColor(ms, safe: safeGreen, warn: warnAmber, danger: dangerRed)
    }

    func apiLatencyColor(_ ms: Int, jitter: Int?) -> Color {
        ShieldMetricsStyle.apiLatencyColor(ms, jitter: jitter, safe: safeGreen, warn: warnAmber, danger: dangerRed)
    }

    var body: some View {
        Group {
            if state.showOnboarding {
                OnboardingWizardView(
                    state: state,
                    vm: vm,
                    onFinishToConsole: {
                        withAnimation(ShieldMotion.modalEase) {
                            state.showOnboarding = false
                            state.isFirstRun = false
                            nav.selectedSection = .radar
                        }
                        onApplied()
                    },
                    onLaunchClaude: onLaunchClaude
                )
            } else {
                ZStack {
                    HStack(spacing: 0) {
                        sidebarColumn
                            .frame(width: 236)

                        Rectangle()
                            .fill(dividerColor)
                            .frame(width: 1)

                        mainCanvasColumn
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }

                    if phoneCheckOpen.value {
                        PhoneCheckSheet(palette: palette) {
                            withAnimation(ShieldMotion.modalEase) { phoneCheckOpen.value = false }
                        }
                        .transition(.opacity)
                        .zIndex(20)
                    }

                    if let editorMode = spaceEditorMode.value {
                        SpaceEditorSheet(
                            mode: editorMode,
                            vm: vm,
                            nodeSwitcher: nodeSwitcher,
                            palette: palette
                        ) {
                            withAnimation(ShieldMotion.modalEase) { spaceEditorMode.value = nil }
                        }
                        .transition(.opacity)
                        .zIndex(21)
                    }

                    if let promoLevel = promotionRoadLevel.value {
                        GuardianPromotionSheet(
                            snapshot: events.boardSnapshot,
                            serialText: serialStore.formattedSerial,
                            holderLabel: vm.profileStore?.activeProfile?.name ?? "主力身份",
                            initialLevel: promoLevel,
                            palette: palette
                        ) {
                            withAnimation(ShieldMotion.modalEase) { promotionRoadLevel.value = nil }
                        }
                        .transition(.opacity)
                        .zIndex(22)
                    }

                    if let purifyTarget = purifyingProfile.value {
                        SpacePurifySheet(
                            profile: purifyTarget,
                            vm: vm,
                            nodeSwitcher: nodeSwitcher,
                            palette: palette
                        ) {
                            withAnimation(ShieldMotion.modalEase) { purifyingProfile.value = nil }
                        }
                        .transition(.opacity)
                        .zIndex(23)
                    }

                    if updateOverlay.isPresented {
                        AppUpdateView(vm: vm, palette: palette) {
                            updateOverlay.dismiss()
                        }
                        .transition(.opacity)
                        .zIndex(25)
                    }
                }
            }
        }
        .background(canvasBg.ignoresSafeArea())
        .frame(minWidth: 820, maxWidth: .infinity, minHeight: 580, maxHeight: .infinity)
        .onAppear {
            if state.isFirstRun || state.expectedIP.isEmpty {
                state.runAutoDetect()
            }
            if nav.selectedSection == .purity && (vm.purity == nil || vm.purity?.needsRecoveryRefresh(against: vm.snapshot) == true) {
                vm.refreshPurity(silent: true)
            }
            vm.refreshProtectionStatus()
        }
        .onChange(of: nav.selectedSection) { newSection in
            if newSection == .purity && (vm.purity == nil || vm.purity?.needsRecoveryRefresh(against: vm.snapshot) == true) {
                vm.refreshPurity(silent: true)
            }
            if newSection == .spaces {
                vm.refreshProtectionStatus()
                nodeSwitcher.refreshSelectorGroups()
            }
            if newSection == .browser || newSection == .radar || newSection == .settings {
                vm.refreshProtectionStatus()
            }
        }
    }

    // MARK: - Sidebar

    private var sidebarColumn: some View {
        ZStack {
            sidebarBg.ignoresSafeArea()

            VStack(alignment: .leading, spacing: 16) {
                // Brand Identity — aligned on H1 baseline (y: 34..78, height 44) with right topBarHeader
                HStack(spacing: 11) {
                    ShieldStatusBadge(
                        isSafe: vm.snapshot.isSafe || state.setupReport != nil,
                        accentColor: vm.snapshot.isSafe ? safeGreen : (state.isFirstRun ? titaniumAccent : dangerRed),
                        isDark: isDark,
                        isActive: vm.isDashboardVisible
                    )
                    .scaleEffect(0.92)
                    .frame(width: 42, height: 42)

                    VStack(alignment: .leading, spacing: 2) {
                        Text("Claude Shield")
                            .font(.system(size: 15.5, weight: .bold, design: .rounded))
                            .foregroundColor(inkPrimary)
                        Text(AppReleaseConfig.shortDisplayVersion)
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .foregroundColor(subtleLabelColor)
                    }
                    Spacer(minLength: 0)
                }
                .frame(height: 44)
                .padding(.top, 34)
                .padding(.horizontal, 16)

                // Navigation Items — starts on H2 baseline matching right content top
                VStack(spacing: 5) {
                    ForEach(ShieldDashboardSection.primarySections) { section in
                        sidebarNavButton(section)
                    }

                    Rectangle()
                        .fill(dividerColor)
                        .frame(height: 1)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)

                    ForEach(ShieldDashboardSection.utilitySections) { section in
                        sidebarNavButton(section)
                    }
                }
                .padding(.horizontal, 12)

                Spacer(minLength: 10)

                VStack(alignment: .leading, spacing: 11) {
                    Rectangle()
                        .fill(dividerColor)
                        .frame(height: 1)

                    // Quick Space Switcher (machined card in sidebar footer: switch spaces or create new)
                    if let store = vm.profileStore, let active = store.activeProfile {
                        ShieldSpaceSwitcherButton(
                            active: active,
                            profiles: store.profiles,
                            verifiedAt: spaceTransition.verifiedAt,
                            isSwitching: spaceTransition.isBusy,
                            style: .sidebarCard,
                            palette: palette,
                            onSwitch: { prof in
                                if prof.id != active.id { vm.switchProfile(id: prof.id) }
                            },
                            onCreateSpace: { beginNewIdentity() },
                            onManageSpaces: {
                                withAnimation(ShieldMotion.snappySpring) { nav.selectedSection = .spaces }
                            }
                        )
                    }

                    VStack(alignment: .leading, spacing: 4.5) {
                        HStack(spacing: 6) {
                            PulsingOpacityView(
                                isActive: vm.isDashboardVisible,
                                duration: 2.2,
                                minOpacity: 0.42,
                                maxOpacity: 1.0
                            ) {
                                Circle().fill(accentColor)
                            }
                            .frame(width: 7, height: 7)

                            Text(vm.snapshot.isSafe ? "静默守护中" : "需要关注")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(accentColor)

                            Spacer(minLength: 4)

                            Text("\(vm.snapshot.defenseScore)/8")
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .foregroundColor(subtleLabelColor)
                        }

                        HStack(spacing: 6) {
                            Text(vm.snapshot.expected_ip)
                                .font(.system(size: 12.5, weight: .semibold, design: .monospaced))
                                .foregroundColor(inkPrimary.opacity(0.84))
                                .lineLimit(1)
                                .minimumScaleFactor(0.85)

                            Spacer(minLength: 4)

                            Text(vm.snapshot.region_short)
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .foregroundColor(subtleLabelColor)
                        }
                    }
                    .padding(.horizontal, 4)

                    Button(action: onLaunchClaude) {
                        HStack(spacing: 6.5) {
                            if vm.isCheckingLaunch {
                                ProgressView()
                                    .controlSize(.mini)
                                    .scaleEffect(0.78)
                            } else {
                                Image(systemName: vm.snapshot.desktopRunning ? "macwindow.on.rectangle" : "play.fill")
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(accentColor)
                            }
                            Text(
                                vm.isCheckingLaunch
                                    ? "正在检测出口…"
                                    : (vm.snapshot.desktopRunning ? "切回 Claude 桌面版" : "安全启动 Claude")
                            )
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)
                        }
                        .frame(maxWidth: .infinity)
                        .frame(height: 36)
                        .background(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .fill(launchHover.value ? palette.cardSurfaceHover : cardSurface)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .strokeBorder(
                                    launchHover.value
                                        ? AnyShapeStyle(accentColor.opacity(isDark ? 0.36 : 0.28))
                                        : AnyShapeStyle(palette.cardSpecularBorder),
                                    lineWidth: 0.8
                                )
                        )
                        .shadow(
                            color: launchHover.value ? accentColor.opacity(isDark ? 0.14 : 0.09) : cardShadow,
                            radius: launchHover.value ? 7 : 5,
                            y: 1.5
                        )
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                    .animation(.easeOut(duration: 0.14), value: launchHover.value)
                    .onHover { launchHover.value = $0 }
                    .disabled(vm.isCheckingLaunch)
                }
                .padding(.horizontal, 14)
                .padding(.bottom, 18)
            }
        }
    }

    private func sidebarNavButton(_ section: ShieldDashboardSection) -> some View {
        DashboardSidebarNavButton(
            section: section,
            active: nav.selectedSection == section,
            purityScore: section == .purity ? vm.purity?.purity_score : nil,
            purityColor: vm.purity.map { purityColor($0.purity_score) },
            aegisRunning: section == .browser && (vm.aegisStatus?.running == true),
            profileCount: section == .spaces ? (vm.profileStore?.profiles.count ?? 0) : 0,
            settingsBadgeColor: section == .settings
                ? (vm.availableUpdate != nil ? titaniumAccent : ((vm.pfStatus != nil && !(vm.pfStatus?.active ?? true)) ? warnAmber : nil))
                : nil,
            palette: palette,
            namespace: navNamespace
        ) {
            if nav.selectedSection != section {
                ShieldSoundEngine.shared.play(.softTap)
            }
            if section == .browser {
                vm.refreshAegisStatus()
            }
            withAnimation(ShieldMotion.snappySpring) {
                nav.selectedSection = section
            }
        }
    }

    // MARK: - Main Canvas

    private var mainCanvasColumn: some View {
        ZStack(alignment: .bottom) {
            canvasBg.ignoresSafeArea()

            VStack(spacing: 0) {
                palette.topAtmosphereGlow(isSafe: vm.snapshot.isSafe)
                    .frame(height: 160)
                Spacer()
            }
            .allowsHitTesting(false)
            .ignoresSafeArea()

            VStack(spacing: 0) {
                topBarHeader

                GeometryReader { geo in
                    let contentWidth = max(480, geo.size.width - 48)
                    let useThreeMatrixCols = contentWidth >= 560

                    ShieldConsoleScroll {
                        VStack(alignment: .leading, spacing: 14) {
                            if shouldShowSettingsUpdateCard && nav.selectedSection != .settings {
                                settingsUpdateCard
                            }

                            if let pf = vm.pfStatus, !pf.active, !vm.dismissedPfReminder, !state.isFirstRun, nav.selectedSection != .settings {
                                ShieldAnnouncementBanner(
                                    icon: "network.badge.shield.half.filled",
                                    title: pf.hasAnySystemArtifact ? "系统级防泄露本次开机未生效" : "建议开启系统级防泄露",
                                    detail: pf.hasAnySystemArtifact
                                        ? "规则配置存在但内核未验证，点击一键重新激活"
                                        : "在 macOS 防火墙层阻断 IPv6 / QUIC / WebRTC 旁路",
                                    tone: .warn,
                                    actionTitle: pf.hasAnySystemArtifact ? "重新激活" : "一键开启",
                                    isBusy: vm.isTogglingPf,
                                    palette: palette,
                                    onAction: { vm.togglePfGuard(enable: true) },
                                    onDismiss: { vm.dismissedPfReminder = true }
                                )
                            }

                            switch nav.selectedSection {
                            case .radar:
                                radarSectionContent(useThreeMatrixCols: useThreeMatrixCols)
                            case .spaces:
                                spacesSectionContent
                            case .browser:
                                browserSectionContent(wide: useThreeMatrixCols)
                            case .purity:
                                puritySectionContent(wide: useThreeMatrixCols)
                            case .events:
                                DashboardEventsSection(
                                    store: events,
                                    palette: palette,
                                    wide: useThreeMatrixCols,
                                    gateState: LiveGateState(status: vm.gateStatus),
                                    profiles: vm.profileStore?.profiles ?? [],
                                    activeProfileName: vm.profileStore?.activeProfile?.name ?? "主力身份",
                                    proxyPort: vm.snapshot.proxy_port,
                                    isVisible: vm.isDashboardVisible,
                                    onOpenPromotionRoad: { level in
                                        withAnimation(ShieldMotion.modalEase) {
                                            promotionRoadLevel.value = level
                                        }
                                    }
                                )
                            case .settings:
                                settingsSectionContent(onUninstall: onUninstall)
                            }
                        }
                        .padding(.horizontal, 24)
                        .padding(.top, 0)
                        .padding(.bottom, 18)
                        .frame(maxWidth: 1040, alignment: .leading)
                        .frame(maxWidth: .infinity, alignment: .center)
                    }
                }
            }

            if let toast = vm.toastMessage {
                let isWarn = toast.contains("失败") || toast.contains("异常") || toast.contains("取消") || toast.contains("仍为") || toast.contains("暂未")
                ShieldToastBanner(
                    message: toast,
                    tone: isWarn ? .warn : .good,
                    palette: palette
                )
                .padding(.bottom, 18)
                .transition(.opacity.combined(with: .scale(scale: 0.94)))
            }
        }
        .animation(ShieldMotion.modalEase, value: vm.toastMessage)
    }

    private var topBarHeader: some View {
        HStack(alignment: .center, spacing: 12) {
            HStack(spacing: 8) {
                Text(state.isFirstRun && nav.selectedSection == .settings ? "欢迎使用 Claude Shield" : nav.selectedSection.title)
                    .font(.system(size: 20, weight: .bold, design: .rounded))
                    .foregroundColor(inkPrimary)

                if !vm.snapshot.isSafe {
                    let chipText: String = {
                        if vm.isShowingCalmNetworkTransition {
                            return vm.networkPhase == .offline ? "未联网" : "切换网络中"
                        }
                        if vm.snapshot.regionBanned { return "地区受限" }
                        if !vm.snapshot.anyClaudeRunning && vm.snapshot.defenses.isGateRunning && vm.snapshot.defenses.gateModeValue != "open" {
                            return "已静默暂停"
                        }
                        return "出口异常"
                    }()
                    let chipTone: ShieldTone = {
                        if vm.isShowingCalmNetworkTransition {
                            return vm.networkPhase == .settling ? .info : .warn
                        }
                        return accentColor == dangerRed ? .danger : .warn
                    }()
                    ShieldChip(
                        text: chipText,
                        tone: chipTone,
                        palette: palette
                    )
                }

                if nav.selectedSection == .settings && !state.isFirstRun {
                    updateCheckPill
                }
            }

            Spacer(minLength: 12)

            HStack(spacing: 8) {
                // Speed test only on the radar (the page that shows latency); other pages have their own actions.
                if nav.selectedSection == .radar {
                    ShieldSecondaryButton(
                        title: vm.isRefreshing ? "测速中" : "重新测速",
                        icon: "arrow.clockwise",
                        isLoading: vm.isRefreshing,
                        height: 32,
                        palette: palette
                    ) {
                        vm.refresh(force: true, mode: .full, userInitiated: true)
                    }
                    .help("重新检测代理出口、全局出口与 Claude API 响应延迟")
                } else if nav.selectedSection == .spaces {
                    ShieldPrimaryButton(
                        title: "新建空间",
                        icon: "plus",
                        height: 32,
                        palette: palette
                    ) {
                        beginNewIdentity()
                    }
                    .help("新建独立 Claude 身份空间")
                }

                Button(action: onHideToMenuBar) {
                    HStack(spacing: 5.5) {
                        Image(systemName: "menubar.arrow.up.rectangle")
                            .font(.system(size: 11.5, weight: .medium))
                        Text("收至状态栏")
                            .font(ShieldType.captionSemibold)
                    }
                    .foregroundColor(hideBarHover.value ? titaniumAccent : inkPrimary.opacity(0.84))
                    .padding(.horizontal, 12.5)
                    .frame(height: 32)
                    .background(
                        RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(
                            hideBarHover.value ? titaniumAccent.opacity(isDark ? 0.16 : 0.09) : cardSurface
                        )
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(
                            hideBarHover.value ? titaniumAccent.opacity(0.32) : cardBorder,
                            lineWidth: 0.8
                        )
                    )
                }
                .buttonStyle(ShieldTonalPressStyle())
                .animation(ShieldMotion.hoverEase, value: hideBarHover.value)
                .onHover { hideBarHover.value = $0 }
                .help("隐藏控制台至顶部状态栏继续后台守护（⌘W）")
            }
        }
        .frame(height: 44)
        .padding(.horizontal, 24)
        .padding(.top, 34)
        .padding(.bottom, 16)
    }

    private var updateCheckPill: some View {
        let isUpdatingBusy: Bool = {
            switch vm.updatePhase {
            case .downloading, .installing: return true
            default: return false
            }
        }()
        let isChecking: Bool = {
            if case .checking = vm.updatePhase { return true }
            return false
        }()
        return Button(action: {
            if isUpdatingBusy {
                AppUpdateOverlayState.shared.present()
            } else if let info = vm.availableUpdate, !vm.updatePhase.isBusy {
                vm.performUpdate(info)
            } else {
                vm.checkForUpdates(manual: true)
            }
        }) {
            HStack(spacing: 4.5) {
                if vm.updatePhase.isBusy {
                    ProgressView().controlSize(.mini).scaleEffect(0.72)
                } else if case .upToDate = vm.updatePhase {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 11, weight: .semibold))
                } else if vm.availableUpdate != nil {
                    Image(systemName: "arrow.down.circle.fill")
                        .font(.system(size: 11, weight: .semibold))
                } else {
                    Image(systemName: "arrow.triangle.2.circlepath")
                        .font(.system(size: 11, weight: .semibold))
                }
                Text(updatePillLabel)
                    .font(ShieldType.caption2Semibold)
            }
            .foregroundColor(updatePillForeground)
            .padding(.horizontal, 9)
            .frame(height: 24)
            .background(Capsule().fill(updatePillBackground))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .animation(ShieldMotion.hoverEase, value: updateHover.value)
        .onHover { updateHover.value = $0 }
        .disabled(isChecking)
        .help(isUpdatingBusy ? "点击查看实时更新进度" : "检查并安装最新正式版")
    }
}

private struct DashboardSidebarNavButton: View {
    let section: ShieldDashboardSection
    let active: Bool
    let purityScore: Int?
    let purityColor: Color?
    let aegisRunning: Bool
    let profileCount: Int
    let settingsBadgeColor: Color?
    let palette: ShieldPalette
    let namespace: Namespace.ID
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                RoundedRectangle(cornerRadius: 2, style: .continuous)
                    .fill(active ? palette.safeGreen : Color.clear)
                    .frame(width: 3, height: 18)

                Image(systemName: section.icon)
                    .font(.system(size: 14.5, weight: active ? .semibold : .medium))
                    .foregroundColor(active ? palette.inkPrimary : palette.labelColor)
                    .frame(width: 20, alignment: .center)

                Text(section.title)
                    .font(.system(size: 13.5, weight: active ? .semibold : .medium))
                    .foregroundColor(active ? palette.inkPrimary : palette.inkPrimary.opacity(hover.value ? 0.94 : 0.78))
                    .lineLimit(1)

                Spacer(minLength: 4)

                if let score = purityScore, let pc = purityColor {
                    Text("\(score)")
                        .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                        .foregroundColor(pc)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(pc.opacity(palette.isDark ? 0.18 : 0.10)))
                } else if aegisRunning {
                    Circle().fill(palette.safeGreen).frame(width: 7, height: 7)
                } else if profileCount > 1 {
                    Text("\(profileCount)")
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                        .foregroundColor(palette.labelColor)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(palette.recessedTray))
                } else if let badgeColor = settingsBadgeColor {
                    Circle().fill(badgeColor).frame(width: 7, height: 7)
                }
            }
            .padding(.leading, 8)
            .padding(.trailing, 12)
            .padding(.vertical, 10)
            .contentShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            .background(
                ZStack {
                    if active {
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(palette.cardSurface)
                            .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.85))
                            .shadow(color: palette.cardShadow, radius: 4, y: 1)
                            .matchedGeometryEffect(id: "dashboardNavPill", in: namespace)
                    } else if hover.value {
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(palette.isDark ? Color.white.opacity(0.05) : Color.black.opacity(0.035))
                    }
                }
            )
        }
        .buttonStyle(.plain)
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
