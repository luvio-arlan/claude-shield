import Cocoa
import SwiftUI
import Combine
import Network

// MARK: - ViewModel

enum ShieldTab: String, CaseIterable {
    case radar = "实时雷达"
    case purity = "纯净度体检"
}

@MainActor
final class ShieldViewModel: ObservableObject {
    @Published var snapshot: TelemetrySnapshot {
        didSet {
            if !hasProcessedLiveUsage || oldValue.defenses.usage != snapshot.defenses.usage {
                hasProcessedLiveUsage = true
                processUsageReport()
            }
        }
    }
    /// 用法守则 UI state (logic in ShieldUsageGuard.swift).
    @Published var usageDismissed: Set<String> = []
    @Published var usageStrictPending: Bool?
    @Published var usageBlockingIDs: Set<String> = []
    var usageNotifiedAt: [String: Date] = [:]
    var usageAutoBlockAt: [String: Date] = [:]
    /// The cached snapshot arrives before any live audit: process its findings once.
    private var hasProcessedLiveUsage = false
    @Published var purity: PurityReport?
    @Published var gateStatus: ProxyGateStatusModel?
    @Published var pfStatus: PfGuardStatusModel?
    @Published var aegisStatus: AegisStatusModel?
    @Published var profileStore: ProfileStoreModel?
    @Published var selectedTab: ShieldTab = .radar
    @Published var isRefreshing: Bool = false
    @Published var isAuditing: Bool = false
    @Published var isCheckingLaunch: Bool = false
    @Published var isOpeningAegis: Bool = false
    @Published var isCheckingProxyMode: Bool = false
    @Published var isTogglingPf: Bool = false
    @Published var isMutatingProfile: Bool = false
    @Published var networkPhase: NetworkTransitionPhase = .steady
    @Published var mihomoProxyState: MihomoProxyState = .unknown
    @Published var isSystemURLRouterActive: Bool = SystemURLRouter.isDefaultForHTTPS()
    /// True only when both CLI OAuth shim and macOS default http(s) routing (when Aegis takeover is ON) are live.
    var isDesktopLoginTakeoverVerified: Bool {
        guard snapshot.defenses.oauth_locked else { return false }
        return (aegisStatus?.oauth_takeover ?? true) ? isSystemURLRouterActive : true
    }
    /// True while a 身份空间 is being entered or its exit measured: the gate is paused on purpose,
    /// so breach handling and toasts stay quiet (SpaceTransition shows the one progress view).
    var spaceTransitionActive = false
    @Published var dismissedPfReminder: Bool {
        didSet { UserDefaults.standard.set(dismissedPfReminder, forKey: "dismissedPfReminder") }
    }
    @Published var autoKillOnBreach: Bool {
        didSet { UserDefaults.standard.set(autoKillOnBreach, forKey: "autoKillOnBreach") }
    }
    @Published var loginAutoStart: Bool = false
    @Published var toastMessage: String?
    @Published var updatePhase: AppUpdatePhase = .idle
    @Published private(set) var isPopoverVisible: Bool = false
    @Published private(set) var isDashboardVisible: Bool = false
    @Published var dismissedUpdateVersion: String? {
        didSet {
            if let v = dismissedUpdateVersion { UserDefaults.standard.set(v, forKey: "dismissedUpdateVersion") }
            else { UserDefaults.standard.removeObject(forKey: "dismissedUpdateVersion") }
        }
    }

    var availableUpdate: AppUpdateInfo? { updatePhase.info }
    var shouldShowPopoverUpdateBanner: Bool {
        guard let info = availableUpdate else { return false }
        return updatePhase.isBusy || dismissedUpdateVersion != info.version
    }

    var onStatusChange: ((TelemetrySnapshot, PurityReport?) -> Void)?
    var onRequestClosePopover: (() -> Void)?
    var onShowLaunchGuard: ((LaunchGuardContext) -> Void)?
    var onShowDashboard: ((ShieldDashboardSection, Bool) -> Void)?

