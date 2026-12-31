import Cocoa
import SwiftUI
import Combine
import Network

// MARK: - ViewModel

enum ShieldTab: String, CaseIterable {
    case radar = "防护概览"
    case purity = "网络体检"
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
    @Published var purity: PurityReport? {
        didSet { purityRevision = purity == nil ? nil : launchCheckRevision }
    }
    var purityRevision: LaunchCheckRevision?
    @Published var gateStatus: ProxyGateStatusModel?
    @Published var pfStatus: PfGuardStatusModel? {
        didSet {
            pfRevision &+= 1
            if oldValue != pfStatus { onStatusChange?(snapshot, purity) }
        }
    }
    var pfRevision: UInt64 = 0
    var defenseProgress: String {
        "\(ProtectionReadiness.score(protectionChecklist))/\(TelemetrySnapshot.defenseCount)"
    }
    @Published var aegisStatus: AegisStatusModel?
    @Published var profileStore: ProfileStoreModel? {
        didSet {
            if oldValue?.active_profile_id != profileStore?.active_profile_id
                || oldValue?.activeProfile != profileStore?.activeProfile {
                profileRevision &+= 1
                lastRefreshAt = nil
            }
        }
    }
    var profileRevision: UInt64 = 0
    var pendingPurityRefreshAfterAudit = false
    var routeRevision: UInt64 = 0
    var routeAuditTask: Task<Void, Never>?
    @Published var selectedTab: ShieldTab = .radar
    @Published var isRefreshing: Bool = false
    @Published var isReconnectingNode: Bool = false
    @Published var isAuditing: Bool = false
    @Published var isCheckingLaunch: Bool = false
    @Published var isOpeningAegis: Bool = false
    @Published var isCheckingProxyMode: Bool = false
    @Published var isRepairingProtection = false
    @Published var isTogglingPf: Bool = false
    @Published var isMutatingProfile: Bool = false
    @Published var isUninstalling = false
    @Published var networkPhase: NetworkTransitionPhase = .steady
    @Published var isRetryingTransientProbe: Bool = false
    @Published var mihomoProxyState: MihomoProxyState = .unknown
    @Published var isSystemURLRouterActive: Bool = false
    @Published var patrolPermission: PatrolPermissionStatus = .checking
    @Published var isCheckingPatrolPermission: Bool = false
    @Published var isRequestingPatrolNotification: Bool = false
    /// True only when both CLI OAuth shim and macOS default http(s) routing (when Aegis takeover is ON) are live.
    var loginTakeover: LoginTakeover {
        LoginTakeover.evaluate(locked: snapshot.defenses.oauth_locked, aegis: aegisStatus,
                               routerActive: isSystemURLRouterActive)
    }
    var isDesktopLoginTakeoverVerified: Bool { loginTakeover == .active }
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
    @Published var lastUpdateCheckAt: Date?
    let updateProgress = UpdateProgressState()
    let updateScheduler = UpdateScheduleState()
    @Published var automaticUpdateChecks = UpdatePreferences.automatic() {
        didSet {
            UpdatePreferences.setAutomatic(automaticUpdateChecks)
            if automaticUpdateChecks {
                checkForUpdatesIfStale(delaySeconds: 1)
            } else {
                updateScheduler.cancelAutomaticCheck()
            }
        }
    }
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
    var onShowLaunchGuard: ((LaunchGuardContext, String?) -> Void)?
    var onShowUsageAdvice: ((UsageFindingModel, Bool) -> Void)?
    var onShowDashboard: ((ShieldDashboardSection, Bool) -> Void)?

