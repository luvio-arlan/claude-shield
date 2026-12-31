import Cocoa
import Combine
import Network

// MARK: - Aegis Guard: fail-closed by construction + fast-path verified handshake
//
//   preparing ──runtime ok + fresh telemetry──▶ ready (+ silent live verify)
//        │      ──runtime ok (cold/stale)─────▶ verifying ──exit ok──▶ ready
//        ▼                                           │  ▲                │
//   notConfigured                                 paused ◀───────────────┘ (sleep/drift/failure)

@MainActor
final class AegisGuard: ObservableObject {
    enum Phase: Equatable {
        case preparing
        case verifying
        case ready
        case reconnecting(String)
        case paused(String)
        case profileChanged(String)
        case notConfigured(String)
    }

    static var knownGatePort: Int = 17897
    static var knownUpstreamPort: Int = 0
    static weak var active: AegisGuard?

    @Published private(set) var phase: Phase = .preparing {
        willSet {
            // Publish the cut before observers can resume pending navigations.
            if newValue != .ready { lastVerifiedAt = nil }
            AegisEngine.shared.setNetworkCut(newValue != .ready)
        }
    }
    @Published private(set) var runtime: AegisRuntimeModel?
    @Published private(set) var exit: AegisExitCheckModel?
    @Published private(set) var integrity = AegisIntegrity()
    @Published private(set) var profiles: [AegisProfileSummaryModel] = []
    private(set) var lastVerifiedAt: Date?
    @Published private(set) var isRefreshing = false
    @Published private(set) var proxyMode: String?

    var isReady: Bool { phase == .ready }
    var normalizedProxyMode: String? {
        proxyMode?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }
    var isGlobalProxyMode: Bool { normalizedProxyMode == "global" }
    var isNonGlobalProxyMode: Bool {
        guard let mode = normalizedProxyMode, !mode.isEmpty else { return false }
        return mode != "global"
    }
    var proxyModeLabel: String? {
        AegisStrings.current.proxyModeLabel(normalizedProxyMode)
    }
    var isProfileChanged: Bool {
        if case .profileChanged = phase { return true }
        return false
    }
    var identity: AegisIdentityModel? { runtime?.identity }

    private var verifyTask: Task<Void, Never>?
    private var verifying: Bool { verifyTask != nil }
    private var verifyCompletions: [(AegisExitCheckModel?) -> Void] = []
    private var preparing = false
    private var needsRuntime = false
    private var waitingForGate = false
    private var gateCooldownSecs: UInt32 = 0
    private var recoveryAttempt = 0
    private var lastPathSatisfied = true
    private var recoveryTask: Task<Void, Never>?
    private var gateWatchdogTask: Task<Void, Never>?
    private var pathMonitor: NWPathMonitor?
    private var pathDebounce: Task<Void, Never>?
    private var lastPathSignature: String?
    private var lastHadUtun = false
    private var networkSettlingUntil: Date = .distantPast
    private var integrityObserver: NSObjectProtocol?
    private var phaseEpoch: UInt64 = 0

