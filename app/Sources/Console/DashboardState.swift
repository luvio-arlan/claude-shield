import Cocoa
import SwiftUI
import Network
import QuartzCore

// MARK: - Console Setup State & NSWindow Lifecycle Controller

extension SetupWizardState {
    func applyOnboarding(vm: ShieldViewModel) {
        guard !isApplying, validateNetworkStep() else { return }
        let ip = expectedIP.trimmingCharacters(in: .whitespacesAndNewlines)
        let tz = targetTZ.trimmingCharacters(in: .whitespacesAndNewlines)
        let port = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)) ?? 7897
        let appPath = Bundle.main.bundleURL.pathExtension == "app"
            ? Bundle.main.bundleURL.path
            : "/Applications/Claude Shield.app"
        guard !vm.spaceTransitionActive && !vm.isMutatingProfile else {
            errorMessage = "身份空间正在变更，请稍后再保存。"
            return
        }
        let wantPf = enableSystemPfGuard
        let form = SetupRequest(
            expected_ip: ip, proxy_port: port, target_tz: tz, hide_original: hideOriginal,
            enable_autostart: enableAutostart, enable_daily_patrol: enableDailyPatrol,
            app_bundle_path: appPath, profile_name: profileName.trimmingCharacters(in: .whitespacesAndNewlines),
            original: originalProfile
        )

        isApplying = true
        applyStage = 0
        errorMessage = nil
        pfActivationMessage = nil

        Task.detached(priority: .userInitiated) {
            let report = RustCoreBridge.runSetup(form)
            guard let report, report.ok else {
                await MainActor.run {
                    self.isApplying = false
                    self.applyStage = 0
                    self.errorMessage = report?.warnings.first ?? "本地防护部署失败，请检查权限后重试。"
                }
                return
            }

            await MainActor.run { self.applyStage = 1 }

            var pfMsg: String? = nil
            if wantPf {
                let pfRes = RustCoreBridge.togglePfGuardPrivileged(enable: true, proxyPort: port)
                pfMsg = pfRes.message
            } else {
                pfMsg = "保留现有防火墙设置"
            }

            await MainActor.run { self.applyStage = 2 }

            let finalPfMsg = pfMsg
            let freshPf = RustCoreBridge.fetchPfStatus()
            let freshProfiles = RustCoreBridge.fetchProfiles()
            let freshAegis = RustCoreBridge.fetchAegisStatus()

            await MainActor.run {
                self.isApplying = false
                self.isFirstRun = false
                self.setupReport = report
                self.expectedIP = report.expected_ip
                self.proxyPortText = String(report.proxy_port)
                self.targetTZ = report.target_tz
                self.pfActivatedOK = freshPf?.isVerified == true
                self.pfActivationMessage = finalPfMsg
                vm.pfStatus = freshPf
                if let freshProfiles { vm.profileStore = freshProfiles }
                if let freshAegis { vm.applyAegisStatus(freshAegis) }
                // A default browser change requires a separate, visible choice on the completion page.
                vm.refreshSystemURLRouterStatus()
                vm.ensureConfigWatchers()
                vm.scheduleRouteAudit()
                vm.refresh(force: true, mode: .full, resetPool: true)
                self.onboardingStep = 4
            }
        }
    }

    /// Instant-apply preference toggle from 「系统设置」 without hijacking the view or changing exit IP.
    func applyPreference(_ key: PreferenceRequest.Key, enabled: Bool, vm: ShieldViewModel, toast: String, onFailure: (() -> Void)? = nil) {
        guard !isSavingPreferences && !isApplying && !showOnboarding && !vm.spaceTransitionActive && !vm.isMutatingProfile else {
            onFailure?()
            return
        }
        guard let active = vm.profileStore?.activeProfile,
              Self.isValidIPAddress(active.expected_ip), !active.target_tz.isEmpty,
              (0...65535).contains(active.proxy_port) else {
            onFailure?()
            vm.showToast("当前空间尚未就绪，请在「身份空间」核对出口后重试")
            return
        }
        let form = PreferenceRequest(preference: key, enabled: enabled, original: active)
        isSavingPreferences = true
        Task.detached(priority: .userInitiated) {
            let report = RustCoreBridge.runSetup(form)
            await MainActor.run {
                self.isSavingPreferences = false
                if let report, report.ok {
                    vm.showToast(toast)
                    vm.refresh(force: true)
                    vm.refreshPatrolPermissionStatus()
                } else {
                    onFailure?()
                    vm.showToast(report?.warnings.first ?? "保存设置失败，请重试")
                }
            }
        }
    }
}

