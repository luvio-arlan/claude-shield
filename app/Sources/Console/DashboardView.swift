import SwiftUI

// MARK: - Studio Console Shell (Sidebar + Main Canvas Chrome)

struct ShieldDashboardView: View {
    @ObservedObject var nav: ShieldDashboardNavState
    @ObservedObject var state: SetupWizardState
    @ObservedObject var vm: ShieldViewModel
    @ObservedObject var events = ShieldEventsStore.shared
    @ObservedObject var nodeSwitcher = MihomoNodeSwitcher.shared
    @ObservedObject var soundEngine = ShieldSoundEngine.shared
    @ObservedObject var glass = ShieldGlassAppearance.shared
    let onHideToMenuBar: () -> Void
    let onToggleWindowZoom: () -> Void
    let onLaunchClaude: () -> Void
    let onUninstall: () -> Void
    let onApplied: () -> Void

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Namespace private var navNamespace
    @StateObject var updateHover = LocalState(false)
    @StateObject private var launchHover = LocalState(false)
    @StateObject var showPfRules = LocalState(false)
    @StateObject var phoneCheckOpen = LocalState(false)
    @StateObject var purityFilter = LocalState<String>("all")
    @StateObject var purifyingProfile = LocalState<IdentityProfileModel?>(nil)
    @StateObject var confirmingDeleteProfileID = LocalState<String?>(nil)
    @ObservedObject var spaceTransition = SpaceTransition.shared
    @ObservedObject var updateOverlay = AppUpdateOverlayState.shared

    func syncModalShortcutBlock() {
        nav.isAnyModalOpen = phoneCheckOpen.value
            || nav.editorMode != nil
            || purifyingProfile.value != nil
            || updateOverlay.isPresented
            || state.showOnboarding
    }

    var isDark: Bool { colorScheme == .dark }
    var palette: ShieldPalette { glass.palette(isDark: isDark, reduceTransparency: reduceTransparency) }

    var canvasBg: Color { palette.canvasBg }
    var sidebarBg: Color { palette.sidebarBg }
    var titaniumAccent: Color { palette.titaniumAccent }
    var safeGreen: Color { palette.safeGreen }
    var dangerRed: Color { palette.dangerRed }
    var warnAmber: Color { palette.warnAmber }
    var accentColor: Color { vm.statusPresentation.accentColor(in: palette) }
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
                            .frame(width: 224)

                        if !palette.isGlassActive || reduceTransparency {
                            Rectangle()
                                .fill(dividerColor)
                                .frame(width: 1)
                        }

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

                    if let editorMode = nav.editorMode {
                        SpaceEditorSheet(
                            mode: editorMode,
                            vm: vm,
                            nodeSwitcher: nodeSwitcher,
                            palette: palette
                        ) {
                            withAnimation(ShieldMotion.modalEase) { nav.editorMode = nil }
                        }
                        .transition(.opacity)
                        .zIndex(21)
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
        .background(
            ShieldGlassSurfaceBackground(
                role: .consoleCanvas,
                palette: palette,
                accentGlow: palette.topAtmosphereGlow(isSafe: vm.showsSafe),
                glowHeight: 168
            )
            .ignoresSafeArea()
        )
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onChange(of: phoneCheckOpen.value) { _ in syncModalShortcutBlock() }
        .onChange(of: nav.editorMode != nil) { _ in syncModalShortcutBlock() }
        .onChange(of: purifyingProfile.value != nil) { _ in syncModalShortcutBlock() }
        .onChange(of: updateOverlay.isPresented) { _ in syncModalShortcutBlock() }
        .onChange(of: state.showOnboarding) { _ in syncModalShortcutBlock() }
        .onAppear {
            syncModalShortcutBlock()
            if nav.selectedSection == .purity && (vm.purity == nil || vm.purity?.needsRecoveryRefresh(against: vm.snapshot) == true) {
                vm.refreshPurity(silent: true)
            }
            if nav.selectedSection == .spaces {
                nodeSwitcher.refreshSelectorGroups()
            }
            vm.checkForUpdatesIfStale()
            if nav.selectedSection == .settings {
                vm.refreshPatrolPermissionStatus()
            }
            vm.refreshProtectionStatus()
        }
        .onChange(of: vm.snapshot.defenses) { _ in
            state.syncFromSnapshot(vm.snapshot)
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
            if newSection == .gallery && !events.hasLoaded {
                events.refreshTimeline()
            }
            if newSection != .gallery {
                ShieldSoundEngine.shared.stopCardSound()
            }
            if newSection == .settings {
                vm.checkForUpdatesIfStale()
                vm.refreshPatrolPermissionStatus()
            }
        }
    }