    private var timer: Timer?
    private var purityTimer: Timer?
    private var updateTimer: Timer?
    private var pathMonitor: NWPathMonitor?
    private let routeWatcher = SystemRouteWatcher()
    private var lastHadUtun: Bool = false
    private var workspaceObservers: [NSObjectProtocol] = []
    private var powerObserver: NSObjectProtocol?
    private var appsWatcher: VnodeWatcher?
    private var configWatcher: VnodeWatcher?
    private var claudeDirWatcher: VnodeWatcher?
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
    var lastRefreshAt: Date? {
        didSet {
            let current = RouteFreshness.isCurrent(lastRefreshAt)
            if hasLiveRoute != current { hasLiveRoute = current }
            routeExpiry?.cancel()
            guard current, let sample = lastRefreshAt else { return }
            let expiry = DispatchWorkItem { [weak self] in
                guard let self, self.lastRefreshAt == sample else { return }
                self.lastRefreshAt = nil
                self.onStatusChange?(self.snapshot, self.purity)
            }
            routeExpiry = expiry
            DispatchQueue.main.asyncAfter(deadline: .now() + max(0, RouteFreshness.maxAge + sample.timeIntervalSinceNow),
                                          execute: expiry)
        }
    }
    private var routeExpiry: DispatchWorkItem?
    @Published private(set) var hasLiveRoute = false
    private var lastProbeAttemptAt: Date?
    var gateClosedAt = Date.distantPast // auto-reopen only trusts probes STARTED after the last close
    var recoveryProbeEpoch: UInt64?
    var gateEpoch: UInt64 = 0
    var verificationTimeout: Task<Void, Never>?
    var gateProbeTask: Task<Void, Never>?
    private var configWatcherArmed = false
    private var claudeDirWatcherArmed = false
    private var currentTimerInterval: TimeInterval?
    var isSystemAsleep: Bool = false
    var isScreenOff: Bool = false
    var isLowPowerMode: Bool = ProcessInfo.processInfo.isLowPowerModeEnabled
    private var isAuditingDefenses: Bool = false
    var isHidingOriginalApp: Bool = false
    var hideOriginalRetryCount: Int = 0
    var hideOriginalRetryTask: Task<Void, Never>?
    private(set) var isProbeInFlight: Bool = false
    var latestHiddenGateStatus: ProxyGateStatusModel?
    var inFlightKillCLIPIDs: Set<String> = []
    var pathDebounceTask: Task<Void, Never>?
    var networkSettleEndTask: Task<Void, Never>?
    var graceRecheckTask: Task<Void, Never>?
    var routerRecheckTask: Task<Void, Never>?
    var deferredPurityCheckTask: Task<Void, Never>?
    var lastAutoRouterPromptAt: Date = .distantPast
    var lastAutoPurityRecoveryAt: Date = .distantPast
    private var toastDismissTask: Task<Void, Never>?
    private(set) var pendingRefresh: TelemetryRequest?
    @Published var liveExit = LiveExitState()

    var isUIVisible: Bool { isPopoverVisible || isDashboardVisible }

    init() {
        self.dismissedPfReminder = UserDefaults.standard.bool(forKey: "dismissedPfReminder")
        self.autoKillOnBreach = UserDefaults.standard.object(forKey: "autoKillOnBreach") as? Bool ?? true
        self.dismissedUpdateVersion = UserDefaults.standard.string(forKey: "dismissedUpdateVersion")
        self.lastUpdateCheckAt = Self.loadLastUpdateCheckAt()
        let cachedSnap = RustCoreBridge.loadCachedTelemetry() ?? .initial
        self.snapshot = cachedSnap
        self.purity = RustCoreBridge.loadCachedPurity()
        self.loginAutoStart = cachedSnap.defenses.login_item_enabled
    }

    deinit {
        timer?.invalidate(); purityTimer?.invalidate(); updateTimer?.invalidate()
        routeExpiry?.cancel()
        updateScheduler.cancelAll()
        verificationTimeout?.cancel(); gateProbeTask?.cancel(); pathDebounceTask?.cancel()
        networkSettleEndTask?.cancel(); graceRecheckTask?.cancel(); routerRecheckTask?.cancel()
        deferredPurityCheckTask?.cancel(); routeAuditTask?.cancel(); hideOriginalRetryTask?.cancel()
        toastDismissTask?.cancel(); pathMonitor?.cancel()
        routeWatcher.stop(); mihomoMonitor.stop()
        appsWatcher?.stop(); configWatcher?.stop(); claudeDirWatcher?.stop()
        for observer in workspaceObservers { NSWorkspace.shared.notificationCenter.removeObserver(observer) }
        if let pObs = powerObserver { NotificationCenter.default.removeObserver(pObs) }
    }