enum ShieldDashboardSection: String, CaseIterable, Identifiable {
    case radar
    case spaces
    case browser
    case purity
    case events
    case gallery
    case settings

    var id: String { rawValue }

    static let primarySections: [ShieldDashboardSection] = [.radar, .spaces, .browser]
    static let utilitySections: [ShieldDashboardSection] = [.purity, .events, .gallery, .settings]

    var title: String {
        switch self {
        case .radar: return "防护概览"
        case .spaces: return "身份空间"
        case .browser: return "隔离浏览器"
        case .purity: return "网络体检"
        case .events: return "防护记录"
        case .gallery: return "九景藏馆"
        case .settings: return "系统设置"
        }
    }

    var icon: String {
        switch self {
        case .radar: return "shield.lefthalf.filled"
        case .spaces: return "square.stack.3d.up"
        case .browser: return "globe"
        case .purity: return "sparkle.magnifyingglass"
        case .events: return "clock.arrow.circlepath"
        case .gallery: return "sparkles.rectangle.stack"
        case .settings: return "gearshape"
        }
    }

    var caption: String {
        switch self {
        case .radar: return "出口态势与延迟监测"
        case .spaces: return "多账号隔离与出口绑定"
        case .browser: return "固定身份 · 独立访问"
        case .purity: return "IP 纯净度与防泄露"
        case .events: return "防护趋势与事件分析"
        case .gallery: return "3D 守护身份卡与里程碑"
        case .settings: return "自动防护与系统防火墙"
        }
    }
}

@MainActor
final class ShieldDashboardNavState: ObservableObject {
    @Published var editorMode: SpaceEditorMode?
    @Published var selectedSection: ShieldDashboardSection = .radar
    @Published var isWindowExpanded: Bool = false
    var isAnyModalOpen: Bool = false
}

final class ShieldDashboardWindow: NSWindow {
    var suppressAutoFocusUntil: Date?
    var onZoomStep: ((Int) -> Void)?
    var onResetDefaultSize: (() -> Void)?
    var onQuit: (() -> Void)?
    var onCloseToMenuBar: (() -> Void)?
    var onSelectSection: ((ShieldDashboardSection) -> Void)?
    var onRefreshActive: (() -> Void)?

    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
    override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        if let until = suppressAutoFocusUntil, Date() < until,
           let r = responder, r is NSTextView || r is NSTextField {
            return super.makeFirstResponder(nil)
        }
        return super.makeFirstResponder(responder)
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
        if mods == .command {
            let sectionMap: [String: ShieldDashboardSection] = [
                "1": .radar, "2": .spaces, "3": .browser, "4": .purity,
                "5": .events, "6": .gallery, "7": .settings, ",": .settings
            ]
            if let sec = sectionMap[chars] {
                onSelectSection?(sec)
                return true
            }
            switch chars {
            case "q": onQuit?(); return true
            case "w": onCloseToMenuBar?(); return true
            case "r": onRefreshActive?(); return true
            case "=", "+": onZoomStep?(1); return true
            case "-": onZoomStep?(-1); return true
            case "0": onResetDefaultSize?(); return true
            default: break
            }
        } else if mods == [.command, .shift], chars == "+" || chars == "=" {
            onZoomStep?(1)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}

@MainActor
final class ShieldDashboardWindowController: NSObject, NSWindowDelegate {
    var onQuit: (() -> Void)?
    private var window: ShieldDashboardWindow?
    private var navState = ShieldDashboardNavState()
    private var wizardState: SetupWizardState?
    private weak var boundViewModel: ShieldViewModel?
    private var isHiding = false
    private var savedWindowFrame: NSRect?

    var currentSection: ShieldDashboardSection {
        navState.selectedSection
    }

    private func setDockVisible(_ visible: Bool) {
        let target: NSApplication.ActivationPolicy = visible ? .regular : .accessory
        if NSApp.activationPolicy() != target {
            NSApp.setActivationPolicy(target)
        }
    }

    func editProxyPort(viewModel: ShieldViewModel) {
        show(viewModel: viewModel, section: .spaces)
        if let profile = viewModel.profileStore?.activeProfile, navState.editorMode == nil {
            navState.editorMode = .editPort(profile)
        }
    }