    // The full-size hosting view has no safe-area inset. Keep the glass rim
    // below the native controls while aligning the brand and page heading.
    private let titleBarClearance: CGFloat = 36
    private let headingTop: CGFloat = 50
    // Align page titles with the brand name above the version line.
    private let headingLift: CGFloat = 8

    // MARK: - Sidebar

    private var sidebarColumn: some View {
        let isFloatingGlass = palette.isGlassActive && !reduceTransparency
        let sidebarShape = RoundedRectangle(cornerRadius: 16, style: .continuous)
        return ZStack {
            if !isFloatingGlass {
                ShieldGlassSurfaceBackground(role: .sidebar, palette: palette)
                    .ignoresSafeArea()
            }

            VStack(alignment: .leading, spacing: 16) {
                HStack(spacing: 11) {
                    let sidebarTone: ShieldTone = vm.showsSafe ? .good : (state.isFirstRun ? .info : vm.statusPresentation.tone)
                    ShieldStatusBadge(
                        isSafe: vm.showsSafe,
                        tone: sidebarTone,
                        accentColor: palette.color(for: sidebarTone),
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
                .padding(.top, isFloatingGlass ? headingTop - titleBarClearance : headingTop)
                .padding(.horizontal, 16)

                ViewThatFits(in: .vertical) {
                    sidebarLinks.fixedSize(horizontal: false, vertical: true)
                    ScrollView(.vertical) { sidebarLinks }
                }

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

                    let paused = vm.gateStatus?.mode == "paused" && !vm.snapshot.desktopRunning
                    let waiting = vm.isCheckingLaunch || (paused && vm.liveExit.manualCheckPending)
                    let canTap = !waiting && (!paused || vm.canManualVerifyGate)
                    Button {
                        ShieldHapticSound.play?(.primaryTap)
                        if paused { vm.verifyAndReopenGateNow() } else { onLaunchClaude() }
                    } label: {
                        HStack(spacing: 6.5) {
                            if waiting {
                                ProgressView()
                                    .controlSize(.mini)
                                    .scaleEffect(0.78)
                            } else {
                                Image(systemName: paused ? "pause.circle" : (vm.snapshot.desktopRunning ? "macwindow.on.rectangle" : "play.fill"))
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(accentColor)
                            }
                            Text(
                                waiting ? "正在检测出口…"
                                    : paused ? (vm.canManualVerifyGate ? "核验并恢复" : "连接已暂停")
                                    : (vm.snapshot.desktopRunning ? "切回 Claude" : "启动 Claude")
                            )
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)
                        }
                        .frame(maxWidth: .infinity)
                        .frame(height: 36)
                        .shieldLiquidGlass(
                            hovered: launchHover.value,
                            enabled: canTap,
                            radius: 11,
                            palette: palette
                        )
                        .contentShape(RoundedRectangle(cornerRadius: 11, style: .continuous))
                    }
                    .buttonStyle(ShieldLiquidPressStyle())
                    .onHover { h in withAnimation(ShieldGlass.hoverSpring) { launchHover.value = h } }
                    .disabled(!canTap)
                }
                .padding(.horizontal, 12)
                .padding(.bottom, isFloatingGlass ? 14 : 18)
            }
            .background(floatingSidebarGlassBackdrop(isFloatingGlass: isFloatingGlass, shape: sidebarShape))
            .clipShape(RoundedRectangle(cornerRadius: isFloatingGlass ? 16 : 0, style: .continuous))
            .overlay(
                Group {
                    if isFloatingGlass {
                        sidebarShape.strokeBorder(palette.cardGlassRim, lineWidth: 0.7)
                    }
                }
            )
            .padding(isFloatingGlass ? EdgeInsets(top: titleBarClearance, leading: 10, bottom: 10, trailing: 4) : EdgeInsets())
        }
    }