    init() {
        Self.active = self
        integrityObserver = NotificationCenter.default.addObserver(
            forName: .aegisIntegrityChanged, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self, !self.isProfileChanged else { return }
                let next = AegisEngine.shared.integrity
                if self.integrity != next { self.integrity = next }
                if next.selfTest != nil,
                   let expectedTZ = self.runtime?.identity.timezone,
                   !expectedTZ.isEmpty,
                   !next.isCoherent(expectedTimezone: expectedTZ) {
                    Task.detached(priority: .userInitiated) {
                        AegisCore.controlGate("trip_if_open", reason: "self_test_failed")
                    }
                    self.pause("环境一致性自检未通过（时区、语言或 WebRTC 未对齐），已暂停联网以保护隐私")
                }
            }
        }
    }

    deinit {
        verifyTask?.cancel()
        recoveryTask?.cancel()
        gateWatchdogTask?.cancel()
        pathDebounce?.cancel()
        pathMonitor?.cancel()
        if let integrityObserver { NotificationCenter.default.removeObserver(integrityObserver) }
    }

    private func advancePhaseEpoch() {
        phaseEpoch &+= 1
        preparing = false
        verifyTask?.cancel()
        verifyTask = nil
        recoveryTask?.cancel()
        recoveryTask = nil
    }

    private func drainVerifyCompletions(_ result: AegisExitCheckModel? = nil) {
        if isRefreshing { isRefreshing = false }
        guard !verifyCompletions.isEmpty else { return }
        let cbs = verifyCompletions
        verifyCompletions.removeAll()
        cbs.forEach { $0(result) }
    }

    func start() {
        guard !isProfileChanged, !preparing else { return }
        advancePhaseEpoch()
        waitingForGate = false
        gateCooldownSecs = 0
        let startEpoch = phaseEpoch
        preparing = true
        if case .ready = phase {} else { phase = .preparing }
        Task.detached(priority: .userInitiated) { [weak self] in
            let rt = AegisCore.runtime()
            let profStore = AegisCore.profiles()
            await MainActor.run { [weak self] in
                guard let self, self.phaseEpoch == startEpoch else { return }
                guard let profStore else {
                    self.needsRuntime = true
                    self.pause("无法读取身份空间配置，已暂停联网")
                    return
                }
                if self.profiles != profStore.profiles { self.profiles = profStore.profiles }
                self.apply(runtime: rt, store: profStore)
            }
        }
        startPathMonitor()
        startGateWatchdog()
    }

    private func validateProfile(_ store: AegisProfileStoreModel?, candidate: AegisRuntimeModel? = nil) -> AegisProfileSummaryModel? {
        guard let rt = candidate ?? runtime, let store,
              let active = store.profiles.first(where: { $0.id == store.active_profile_id }) else {
            needsRuntime = true
            pause("暂时无法确认当前空间，正在重新检测")
            return nil
        }
        guard active.id == rt.identity.profile_id, active.target_tz == rt.identity.timezone,
              active.store_uuid == rt.identity.store_uuid else {
            lockForProfileChange("身份空间或隔离环境已变更，请重启 Aegis")
            return nil
        }
        guard active.expected_ip == rt.expected_ip, rt.gate_enabled || active.proxy_port == rt.proxy_port else {
            needsRuntime = true
            pause("当前出口已变更，正在重新检测")
            return nil
        }
        if profiles != store.profiles { profiles = store.profiles }
        if active.proxy_port > 0 { Self.knownUpstreamPort = active.proxy_port }
        return active
    }

    func reloadProfiles() {
        let epoch = phaseEpoch
        Task { @MainActor [weak self] in
            let store = await Task.detached(priority: .utility) { AegisCore.profiles() }.value
            guard let self, self.phaseEpoch == epoch, !self.isProfileChanged else { return }
            if AegisEngine.shared.isConfigured, self.runtime != nil {
                _ = self.validateProfile(store)
            } else if let store, self.profiles != store.profiles {
                self.profiles = store.profiles
            }
        }
    }

    func refreshProxyMode() {
        Task { @MainActor [weak self] in
            let mode = await Task.detached(priority: .utility) { AegisCore.proxyMode() }.value
            guard let self, self.proxyMode != mode else { return }
            self.proxyMode = mode
        }
    }

    /// Switch the active identity space through Claude Shield's one fail-closed transition
    /// (pause → close this space's apps → select node → verify → reopen, or return automatically),
    /// which reopens Aegis in the new space once its exit verifies.
    func switchProfileAndRelaunch(id: String) {
        guard id != identity?.profile_id,
              id.range(of: "^(primary|id-[0-9a-f]{4,32})$", options: .regularExpression) != nil else { return }
        let appURL = AegisCore.shieldAppURL
            ?? NSWorkspace.shared.urlForApplication(withBundleIdentifier: AegisShell.shieldBundleID)
        guard let appURL else { return }
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.createsNewApplicationInstance = true
        cfg.activates = true
        cfg.arguments = ["--enter-space", id, "--then", "aegis"]
        NSWorkspace.shared.openApplication(at: appURL, configuration: cfg) { _, _ in }
    }

    /// Relaunch Aegis cleanly when the user switched spaces outside Aegis so the new WKWebsiteDataStore
    /// and timezone process pool initialize from scratch without cross-profile contamination.
    func relaunchForNewSpace() {
        // Flush store/downloads/session synchronously BEFORE spawning the new instance so a
        // same-profile relaunch (e.g. timezone change) never races ahead and reads stale files.
        (NSApp.delegate as? AegisAppDelegate)?.flushPersistenceBeforeRelaunch()
        AegisStore.shared.flushSaveSync()
        AegisDownloads.shared.flushSaveSync()
        let selfURL = Bundle.main.bundleURL
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.createsNewApplicationInstance = true
        cfg.activates = true
        NSWorkspace.shared.openApplication(at: selfURL, configuration: cfg) { _, error in
            guard error == nil else { return }
            Task { @MainActor in NSApp.terminate(nil) }
        }
    }

    /// Enter terminal profile-changed state: never auto-recover, never load new IP under old cookies.
    private func lockForProfileChange(_ message: String) {
        advancePhaseEpoch()
        gateWatchdogTask?.cancel()
        pathDebounce?.cancel()
        pathDebounce = nil
        phase = .profileChanged(message)
        drainVerifyCompletions(nil)
    }

    func onWindowBecameActive() {
        guard !isProfileChanged else { return }
        startGateWatchdog()
        let needsWake: Bool = {
            switch phase {
            case .paused, .reconnecting: return true
            default: return false
            }
        }()
        if needsWake, recoveryTask == nil, lastPathSatisfied {
            recoveryAttempt = 0
            verify(resetPool: true, silent: true)
        }
    }

    private func apply(runtime rt: AegisRuntimeModel?, store: AegisProfileStoreModel) {
        preparing = false
        guard !isProfileChanged else {
            drainVerifyCompletions(nil)
            return
        }
        guard let rt else {
            needsRuntime = true
            pause("无法连接 Claude Shield 安全内核")
            return
        }
        // Refuse silent profile/store/timezone swap on an already-configured engine.
        if AegisEngine.shared.isConfigured,
           let existing = runtime,
           existing.identity.profile_id != rt.identity.profile_id
            || existing.identity.store_uuid != rt.identity.store_uuid
            || existing.identity.timezone != rt.identity.timezone {
            lockForProfileChange("控制台已切换身份空间，请重启 Aegis 以进入独立环境")
            return
        }
        guard rt.configured else {
            needsRuntime = true
            drainVerifyCompletions(nil)
            phase = .notConfigured(rt.message)
            return
        }
        guard validateProfile(store, candidate: rt) != nil else { return }
        guard UUID(uuidString: rt.identity.store_uuid) != nil else {
            lockForProfileChange("当前空间的浏览数据标识无效，请检查空间配置")
            return
        }
        guard rt.ok else {
            needsRuntime = true
            pause(rt.message)
            return
        }
        let engine = AegisEngine.shared
        let engineOK = engine.configure(
            timezone: rt.identity.timezone,
            proxyPort: rt.proxy_port,
            storeUUIDString: rt.identity.store_uuid
        )
        if integrity != engine.integrity { integrity = engine.integrity }
        guard engineOK else {
            if engine.isConfigured {
                lockForProfileChange("隔离环境参数已变更，请重启 Aegis 以应用新配置")
            } else {
                drainVerifyCompletions(nil)
                pause("无法锁定隔离通道或时区环境，已阻止联网以防泄露")
            }
            return
        }
        // Publishing triggers session restore, purge and inbox observers.
        // Do so only after the store and the engine both accept this identity.
        needsRuntime = false
        AegisStore.shared.load(profileID: rt.identity.profile_id)
        AegisDownloads.shared.load(profileID: rt.identity.profile_id)
        if proxyMode != rt.proxy_mode { proxyMode = rt.proxy_mode }
        runtime = rt

        // Fast-path: radar holds a live boot-bound verified exit lease (<= 12s) and 0ms gate is open.
        // Hydrate exit metadata synchronously, await cached C++ content rules (~2-5ms) before `.ready`,
        // then run a staggered background live probe (SWR) so first paint is completely uncontested.
        if rt.fast_verified {
            self.exit = AegisExitCheckModel(
                ok: true,
                error: nil,
                expected_ip: rt.expected_ip,
                proxy_ip: rt.expected_ip,
                tun_ip: rt.expected_ip,
                claude_loc: rt.fast_loc,
                claude_colo: rt.fast_colo,
                elapsed_ms: 0
            )
            self.lastVerifiedAt = Date()
            let epoch = self.phaseEpoch
            let expectedPort = rt.proxy_port
            Task { @MainActor [weak self] in
                await AegisEngine.shared.ensureContentRulesReady()
                await AegisEngine.shared.ensureSelfTestReady()
                let (gate, profStore) = await Task.detached(priority: .userInitiated) {
                    (AegisCore.gateState(), AegisCore.profiles())
                }.value
                guard let self, self.phaseEpoch == epoch, !self.isProfileChanged else { return }
                guard let active = self.validateProfile(profStore) else { return }
                if let gate, gate.gate_port > 0 { Self.knownGatePort = gate.gate_port }
                if rt.gate_enabled && (gate?.isOpen != true || gate?.gate_port != expectedPort || gate?.upstream_port != active.proxy_port) {
                    self.verify(resetPool: true, silent: false)
                    return
                }
                guard self.finishFastPath(epoch: epoch) else { return }
                try? await Task.sleep(nanoseconds: 1_200_000_000)
                guard self.phaseEpoch == epoch, self.phase == .ready else { return }
                self.verify(resetPool: false, silent: true)
            }
            return
        }

        verify()
    }

    private func finishFastPath(epoch: UInt64) -> Bool {
        guard phaseEpoch == epoch, !isProfileChanged else { return false }
        if integrity != AegisEngine.shared.integrity { integrity = AegisEngine.shared.integrity }
        if let reason = engineBlockReason() {
            pause(reason)
            drainVerifyCompletions(nil)
            return false
        }
        recoveryAttempt = 0
        if phase != .ready { phase = .ready }
        drainVerifyCompletions(exit)
        return true
    }

    func verify(
        resetPool: Bool = false,
        silent: Bool = false,
        onComplete: ((AegisExitCheckModel?) -> Void)? = nil
    ) {
        if isProfileChanged {
            onComplete?(nil)
            return
        }
        if !silent {
            recoveryAttempt = 0
            waitingForGate = false
            gateCooldownSecs = 0
            AegisEngine.shared.retrySelfTestIfNeeded()
        }
        if let onComplete {
            verifyCompletions.append(onComplete)
        }
        guard runtime?.configured == true, !needsRuntime, runtime?.ok == true else {
            needsRuntime = false
            if !silent { isRefreshing = true }
            start()
            return
        }
        if preparing || (verifying && (!resetPool || silent)) {
            if !silent {
                isRefreshing = true
            }
            return
        }
        advancePhaseEpoch()
        let startEpoch = phaseEpoch
        if !silent { isRefreshing = true }
        if phase == .preparing { phase = .verifying }
        verifyTask = Task { @MainActor [weak self] in
            let (result, cutBeforeProbe) = await Task.detached(priority: .userInitiated) {
                let cutBeforeProbe = AegisCore.gateState().map { $0.running && $0.isAutoCut } ?? false
                return (AegisCore.verifyExit(resetPool: resetPool), cutBeforeProbe)
            }.value
            guard !Task.isCancelled else { return }
            await self?.finishVerify(result, mayReopenCut: cutBeforeProbe, startEpoch: startEpoch)
        }
    }

    /// Silent recheck when returning to Aegis after an idle window so manual Clash node switches are caught.
    func refreshIfStale(maxAgeSeconds: TimeInterval = 20) {
        guard !isProfileChanged, runtime?.configured == true, phase == .ready, !verifying else { return }
        if let last = lastVerifiedAt, Date().timeIntervalSince(last) < maxAgeSeconds {
            return
        }
        verify(resetPool: false, silent: true)
    }

    private func finishVerify(_ result: AegisExitCheckModel?, mayReopenCut: Bool, startEpoch: UInt64) async {
        guard phaseEpoch == startEpoch, !isProfileChanged else { return }
        guard let result else {
            if Date() < networkSettlingUntil {
                enterReconnecting("新网络仍在握手，稍后将自动重试验证")
            } else {
                pause("出口验证暂不可用，正在自动重试")
            }
            drainVerifyCompletions(nil)
            return
        }
        if exit != result { exit = result }
        guard result.ok else {
            Task.detached(priority: .userInitiated) {
                AegisCore.controlGate("trip_if_open", reason: "aegis_exit_check")
            }
            let channelDown = result.proxy_ip.isEmpty
                || result.proxy_ip == "无法连通"
                || result.tun_ip == nil
                || result.tun_ip == "无法连通"
            if Date() < networkSettlingUntil && channelDown {
                enterReconnecting("网络切换后通道尚未就绪，正在等待代理重连")
            } else {
                pause(result.error ?? "当前出口 IP 与已绑定节点不一致")
            }
            drainVerifyCompletions(result)
            return
        }
        let expectedPort = runtime?.proxy_port
        let expectedProfileID = runtime?.identity.profile_id
        await AegisEngine.shared.ensureContentRulesReady()
        await AegisEngine.shared.ensureSelfTestReady()
        guard phaseEpoch == startEpoch else { return }
        let (gate, profileStore, latestProxyMode) = await Task.detached(priority: .userInitiated) {
            (AegisCore.gateState(), AegisCore.profiles(), AegisCore.proxyMode())
        }.value
        guard phaseEpoch == startEpoch else { return }
        if proxyMode != latestProxyMode { proxyMode = latestProxyMode }
        if let gate, gate.gate_port > 0 { Self.knownGatePort = gate.gate_port }
        guard let active = validateProfile(profileStore) else { return }
        guard result.expected_ip == active.expected_ip else {
            needsRuntime = true
            pause("核验期间出口已变化，正在重新检测")
            return
        }
        if integrity != AegisEngine.shared.integrity { integrity = AegisEngine.shared.integrity }
        if let reason = engineBlockReason() {
            pause(reason)
            drainVerifyCompletions(nil)
            return
        }
        let canReopen = mayReopenCut && active.id == expectedProfileID
        if let blocked = await checkGateState(gate, expectedPort: expectedPort, upstream: active.proxy_port, mayReopenCut: canReopen, startEpoch: startEpoch) {
            guard phaseEpoch == startEpoch else { return }
            pause(blocked)
            drainVerifyCompletions(nil)
            return
        }
        guard phaseEpoch == startEpoch else { return }
        recoveryAttempt = 0
        verifyTask = nil
        lastVerifiedAt = Date()
        if phase != .ready { phase = .ready }
        drainVerifyCompletions(result)
    }

    private func engineBlockReason() -> String? {
        guard AegisEngine.shared.hasCompiledRules else { return "本地防探测规则加载失败，已暂停联网" }
        guard let expectedTZ = runtime?.identity.timezone, !expectedTZ.isEmpty else {
            return "缺少锁定时区配置，已暂停联网以保护隐私"
        }
        guard integrity.selfTest != nil, integrity.isCoherent(expectedTimezone: expectedTZ) else {
            return "环境一致性自检未通过，已暂停联网以保护隐私"
        }
        return nil
    }

    private func checkGateState(_ status: AegisGateStateModel?, expectedPort: Int?, upstream: Int, mayReopenCut: Bool, startEpoch: UInt64) async -> String? {
        guard let expectedPort, expectedPort > 0 else {
            needsRuntime = true
            return "缺少有效代理端口，已阻止联网"
        }
        if runtime?.gate_enabled == false { return nil }
        guard var gate = status else {
            needsRuntime = true
            return "无法连接断线保护服务，正在重试"
        }
        guard expectedPort == gate.gate_port, gate.upstream_port == upstream else {
            needsRuntime = true
            return "保护端口已变化，正在重新检测"
        }
        if !gate.running {
            needsRuntime = true
            return "断线保护服务正在重启"
        }
        guard gate.compatible else {
            needsRuntime = true
            return "保护服务版本未同步，请重新打开 Claude Shield"
        }
        if gate.isAutoCut, !mayReopenCut {
            return "出口刚发生变化，正在重新核验"
        }
        if gate.isAutoCut {
            let reopened = await Task.detached(priority: .userInitiated) {
                AegisCore.controlGate("open_auto")
            }.value
            guard phaseEpoch == startEpoch else { return "保护状态已变更，正在重新核验" }
            guard let reopened, reopened.compatible, reopened.gate_port == expectedPort, reopened.upstream_port == upstream else {
                needsRuntime = true
                return "无法确认恢复后的保护端口，正在重新检测"
            }
            gate = reopened
        }
        if gate.upstream_failing == true { return "上游连接异常，等待恢复" }
        if gate.running, gate.isOpen {
            gateCooldownSecs = 0
            return nil
        }
        waitingForGate = true
        gateCooldownSecs = gate.cooldown_remaining_secs ?? 0
        return Self.describeCut(gate)
    }

    private func enterReconnecting(_ reason: String) {
        guard !isProfileChanged else { return }
        advancePhaseEpoch()
        phase = .reconnecting(reason)
        drainVerifyCompletions(nil)
        scheduleRecovery()
    }

    private func pause(_ reason: String) {
        guard !isProfileChanged else { return }
        advancePhaseEpoch()
        phase = .paused(reason)
        drainVerifyCompletions(nil)
        scheduleRecovery()
    }

    private func scheduleRecovery() {
        recoveryTask?.cancel()
        guard !isProfileChanged else { return }
        // Don't burn CPU/network while completely offline or all browser windows are hidden.
        guard lastPathSatisfied, AegisAppDelegate.hasVisibleBrowserWindows else {
            recoveryTask = nil
            return
        }
        let backoffSecs: UInt64 = waitingForGate
            ? min(max(2, UInt64(gateCooldownSecs)), 6)
            : [3, 6, 12, 30][min(recoveryAttempt, 3)]
        if !waitingForGate { recoveryAttempt = min(recoveryAttempt + 1, 3) }
        recoveryTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: backoffSecs * 1_000_000_000)
            guard let self, !Task.isCancelled, !self.isProfileChanged else { return }
            let startEpoch = self.phaseEpoch
            guard self.lastPathSatisfied, AegisAppDelegate.hasVisibleBrowserWindows else {
                self.recoveryTask = nil
                self.drainVerifyCompletions(nil)
                return
            }
            if AegisEngine.shared.selfTestTimedOut {
                AegisEngine.shared.retrySelfTestIfNeeded()
            }
            if self.waitingForGate {
                let gate = await Task.detached(priority: .utility) { AegisCore.gateState() }.value
                guard !Task.isCancelled, self.phaseEpoch == startEpoch else { return }
                if let gate, gate.running, !gate.isOpen, (!gate.isAutoCut || (gate.cooldown_remaining_secs ?? 0) > 0) {
                    self.gateCooldownSecs = gate.cooldown_remaining_secs ?? 0
                    self.phase = .paused(Self.describeCut(gate))
                    self.scheduleRecovery()
                    return
                }
                self.waitingForGate = false
                self.gateCooldownSecs = 0
            }
            if self.needsRuntime || self.runtime?.ok != true {
                self.needsRuntime = false
                self.start()
            } else {
                self.verify(resetPool: true, silent: true)
            }
        }
    }

    func pageLoadFailed() {
        guard !isProfileChanged, runtime?.gate_enabled == true, let expectedPort = runtime?.proxy_port else { return }
        let startEpoch = phaseEpoch
        Task.detached(priority: .utility) { [weak self] in
            let gate = AegisCore.gateState()
            await MainActor.run { [weak self] in
                guard let self, self.phaseEpoch == startEpoch, !self.isProfileChanged else { return }
                guard let gate else {
                    self.needsRuntime = true
                    self.pause("无法连接断线保护服务")
                    return
                }
                guard self.runtime?.gate_enabled == true else { return }
                guard expectedPort == gate.gate_port else {
                    self.needsRuntime = true
                    self.pause("保护端口已变化，正在重新检测")
                    return
                }
                if !gate.running {
                    self.needsRuntime = true
                    self.pause("保护通道正在重启")
                } else if !gate.isOpen {
                    self.waitingForGate = !gate.isAutoCut || (gate.cooldown_remaining_secs ?? 0) > 0
                    self.gateCooldownSecs = gate.cooldown_remaining_secs ?? 0
                    self.pause(Self.describeCut(gate))
                }
            }
        }
    }

    nonisolated static func describeCut(_ gate: AegisGateStateModel) -> String {
        if !gate.compatible { return "保护服务版本未同步，请重新打开 Claude Shield" }
        if gate.upstream_failing == true { return "上游连接异常，等待恢复" }
        if gate.mode != "paused", let secs = gate.cooldown_remaining_secs, secs > 0 {
            return "线路连续波动，防抖冷却中（剩余 \(secs) 秒）"
        }
        switch gate.mode {
        case "frozen_sleep": return "系统休眠期间已自动断网"
        case "tripped_drift": return "检测到出口 IP 或网络变化，已自动断网保护"
        case "paused": return "断线保护已暂停联网"
        default: return "保护通道暂不可用"
        }
    }

    func systemWillSleep() {
        advancePhaseEpoch()
        // Synchronously freeze before macOS suspends the process so zero sleep/DarkWake bytes leak.
        AegisCore.controlGate("freeze_if_open", reason: "system_sleep")
        AegisDownloads.shared.cancelAllActiveDownloads()
        pathDebounce?.cancel()
        AegisEngine.shared.releaseStandbyWebView()
        if !isProfileChanged {
            phase = .paused("系统休眠期间已自动断网")
        }
        drainVerifyCompletions(nil)
    }

    func systemDidWake() {
        guard !isProfileChanged else { return }
        recoveryAttempt = 0
        waitingForGate = false
        verify(resetPool: true)
    }

    private func startPathMonitor() {
        guard pathMonitor == nil else { return }
        let monitor = NWPathMonitor()
        monitor.pathUpdateHandler = { [weak self] path in
            let ifaces = path.availableInterfaces.map(\.name).sorted()
            let hasUtun = ifaces.contains { $0.hasPrefix("utun") }
            let satisfied = path.status == .satisfied
            let sig = "\(path.status)|\(ifaces.joined(separator: ","))"
            Task { @MainActor in
                guard let self, !self.isProfileChanged else { return }
                let hadUtun = self.lastHadUtun
                self.lastHadUtun = hasUtun
                self.lastPathSatisfied = satisfied
                let changed = self.lastPathSignature.map { $0 != sig } ?? !satisfied
                self.lastPathSignature = sig
                guard changed else { return }
                self.networkSettlingUntil = Date().addingTimeInterval(6.0)
                // 0ms fail-closed cut the instant TUN disappears or network drops.
                if !satisfied || (hadUtun && !hasUtun) {
                    Task.detached(priority: .userInitiated) {
                        AegisCore.controlGate("trip_if_open", reason: "tun_lost")
                    }
                    self.enterReconnecting(!satisfied ? "检测到网络断开或正在切换，已静默暂停连接" : "正在等待代理隧道重新建立")
                }
                self.pathDebounce?.cancel()
                guard satisfied else { return }
                self.recoveryAttempt = 0
                self.pathDebounce = Task { @MainActor [weak self] in
                    try? await Task.sleep(nanoseconds: 1_400_000_000)
                    guard let self, !Task.isCancelled, !self.isProfileChanged, self.lastPathSatisfied else { return }
                    self.verify(resetPool: true, silent: true)
                }
            }
        }
        monitor.start(queue: DispatchQueue.global(qos: .utility))
        pathMonitor = monitor
    }

    /// Check the gate and active profile while any browser window exists (throttled when hidden).
    private func startGateWatchdog() {
        guard gateWatchdogTask == nil, !isProfileChanged else { return }
        gateWatchdogTask = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                let anyVisible = AegisAppDelegate.hasVisibleBrowserWindows
                try? await Task.sleep(nanoseconds: anyVisible ? 4_000_000_000 : 10_000_000_000)
                guard let self, !Task.isCancelled else { return }
                guard AegisAppDelegate.hasOpenBrowserWindows else {
                    self.gateWatchdogTask = nil
                    return
                }
                guard self.phase == .ready, let rt = self.runtime, rt.configured else { continue }
                let startEpoch = self.phaseEpoch
                let (gate, profStore) = await Task.detached(priority: .utility) {
                    (rt.gate_enabled ? AegisCore.gateState() : nil, AegisCore.profiles())
                }.value
                guard !Task.isCancelled, self.phaseEpoch == startEpoch, self.phase == .ready else { continue }
                guard let active = self.validateProfile(profStore), rt.gate_enabled else { continue }
                guard let gate, gate.compatible, gate.gate_port == rt.proxy_port, gate.upstream_port == active.proxy_port else {
                    self.needsRuntime = true
                    self.pause("无法确认当前保护通道，正在重新检测")
                    continue
                }
                if gate.gate_port > 0 { Self.knownGatePort = gate.gate_port }
                if !gate.running {
                    self.needsRuntime = true
                    self.pause("断线保护服务正在重启")
                } else if !gate.isOpen {
                    self.waitingForGate = !gate.isAutoCut || (gate.cooldown_remaining_secs ?? 0) > 0
                    self.gateCooldownSecs = gate.cooldown_remaining_secs ?? 0
                    self.pause(Self.describeCut(gate))
                }
            }
        }
    }

    var isCriticalBlock: Bool {
        if case .paused(let msg) = phase {
            return msg.contains("封禁") || msg.contains("漂移") || msg.contains("不一致")
        }
        return false
    }

    var statusTitle: String {
        let s = AegisStrings.current
        switch phase {
        case .preparing: return s.statusPreparing
        case .verifying: return s.statusVerifying
        case .ready: return s.statusReady
        case .reconnecting: return s.statusReconnecting
        case .paused: return s.statusPaused
        case .profileChanged: return s.statusProfileChanged
        case .notConfigured: return s.statusNotConfigured
        }
    }

    var statusDetail: String {
        let s = AegisStrings.current
        switch phase {
        case .preparing: return s.statusPreparingDetail
        case .verifying: return s.statusVerifyingDetail
        case .ready:
            if let e = exit {
                let loc = [e.claude_loc, e.claude_colo].compactMap { $0 }.joined(separator: " · ")
                return loc.isEmpty ? e.proxy_ip : "\(e.proxy_ip) · \(loc)"
            }
            return s.statusExitConfirmed
        case .reconnecting(let why): return why
        case .paused(let why): return why
        case .profileChanged(let why): return why
        case .notConfigured(let why): return why
        }
    }
}