    func show(viewModel: ShieldViewModel, section: ShieldDashboardSection = .radar, isFirstRun: Bool = false) {
        navState.selectedSection = section
        isHiding = false
        setDockVisible(true)
        viewModel.setDashboardVisible(true)

        if let existing = window, boundViewModel === viewModel {
            if isFirstRun {
                wizardState?.beginWizard(snapshot: viewModel.snapshot, profile: viewModel.profileStore?.activeProfile, firstRun: true)
            }
            wizardState?.syncFromSnapshot(viewModel.snapshot)
            existing.suppressAutoFocusUntil = Date().addingTimeInterval(0.18)
            if existing.isMiniaturized {
                existing.deminiaturize(nil)
                existing.makeKeyAndOrderFront(nil)
                NSApp.activate(ignoringOtherApps: true)
            } else if existing.isVisible {
                NSAnimationContext.runAnimationGroup { ctx in
                    ctx.duration = 0
                    existing.animator().alphaValue = 1.0
                }
                existing.alphaValue = 1.0
                existing.makeKeyAndOrderFront(nil)
                NSApp.activate(ignoringOtherApps: true)
            } else {
                presentSmoothly(existing)
            }
            return
        }

        let state = SetupWizardState(isFirstRun: isFirstRun, currentSnapshot: viewModel.snapshot)
        self.wizardState = state
        self.boundViewModel = viewModel

        let rootView = ShieldDashboardView(
            nav: navState,
            state: state,
            vm: viewModel,
            onHideToMenuBar: { [weak self] in
                self?.hideToMenuBar(animated: true)
            },
            onToggleWindowZoom: { [weak self] in
                self?.toggleWindowZoom()
            },
            onLaunchClaude: {
                viewModel.launchClaudeSafe()
            },
            onUninstall: { [weak self] in
                self?.hideToMenuBar(animated: false)
                viewModel.confirmAndUninstall()
            },
            onApplied: {
                viewModel.refresh(force: true, mode: .full, resetPool: true)
                viewModel.refreshPurity(silent: true)
            }
        )

        let screenFrame = (NSScreen.main ?? NSScreen.screens.first)?.visibleFrame
        let initialFrame: NSRect = {
            if let restored = savedWindowFrame {
                return ConsoleWindowGeometry.clampedRestoredFrame(restored, in: screenFrame)
            }
            return ConsoleWindowGeometry.defaultFrame(in: screenFrame)
        }()

        // Plain NSViewController + child NSHostingView avoids macOS 26+ NSHostingController resetting win.minSize to (0, 0).
        let containerVC = NSViewController()
        let container = NSView(frame: NSRect(origin: .zero, size: initialFrame.size))
        containerVC.view = container
        let hostingView = NSHostingView(rootView: rootView)
        hostingView.sizingOptions = []
        if #available(macOS 13.3, *) {
            hostingView.safeAreaRegions = []
        }
        hostingView.autoresizingMask = [.width, .height]
        hostingView.frame = container.bounds
        container.addSubview(hostingView)

        let win = ShieldDashboardWindow(
            contentRect: initialFrame,
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        win.title = "Claude Shield"
        win.titleVisibility = .hidden
        win.titlebarAppearsTransparent = true
        win.titlebarSeparatorStyle = .none
        win.isOpaque = false
        win.backgroundColor = .clear
        win.isMovableByWindowBackground = true
        win.isReleasedWhenClosed = false
        win.level = .normal
        win.collectionBehavior = [.fullScreenPrimary, .managed]
        win.contentViewController = containerVC
        win.delegate = self
        win.onZoomStep = { [weak self] in self?.stepWindowScale(delta: $0) }
        win.onResetDefaultSize = { [weak self] in self?.resetWindowToDefaultSize() }
        win.onQuit = onQuit
        win.onCloseToMenuBar = { [weak self] in
            guard let self, !self.navState.isAnyModalOpen else { return }
            self.hideToMenuBar(animated: true)
        }
        win.onSelectSection = { [weak self] sec in
            guard let self, self.wizardState?.showOnboarding != true, !self.navState.isAnyModalOpen else { return }
            withAnimation(ShieldMotion.snappySpring) { self.navState.selectedSection = sec }
        }
        win.onRefreshActive = { [weak self] in
            guard let self, let vm = self.boundViewModel, self.wizardState?.showOnboarding != true, !self.navState.isAnyModalOpen else { return }
            switch self.navState.selectedSection {
            case .radar: vm.refresh(force: true, mode: .full, userInitiated: true)
            case .purity: vm.runFullCheckup()
            case .spaces: vm.refreshProtectionStatus(); MihomoNodeSwitcher.shared.refreshSelectorGroups()
            case .events, .gallery: ShieldEventsStore.shared.refreshTimeline()
            case .browser, .settings: vm.refreshProtectionStatus()
            }
        }
        win.suppressAutoFocusUntil = Date().addingTimeInterval(0.24)
        applyProportionalConstraints(to: win, visibleFrame: screenFrame)
        win.setFrame(initialFrame, display: false)
        if savedWindowFrame == nil && screenFrame == nil {
            win.center()
        }
        win.contentView?.layoutSubtreeIfNeeded()

        self.window = win
        syncExpandedState(for: win)
        presentSmoothly(win)
    }