    func setPopoverVisible(_ visible: Bool) {
        guard isPopoverVisible != visible else { return }
        isPopoverVisible = visible
        rescheduleTimer()
        if visible {
            flushHiddenGateStatus()
            let needsLive = lastRefreshAt.map { Date().timeIntervalSince($0) >= 2.2 } ?? true
            if !loadingInitialState && !isProbeInFlight && (needsLive || snapshot.api_latency.warm_rtt_ms == nil) {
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
            flushHiddenGateStatus()
            let needsLive = lastRefreshAt.map { Date().timeIntervalSince($0) >= 2.2 } ?? true
            if !loadingInitialState && !isProbeInFlight && (needsLive || snapshot.api_latency.warm_rtt_ms == nil) {
                refresh(force: true, mode: .light, userInitiated: false)
            }
            if checkProtection { runAutopilot() }
            refreshSystemURLRouterStatus()
        }
    }

    private func desiredTimerInterval() -> TimeInterval? {
        if isSystemAsleep { return nil }
        if !isPathSatisfied && !isUIVisible { return nil }
        if isUIVisible {
            if !isPathSatisfied { return 8.0 }
            // Keep Popover or degraded states responsive (3s); calm steady Console polls at 6s since LiveExitWatch pushes instantly.
            return (isPopoverVisible || !snapshot.isSafe) ? 3.0 : 6.0
        }
        if !snapshot.isSafe {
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
        if target == currentTimerInterval { return }
        timer?.invalidate(); timer = nil; currentTimerInterval = target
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
            "expected_ip", "proxy_port", "gate_port", "gate_enabled", "gate_keep_alive",
            "gate_block_telemetry", "oauth_browser_mode", "target_tz", "hide_original", "usage_guard_strict"
        ]
        return names.map { name in
            let path = "\(configDir)/\(name)"
            guard let attrs = try? fm.attributesOfItem(atPath: path) else { return "\(name):-" }
            let size = (attrs[.size] as? NSNumber)?.int64Value ?? 0
            let mtime = (attrs[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
            return "\(name):\(size):\(Int64(mtime * 1000))"
        }.joined(separator: "|")
    }

    private(set) var loadingInitialState = false

    func startMonitoring() {
        MihomoNodeSwitcher.shared.attach(vm: self)
        SpaceTransition.shared.attach(vm: self)
        SpaceLaunchers.cleanupLegacyLaunchers()
        // Bind the first probe to the actual daemon and profile revisions. Otherwise
        // their first replies invalidate a cold, multi-sample measurement in flight.
        loadingInitialState = true
        startGateWatch()
        let rev = profileRevision, epoch = gateEpoch
        Task.detached(priority: .userInitiated) {
            let profiles = RustCoreBridge.fetchProfiles()
            let gate = RustCoreBridge.fetchGateDaemonStatus()
            await MainActor.run {
                if rev == self.profileRevision, !self.isMutatingProfile, let profiles {
                    self.profileStore = profiles
                }
                self.applyGateReply(gate, startedAt: epoch)
                self.loadingInitialState = false
                guard self.isPathSatisfied, !self.isSystemAsleep, !self.spaceTransitionActive else { return }
                self.refresh(force: true, mode: .light, skipApiOverride: true)
            }
        }
        rescheduleTimer()
        runAutopilot()
        refreshPatrolPermissionStatus()

        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) { [weak self] in
            guard let self = self else { return }
            if self.purity == nil || self.purityRevision != self.launchCheckRevision { self.refreshPurity(silent: true) }
        }
        purityTimer?.invalidate()
        let pTimer = Timer.scheduledTimer(withTimeInterval: 14400.0, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.handleScheduledPurityTick() }
        }
        pTimer.tolerance = 600.0
        purityTimer = pTimer

        checkForUpdatesIfStale(delaySeconds: 8.0)
        updateTimer?.invalidate()
        let uTimer = Timer.scheduledTimer(withTimeInterval: 15 * 60, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.checkForUpdatesIfStale() }
        }
        uTimer.tolerance = 90.0
        updateTimer = uTimer

        let wsCenter = NSWorkspace.shared.notificationCenter
        for existing in workspaceObservers { wsCenter.removeObserver(existing) }
        workspaceObservers.removeAll()

        let launchObs = wsCenter.addObserver(forName: NSWorkspace.didLaunchApplicationNotification, object: nil, queue: .main) { [weak self] note in
            if Self.isClaudeDesktopNotification(note) {
                Task { @MainActor in self?.auditDefensesImmediately() }
            } else if Self.isAegisNotification(note) {
                Task { @MainActor in self?.handleAegisRunningChange(running: true) }
            }
        }
        let terminateObs = wsCenter.addObserver(forName: NSWorkspace.didTerminateApplicationNotification, object: nil, queue: .main) { [weak self] note in
            if Self.isClaudeDesktopNotification(note) {
                Task { @MainActor in self?.auditDefensesImmediately() }
            } else if Self.isAegisNotification(note) {
                Task { @MainActor in self?.handleAegisRunningChange(running: false) }
            }
        }
        // True system sleep synchronously freezes the 0ms Proxy Gate BEFORE macOS suspends;
        // screen sleep / lock NEVER blinds watchers or auto-kill!
        let willSleepObs = wsCenter.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
            _ = RustCoreBridge.controlGateDaemon(action: "freeze_if_open", reason: "system_sleep")
            MainActor.assumeIsolated {
                guard let self else { return }
                self.gateClosedAt = Date()
                self.isSystemAsleep = true
                self.lastRefreshAt = nil
                self.gateEpoch &+= 1
                self.isRetryingTransientProbe = false
                self.graceRecheckTask?.cancel(); self.graceRecheckTask = nil
                self.mihomoMonitor.setPaused(true)
                self.rescheduleTimer()
            }
        }
        let didWakeObs = wsCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                let wasAsleep = self.isSystemAsleep
                self.isSystemAsleep = false; self.isScreenOff = false
                self.consecutiveUnreachableCount = 0; self.isRetryingTransientProbe = false
                self.mihomoMonitor.setPaused(false)
                self.rescheduleTimer()
                self.auditDefensesImmediately()
                self.runAutopilot()
                if wasAsleep {
                    self.beginNetworkSettling()
                    self.checkForUpdatesIfStale(delaySeconds: 9.0)
                } else {
                    self.refresh(force: true, mode: .light, resetPool: true)
                }
            }
        }
        let screenSleepObs = wsCenter.addObserver(forName: NSWorkspace.screensDidSleepNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.isScreenOff = true; self.mihomoMonitor.setLowPowerMode(true); self.rescheduleTimer()
            }
        }
        let screenWakeObs = wsCenter.addObserver(forName: NSWorkspace.screensDidWakeNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.isScreenOff = false; self.mihomoMonitor.setLowPowerMode(self.isLowPowerMode); self.rescheduleTimer()
                guard !self.isSystemAsleep else { return }
                let isStale = self.lastRefreshAt.map { Date().timeIntervalSince($0) >= 3.0 } ?? true
                if isStale { self.refresh(force: true, mode: .light) }
            }
        }
        workspaceObservers = [launchObs, terminateObs, willSleepObs, screenSleepObs, didWakeObs, screenWakeObs]

        pathMonitor?.cancel()
        let monitor = NWPathMonitor()
        monitor.pathUpdateHandler = { [weak self] path in
            let ifaceNames = path.availableInterfaces.map(\.name).sorted()
            let hasUtun = ifaceNames.contains { $0.hasPrefix("utun") }
            let satisfied = path.status == .satisfied
            let sig = "\(path.status)|\(ifaceNames.joined(separator: ","))|\(path.isExpensive)|\(path.isConstrained)"
            Task { @MainActor in
                guard let self = self else { return }
                let hadUtun = self.lastHadUtun; self.lastHadUtun = hasUtun
                let firstEvent = self.lastPathSignature == nil
                let changed = self.lastPathSignature != nil && self.lastPathSignature != sig
                self.lastPathSignature = sig; self.isPathSatisfied = satisfied
                if firstEvent && !satisfied {
                    self.gateClosedAt = Date()
                    GateControlQueue.shared.enqueue(action: "trip_if_open", reason: "tun_lost")
                    self.handleNetworkOffline()
                    return
                }
                if changed && !self.isSystemAsleep {
                    // 0ms fail-closed cut when TUN drops or interface disconnects (eliminates 800ms leak window).
                    if !satisfied || (hadUtun && !hasUtun) {
                        self.gateClosedAt = Date()
                        GateControlQueue.shared.enqueue(action: "trip_if_open", reason: "tun_lost")
                    }
                    if !satisfied {
                        self.handleNetworkOffline()
                    } else {
                        self.beginNetworkSettling()
                        self.checkForUpdatesIfStale(delaySeconds: 8.0)
                    }
                }
            }
        }
        monitor.start(queue: DispatchQueue.global(qos: .background))
        self.pathMonitor = monitor

        routeWatcher.start { [weak self] _ in
            Task { @MainActor in
                guard let self, !self.isSystemAsleep, self.isPathSatisfied else { return }
                self.beginNetworkSettling()
            }
        }

        if let existingPower = powerObserver { NotificationCenter.default.removeObserver(existingPower) }
        powerObserver = NotificationCenter.default.addObserver(forName: .NSProcessInfoPowerStateDidChange, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in
                guard let self = self else { return }
                self.isLowPowerMode = ProcessInfo.processInfo.isLowPowerModeEnabled
                self.mihomoMonitor.setLowPowerMode(self.isLowPowerMode || self.isScreenOff)
                self.rescheduleTimer()
            }
        }

        // Kernel kqueue VNODE watchers (0% idle CPU, Apple Silicon E-Core queue)
        appsWatcher?.stop(); appsWatcher = nil
        configWatcher?.stop(); configWatcher = nil
        claudeDirWatcher?.stop(); claudeDirWatcher = nil
        configWatcherArmed = false; claudeDirWatcherArmed = false
        let aw = VnodeWatcher(path: "/Applications", debounceInterval: 2.0) { [weak self] in
            Task { @MainActor in
                guard let self = self, !self.isSystemAsleep else { return }
                if FileManager.default.fileExists(atPath: "/Applications/Claude.app") {
                    self.hideOriginalRetryCount = 0
                    self.auditDefensesImmediately()
                }
            }
        }
        if aw.start() { appsWatcher = aw }
        ensureConfigWatchers()
        refreshSystemURLRouterStatus()

        mihomoMonitor.start(
            onInfoUpdated: { [weak self] state in Task { @MainActor in self?.updateMihomoProxyState(state) } },
            onRouteChanged: { [weak self] in Task { @MainActor in self?.beginExitVerification() } },
            onChange: { [weak self] _ in Task { @MainActor in self?.handleMihomoProxyChange() } }
        )
        rescheduleTimer()
    }

    func ensureConfigWatchers() {
        let homePath = FileManager.default.homeDirectoryForCurrentUser.path
        let configDir = "\(homePath)/.config/claude-guard"
        if !configWatcherArmed && FileManager.default.fileExists(atPath: configDir) {
            configWatcher?.stop(); configWatcher = nil
            self.lastConfigFilesStamp = Self.captureConfigFilesStamp(configDir: configDir)
            let cfgWatcher = VnodeWatcher(path: configDir, debounceInterval: 0.50, onExhausted: { [weak self] in
                Task { @MainActor in
                    self?.configWatcher?.stop()
                    self?.configWatcher = nil
                    self?.configWatcherArmed = false
                }
            }) { [weak self] in
                let newStamp = Self.captureConfigFilesStamp(configDir: configDir)
                let deliveredPatrol = PatrolPermissionMonitor.deliverPendingPatrolNotificationIfAny()
                Task { @MainActor in
                    guard let self = self, !self.isSystemAsleep else { return }
                    if deliveredPatrol { self.refreshPatrolPermissionStatus() }
                    guard newStamp != self.lastConfigFilesStamp else { return }
                    self.lastConfigFilesStamp = newStamp
                    self.refresh(force: true, mode: .light, resetPool: true)
                }
            }
            if cfgWatcher.start() { configWatcher = cfgWatcher; configWatcherArmed = true }
        }
        let claudeDir = "\(homePath)/.claude"
        if !claudeDirWatcherArmed && FileManager.default.fileExists(atPath: claudeDir) {
            claudeDirWatcher?.stop(); claudeDirWatcher = nil
            let settingsWatcher = VnodeWatcher(path: claudeDir, debounceInterval: 0.50, onExhausted: { [weak self] in
                Task { @MainActor in
                    self?.claudeDirWatcher?.stop()
                    self?.claudeDirWatcher = nil
                    self?.claudeDirWatcherArmed = false
                }
            }) { [weak self] in
                Task { @MainActor in
                    guard let self = self, !self.isSystemAsleep else { return }
                    self.auditDefensesImmediately()
                }
            }
            if settingsWatcher.start() { claudeDirWatcher = settingsWatcher; claudeDirWatcherArmed = true }
        }
    }

    func auditDefensesImmediately() {
        guard !isAuditingDefenses, !isSystemAsleep, !spaceTransitionActive, !MihomoNodeSwitcher.shared.isSwitching else { return }
        isAuditingDefenses = true
        let profile = profileRevision
        Task.detached(priority: .userInitiated) {
            let defenses = RustCoreBridge.fetchLocalDefenses()
            await MainActor.run {
                self.isAuditingDefenses = false
                guard let defenses, profile == self.profileRevision, !self.isSystemAsleep else { return }
                let updated = self.snapshot.replacingDefenses(defenses).withLiveGate(self.gateStatus)
                if self.snapshot != updated { self.snapshot = updated }
                if updated.defenses.isGateRunning && updated.defenses.gateModeValue != "open" {
                    self.isRetryingTransientProbe = false
                }
                self.loginAutoStart = defenses.login_item_enabled
                self.onStatusChange?(updated, self.purity)
                self.rescheduleTimer()

                if defenses.original_app_exposed && defenses.hideOriginalPreference {
                    self.triggerAutoHideOriginalAppIfNeeded()
                }

                if self.autoKillOnBreach && !self.spaceTransitionActive && !MihomoNodeSwitcher.shared.isSwitching {
                    if updated.desktopUnprotected {
                        self.emergencyKillClaude(
                            includeCLI: false,
                            reason: "已关闭未通过代理或网络保护核验的 Claude 桌面版进程。",
                            auditedDesktop: defenses.desktop_pid
                        )
                    }
                    if updated.hasUnprotectedCLI {
                        self.killUnprotectedCLI(pids: defenses.unprotected_cli_pids)
                    }
                }
            }
        }
    }

    private var menuLatency = MenuLatency()
    private var latencyExpiry: Task<Void, Never>?

    private var latencyRoute: MenuLatency.Route {
        .init(revision: launchCheckRevision, epoch: gateEpoch, ip: snapshot.expected_ip, port: snapshot.proxy_port)
    }

    var retainedMenuLatency: Int? {
        showsSafe && menuLatency.missing ? menuLatency.value(for: latencyRoute) : nil
    }

    private func updateMenuLatency(_ result: TelemetrySnapshot?, skipped: Bool) -> Bool {
        latencyExpiry?.cancel()
        let verified = result?.isSafe == true && result?.hasSplitRoute == false
        let retry = menuLatency.record(route: verified ? latencyRoute : nil,
                                       ms: result?.api_latency.warm_rtt_ms,
                                       age: result?.api_latency.sample_age_secs, skipped: skipped)
        if menuLatency.missing, let deadline = menuLatency.deadline, deadline > .now {
            latencyExpiry = Task { [weak self] in
                try? await Task.sleep(until: deadline, clock: .continuous)
                guard !Task.isCancelled, let self else { return }
                self.onStatusChange?(self.snapshot, self.purity)
            }
        }
        return retry
    }

    func refresh(
        force: Bool = false,
        mode: TelemetryProbeMode? = nil,
        resetPool: Bool = false,
        userInitiated: Bool = false,
        skipApiOverride: Bool? = nil
    ) {
        let request = TelemetryRequest(mode: mode ?? (userInitiated ? .full : .light),
                                       resetPool: resetPool, userInitiated: userInitiated, skipApiOverride: skipApiOverride)
        let resolvedMode = request.mode
        if isProbeInFlight {
            if force || userInitiated {
                let alreadyReset = pendingRefresh?.resetPool ?? false
                pendingRefresh = request.merging(pendingRefresh)
                if pendingRefresh?.resetPool == true && !alreadyReset { RustCoreBridge.preemptProbes() }
                if userInitiated { isRefreshing = true }
            }
            return
        }
        if !force, !userInitiated, let last = lastProbeAttemptAt, Date().timeIntervalSince(last) < 1.8 { return }
        let startedAt = Date()
        let epoch = gateEpoch
        let route = routeRevision
        let profile = profileRevision
        let held = request.resetPool && !request.userInitiated ? gateStatus : nil
        recoveryProbeEpoch = held?.isClosedByGate == true ? epoch : nil
        lastProbeAttemptAt = startedAt
        isProbeInFlight = true
        if userInitiated { isRefreshing = true }
        // Leave time for the next idle tick and a retry before the sample expires.
        let apiFresh = !menuLatency.missing && menuLatency.value(for: latencyRoute, now: .now.advanced(by: .seconds(20))) != nil
        let skipApi: Bool = request.skipApiOverride ?? (
            resolvedMode == .light && !userInitiated
                && (!snapshot.isSafe || (!isUIVisible && !snapshot.anyClaudeRunning && apiFresh))
        )
        let priority: TaskPriority = (isUIVisible || force || userInitiated) ? .userInitiated : .utility
        Task.detached(priority: priority) {
            let result = RustCoreBridge.fetchTelemetry(mode: resolvedMode, resetPool: request.resetPool, skipApi: skipApi)
            await MainActor.run {
                self.isProbeInFlight = false
                self.recoveryProbeEpoch = nil
                // Only finish a fresh check started after this very cut. This
                // path requires the daemon to have independently reopened.
                let recovered = self.gateEpoch == epoch &+ 1 && self.pendingRefresh == nil
                    && self.gateStatus?.reopensSameCut(held, version: AppReleaseConfig.currentVersion) == true
                    && !self.spaceTransitionActive && !self.liveExit.adoptPending && !MihomoNodeSwitcher.shared.isSwitching
                    && (0...5).contains(Date().timeIntervalSince(startedAt))
                    && result?.isSafe == true && result?.proxy_port == held?.upstream_port
                    && result?.expected_ip == self.profileStore?.activeProfile?.expected_ip
                    && result?.proxy_port == self.profileStore?.activeProfile?.proxy_port
                let valid = (epoch == self.gateEpoch || recovered) && profile == self.profileRevision && route == self.routeRevision
                    && self.isPathSatisfied && !self.isSystemAsleep
                if let next = self.pendingRefresh {
                    if !next.userInitiated { self.isRefreshing = false }
                    if valid && !next.resetPool { self.applyTelemetryResult(result, startedAt: startedAt, skippedApi: skipApi) }
                    self.pendingRefresh = nil
                    self.refresh(force: true, mode: next.mode, resetPool: next.resetPool, userInitiated: next.userInitiated, skipApiOverride: next.skipApiOverride)
                    return
                }
                if self.isRefreshing { self.isRefreshing = false }
                if valid { self.applyTelemetryResult(result, startedAt: startedAt, skippedApi: skipApi) }
            }
        }
    }

    private func applyTelemetryResult(_ result: TelemetrySnapshot?, startedAt: Date, skippedApi: Bool = false) {
        guard let result = result?.withLiveGate(gateStatus) else {
            _ = updateMenuLatency(nil, skipped: skippedApi)
            lastRefreshAt = nil
            onStatusChange?(snapshot, purity)
            return
        }
        lastRefreshAt = startedAt
        let ownsHold = ownsVerifyingHold(result: result, startedAt: startedAt)
        defer { finishExitVerification(startedAt: startedAt) }
        if self.snapshot.differsVisually(from: result) { self.snapshot = result }
        let retryLatency = updateMenuLatency(result, skipped: skippedApi)
        if self.loginAutoStart != result.defenses.login_item_enabled { self.loginAutoStart = result.defenses.login_item_enabled }
        if result.defenses.original_app_exposed && result.defenses.hideOriginalPreference { triggerAutoHideOriginalAppIfNeeded() }

        if result.isSafe {
            let hadOutage = self.hasNotifiedCurrentOutageToast
            let wasTransitioning = self.networkPhase != .steady
            self.hasNotifiedCurrentOutageToast = false
            self.clearNetworkTransitionOnSafe()
            let mode = result.defenses.gateModeValue
            if !self.isSystemAsleep && !self.spaceTransitionActive && !MihomoNodeSwitcher.shared.isSwitching,
               result.defenses.isGateRunning && (mode == "frozen_sleep" || mode == "tripped_drift" || ownsHold),
               startedAt > gateClosedAt, result.exitRegionKnown {
                let reopenToast: String? = (hadOutage || (self.isUIVisible && !wasTransitioning && !ownsHold))
                    ? "网络已恢复正常，断线保护已自动重新放行" : nil
                self.controlGateDaemon(action: "open_auto", reason: nil, toast: reopenToast)
            }
            self.onStatusChange?(result, self.purity)
            self.rescheduleTimer()
            self.reconcileStalePurityIfNeeded(for: result)
            if retryLatency && !self.isSystemAsleep && self.pendingRefresh == nil {
                self.refresh(force: true, mode: .light, resetPool: false, userInitiated: false, skipApiOverride: false)
            }
            return
        }
        if spaceTransitionActive || MihomoNodeSwitcher.shared.isSwitching {
            if self.isRetryingTransientProbe { self.isRetryingTransientProbe = false }
            self.onStatusChange?(result, self.purity)
            self.rescheduleTimer()
        }
        if spaceTransitionActive { return }
        if MihomoNodeSwitcher.shared.isSwitching { return }

        self.handleUnsafeTelemetry(result)
        self.onStatusChange?(result, self.purity)
        self.rescheduleTimer()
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

extension TelemetrySnapshot {
    /// Ignores `checked_at` and sub-stale `sample_age_secs` ticks so steady 3–6s probes never force full Console redraws.
    func differsVisually(from other: TelemetrySnapshot) -> Bool {
        expected_ip != other.expected_ip
            || proxy_port != other.proxy_port
            || target_tz != other.target_tz
            || region_short != other.region_short
            || region_full != other.region_full
            || proxy != other.proxy
            || tun != other.tun
            || claude_edge != other.claude_edge
            || api_edge != other.api_edge
            || proxy_canary != other.proxy_canary
            || system_canary != other.system_canary
            || api_latency.warm_rtt_ms != other.api_latency.warm_rtt_ms
            || api_latency.cold_connect_ms != other.api_latency.cold_connect_ms
            || api_latency.jitter_ms != other.api_latency.jitter_ms
            || api_latency.status_code != other.api_latency.status_code
            || api_latency.p95_rtt_ms != other.api_latency.p95_rtt_ms
            || api_latency.isStale != other.api_latency.isStale
            || api_latency.recent_rtts != other.api_latency.recent_rtts
            || api_latency.grade != other.api_latency.grade
            || defenses != other.defenses
    }
}