    private var timer: Timer?
    private var purityTimer: Timer?
    private var updateTimer: Timer?
    private var pathMonitor: NWPathMonitor?
    private let routeWatcher = SystemRouteWatcher()
    private var lastHadUtun: Bool = false
    private var workspaceObservers: [NSObjectProtocol] = []
    private var powerObserver: NSObjectProtocol?
    private var vnodeWatchers: [VnodeWatcher] = []
    let mihomoMonitor = MihomoEventMonitor()
    private var lastPathSignature: String?
    private var lastConfigFilesStamp: String?
    var consecutiveUnreachableCount = 0
    var persistentUnsafeTicks = 0
    var isPathSatisfied = true
    var networkSettlingUntil: Date = .distantPast
    var hasNotifiedCurrentOutageToast = false
    var lastBreachNotificationKey: String?
    var lastBreachNotificationAt: Date = .distantPast
    private(set) var lastRefreshAt: Date?
    var gateClosedAt = Date.distantPast // auto-reopen only trusts probes STARTED after the last close
    private var configWatcherArmed = false
    private var claudeDirWatcherArmed = false
    private var currentTimerInterval: TimeInterval?
    var isSystemAsleep: Bool = false
    var isScreenOff: Bool = false
    var isLowPowerMode: Bool = ProcessInfo.processInfo.isLowPowerModeEnabled
    private var isAuditingDefenses: Bool = false
    private var isHidingOriginalApp: Bool = false
    private var hideOriginalRetryCount: Int = 0
    private var hideOriginalRetryTask: Task<Void, Never>?
    private var isProbeInFlight: Bool = false
    var inFlightKillCLIPIDs: Set<String> = []
    var pathDebounceTask: Task<Void, Never>?
    var networkSettleEndTask: Task<Void, Never>?
    var graceRecheckTask: Task<Void, Never>?
    var routerRecheckTask: Task<Void, Never>?
    var deferredPurityCheckTask: Task<Void, Never>?
    var lastAutoRouterPromptAt: Date = .distantPast
    var lastAutoPurityRecoveryAt: Date = .distantPast
    private var toastDismissTask: Task<Void, Never>?
    private var pendingRefresh: (mode: TelemetryProbeMode, resetPool: Bool, userInitiated: Bool, skipApiOverride: Bool?)?
    @Published var liveExit = LiveExitState()

    var isUIVisible: Bool { isPopoverVisible || isDashboardVisible }

    init() {
        self.dismissedPfReminder = UserDefaults.standard.bool(forKey: "dismissedPfReminder")
        self.autoKillOnBreach = UserDefaults.standard.object(forKey: "autoKillOnBreach") as? Bool ?? true
        self.dismissedUpdateVersion = UserDefaults.standard.string(forKey: "dismissedUpdateVersion")
        let cachedSnap = RustCoreBridge.loadCachedTelemetry() ?? .initial
        self.snapshot = cachedSnap
        self.purity = RustCoreBridge.loadCachedPurity()
        self.loginAutoStart = cachedSnap.defenses.login_item_enabled
    }

    deinit {
        timer?.invalidate()
        purityTimer?.invalidate()
        updateTimer?.invalidate()
        pathDebounceTask?.cancel()
        networkSettleEndTask?.cancel()
        graceRecheckTask?.cancel()
        routerRecheckTask?.cancel()
        deferredPurityCheckTask?.cancel()
        hideOriginalRetryTask?.cancel()
        toastDismissTask?.cancel()
        pathMonitor?.cancel()
        routeWatcher.stop()
        mihomoMonitor.stop()
        for w in vnodeWatchers { w.stop() }
        for observer in workspaceObservers {
            NSWorkspace.shared.notificationCenter.removeObserver(observer)
        }
        if let pObs = powerObserver {
            NotificationCenter.default.removeObserver(pObs)
        }
    }