    private func applyProportionalConstraints(to win: NSWindow, visibleFrame: NSRect?) {
        let minS = ConsoleWindowGeometry.effectiveMinSize(for: visibleFrame)
        win.minSize = minS
        if !win.styleMask.contains(.fullScreen) {
            win.aspectRatio = ConsoleWindowGeometry.aspectSize
        }
    }

    private func syncExpandedState(for win: NSWindow) {
        let expanded = ConsoleWindowGeometry.isExpanded(
            win.frame,
            isFullScreen: win.styleMask.contains(.fullScreen),
            visibleFrame: win.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        )
        if navState.isWindowExpanded != expanded {
            navState.isWindowExpanded = expanded
        }
    }

    private func animateWindow(to frame: NSRect, on win: NSWindow) {
        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        win.setFrame(frame, display: true, animate: !reduceMotion)
        if !win.styleMask.contains(.fullScreen) {
            savedWindowFrame = win.frame
        }
        syncExpandedState(for: win)
    }

    func toggleWindowZoom() {
        guard let win = window else { return }
        if win.styleMask.contains(.fullScreen) {
            win.toggleFullScreen(nil)
            return
        }
        let vf = win.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        let defFrame = ConsoleWindowGeometry.defaultFrame(in: vf)
        if ConsoleWindowGeometry.isExpanded(win.frame, isFullScreen: false, visibleFrame: vf) {
            animateWindow(to: defFrame, on: win)
            return
        }
        if let vf {
            let enlarged = ConsoleWindowGeometry.enlargedStandardFrame(in: vf)
            if enlarged.width > win.frame.width + 40 {
                animateWindow(to: enlarged, on: win)
            } else {
                win.toggleFullScreen(nil)
            }
        } else {
            win.toggleFullScreen(nil)
        }
    }

    func stepWindowScale(delta: Int) {
        guard let win = window, !win.styleMask.contains(.fullScreen) else { return }
        let vf = win.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        let nextSize = ConsoleWindowGeometry.steppedSize(from: win.frame.size, delta: delta, visibleFrame: vf)
        guard abs(nextSize.width - win.frame.width) >= 1 else { return }
        let target = ConsoleWindowGeometry.clampedRestoredFrame(
            NSRect(
                x: win.frame.midX - nextSize.width / 2,
                y: win.frame.midY - nextSize.height / 2,
                width: nextSize.width,
                height: nextSize.height
            ),
            in: vf
        )
        animateWindow(to: target, on: win)
    }

    func resetWindowToDefaultSize() {
        guard let win = window else { return }
        if win.styleMask.contains(.fullScreen) {
            win.toggleFullScreen(nil)
            return
        }
        let vf = win.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        animateWindow(to: ConsoleWindowGeometry.defaultFrame(in: vf), on: win)
    }

    private func releaseHiddenWindow(_ win: ShieldDashboardWindow) {
        if !win.styleMask.contains(.fullScreen) {
            savedWindowFrame = win.frame
        }
        win.orderOut(nil)
        win.alphaValue = 1.0
        win.delegate = nil
        win.contentViewController = nil
        if self.window === win {
            navState.editorMode = nil
            self.window = nil
        }
        self.wizardState = nil
        boundViewModel?.setDashboardVisible(false)
        ShieldSoundEngine.shared.stopCardSound()
        ShieldSoundEngine.shared.purgeCache()
        GuardianArtworkCache.purge()
        setDockVisible(false)
    }

    func hideToMenuBar(animated: Bool = true, completion: (() -> Void)? = nil) {
        guard let win = window, win.isVisible || win.isMiniaturized else {
            boundViewModel?.setDashboardVisible(false)
            setDockVisible(false)
            completion?()
            return
        }
        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        if win.isMiniaturized || !animated || reduceMotion {
            isHiding = false
            releaseHiddenWindow(win)
            completion?()
            return
        }
        guard !isHiding else { return }

        isHiding = true
        NSAnimationContext.runAnimationGroup({ ctx in
            ctx.duration = 0.14
            ctx.timingFunction = CAMediaTimingFunction(controlPoints: 0.4, 0.0, 1.0, 1.0)
            win.animator().alphaValue = 0.0
        }, completionHandler: { [weak self, weak win] in
            Task { @MainActor [weak self, weak win] in
                guard let self, let win else {
                    completion?()
                    return
                }
                guard self.isHiding else {
                    win.alphaValue = 1.0
                    completion?()
                    return
                }
                self.isHiding = false
                self.releaseHiddenWindow(win)
                completion?()
            }
        })
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        hideToMenuBar(animated: true)
        return false
    }

