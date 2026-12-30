import Cocoa
import SwiftUI

// MARK: - AppDelegate (Unified Safe Launcher + Menu Bar Radar)

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSPopoverDelegate {
    private static let reopenNotification = Notification.Name("com.local.claude.shield.launchDesktop")
    /// A space launcher (or Aegis) asked to enter a 身份空间: userInfo `id` + `then`.
    private static let enterSpaceNotification = Notification.Name("com.local.claude.shield.enterSpace")

    private static func isValidSpaceID(_ id: String) -> Bool {
        id.range(of: #"^(primary|id-[0-9a-f]{4,32})$"#, options: .regularExpression) != nil
    }

    /// `--enter-space <id> [--then desktop|aegis]` from a generated space launcher.
    private static var enterSpaceRequest: (id: String, then: SpaceTransition.Then)? {
        let args = CommandLine.arguments
        guard let i = args.firstIndex(of: "--enter-space"), i + 1 < args.count else { return nil }
        let id = args[i + 1]
        guard isValidSpaceID(id) else { return nil }
        let thenArg = args.firstIndex(of: "--then").flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
        return (id, SpaceTransition.Then(rawValue: thenArg ?? "") ?? .none)
    }
    private static let statusTitleAttrs: [NSAttributedString.Key: Any] = [
        .font: NSFont.monospacedDigitSystemFont(ofSize: 12.5, weight: .medium),
        .baselineOffset: 0.2
    ]

    private var statusItem: NSStatusItem!
    private var popover: NSPopover?
    private var hostingController: NSHostingController<ShieldPopoverView>?
    private var contextMenuPopover: NSPopover?
    private var contextMenuHostingController: NSHostingController<StatusBarContextMenuView>?
    private let viewModel = ShieldViewModel()
    private let launchGuardController = LaunchGuardWindowController()
    private let usageAdviceController = UsageAdviceWindowController()
    private let hoverTooltipController = StatusBarHoverController()
    private let dashboardController = ShieldDashboardWindowController()
    private var hasCompletedInitialLaunch = false
    private var launchedForIncomingURL = false
    private var lastPopoverClosedAt: Date = .distantPast
    private var lastContextMenuClosedAt: Date = .distantPast
    private var popoverGlobalMonitor: Any?
    private var popoverLocalMonitor: Any?
    private var resignActiveObserver: NSObjectProtocol?
    private var becomeActiveObserver: NSObjectProtocol?
    private var lastStatusState: MenuBarShieldState?
    private var lastStatusText: String?
    private var lastStatusBaseKey: String?
    private var lastActivationPatrolCheckAt: Date = .distantPast
    private var lastStatusLatencyMs: Int?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let spaceRequest = Self.enterSpaceRequest
        let currentAE = NSAppleEventManager.shared().currentAppleEvent
        let isColdURLOpen = launchedForIncomingURL
            || (currentAE?.eventClass == AEEventClass(kInternetEventClass) && currentAE?.eventID == AEEventID(kAEGetURL))
        let radarOnly = CommandLine.arguments.contains("--radar-only") || spaceRequest != nil || isColdURLOpen

        if let icnsURL = Bundle.main.url(forResource: "app", withExtension: "icns"),
           let icon = NSImage(contentsOf: icnsURL) {
            // Alerts and the Dock never draw above 512px: drop the 1024px rep so it is never decoded (~4MB).
            for rep in icon.representations where rep.pixelsWide > 512 { icon.removeRepresentation(rep) }
            NSApp.applicationIconImage = icon
        }

        if let bundleID = Bundle.main.bundleIdentifier {
            let others = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID)
                .filter { $0.processIdentifier != ProcessInfo.processInfo.processIdentifier }
            if !others.isEmpty {
                if let req = spaceRequest {
                    DistributedNotificationCenter.default().postNotificationName(
                        Self.enterSpaceNotification, object: nil,
                        userInfo: ["id": req.id, "then": req.then.rawValue], deliverImmediately: true
                    )
                } else if !radarOnly {
                    DistributedNotificationCenter.default().postNotificationName(
                        Self.reopenNotification, object: nil, userInfo: nil, deliverImmediately: true
                    )
                }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
                    NSApp.terminate(nil)
                }
                return
            }
        }

        dashboardController.onQuit = { [weak self] in self?.requestQuit() }
        ShieldEventsStore.shared.start()
        PatrolPermissionMonitor.installNotificationDelegateIfSupported()
        ShieldHapticSound.play = { ShieldSoundEngine.shared.playHook($0) }
        NSApp.servicesProvider = self

        DistributedNotificationCenter.default().addObserver(
            self,
            selector: #selector(handleExternalLaunchRequest),
            name: Self.reopenNotification,
            object: nil
        )
        DistributedNotificationCenter.default().addObserver(
            self,
            selector: #selector(handleEnterSpaceRequest(_:)),
            name: Self.enterSpaceNotification,
            object: nil
        )
        becomeActiveObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didBecomeActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                guard let self else { return }
                if self.viewModel.isDashboardVisible {
                    self.viewModel.refreshSystemURLRouterStatus()
                    self.viewModel.refreshAegisStatus()
                    if Date().timeIntervalSince(self.lastActivationPatrolCheckAt) >= 20 {
                        self.lastActivationPatrolCheckAt = Date()
                        self.viewModel.refreshPatrolPermissionStatus()
                    }
                }
            }
        }

        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        if let button = statusItem.button {
            button.imagePosition = .imageLeading
            button.action = #selector(handleStatusBarClick(_:))
            button.target = self
            button.sendAction(on: [.leftMouseDown, .rightMouseDown])
            hoverTooltipController.isSuppressed = { [weak self] in
                self?.activePopover != nil
            }
            hoverTooltipController.attach(to: button)
            applyStatusButtonFromSnapshot(viewModel.snapshot, purity: viewModel.purity)
        }

        viewModel.onStatusChange = { [weak self] snap, purity in
            guard let self = self else { return }
            self.applyStatusButtonFromSnapshot(snap, purity: purity)
            self.usageAdviceController.refreshIfOpen(viewModel: self.viewModel)
        }

        viewModel.onRequestClosePopover = { [weak self] in
            self?.closeAllPopovers(nil)
        }

        viewModel.onShowLaunchGuard = { [weak self] context, failure in
            guard let self = self else { return }
            self.launchGuardController.show(context: context, failure: failure, viewModel: self.viewModel) { [weak self] in
                guard let self else { return }
                self.dashboardController.editProxyPort(viewModel: self.viewModel)
            }
        }

        viewModel.onShowUsageAdvice = { [weak self] finding, userInitiated in
            guard let self = self else { return }
            if userInitiated {
                self.closeAllPopovers(nil)
            }
            self.usageAdviceController.show(finding: finding, viewModel: self.viewModel, userInitiated: userInitiated)
        }

        viewModel.onShowDashboard = { [weak self] section, isFirstRun in
            guard let self = self else { return }
            self.closeAllPopovers(nil)
            self.dashboardController.show(viewModel: self.viewModel, section: section, isFirstRun: isFirstRun)
        }

        let willShowConsole = RustCoreBridge.needsInitialSetup || !radarOnly
        viewModel.startMonitoring(initialFullProbe: willShowConsole)
        hasCompletedInitialLaunch = true
        if let req = spaceRequest, !RustCoreBridge.needsInitialSetup {
            SpaceTransition.shared.enter(id: req.id, then: req.then)
        }

        if RustCoreBridge.needsInitialSetup {
            dashboardController.show(viewModel: viewModel, section: .settings, isFirstRun: true)
        } else if !radarOnly {
            dashboardController.show(viewModel: viewModel, section: .radar, isFirstRun: false)
        }
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        launchedForIncomingURL = true
        SystemURLRouter.handleIncomingURLs(
            urls,
            onClaudeRouted: { [weak self] in
                self?.viewModel.refreshAegisStatus()
            },
            onAegisBlocked: { [weak self] message in
                self?.handleAegisRouteBlocked(message)
            }
        )
    }

    @objc func openURLInAegis(
        _ pasteboard: NSPasteboard,
        userData: String?,
        error: AutoreleasingUnsafeMutablePointer<NSString?>
    ) {
        let urls = SystemURLRouter.extractHTTPURLs(from: pasteboard)
        guard !urls.isEmpty else {
            error.pointee = "未找到可在 Aegis 中打开的网页链接" as NSString
            return
        }
        launchedForIncomingURL = true
        SystemURLRouter.openInAegisExplicitly(
            urls,
            onRouted: { [weak self] in
                self?.viewModel.refreshAegisStatus()
            },
            onBlocked: { [weak self] message in
                self?.handleAegisRouteBlocked(message)
            }
        )
    }

    private func handleAegisRouteBlocked(_ message: String) {
        viewModel.showToast(message)
        if !viewModel.isDashboardVisible {
            dashboardController.show(viewModel: viewModel, section: .browser, isFirstRun: false)
        }
    }

    private func requestQuit() {
        if !RustCoreBridge.isGateKeepAliveEnabled() {
            let alert = NSAlert()
            alert.alertStyle = .warning
            alert.messageText = "退出 Claude Shield 并停止防护？"
            alert.informativeText = "后台常驻已关闭。若要继续防护，可以按 ⌘W 将控制台隐藏到菜单栏。"
            alert.addButton(withTitle: "取消").keyEquivalent = "\r"
            alert.addButton(withTitle: "退出并停止防护").keyEquivalent = ""
            guard alert.runModal() == .alertSecondButtonReturn else { return }
        }
        NSApp.terminate(nil)
    }

    func applicationWillTerminate(_ notification: Notification) {
        guard hasCompletedInitialLaunch else { return }
        if !RustCoreBridge.isGateKeepAliveEnabled() {
            _ = RustCoreBridge.controlGateDaemon(action: "shutdown", reason: "app_exit")
        }
        CoreWorkerClient.shared.shutdown()
    }

    private func ensurePopover() -> NSPopover {
        if let existing = popover {
            return existing
        }
        let hc = NSHostingController(rootView: ShieldPopoverView(vm: viewModel))
        hc.sizingOptions = .preferredContentSize
        self.hostingController = hc

        let pop = NSPopover()
        pop.behavior = .applicationDefined
        pop.animates = true
        pop.delegate = self
        pop.contentViewController = hc
        self.popover = pop
        return pop
    }

    private func ensureContextMenuPopover() -> NSPopover {
        if let existing = contextMenuPopover {
            return existing
        }
        let view = StatusBarContextMenuView(
            vm: viewModel,
            onClose: { [weak self] in
                self?.closeContextMenuPopover(nil)
            },
            onQuit: { [weak self] in self?.requestQuit() }
        )
        let hc = NSHostingController(rootView: view)
        hc.sizingOptions = .preferredContentSize
        self.contextMenuHostingController = hc

        let pop = NSPopover()
        pop.behavior = .applicationDefined
        pop.animates = true
        pop.delegate = self
        pop.contentViewController = hc
        self.contextMenuPopover = pop
        return pop
    }

    private var activePopover: NSPopover? {
        if let pop = popover, pop.isShown { return pop }
        if let ctx = contextMenuPopover, ctx.isShown { return ctx }
        return nil
    }

    private func closeMainPopover(_ sender: Any?) {
        if popover?.isShown == true {
            popover?.performClose(sender)
        }
    }

    private func closeContextMenuPopover(_ sender: Any?) {
        if contextMenuPopover?.isShown == true {
            contextMenuPopover?.performClose(sender)
        }
    }

    private func closeAllPopovers(_ sender: Any?) {
        closeMainPopover(sender)
        closeContextMenuPopover(sender)
    }

    private func applyStatusButtonFromSnapshot(_ snap: TelemetrySnapshot, purity: PurityReport?) {
        let activeSpace: IdentityProfileModel? = {
            guard let store = viewModel.profileStore, store.profiles.count > 1 else { return nil }
            return store.activeProfile
        }()
        let usageAlertTitle = viewModel.visibleUsageFindings.first.map {
            $0.isAIDriven ? "检测到后台代跑调用" : "最近一小时用量偏高"
        }
        let validIP: String? = (!snap.expected_ip.isEmpty && snap.expected_ip != "检测中..." && snap.expected_ip != "未配置")
            ? snap.expected_ip : nil
        let region: String? = snap.region_full.isEmpty ? nil : snap.region_full

        func hoverModel(
            tone: ShieldTone,
            badge: String,
            showDot: Bool = true,
            isSafe: Bool = false,
            detail: String? = nil,
            summary: String
        ) -> StatusBarHoverModel {
            StatusBarHoverModel(
                tone: tone,
                badge: badge,
                showDot: showDot,
                isSafe: isSafe,
                exitIP: validIP,
                regionFull: region,
                spaceName: activeSpace?.name,
                spaceColor: activeSpace?.color,
                apiWarmMs: isSafe ? snap.api_latency.warm_rtt_ms : nil,
                apiP95Ms: isSafe ? snap.api_latency.p95_rtt_ms : nil,
                apiJitterMs: isSafe ? snap.api_latency.jitter_ms : nil,
                purityScore: isSafe ? viewModel.freshPurity?.purity_score : nil,
                purityGrade: isSafe ? viewModel.freshPurity?.grade : nil,
                statusDetail: detail,
                usageAlertTitle: isSafe ? usageAlertTitle : nil,
                accessibilitySummary: summary
            )
        }

        if snap.expected_ip == "检测中..." {
            let msg = "Claude Shield 正在检测网络出口…"
            updateStatusButton(
                state: .loading, text: "Shield", baseKey: "loading", latencyMs: nil,
                hover: hoverModel(tone: .info, badge: "检测中", detail: msg, summary: msg)
            )
            return
        }
        if viewModel.gateUnavailable && snap.isSafe && viewModel.networkPhase == .steady && !viewModel.liveExit.verifying {
            let checking = viewModel.gateStatus == nil
            let text = checking ? "正在连接…" : "防护未连接"
            updateStatusButton(
                state: checking ? .loading : .alert, text: text, baseKey: "gate-unavailable", latencyMs: nil,
                hover: hoverModel(tone: .warn, badge: text, detail: text, summary: text)
            )
            return
        }
        if viewModel.liveExit.verifying && !snap.desktopUnprotected && !snap.hasUnprotectedCLI {
            let msg = "检测到代理线路变化，已先暂停 Claude 访问，正在核验新出口…"
            updateStatusButton(
                state: .loading, text: "核验出口…", baseKey: "verifying", latencyMs: nil,
                hover: hoverModel(tone: .info, badge: "核验中", detail: msg, summary: msg)
            )
            return
        }
        if !viewModel.showsSafe && !snap.desktopUnprotected && !snap.hasUnprotectedCLI {
            if viewModel.networkPhase == .offline {
                let msg = "当前无网络连接，已静默暂停 Claude 访问，联网后自动恢复"
                updateStatusButton(
                    state: .loading, text: "未联网", baseKey: "offline", latencyMs: nil,
                    hover: hoverModel(tone: .warn, badge: "未联网", detail: msg, summary: msg)
                )
                return
            }
            if viewModel.networkPhase == .settling {
                let msg = "检测到网络变动，已保护通道并等待新网络就绪…"
                updateStatusButton(
                    state: .loading, text: "切换网络…", baseKey: "settling", latencyMs: nil,
                    hover: hoverModel(tone: .info, badge: "重连中", detail: msg, summary: msg)
                )
                return
            }
            if viewModel.isRetryingTransientProbe {
                let msg = "单次网络探测超时，正在重建连接复测出口…"
                updateStatusButton(
                    state: .loading, text: "复测中…", baseKey: "recheck", latencyMs: nil,
                    hover: hoverModel(tone: .info, badge: "复测中", detail: msg, summary: msg)
                )
                return
            }
        }
        if viewModel.isGateClosedByStatus && !snap.regionBanned && !snap.desktopUnprotected && !snap.hasUnprotectedCLI {
            let isPaused = (viewModel.gateStatus?.mode ?? snap.defenses.gateModeValue) == "paused"
            if !isPaused, let secs = viewModel.gateStatus?.cooldown_remaining_secs, secs > 0 {
                let msg = "线路短时连续波动，防抖冷却剩余 \(secs) 秒后自动放行"
                updateStatusButton(
                    state: .loading,
                    text: "冷却 \(secs)s",
                    baseKey: "cooldown-gate",
                    latencyMs: nil,
                    hover: hoverModel(tone: .warn, badge: "冷却中", detail: msg, summary: msg)
                )
                return
            }
            let copy = ShieldStatusPresentation.gateReasonCopy(viewModel.gateStatus?.reason)
            let observed = viewModel.effectiveObservedDriftIP.map { "（实际 \($0)）" } ?? ""
            let msg = isPaused
                ? "已静默暂停 Claude 访问；确认节点后即可恢复"
                : "\(copy.title)\(observed)，通道已关闭，出口核验通过后恢复"
            let urgent = copy.isDrift || (snap.anyClaudeRunning && !isPaused)
            let badgeText = viewModel.statusPresentation.badge
            updateStatusButton(
                state: urgent ? .alert : .loading,
                text: isPaused ? "已暂停保护" : copy.menuText,
                baseKey: isPaused ? "paused-gate" : "cut-\(viewModel.gateStatus?.reason ?? "gate")",
                latencyMs: nil,
                hover: hoverModel(tone: urgent ? .danger : .warn, badge: badgeText, showDot: !isPaused, detail: msg, summary: msg)
            )
            return
        }
        if viewModel.exitReady, viewModel.pfStatus?.needsReactivation == true {
            let msg = viewModel.statusPresentation.heroTitle
            updateStatusButton(
                state: .alert, text: "防火墙待验证", baseKey: "pf-unverified", latencyMs: nil,
                hover: hoverModel(tone: .warn, badge: "待激活", detail: msg, summary: msg)
            )
            return
        }
        if viewModel.exitReady && snap.hasSplitRoute {
            let msg = "Claude 网页与 API 均符合绑定，但通用出口不同。点击查看各路地址。"
            updateStatusButton(state: .alert, text: "Claude 分流", baseKey: "split-route", latencyMs: nil,
                hover: hoverModel(tone: .warn, badge: "已分流", detail: msg, summary: msg))
            return
        }
        if snap.isSafe && viewModel.needsLiveCheck && viewModel.gateStatus?.isOpen == true {
            let msg = "等待当前线路和保护服务完成核验"
            updateStatusButton(state: .loading, text: "核验出口…", baseKey: "pending-route", latencyMs: nil,
                hover: hoverModel(tone: .info, badge: "核验中", detail: msg, summary: msg))
            return
        }
        if viewModel.showsSafe {
            // Always keep the menu bar locked to calibrated Anthropic API RTT (refreshed every ~55s
            // even while idle) — never silently substitute Cloudflare edge `proxy.latency_ms`, which
            // is structurally ~90–100ms lower and caused a jarring 200ms → 330ms jump on click.
            let bestMs = snap.api_latency.warm_rtt_ms
            let msText = bestMs.map { " \($0)ms" } ?? ""
            let freshP = viewModel.freshPurity
            let gradeText = freshP.map { " · \($0.grade)" } ?? ""
            let baseKey = "\(snap.region_short)\(gradeText)"
            var tipParts = ["Claude Shield · 守护正常", "出口 \(snap.expected_ip)（\(snap.region_full)）"]
            if let api = snap.api_latency.warm_rtt_ms {
                let p95 = snap.api_latency.p95_rtt_ms.map { " · 偏慢时 \($0)ms" } ?? ""
                let jit = snap.api_latency.jitter_ms.map { " · 抖动 ±\($0)ms" } ?? ""
                tipParts.append("Claude API 延迟 \(api)ms\(p95)\(jit)")
            }
            if let p = freshP {
                tipParts.append("IP 纯净度 \(p.purity_score) 分（\(p.grade) 级）")
            }
            updateStatusButton(
                state: .armed,
                text: "\(snap.region_short)\(msText)\(gradeText)",
                baseKey: baseKey,
                latencyMs: bestMs,
                hover: hoverModel(tone: .good, badge: "守护正常", isSafe: true, summary: tipParts.joined(separator: "\n"))
            )
        } else if snap.regionBanned {
            let codeSuffix = snap.bannedRegionCode.map { "（\($0)）" } ?? ""
            let msg = "当前出口地区\(codeSuffix)不支持 Claude，已自动保护"
            updateStatusButton(
                state: .alert, text: "地区受限", baseKey: "alert-region", latencyMs: nil,
                hover: hoverModel(tone: .danger, badge: "地区受限", detail: msg, summary: msg)
            )
        } else if snap.desktopUnprotected || snap.hasUnprotectedCLI {
            let msg = "检测到未受保护的 Claude 进程，点击查看详情"
            updateStatusButton(
                state: .alert, text: "进程异常", baseKey: "alert-proc", latencyMs: nil,
                hover: hoverModel(tone: .danger, badge: "进程异常", detail: msg, summary: msg)
            )
        } else if !snap.anyClaudeRunning && snap.defenses.isGateRunning && snap.defenses.gateModeValue != "open" {
            let msg = "当前出口与绑定节点不一致，已静默暂停 Claude 访问；切回节点后自动恢复"
            updateStatusButton(
                state: .loading, text: "已暂停保护", baseKey: "paused-idle", latencyMs: nil,
                hover: hoverModel(tone: .warn, badge: "已暂停", showDot: false, detail: msg, summary: msg)
            )
        } else {
            let msg = snap.isConfirmedIPDrift
                ? "当前出口与已绑定节点不一致，已自动拦截"
                : "当前暂无法连通绑定出口，已自动拦截"
            updateStatusButton(
                state: .alert, text: "出口异常", baseKey: "alert-ip", latencyMs: nil,
                hover: hoverModel(tone: .danger, badge: "出口异常", detail: msg, summary: msg)
            )
        }
    }

    func popoverDidClose(_ notification: Notification) {
        let closedPopover = notification.object as? NSPopover

        if closedPopover === contextMenuPopover || (closedPopover == nil && popover == nil) {
            lastContextMenuClosedAt = Date()
            contextMenuPopover?.contentViewController = nil
            contextMenuHostingController = nil
            contextMenuPopover = nil
        }

        if closedPopover === popover || closedPopover == nil {
            lastPopoverClosedAt = Date()
            viewModel.setPopoverVisible(false)
            // Release hidden SwiftUI view tree so closed menu bar radar uses zero background CPU/GPU
            popover?.contentViewController = nil
            hostingController = nil
            popover = nil
        }

        if activePopover == nil {
            teardownPopoverMonitors()
            if !viewModel.isDashboardVisible {
                ShieldSoundEngine.shared.purgeCache()
            }
        }
    }

    private func installPopoverMonitors() {
        teardownPopoverMonitors()

        popoverGlobalMonitor = NSEvent.addGlobalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown]
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                guard let self, let pop = self.activePopover else { return }
                if let btnFrame = self.statusItem.button?.window?.frame,
                   btnFrame.contains(NSEvent.mouseLocation) {
                    return
                }
                pop.performClose(nil)
            }
        }

        popoverLocalMonitor = NSEvent.addLocalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown, .keyDown]
        ) { [weak self] event in
            guard let self, let pop = self.activePopover else { return event }
            if event.type == .keyDown {
                if event.keyCode == 53 {
                    pop.performClose(nil)
                    return nil
                }
                return event
            }
            let popWindow = pop.contentViewController?.view.window
            let btnWindow = self.statusItem.button?.window
            if event.window !== popWindow && event.window !== btnWindow {
                pop.performClose(nil)
            }
            return event
        }

        resignActiveObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didResignActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.closeAllPopovers(nil)
            }
        }
    }

    private func teardownPopoverMonitors() {
        if let global = popoverGlobalMonitor {
            NSEvent.removeMonitor(global)
            popoverGlobalMonitor = nil
        }
        if let local = popoverLocalMonitor {
            NSEvent.removeMonitor(local)
            popoverLocalMonitor = nil
        }
        if let resign = resignActiveObserver {
            NotificationCenter.default.removeObserver(resign)
            resignActiveObserver = nil
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if hasCompletedInitialLaunch {
            dashboardController.show(viewModel: viewModel, section: dashboardController.currentSection, isFirstRun: false)
        }
        return true
    }

    @objc private func handleEnterSpaceRequest(_ note: Notification) {
        guard let id = note.userInfo?["id"] as? String, Self.isValidSpaceID(id) else { return }
        let then = SpaceTransition.Then(rawValue: note.userInfo?["then"] as? String ?? "") ?? .none
        SpaceTransition.shared.enter(id: id, then: then)
    }

    @objc private func handleExternalLaunchRequest() {
        dashboardController.show(viewModel: viewModel, section: dashboardController.currentSection, isFirstRun: false)
    }

    private func updateStatusButton(state: MenuBarShieldState, text: String, baseKey: String, latencyMs: Int?, hover: StatusBarHoverModel) {
        hoverTooltipController.update(hover)
        if lastStatusState == state && lastStatusText == text {
            return
        }
        // Hysteresis in background mode: skip tiny <3ms noise redraws while keeping live accuracy
        if !viewModel.isUIVisible,
           state == .armed,
           lastStatusState == .armed,
           lastStatusBaseKey == baseKey,
           let prevMs = lastStatusLatencyMs,
           let nextMs = latencyMs,
           abs(nextMs - prevMs) < 3 {
            return
        }
        guard let button = statusItem.button else { return }
        let stateChanged = lastStatusState != state
        lastStatusState = state
        lastStatusText = text
        lastStatusBaseKey = baseKey
        lastStatusLatencyMs = latencyMs
        if stateChanged || button.image == nil {
            button.image = ShieldBrandGraphics.makeMenuBarIcon(state: state)
        }
        button.attributedTitle = NSAttributedString(string: " \(text)", attributes: Self.statusTitleAttrs)
    }

    private func showPopoverNow() {
        guard let button = statusItem.button else { return }
        hoverTooltipController.hide(animated: false)
        closeContextMenuPopover(nil)
        let pop = ensurePopover()
        viewModel.setPopoverVisible(true)
        NSApp.activate(ignoringOtherApps: true)
        pop.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
        pop.contentViewController?.view.window?.makeKey()
        installPopoverMonitors()
    }

    private func showContextMenuPopoverNow() {
        guard let button = statusItem.button else { return }
        hoverTooltipController.hide(animated: false)
        closeMainPopover(nil)
        let pop = ensureContextMenuPopover()
        NSApp.activate(ignoringOtherApps: true)
        pop.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
        pop.contentViewController?.view.window?.makeKey()
        installPopoverMonitors()
    }

    @objc private func handleStatusBarClick(_ sender: AnyObject?) {
        hoverTooltipController.hide(animated: false)
        let event = NSApp.currentEvent
        let isContextClick = event?.type == .rightMouseDown
            || (event?.type == .leftMouseDown && event?.modifierFlags.contains(.control) == true)
        if isContextClick {
            toggleContextMenuPopover(sender)
        } else {
            togglePopover(sender)
        }
    }

    private func toggleContextMenuPopover(_ sender: AnyObject?) {
        if let ctx = contextMenuPopover, ctx.isShown {
            ctx.performClose(sender)
            return
        }
        let switchingFromMain = popover?.isShown == true
        if !switchingFromMain && Date().timeIntervalSince(lastContextMenuClosedAt) < 0.06 {
            return
        }
        showContextMenuPopoverNow()
    }

    private func togglePopover(_ sender: AnyObject?) {
        if let pop = popover, pop.isShown {
            pop.performClose(sender)
            return
        }
        let switchingFromContext = contextMenuPopover?.isShown == true
        if !switchingFromContext && Date().timeIntervalSince(lastPopoverClosedAt) < 0.06 {
            return
        }
        showPopoverNow()
    }
}