    func setPopoverVisible(_ visible: Bool) {
        guard isPopoverVisible != visible else { return }
        isPopoverVisible = visible
        rescheduleTimer()
        if visible {
            let needsLive = lastRefreshAt.map { Date().timeIntervalSince($0) >= 2.2 } ?? true
            if needsLive || snapshot.api_latency.warm_rtt_ms == nil {
                refresh(force: true, mode: .light, userInitiated: false)
            }
            refreshProtectionStatus()
            refreshSystemURLRouterStatus()
        }
    }

    func setDashboardVisible(_ visible: Bool, checkProtection: Bool = true) {
        guard isDashboardVisible != visible else { return }
        isDashboardVisible = visible
        rescheduleTimer()
        if visible {
            let needsLive = lastRefreshAt.map { Date().timeIntervalSince($0) >= 2.2 } ?? true
            if needsLive || snapshot.api_latency.warm_rtt_ms == nil {
                refresh(force: true, mode: .light, userInitiated: false)
            }
            if checkProtection { runAutopilot() }
            refreshSystemURLRouterStatus()
        }
    }

    private func desiredTimerInterval() -> TimeInterval? {
        if isSystemAsleep {
            return nil
        }
        if !isPathSatisfied && !isUIVisible {
            return nil
        }
        if isUIVisible {
            return isPathSatisfied ? 3.0 : 8.0
        }
        if !snapshot.isSafe {
            // Back off cleanly when persistently offline or on a non-bound network with UI hidden.
            // A running Claude is waiting on this exit: re-check sooner so recovery shows fast.
            let steps: [TimeInterval] = snapshot.anyClaudeRunning ? [3.0, 5.0, 8.0, 15.0] : [4.0, 8.0, 15.0, 30.0]
            return steps[min(persistentUnsafeTicks, steps.count - 1)]
        }
        if snapshot.anyClaudeRunning {
            return (isLowPowerMode || isScreenOff) ? 10.0 : 4.0
        }
        return (isLowPowerMode || isScreenOff) ? 25.0 : 15.0
    }

