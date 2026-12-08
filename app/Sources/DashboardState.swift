import Cocoa
import SwiftUI
import Network
import QuartzCore

// MARK: - Console Setup State & NSWindow Lifecycle Controller

@MainActor
final class SetupWizardState: ObservableObject {
    @Published var isFirstRun: Bool
    @Published var showOnboarding: Bool
    @Published var onboardingStep: Int = 0
    @Published var isDetecting: Bool = false
    @Published var isApplying: Bool = false
    @Published var applyStage: Int = 0
    @Published var profileName: String = "主力身份"
    @Published var expectedIP: String = ""
    @Published var proxyPortText: String = "7897"
    @Published var targetTZ: String = "America/Los_Angeles"
    @Published var hideOriginal: Bool = true
    @Published var enableAutostart: Bool = true
    @Published var enableDailyPatrol: Bool = true
    @Published var enableSystemPfGuard: Bool = true
    @Published var pfActivatedOK: Bool = false
    @Published var pfActivationMessage: String?
    @Published var detectedInfo: DetectResultModel?
    @Published var setupReport: SetupReportModel?
    @Published var errorMessage: String?

    private var lastSyncedIP: String
    private var lastSyncedPort: String
    private var lastSyncedTZ: String

    init(isFirstRun: Bool, currentSnapshot: TelemetrySnapshot) {
        self.isFirstRun = isFirstRun
        self.showOnboarding = isFirstRun
        let initIP = (currentSnapshot.expected_ip != "未配置" && currentSnapshot.expected_ip != "检测中...")
            ? currentSnapshot.expected_ip
            : ""
        let initPort = String(currentSnapshot.proxy_port)
        let initTZ = currentSnapshot.target_tz
        self.expectedIP = initIP
        self.proxyPortText = initPort
        self.targetTZ = initTZ
        self.lastSyncedIP = initIP
        self.lastSyncedPort = initPort
        self.lastSyncedTZ = initTZ
        self.hideOriginal = isFirstRun ? true : currentSnapshot.defenses.hideOriginalPreference
        self.enableAutostart = isFirstRun ? true : currentSnapshot.defenses.login_item_enabled
        self.enableDailyPatrol = isFirstRun ? true : currentSnapshot.defenses.daily_patrol_enabled
    }

    func syncFromSnapshot(_ snapshot: TelemetrySnapshot) {
        guard !isApplying && !isDetecting && !isSavingPreferences else { return }
        if !isFirstRun {
            if snapshot.expected_ip != "未配置" && snapshot.expected_ip != "检测中..." {
                if (expectedIP.isEmpty || expectedIP == lastSyncedIP) && expectedIP != snapshot.expected_ip {
                    expectedIP = snapshot.expected_ip
                }
                lastSyncedIP = snapshot.expected_ip
            }
            let snapPort = String(snapshot.proxy_port)
            if proxyPortText == lastSyncedPort && proxyPortText != snapPort {
                proxyPortText = snapPort
            }
            lastSyncedPort = snapPort
            if targetTZ == lastSyncedTZ && targetTZ != snapshot.target_tz {
                targetTZ = snapshot.target_tz
            }
            lastSyncedTZ = snapshot.target_tz
            let nextHide = snapshot.defenses.hideOriginalPreference
            if hideOriginal != nextHide { hideOriginal = nextHide }
            let nextAuto = snapshot.defenses.login_item_enabled
            if enableAutostart != nextAuto { enableAutostart = nextAuto }
            let nextPatrol = snapshot.defenses.daily_patrol_enabled
            if enableDailyPatrol != nextPatrol { enableDailyPatrol = nextPatrol }
        }
    }

    static func isValidIPAddress(_ ip: String) -> Bool {
        IPv4Address(ip) != nil || IPv6Address(ip) != nil
    }