    func windowWillResize(_ sender: NSWindow, to frameSize: NSSize) -> NSSize {
        guard sender === window, !sender.styleMask.contains(.fullScreen) else { return frameSize }
        let vf = sender.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        let minS = ConsoleWindowGeometry.effectiveMinSize(for: vf)
        return ConsoleWindowGeometry.clampedResize(frameSize, current: sender.frame.size, minSize: minS, visibleFrame: vf)
    }

    func windowDidResize(_ notification: Notification) {
        guard let win = notification.object as? NSWindow, win === window else { return }
        if !win.styleMask.contains(.fullScreen) {
            savedWindowFrame = win.frame
        }
        syncExpandedState(for: win)
    }

    func windowWillUseStandardFrame(_ window: NSWindow, defaultFrame newFrame: NSRect) -> NSRect {
        let vf = window.screen?.visibleFrame ?? newFrame
        if ConsoleWindowGeometry.isExpanded(window.frame, isFullScreen: false, visibleFrame: vf) {
            return ConsoleWindowGeometry.defaultFrame(in: vf)
        }
        return ConsoleWindowGeometry.enlargedStandardFrame(in: vf)
    }

    func windowWillEnterFullScreen(_ notification: Notification) {
        guard let win = notification.object as? NSWindow, win === window else { return }
        savedWindowFrame = win.frame
        // Release fixed aspect ratio so native Full Screen fills the display cleanly without bars.
        win.resizeIncrements = NSSize(width: 1, height: 1)
    }

    func windowDidEnterFullScreen(_ notification: Notification) {
        guard let win = notification.object as? NSWindow, win === window else { return }
        syncExpandedState(for: win)
    }

    func windowDidExitFullScreen(_ notification: Notification) {
        guard let win = notification.object as? NSWindow, win === window else { return }
        let vf = win.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        applyProportionalConstraints(to: win, visibleFrame: vf)
        let target = ConsoleWindowGeometry.clampedRestoredFrame(savedWindowFrame ?? win.frame, in: vf)
        win.setFrame(target, display: true)
        syncExpandedState(for: win)
    }

    func windowDidChangeScreen(_ notification: Notification) {
        guard let win = notification.object as? NSWindow, win === window, !win.styleMask.contains(.fullScreen) else { return }
        let vf = win.screen?.visibleFrame
        applyProportionalConstraints(to: win, visibleFrame: vf)
        if let vf, win.frame.width > vf.width || win.frame.height > vf.height {
            win.setFrame(ConsoleWindowGeometry.clampedRestoredFrame(win.frame, in: vf), display: true)
        }
        syncExpandedState(for: win)
    }

    func windowDidMiniaturize(_ notification: Notification) {
        boundViewModel?.setDashboardVisible(false)
    }

    func windowDidChangeOcclusionState(_ notification: Notification) {
        guard let win = notification.object as? NSWindow, win === window, !isHiding else { return }
        boundViewModel?.setDashboardVisible(win.occlusionState.contains(.visible) && !win.isMiniaturized, checkProtection: false)
    }

    func windowDidDeminiaturize(_ notification: Notification) {
        guard let win = window else { return }
        boundViewModel?.setDashboardVisible(true)
        win.alphaValue = 1.0
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func presentSmoothly(_ win: ShieldDashboardWindow) {
        if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            win.alphaValue = 1.0
            win.makeKeyAndOrderFront(nil)
            _ = win.makeFirstResponder(nil)
            NSApp.activate(ignoringOtherApps: true)
            return
        }
        win.alphaValue = 0.0
        win.makeKeyAndOrderFront(nil)
        _ = win.makeFirstResponder(nil)
        NSApp.activate(ignoringOtherApps: true)

        NSAnimationContext.runAnimationGroup({ ctx in
            ctx.duration = 0.16
            ctx.timingFunction = CAMediaTimingFunction(controlPoints: 0.16, 1.0, 0.30, 1.0)
            win.animator().alphaValue = 1.0
        }, completionHandler: { [weak win] in
            Task { @MainActor [weak win] in
                win?.alphaValue = 1.0
            }
        })
    }
}