    func rescheduleTimer() {
        syncMihomoMonitorCadence()
        let target = desiredTimerInterval()
        if target == currentTimerInterval {
            return
        }
        timer?.invalidate()
        timer = nil
        currentTimerInterval = target

        guard let interval = target else { return }
        let newTimer = Timer.scheduledTimer(withTimeInterval: interval, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self = self, !self.isSystemAsleep else { return }
                self.refresh(force: false, mode: .light, userInitiated: false)
            }
        }
        newTimer.tolerance = min(interval * 0.15, 2.0)
        timer = newTimer
    }

    nonisolated private static func captureConfigFilesStamp(configDir: String) -> String {
        let fm = FileManager.default
        let names = [
            "expected_ip",
            "proxy_port",
            "gate_port",
            "gate_enabled",
            "gate_keep_alive",
            "gate_block_telemetry",
            "oauth_browser_mode",
            "target_tz",
            "hide_original",
            "usage_guard_strict"
        ]
        return names.map { name in
            let path = "\(configDir)/\(name)"
            guard let attrs = try? fm.attributesOfItem(atPath: path) else { return "\(name):-" }
            let size = (attrs[.size] as? NSNumber)?.int64Value ?? 0
            let mtime = (attrs[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
            return "\(name):\(size):\(Int64(mtime * 1000))"
        }.joined(separator: "|")
    }

    func startMonitoring(initialFullProbe: Bool = false) {
        MihomoNodeSwitcher.shared.attach(vm: self)
        SpaceTransition.shared.attach(vm: self)
        SpaceLaunchers.cleanupLegacyLaunchers()
        refresh(force: true, mode: initialFullProbe ? .full : .light)
        rescheduleTimer()
        runAutopilot()

        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) { [weak self] in
            guard let self = self else { return }
            if self.purity == nil {
                self.refreshPurity(silent: true)
            }
        }
        purityTimer?.invalidate()
        let pTimer = Timer.scheduledTimer(withTimeInterval: 14400.0, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.handleScheduledPurityTick() }
        }
        pTimer.tolerance = 600.0
        purityTimer = pTimer

        DispatchQueue.main.asyncAfter(deadline: .now() + 8.0) { [weak self] in self?.checkForUpdates(manual: false) }
        updateTimer?.invalidate()
        let uTimer = Timer.scheduledTimer(withTimeInterval: 21600.0, repeats: true) { [weak self] _ in
            Task { @MainActor in guard let self = self, !self.isSystemAsleep else { return }; self.checkForUpdates(manual: false) }
        }
        uTimer.tolerance = 900.0
        updateTimer = uTimer

        let wsCenter = NSWorkspace.shared.notificationCenter
        for existing in workspaceObservers {
            wsCenter.removeObserver(existing)
        }
        workspaceObservers.removeAll()

        let launchObs = wsCenter.addObserver(
            forName: NSWorkspace.didLaunchApplicationNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            if Self.isClaudeDesktopNotification(note) {
                Task { @MainActor in
                    self?.auditDefensesImmediately()
                }
            } else if Self.isAegisNotification(note) {
                Task { @MainActor in
                    self?.handleAegisRunningChange(running: true)
                }
            }
        }

        let terminateObs = wsCenter.addObserver(
            forName: NSWorkspace.didTerminateApplicationNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            if Self.isClaudeDesktopNotification(note) {
                Task { @MainActor in
                    self?.auditDefensesImmediately()
                }
            } else if Self.isAegisNotification(note) {
                Task { @MainActor in
                    self?.handleAegisRunningChange(running: false)
                }
            }
        }

        // True system sleep synchronously freezes the 0ms Proxy Gate BEFORE macOS suspends;
        // screen sleep / lock NEVER blinds watchers or auto-kill!
        let willSleepObs = wsCenter.addObserver(
            forName: NSWorkspace.willSleepNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            _ = RustCoreBridge.controlGateDaemon(action: "freeze", reason: "system_sleep")
            MainActor.assumeIsolated {
                guard let self else { return }
                self.gateClosedAt = Date()
                self.isSystemAsleep = true
                self.mihomoMonitor.setPaused(true)
                self.rescheduleTimer()
            }
        }

        let didWakeObs = wsCenter.addObserver(
            forName: NSWorkspace.didWakeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                let wasAsleep = self.isSystemAsleep
                self.isSystemAsleep = false
                self.isScreenOff = false
                self.consecutiveUnreachableCount = 0
                self.mihomoMonitor.setPaused(false)
                self.rescheduleTimer()
                self.auditDefensesImmediately()
                self.runAutopilot()
                if wasAsleep {
                    self.beginNetworkSettling(probeDelayNs: 1_200_000_000, windowSeconds: 7.0)
                } else {
                    self.refresh(force: true, mode: .light, resetPool: true)
                }
            }
        }

        let screenSleepObs = wsCenter.addObserver(
            forName: NSWorkspace.screensDidSleepNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.isScreenOff = true
                self.mihomoMonitor.setLowPowerMode(true)
                self.rescheduleTimer()
            }
        }

        let screenWakeObs = wsCenter.addObserver(
            forName: NSWorkspace.screensDidWakeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.isScreenOff = false
                self.mihomoMonitor.setLowPowerMode(self.isLowPowerMode)
                self.rescheduleTimer()
                guard !self.isSystemAsleep else { return }
                let isStale = self.lastRefreshAt.map { Date().timeIntervalSince($0) >= 3.0 } ?? true
                if isStale {
                    self.refresh(force: true, mode: .light)
                }
            }
        }

        workspaceObservers = [
            launchObs,
            terminateObs,
            willSleepObs,
            screenSleepObs,
            didWakeObs,
            screenWakeObs
        ]

        pathMonitor?.cancel()
        let monitor = NWPathMonitor()
        monitor.pathUpdateHandler = { [weak self] path in
            let ifaceNames = path.availableInterfaces.map(\.name).sorted()
            let hasUtun = ifaceNames.contains { $0.hasPrefix("utun") }
            let satisfied = path.status == .satisfied
            let sig = "\(path.status)|\(ifaceNames.joined(separator: ","))|\(path.isExpensive)|\(path.isConstrained)"
            Task { @MainActor in
                guard let self = self else { return }
                let hadUtun = self.lastHadUtun
                self.lastHadUtun = hasUtun
                let firstEvent = self.lastPathSignature == nil
                let changed = self.lastPathSignature != nil && self.lastPathSignature != sig
                self.lastPathSignature = sig
                self.isPathSatisfied = satisfied
                if firstEvent && !satisfied {
                    self.gateClosedAt = Date()
                    Task.detached(priority: .userInitiated) { _ = RustCoreBridge.controlGateDaemon(action: "trip", reason: "tun_lost") }
                    self.handleNetworkOffline()
                    return
                }
                if changed && !self.isSystemAsleep {
                    // 0ms fail-closed cut when TUN drops or interface disconnects (eliminates 800ms leak window).
                    if !satisfied || (hadUtun && !hasUtun) {
                        self.gateClosedAt = Date()
                        Task.detached(priority: .userInitiated) {
                            _ = RustCoreBridge.controlGateDaemon(action: "trip", reason: "tun_lost")
                        }
                    }
                    if !satisfied {
                        self.handleNetworkOffline()
                    } else {
                        self.beginNetworkSettling(probeDelayNs: 1_500_000_000, windowSeconds: 7.0)
                    }
                }
            }
        }
        monitor.start(queue: DispatchQueue.global(qos: .background))
        self.pathMonitor = monitor

        routeWatcher.start { [weak self] _ in
            Task { @MainActor in
                guard let self, !self.isSystemAsleep, self.isPathSatisfied else { return }
                self.beginNetworkSettling(probeDelayNs: 1_200_000_000, windowSeconds: 7.0)
            }
        }

        // Low Power Mode adaptive throttling
        if let existingPower = powerObserver {
            NotificationCenter.default.removeObserver(existingPower)
        }
        powerObserver = NotificationCenter.default.addObserver(
            forName: .NSProcessInfoPowerStateDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self = self else { return }
                self.isLowPowerMode = ProcessInfo.processInfo.isLowPowerModeEnabled
                self.mihomoMonitor.setLowPowerMode(self.isLowPowerMode || self.isScreenOff)
                self.rescheduleTimer()
            }
        }

        // Kernel kqueue VNODE watchers (0% idle CPU, Apple Silicon E-Core queue)
        for w in vnodeWatchers { w.stop() }
        vnodeWatchers.removeAll()
        configWatcherArmed = false
        claudeDirWatcherArmed = false
        // Use a 2s debounce on /Applications so Finder DMG drags have time to begin cleanly,
        // paired with Rust's bundle-completeness & 3s settle guard in `app_vault.rs`.
        let appsWatcher = VnodeWatcher(path: "/Applications", debounceInterval: 2.0) { [weak self] in
            Task { @MainActor in
                guard let self = self, !self.isSystemAsleep else { return }
                if FileManager.default.fileExists(atPath: "/Applications/Claude.app") {
                    self.hideOriginalRetryCount = 0
                    self.auditDefensesImmediately()
                }
            }
        }
        if appsWatcher.start() { vnodeWatchers.append(appsWatcher) }
        ensureConfigWatchers()

        // Dual-layer Clash Verge Rev / Mihomo real-time proxy switch & TUN monitor
        mihomoMonitor.start(
            onInfoUpdated: { [weak self] state in
                Task { @MainActor in self?.updateMihomoProxyState(state) }
            },
            onRouteChanged: { [weak self] in
                Task { @MainActor in self?.beginExitVerification() }
            },
            onChange: { [weak self] _ in
                Task { @MainActor in self?.handleMihomoProxyChange() }
            }
        )
        startGateWatch()
        rescheduleTimer()
    }

    /// Arm kqueue directory watchers for `~/.config/claude-guard` and `~/.claude` once they exist
    /// (called at startup AND right after first-run onboarding creates those directories).
    func ensureConfigWatchers() {
        let homePath = FileManager.default.homeDirectoryForCurrentUser.path
        let configDir = "\(homePath)/.config/claude-guard"
        if !configWatcherArmed && FileManager.default.fileExists(atPath: configDir) {
            self.lastConfigFilesStamp = Self.captureConfigFilesStamp(configDir: configDir)
            let cfgWatcher = VnodeWatcher(path: configDir, debounceInterval: 0.50) { [weak self] in
                let newStamp = Self.captureConfigFilesStamp(configDir: configDir)
                Task { @MainActor in
                    guard let self = self, !self.isSystemAsleep else { return }
                    guard newStamp != self.lastConfigFilesStamp else { return }
                    self.lastConfigFilesStamp = newStamp
                    self.refresh(force: true, mode: .light, resetPool: true)
                }
            }
            if cfgWatcher.start() {
                vnodeWatchers.append(cfgWatcher)
                configWatcherArmed = true
            }
        }
        let claudeDir = "\(homePath)/.claude"
        if !claudeDirWatcherArmed && FileManager.default.fileExists(atPath: claudeDir) {
            let settingsWatcher = VnodeWatcher(path: claudeDir, debounceInterval: 0.50) { [weak self] in
                Task { @MainActor in
                    guard let self = self, !self.isSystemAsleep else { return }
                    self.auditDefensesImmediately()
                }
            }
            if settingsWatcher.start() {
                vnodeWatchers.append(settingsWatcher)
                claudeDirWatcherArmed = true
            }
        }
    }

    func auditDefensesImmediately() {
        guard !isAuditingDefenses else { return }
        isAuditingDefenses = true
        Task.detached(priority: .userInitiated) {
            let defenses = RustCoreBridge.fetchLocalDefenses()
            await MainActor.run {
                self.isAuditingDefenses = false
                guard let defenses = defenses else { return }
                let updated = self.snapshot.replacingDefenses(defenses)
                self.snapshot = updated
                self.loginAutoStart = defenses.login_item_enabled
                self.onStatusChange?(updated, self.purity)
                self.rescheduleTimer()

                if defenses.original_app_exposed && defenses.hideOriginalPreference {
                    self.triggerAutoHideOriginalAppIfNeeded()
                }

                if self.autoKillOnBreach {
                    if updated.desktopUnprotected {
                        self.emergencyKillClaude(
                            includeCLI: false,
                            reason: "发现未经保护启动的 Claude 桌面版（进程 #\(defenses.desktop_pid ?? "?")），它可能绕过代理直连，已立即关闭以防真实 IP 泄露"
                        )
                    }
                    if updated.hasUnprotectedCLI {
                        self.killUnprotectedCLI(
                            pids: defenses.unprotected_cli_pids,
                            details: defenses.unprotectedCLIDetails
                        )
                    }
                }
            }
        }
    }

    func refresh(
        force: Bool = false,
        mode: TelemetryProbeMode? = nil,
        resetPool: Bool = false,
        userInitiated: Bool = false,
        skipApiOverride: Bool? = nil
    ) {
        let resolvedMode: TelemetryProbeMode = mode ?? (userInitiated ? .full : .light)
        if isProbeInFlight {
            if force || userInitiated {
                let mergedMode: TelemetryProbeMode =
                    (pendingRefresh?.mode == .full || resolvedMode == .full) ? .full : .light
                let mergedReset = (pendingRefresh?.resetPool ?? false) || resetPool
                let mergedUser = (pendingRefresh?.userInitiated ?? false) || userInitiated
                let mergedSkip: Bool? = (mergedMode == .full || mergedUser) ? nil : (skipApiOverride ?? pendingRefresh?.skipApiOverride)
                pendingRefresh = (mergedMode, mergedReset, mergedUser, mergedSkip)
                // Urgent post-change check: the routine tick in flight yields (returns nil) at once.
                if resetPool { RustCoreBridge.preemptProbes() }
                if mergedUser {
                    isRefreshing = true
                }
            }
            return
        }
        if !force, !userInitiated, let last = lastRefreshAt, Date().timeIntervalSince(last) < 1.8 {
            return
        }
        let startedAt = Date()
        lastRefreshAt = startedAt
        isProbeInFlight = true
        if userInitiated {
            isRefreshing = true
        }
        let apiFresh = snapshot.api_latency.warm_rtt_ms != nil && (snapshot.api_latency.sample_age_secs ?? 999) < 55
        let skipApi: Bool = skipApiOverride ?? (
            resolvedMode == .light
                && !userInitiated
                && (!snapshot.isSafe || (!isUIVisible && !resetPool && !snapshot.anyClaudeRunning && apiFresh))
        )
        let priority: TaskPriority = (isUIVisible || force || userInitiated) ? .userInitiated : .utility
        Task.detached(priority: priority) {
            let result = RustCoreBridge.fetchTelemetry(mode: resolvedMode, resetPool: resetPool, skipApi: skipApi)
            await MainActor.run {
                self.isProbeInFlight = false
                if let next = self.pendingRefresh {
                    self.pendingRefresh = nil
                    if !next.userInitiated {
                        self.isRefreshing = false
                    }
                    self.applyTelemetryResult(result, startedAt: startedAt, skippedApi: skipApi)
                    self.refresh(
                        force: true,
                        mode: next.mode,
                        resetPool: next.resetPool,
                        userInitiated: next.userInitiated,
                        skipApiOverride: next.skipApiOverride
                    )
                    return
                }
                self.isRefreshing = false
                self.applyTelemetryResult(result, startedAt: startedAt, skippedApi: skipApi)
            }
        }
    }

    private func applyTelemetryResult(_ result: TelemetrySnapshot?, startedAt: Date, skippedApi: Bool = false) {
        guard let result = result else { return }
        let ownsHold = ownsVerifyingHold(result: result, startedAt: startedAt)
        defer { finishExitVerification(startedAt: startedAt) }
        if self.snapshot != result {
            self.snapshot = result
        }
        if self.loginAutoStart != result.defenses.login_item_enabled {
            self.loginAutoStart = result.defenses.login_item_enabled
        }
        self.onStatusChange?(result, self.purity)
        self.rescheduleTimer()

        if result.defenses.original_app_exposed && result.defenses.hideOriginalPreference {
            triggerAutoHideOriginalAppIfNeeded()
        }

        if result.isSafe {
            let hadOutage = self.hasNotifiedCurrentOutageToast
            let wasTransitioning = self.networkPhase != .steady
            self.hasNotifiedCurrentOutageToast = false
            self.clearNetworkTransitionOnSafe()
            let mode = result.defenses.gateModeValue
            if result.defenses.isGateRunning && (mode == "frozen_sleep" || mode == "tripped_drift" || ownsHold),
               startedAt > gateClosedAt, result.exitRegionKnown {
                let reopenToast: String? = (hadOutage || (self.isUIVisible && !wasTransitioning && !ownsHold))
                    ? "网络已恢复正常，断线保护已自动重新放行"
                    : nil
                self.controlGateDaemon(action: "open", reason: nil, toast: reopenToast)
            }
            self.onStatusChange?(result, self.purity)
            self.rescheduleTimer()
            self.reconcileStalePurityIfNeeded(for: result)
            if skippedApi && result.api_latency.warm_rtt_ms == nil && !self.isSystemAsleep && self.pendingRefresh == nil {
                self.refresh(force: true, mode: .light, resetPool: false, userInitiated: false, skipApiOverride: false)
            }
            return
        }
        // Entering a space / measuring its exit: the mismatch is expected and the gate is paused.
        if spaceTransitionActive { return }
        if MihomoNodeSwitcher.shared.isSwitching { return }

        if self.autoKillOnBreach {
            self.handleUnsafeTelemetry(result)
        }
    }

    func refreshPurity(silent: Bool = false) {
        guard !isAuditing else { return }
        isAuditing = true
        Task.detached(priority: silent ? .utility : .userInitiated) {
            let report = RustCoreBridge.fetchPurity()
            await MainActor.run {
                self.isAuditing = false
                if let report = report {
                    self.purity = report
                    self.onStatusChange?(self.snapshot, report)
                    if !silent {
                        self.showToast("全面体检完成：\(report.purity_score) 分（\(report.grade) 级）")
                    }
                } else if !silent {
                    self.showToast("全面体检失败，请检查代理连通性")
                }
            }
        }
    }

    func runFullCheckup(silent: Bool = false) {
        guard !isAuditing else { return }
        isAuditing = true
        let autoKill = autoKillOnBreach
        Task.detached(priority: silent ? .utility : .userInitiated) {
            let report = RustCoreBridge.runPatrol(notify: silent, autoKill: autoKill)
            await MainActor.run {
                self.isAuditing = false
                if let report = report {
                    let updatedSnap = self.snapshot.replacingDefenses(report.defenses)
                    self.snapshot = updatedSnap
                    self.loginAutoStart = report.defenses.login_item_enabled
                    self.purity = report.purity
                    self.onStatusChange?(updatedSnap, report.purity)
                    self.rescheduleTimer()
                    self.refresh(force: true)
                    if !silent, report.status == "offline" { self.showToast("这次连不上网络，没有完成体检，请确认代理已开启后再试") } else if !silent {
                        if report.passed {
                            if !report.auto_healed.isEmpty {
                                self.showToast("全面体检通过（已自动修复 \(report.auto_healed.count) 项）· \(report.purity_score) 分")
                            } else {
                                self.showToast("全面体检通过 · 纯净度 \(report.purity_score) 分（\(report.grade) 级）")
                            }
                        } else {
                            self.showToast("体检发现 \(report.alerts.count) 项异常，请查看纯净度详情")
                        }
                    }
                } else if !silent {
                    self.showToast("全面体检失败，请检查代理连通性")
                }
            }
        }
    }

    private func triggerAutoHideOriginalAppIfNeeded() {
        guard !isHidingOriginalApp, hideOriginalRetryCount < 12 else { return }
        isHidingOriginalApp = true
        Task.detached(priority: .utility) { [weak self] in
            let actions = RustCoreBridge.hideOriginalApp()
            let userAppsClaude = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications/Claude.app").path
            let stillExposed = FileManager.default.fileExists(atPath: "/Applications/Claude.app")
                || FileManager.default.fileExists(atPath: userAppsClaude)
            await MainActor.run { [weak self] in
                guard let self else { return }
                self.isHidingOriginalApp = false
                if !actions.isEmpty {
                    self.hideOriginalRetryCount = 0
                    self.hideOriginalRetryTask?.cancel()
                    self.hideOriginalRetryTask = nil
                    if self.isUIVisible {
                        self.showToast("已将新安装的 Claude.app 移入安全隔离仓")
                    }
                    self.auditDefensesImmediately()
                } else if stillExposed && self.hideOriginalRetryCount < 12 {
                    // Finder DMG copy or auto-updater is still writing Claude.app; retry calmly once settled.
                    self.hideOriginalRetryCount += 1
                    self.hideOriginalRetryTask?.cancel()
                    self.hideOriginalRetryTask = Task { @MainActor [weak self] in
                        try? await Task.sleep(nanoseconds: 3_000_000_000)
                        guard !Task.isCancelled, let self, !self.isSystemAsleep else { return }
                        self.triggerAutoHideOriginalAppIfNeeded()
                    }
                }
            }
        }
    }

    func showToast(_ msg: String) {
        guard !spaceTransitionActive else { return }
        toastDismissTask?.cancel()
        withAnimation(.easeInOut(duration: 0.2)) {
            toastMessage = msg
        }
        toastDismissTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            guard !Task.isCancelled, let self = self else { return }
            withAnimation(.easeInOut(duration: 0.2)) {
                if self.toastMessage == msg {
                    self.toastMessage = nil
                }
            }
        }
    }
}