    func validateNetworkStep() -> Bool {
        let ip = expectedIP.trimmingCharacters(in: .whitespacesAndNewlines)
        let tz = targetTZ.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !ip.isEmpty, ip != "未配置", Self.isValidIPAddress(ip) else {
            errorMessage = "请输入有效的 IPv4 或 IPv6 出口地址（例如 45.77.12.34）。"
            return false
        }
        guard let port = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)), port > 0, port <= 65535 else {
            errorMessage = "请输入有效的本地代理端口（例如 7897 或 7890）。"
            return false
        }
        guard !tz.isEmpty else {
            errorMessage = "请选择或填写与出口节点一致的目标时区（例如 America/Los_Angeles）。"
            return false
        }
        if let info = detectedInfo, info.exit_ip == ip {
            let cc = info.country_code.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
            if TelemetrySnapshot.blockedRegions.contains(cc) || TelemetrySnapshot.extraUnsupportedRegions.contains(cc) {
                errorMessage = "当前检测到的出口位于 Claude 不支持的地区（\(cc)），请先在代理软件中切换到美国、日本、新加坡或欧洲等支持地区的节点后再重新检测。"
                return false
            }
            if !info.proxy_reachable {
                errorMessage = "本地代理端口 :\(port) 当前不可连通，请先启动代理软件并点击「重新检测」。"
                return false
            }
        }
        errorMessage = nil
        return true
    }

    func runAutoDetect() {
        guard !isDetecting else { return }
        isDetecting = true
        errorMessage = nil
        let preferredPort = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines))
        Task.detached(priority: .userInitiated) {
            let res = RustCoreBridge.detectEnvironment(port: preferredPort)
            await MainActor.run {
                self.isDetecting = false
                guard let res = res else {
                    self.errorMessage = "无法调用安全核心探测网络环境，请检查代理软件是否已启动。"
                    return
                }
                self.detectedInfo = res
                self.proxyPortText = String(res.proxy_port)
                if !res.exit_ip.isEmpty {
                    self.expectedIP = res.exit_ip
                }
                if !res.detected_tz.isEmpty {
                    self.targetTZ = res.detected_tz
                    if self.profileName == "主力身份" || self.profileName.hasPrefix("主力身份 ·") {
                        let city = res.city.isEmpty
                            ? (res.detected_tz.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? "")
                            : res.city
                        if !city.isEmpty { self.profileName = "主力身份 · \(city)" }
                    }
                }
                if !res.proxy_reachable {
                    self.errorMessage = "未检测到可用的本地代理（已扫描 7897/7890/6152 等端口），请先开启代理后点击「重新探测」。"
                }
            }
        }
    }

    func applyOnboarding(vm: ShieldViewModel) {
        guard validateNetworkStep() else { return }
        let ip = expectedIP.trimmingCharacters(in: .whitespacesAndNewlines)
        let tz = targetTZ.trimmingCharacters(in: .whitespacesAndNewlines)
        let port = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)) ?? 7897
        let appPath = Bundle.main.bundleURL.pathExtension == "app"
            ? Bundle.main.bundleURL.path
            : "/Applications/Claude Shield.app"
        let hideOrig = hideOriginal
        let autoStart = enableAutostart
        let patrol = enableDailyPatrol
        let wantPf = enableSystemPfGuard
        let pName = profileName

        isApplying = true
        applyStage = 0
        errorMessage = nil
        pfActivationMessage = nil

        Task.detached(priority: .userInitiated) {
            let report = RustCoreBridge.runSetup(
                ip: ip,
                port: port,
                tz: tz,
                hideOriginal: hideOrig,
                autostart: autoStart,
                patrol: patrol,
                appPath: appPath,
                profileName: pName
            )
            guard let report, report.ok else {
                await MainActor.run {
                    self.isApplying = false
                    self.applyStage = 0
                    self.errorMessage = report?.warnings.first ?? "本地防护部署失败，请检查权限后重试。"
                }
                return
            }

            await MainActor.run { self.applyStage = 1 }

            var pfOK = false
            var pfMsg: String? = nil
            if wantPf {
                let pfRes = RustCoreBridge.togglePfGuardPrivileged(enable: true, proxyPort: port)
                pfOK = pfRes.ok
                pfMsg = pfRes.message
            } else {
                pfMsg = "你选择暂不开启系统级防泄露"
            }

            await MainActor.run { self.applyStage = 2 }

            let finalPfOK = pfOK
            let finalPfMsg = pfMsg
            let freshPf = RustCoreBridge.fetchPfStatus()
            let freshProfiles = RustCoreBridge.fetchProfiles()
            let freshAegis = RustCoreBridge.fetchAegisStatus()

            await MainActor.run {
                self.isApplying = false
                self.isFirstRun = false
                self.setupReport = report
                self.pfActivatedOK = freshPf?.active ?? finalPfOK
                self.pfActivationMessage = finalPfMsg
                if let freshPf { vm.pfStatus = freshPf }
                if let freshProfiles { vm.profileStore = freshProfiles }
                if let freshAegis { vm.applyAegisStatus(freshAegis) }
                if freshAegis?.oauth_takeover ?? true {
                    SystemURLRouter.registerAsDefaultRouterIfNeeded { _ in
                        Task { @MainActor in vm.refreshSystemURLRouterStatus() }
                    }
                }
                vm.refreshSystemURLRouterStatus()
                vm.ensureConfigWatchers()
                vm.refresh(force: true, mode: .full, resetPool: true)
                vm.refreshPurity(silent: true)
                self.onboardingStep = 4
            }
        }
    }

    @Published private(set) var isSavingPreferences = false

    /// Instant-apply preference toggle from 「系统设置」 without hijacking the view or changing exit IP.
    func applyPreferences(vm: ShieldViewModel, toast: String, onFailure: (() -> Void)? = nil) {
        guard !isSavingPreferences else {
            onFailure?()
            return
        }
        let active = vm.profileStore?.activeProfile
        let ip = (active?.expected_ip ?? expectedIP).trimmingCharacters(in: .whitespacesAndNewlines)
        let tz = (active?.target_tz ?? targetTZ).trimmingCharacters(in: .whitespacesAndNewlines)
        let port = active?.proxy_port ?? (Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)) ?? 7897)
        guard !ip.isEmpty, ip != "未配置", Self.isValidIPAddress(ip), !tz.isEmpty, (1...65535).contains(port) else {
            onFailure?()
            vm.showToast("请先在「身份空间」配置有效的出口 IP")
            return
        }
        let appPath = Bundle.main.bundleURL.pathExtension == "app"
            ? Bundle.main.bundleURL.path
            : "/Applications/Claude Shield.app"
        let hideOrig = hideOriginal
        let autoStart = vm.loginAutoStart
        let patrol = enableDailyPatrol
        isSavingPreferences = true

        Task.detached(priority: .userInitiated) {
            let report = RustCoreBridge.runSetup(
                ip: ip,
                port: port,
                tz: tz,
                hideOriginal: hideOrig,
                autostart: autoStart,
                patrol: patrol,
                appPath: appPath
            )
            await MainActor.run {
                self.isSavingPreferences = false
                if let report, report.ok {
                    vm.showToast(toast)
                    vm.refresh(force: true)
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
    case settings

    var id: String { rawValue }

    static let primarySections: [ShieldDashboardSection] = [.radar, .spaces, .browser]
    static let utilitySections: [ShieldDashboardSection] = [.purity, .events, .settings]

    var title: String {
        switch self {
        case .radar: return "实时雷达"
        case .spaces: return "身份空间"
        case .browser: return "Aegis 浏览器"
        case .purity: return "纯净度体检"
        case .events: return "防护记录"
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
        case .settings: return "gearshape"
        }
    }

    var caption: String {
        switch self {
        case .radar: return "出口态势与延迟监测"
        case .spaces: return "多账号隔离与出口绑定"
        case .browser: return "固定身份 · 独立访问"
        case .purity: return "IP 纯净度与防泄露"
        case .events: return "自动保护时间线"
        case .settings: return "自动防护与系统防火墙"
        }
    }
}

@MainActor
final class ShieldDashboardNavState: ObservableObject {
    @Published var selectedSection: ShieldDashboardSection = .radar
}

final class ShieldDashboardWindow: NSWindow {
    var suppressAutoFocusUntil: Date?
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
    override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        if let until = suppressAutoFocusUntil, Date() < until,
           let r = responder, r is NSTextView || r is NSTextField {
            return super.makeFirstResponder(nil)
        }
        return super.makeFirstResponder(responder)
    }
}

@MainActor
final class ShieldDashboardWindowController: NSObject, NSWindowDelegate {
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

    func show(viewModel: ShieldViewModel, section: ShieldDashboardSection = .radar, isFirstRun: Bool = false) {
        navState.selectedSection = section
        isHiding = false
        setDockVisible(true)
        viewModel.setDashboardVisible(true)

        if let existing = window, boundViewModel === viewModel {
            if isFirstRun {
                wizardState?.isFirstRun = true
                wizardState?.showOnboarding = true
                wizardState?.onboardingStep = 0
                wizardState?.setupReport = nil
            }
            wizardState?.syncFromSnapshot(viewModel.snapshot)
            existing.suppressAutoFocusUntil = Date().addingTimeInterval(0.18)
            if existing.isMiniaturized {
                existing.deminiaturize(nil)
                existing.makeKeyAndOrderFront(nil)
                NSApp.activate(ignoringOtherApps: true)
            } else if existing.isVisible {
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

        let hc = NSHostingController(rootView: rootView)
        hc.sizingOptions = []
        if #available(macOS 13.3, *) {
            hc.safeAreaRegions = []
        }

        let initialFrame: NSRect
        if let restored = savedWindowFrame {
            initialFrame = restored
        } else if let screen = NSScreen.main ?? NSScreen.screens.first {
            let vf = screen.visibleFrame
            // Roomy enough that the 守护者卡册 and the 防护记录 board open fully without scrolling.
            let w = min(1180, vf.width - 64)
            let h = min(860, vf.height - 40)
            initialFrame = NSRect(
                x: vf.midX - w / 2.0,
                y: vf.midY - h / 2.0 + 12,
                width: w,
                height: h
            )
        } else {
            initialFrame = NSRect(x: 0, y: 0, width: 1180, height: 860)
        }

        let win = ShieldDashboardWindow(
            contentRect: initialFrame,
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        win.title = "Claude Shield"
        win.titleVisibility = .hidden
        win.titlebarAppearsTransparent = true
        let toolbar = NSToolbar(identifier: "ShieldConsoleToolbar")
        win.toolbar = toolbar
        win.toolbarStyle = .unified
        win.titlebarSeparatorStyle = .none
        win.isOpaque = false
        win.backgroundColor = .clear
        win.isMovableByWindowBackground = true
        win.isReleasedWhenClosed = false
        win.minSize = NSSize(width: 820, height: 580)
        win.level = .normal
        win.collectionBehavior = [.fullScreenPrimary, .managed]
        win.contentViewController = hc
        win.delegate = self
        win.suppressAutoFocusUntil = Date().addingTimeInterval(0.24)
        win.setFrame(initialFrame, display: false)
        if savedWindowFrame == nil && NSScreen.main == nil && NSScreen.screens.isEmpty {
            win.center()
        }
        win.contentView?.layoutSubtreeIfNeeded()

        self.window = win
        presentSmoothly(win)
    }

    private func releaseHiddenWindow(_ win: ShieldDashboardWindow) {
        savedWindowFrame = win.frame
        win.orderOut(nil)
        win.alphaValue = 1.0
        win.delegate = nil
        win.contentViewController = nil
        if self.window === win {
            self.window = nil
        }
        self.wizardState = nil
        boundViewModel?.setDashboardVisible(false)
        ShieldSoundEngine.shared.stopCardSound()
        ShieldSoundEngine.shared.purgeCache()
        setDockVisible(false)
    }

    func hideToMenuBar(animated: Bool = true, completion: (() -> Void)? = nil) {
        guard let win = window, win.isVisible || win.isMiniaturized else {
            boundViewModel?.setDashboardVisible(false)
            setDockVisible(false)
            completion?()
            return
        }
        if win.isMiniaturized || !animated {
            isHiding = false
            releaseHiddenWindow(win)
            completion?()
            return
        }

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