    private var sidebarLinks: some View {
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
    }

    @ViewBuilder
    private func floatingSidebarGlassBackdrop(isFloatingGlass: Bool, shape: RoundedRectangle) -> some View {
        if isFloatingGlass {
            if #available(macOS 26.0, *) {
                ZStack {
                    Color.clear
                        .glassEffect(.regular, in: shape)
                    shape.fill(palette.sidebarGlassWash)
                }
            } else {
                ZStack(alignment: .top) {
                    ShieldGlassSurfaceBackground(role: .sidebar, palette: palette)
                    shape.fill(palette.cardGlassSheen)
                }
            }
        }
    }

    private func sidebarNavButton(_ section: ShieldDashboardSection) -> some View {
        DashboardSidebarNavButton(
            section: section,
            active: nav.selectedSection == section,
            purityScore: section == .purity ? vm.freshPurity?.purity_score : nil,
            purityColor: vm.freshPurity.map { purityColor($0.purity_score) },
            aegisRunning: section == .browser && (vm.aegisStatus?.running == true),
            profileCount: section == .spaces ? (vm.profileStore?.profiles.count ?? 0) : 0,
            gallerySeal: section == .gallery && events.hasLoaded ? events.boardSnapshot.tier.edition.sealGlyph : nil,
            settingsBadgeColor: section == .settings
                ? (vm.availableUpdate != nil
                    ? titaniumAccent
                    : (((vm.pfStatus != nil && !(vm.pfStatus?.isVerified ?? true))
                        || (state.enableDailyPatrol && vm.patrolPermission.needsAttention)) ? warnAmber : nil))
                : nil,
            palette: palette,
            namespace: navNamespace
        ) {
            if nav.selectedSection != section {
                ShieldSoundEngine.shared.play(.softTap)
            }
            withAnimation(ShieldMotion.snappySpring) {
                nav.selectedSection = section
            }
        }
    }

    // MARK: - Main Canvas

    @ViewBuilder
    private var cityBackdrop: some View {
        if !reduceTransparency, !state.showOnboarding {
            let zone = vm.profileStore?.activeProfile?.target_tz ?? vm.snapshot.target_tz
            let scene = CityScene.background(forTimeZone: zone)
            if let image = CityPanorama.image(scene.index) ?? CityPanorama.image(0) {
                Image(decorative: image, scale: 2)
                    .resizable().interpolation(.high).scaledToFill()
                    .frame(width: 460, height: 150)
                    .clipped()
                    .mask(LinearGradient(colors: [.clear, .black, .black], startPoint: .leading, endPoint: .trailing))
                    .mask(LinearGradient(stops: [.init(color: .black, location: 0.5),
                                                .init(color: .clear, location: 1)],
                                         startPoint: .top, endPoint: .bottom))
                    .opacity(isDark ? 0.13 : 0.20)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
    }

    private var mainCanvasColumn: some View {
        ZStack(alignment: .bottom) {
            Color.clear.ignoresSafeArea()
                .overlay(alignment: .topTrailing) { cityBackdrop }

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

                            if let pf = vm.pfStatus, !pf.isVerified, !vm.dismissedPfReminder, !state.isFirstRun, nav.selectedSection != .settings {
                                ShieldAnnouncementBanner(
                                    icon: "network.badge.shield.half.filled",
                                    title: pf.hasAnySystemArtifact ? "系统级防泄露尚未验证" : "建议开启系统级防泄露",
                                    detail: pf.hasAnySystemArtifact
                                        ? pf.note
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
                                    wide: contentWidth >= 664,
                                    gateState: LiveGateState(status: vm.gateStatus),
                                    profiles: vm.profileStore?.profiles ?? [],
                                    isVisible: vm.isDashboardVisible,
                                    onOpenGallery: {
                                        withAnimation(ShieldMotion.snappySpring) {
                                            nav.selectedSection = .gallery
                                        }
                                    }
                                )
                            case .gallery:
                                DashboardGallerySection(
                                    store: events,
                                    holderLabel: vm.profileStore?.activeProfile?.name ?? "主力身份",
                                    wide: contentWidth >= 664,
                                    spacious: contentWidth >= 820,
                                    isModalBlocked: phoneCheckOpen.value
                                        || nav.editorMode != nil
                                        || purifyingProfile.value != nil
                                        || updateOverlay.isPresented
                                        || state.showOnboarding,
                                    palette: palette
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
                    .id(nav.selectedSection)
                }
            }

            toastOverlay
        }
    }

    private var toastOverlay: some View {
        Group {
            if let toast = vm.toastMessage {
                ShieldToastBanner(
                    message: toast,
                    tone: ShieldToastBanner.toastTone(for: toast),
                    palette: palette
                )
                .padding(.horizontal, 24)
                .padding(.bottom, 18)
                .zIndex(1)
                .transition(.opacity.combined(with: .scale(scale: 0.94)))
            }
        }
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: vm.toastMessage)
    }

    private var topBarHeader: some View {
        HStack(alignment: .center, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(state.isFirstRun && nav.selectedSection == .settings ? "欢迎使用 Claude Shield" : nav.selectedSection.title)
                    .font(.system(size: 22, weight: .bold, design: .rounded))
                    .lineLimit(1).minimumScaleFactor(0.85).layoutPriority(1)
                    .foregroundColor(inkPrimary)

                if nav.selectedSection != .radar && !vm.showsSafe {
                    let status = vm.statusPresentation
                    ShieldTitleBadge(
                        text: status.badge,
                        tone: status.tone,
                        dot: status.dot,
                        palette: palette
                    )
                }

                if nav.selectedSection == .settings && !state.isFirstRun {
                    updateCheckPill
                    if vm.showsSafe && vm.availableUpdate == nil && !vm.updatePhase.isBusy {
                        Text(vm.updateCadenceLabel)
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(subtleLabelColor.opacity(0.85))
                            .lineLimit(1)
                    }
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

                DashboardWindowZoomButton(
                    expanded: nav.isWindowExpanded,
                    palette: palette,
                    action: onToggleWindowZoom
                )

                ShieldSecondaryButton(
                    title: "收起",
                    icon: "menubar.arrow.up.rectangle",
                    height: 32,
                    palette: palette,
                    action: onHideToMenuBar
                )
                .help("收至菜单栏，继续后台防护（⌘W）")
                .accessibilityLabel("收至菜单栏")
            }
        }
        .frame(height: 44)
        .padding(.horizontal, 24)
        .padding(.top, headingTop - headingLift)
        .padding(.bottom, 16 + headingLift)
        .frame(maxWidth: 1040, alignment: .leading)
        .frame(maxWidth: .infinity, alignment: .center)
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
        .animation(reduceMotion ? nil : ShieldMotion.hoverEase, value: updateHover.value)
        .onHover { updateHover.value = $0 }
        .disabled(isChecking)
        .help(vm.updateCheckHelpText)
    }
}

private struct DashboardSidebarNavButton: View {
    let section: ShieldDashboardSection
    let active: Bool
    let purityScore: Int?
    let purityColor: Color?
    let aegisRunning: Bool
    let profileCount: Int
    let gallerySeal: String?
    let settingsBadgeColor: Color?
    let palette: ShieldPalette
    let namespace: Namespace.ID
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 0) {
                RoundedRectangle(cornerRadius: 2, style: .continuous)
                    .fill(active ? palette.claudeSpark : Color.clear)
                    .frame(width: 3, height: 18)
                    .padding(.trailing, 9)

                Image(systemName: section.icon)
                    .font(.system(size: 14.5, weight: active ? .semibold : .medium))
                    .foregroundColor(active ? palette.claudeSpark : palette.labelColor)
                    .frame(width: 20, alignment: .center)
                    .padding(.trailing, 9)

                Text(section.title)
                    .font(.system(size: 13.5, weight: active ? .semibold : .medium))
                    .foregroundColor(active || hover.value ? palette.inkPrimary : palette.labelColor)
                    .lineLimit(1)
                    .layoutPriority(1)

                Spacer(minLength: 4)

                ZStack {
                    if let score = purityScore, let pc = purityColor {
                        Text("\(score)")
                            .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                            .foregroundColor(pc)
                            .lineLimit(1)
                            .fixedSize()
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(pc.opacity(palette.isDark ? 0.18 : 0.10)))
                    } else if aegisRunning {
                        Circle().fill(palette.safeGreen).frame(width: 7, height: 7)
                    } else if profileCount > 1 {
                        Text("\(profileCount)")
                            .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                            .fixedSize()
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(palette.recessedTray))
                    } else if let seal = gallerySeal {
                        Text(seal)
                            .font(.custom("Songti SC", size: 11).weight(.bold))
                            .foregroundColor(palette.claudeSpark)
                            .frame(width: 20, height: 20)
                            .background(RoundedRectangle(cornerRadius: 5, style: .continuous).fill(palette.claudeSpark.opacity(palette.isDark ? 0.18 : 0.10)))
                    } else if let badgeColor = settingsBadgeColor {
                        Circle().fill(badgeColor).frame(width: 7, height: 7)
                    }
                }
                .frame(width: 38, alignment: .center)
            }
            .padding(.leading, 8)
            .padding(.trailing, 10)
            .frame(height: 42)
            .contentShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            .background(
                ZStack {
                    if active {
                        let pillShape = RoundedRectangle(cornerRadius: 10, style: .continuous)
                        ZStack(alignment: .top) {
                            pillShape
                                .fill(palette.cardSurface)
                                .shadow(color: palette.cardShadow, radius: 5, y: 1.5)
                            if palette.isGlassActive {
                                pillShape.fill(palette.cardGlassSheen)
                            }
                        }
                        .overlay(
                            pillShape.strokeBorder(
                                palette.isGlassActive ? AnyShapeStyle(palette.cardGlassRim) : AnyShapeStyle(palette.cardBorder),
                                lineWidth: 0.9
                            )
                        )
                        .matchedGeometryEffect(id: "dashboardNavPill", in: namespace)
                    } else if hover.value {
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(palette.glassHoverFill)
                    }
                }
            )
        }
        .buttonStyle(.plain)
        .help(section.caption)
        .accessibilityAddTraits(active ? .isSelected : [])
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}

private struct DashboardWindowZoomButton: View {
    let expanded: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button {
            ShieldHapticSound.play?(.softTap)
            action()
        } label: {
            Image(systemName: expanded ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundColor(hover.value ? palette.inkPrimary : palette.labelColor)
                .frame(width: 32, height: 32)
                .shieldLiquidGlass(hovered: hover.value, radius: ShieldRadius.control, palette: palette)
                .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldLiquidPressStyle())
        .onHover { h in withAnimation(ShieldGlass.hoverSpring) { hover.value = h } }
        .help(expanded ? "恢复默认比例（⌘0）" : "放大窗口（⌘+）")
    }
}
