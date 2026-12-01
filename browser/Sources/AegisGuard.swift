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
    static weak var active: AegisGuard?

    @Published private(set) var phase: Phase = .preparing
    @Published private(set) var runtime: AegisRuntimeModel?
    @Published private(set) var exit: AegisExitCheckModel?
    @Published private(set) var integrity = AegisIntegrity()
    @Published private(set) var profiles: [AegisProfileSummaryModel] = []
    @Published private(set) var lastVerifiedAt: Date?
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
        switch normalizedProxyMode {
        case "global": return "全局模式（全流量锁定）"
        case "rule": return "规则模式（推荐切全局）"
        case "direct": return "直连模式（请切全局）"
        case "script": return "脚本模式（推荐切全局）"
        default: return nil
        }
    }
    var isProfileChanged: Bool {
        if case .profileChanged = phase { return true }
        return false
    }
    var identity: AegisIdentityModel? { runtime?.identity }

    private var verifying = false
    private var queuedResetVerify = false
    private var verifyCompletions: [(AegisExitCheckModel?) -> Void] = []
    private var preparing = false
    private var needsRuntime = false
    private var waitingForGate = false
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
    /// Monotonic epoch bumped on every pause/sleep/reconnect/profile-change so stale async awaits
    /// can never overwrite a newer pause/sleep state back to `.ready`.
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
                    self.pause("环境一致性自检未通过（时区、语言或 WebRTC 未对齐），已暂停联网以保护隐私")
                }
            }
        }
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
        preparing = true
        phaseEpoch &+= 1
        if case .ready = phase {} else { phase = .preparing }
        Task.detached(priority: .userInitiated) {
            let rt = AegisCore.runtime()
            let profStore = AegisCore.profiles()
            await MainActor.run {
                if let profStore, self.profiles != profStore.profiles {
                    self.profiles = profStore.profiles
                }
                self.apply(runtime: rt)
            }
        }
        startPathMonitor()
        startGateWatchdog()
    }

    func reloadProfiles() {
        Task.detached(priority: .utility) {
            let profStore = AegisCore.profiles()
            await MainActor.run {
                if let profStore, self.profiles != profStore.profiles {
                    self.profiles = profStore.profiles
                }
            }
        }
    }

    func refreshProxyMode() {
        Task.detached(priority: .utility) {
            let mode = AegisCore.proxyMode()
            await MainActor.run {
                if self.proxyMode != mode {
                    self.proxyMode = mode
                }
            }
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
        NSWorkspace.shared.openApplication(at: selfURL, configuration: cfg) { _, _ in
            Task { @MainActor in NSApp.terminate(nil) }
        }
    }

    /// Enter terminal profile-changed state: never auto-recover, never load new IP under old cookies.
    private func lockForProfileChange(_ message: String) {
        phaseEpoch &+= 1
        recoveryTask?.cancel()
        recoveryTask = nil
        pathDebounce?.cancel()
        pathDebounce = nil
        drainVerifyCompletions(nil)
        phase = .profileChanged(message)
    }

    func onWindowBecameActive() {
        guard !isProfileChanged else { return }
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

    private func apply(runtime rt: AegisRuntimeModel?) {
        preparing = false
        guard !isProfileChanged else {
            drainVerifyCompletions(nil)
            return
        }
        guard let rt else {
            drainVerifyCompletions(nil)
            pause("无法连接 Claude Shield 安全内核")
            return
        }
        // Refuse silent profile/store/timezone swap on an already-configured engine.
        if AegisEngine.shared.isConfigured,
           let existing = runtime,
           existing.identity.profile_id != rt.identity.profile_id {
            lockForProfileChange("控制台已切换身份空间，请重启 Aegis 以进入独立环境")
            return
        }
        runtime = rt
        if proxyMode != rt.proxy_mode { proxyMode = rt.proxy_mode }
        guard rt.configured else {
            drainVerifyCompletions(nil)
            phase = .notConfigured(rt.message)
            return
        }
        AegisStore.shared.load(profileID: rt.identity.profile_id)
        AegisDownloads.shared.load(profileID: rt.identity.profile_id)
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
        guard rt.ok else {
            drainVerifyCompletions(nil)
            pause(rt.message)
            return
        }

        // Fast-path: radar holds a live boot-bound verified exit lease (<= 45s) and 0ms gate is open.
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
            Task { @MainActor [weak self] in
                await AegisEngine.shared.ensureContentRulesReady()
                guard let self, !self.isProfileChanged, self.phaseEpoch == epoch,
                      self.runtime?.identity.profile_id == rt.identity.profile_id else { return }
                if self.integrity != AegisEngine.shared.integrity {
                    self.integrity = AegisEngine.shared.integrity
                }
                guard AegisEngine.shared.hasCompiledRules else {
                    self.drainVerifyCompletions(nil)
                    self.pause("本地防探测规则加载失败，已暂停联网")
                    return
                }
                self.recoveryAttempt = 0
                if self.phase != .ready { self.phase = .ready }
                self.drainVerifyCompletions(self.exit)
                try? await Task.sleep(nanoseconds: 1_200_000_000)
                guard !self.isProfileChanged, self.phaseEpoch == epoch, self.phase == .ready else { return }
                self.verify(resetPool: false, silent: true)
            }
            return
        }

        verify()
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
        if !silent { recoveryAttempt = 0 }
        if let onComplete {
            verifyCompletions.append(onComplete)
        }
        guard runtime?.configured == true else {
            if !silent { isRefreshing = true }
            start()
            return
        }
        if verifying {
            if !silent {
                isRefreshing = true
                if resetPool { queuedResetVerify = true }
            }
            return
        }
        verifying = true
        if !silent { isRefreshing = true }
        if phase == .preparing { phase = .verifying }
        let startEpoch = self.phaseEpoch
        Task.detached(priority: .userInitiated) {
            // A cut that lands DURING the probe means this result may predate the drift: it must
            // never reopen the gate. Only a probe that started on an already-cut gate may.
            let cutBeforeProbe = AegisCore.gateState().map { !$0.isOpen } ?? true
            let result = AegisCore.verifyExit(resetPool: resetPool)
            await MainActor.run { self.finishVerify(result, mayReopenCut: cutBeforeProbe, startEpoch: startEpoch) }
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

    private func finishVerify(_ result: AegisExitCheckModel?, mayReopenCut: Bool, startEpoch: UInt64) {
        if isProfileChanged {
            verifying = false
            drainVerifyCompletions(nil)
            return
        }
        if queuedResetVerify {
            verifying = false
            queuedResetVerify = false
            verify(resetPool: true, silent: false)
            return
        }
        let callbacks = verifyCompletions
        verifyCompletions.removeAll()

        guard let result else {
            verifying = false
            if isRefreshing { isRefreshing = false }
            if Date() < networkSettlingUntil {
                enterReconnecting("新网络仍在握手，稍后将自动重试验证")
            } else {
                pause("出口验证暂不可用，正在自动重试")
            }
            callbacks.forEach { $0(nil) }
            return
        }
        exit = result
        guard result.ok else {
            verifying = false
            if isRefreshing { isRefreshing = false }
            Task.detached(priority: .userInitiated) {
                AegisCore.controlGate("trip", reason: "aegis_exit_check")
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
            callbacks.forEach { $0(result) }
            return
        }
        let expectedPort = runtime?.proxy_port
        let expectedProfileID = runtime?.identity.profile_id
        Task { @MainActor [weak self] in
            guard let self else { return }
            defer {
                self.verifying = false
                if self.isRefreshing { self.isRefreshing = false }
            }
            guard !self.isProfileChanged, self.phaseEpoch == startEpoch else {
                callbacks.forEach { $0(result) }
                return
            }
            await AegisEngine.shared.ensureContentRulesReady()
            let (blocked, needRt, waitGate, activeID, gatePort, latestProxyMode) = await Task.detached(priority: .userInitiated) {
                let (b, nr, wg, gp) = Self.checkGateStateOffMain(expectedPort: expectedPort, mayReopenCut: mayReopenCut)
                let aid = AegisCore.profiles()?.active_profile_id
                let mode = AegisCore.proxyMode()
                return (b, nr, wg, aid, gp, mode)
            }.value
            guard !self.isProfileChanged, self.phaseEpoch == startEpoch else {
                callbacks.forEach { $0(result) }
                return
            }
            if self.proxyMode != latestProxyMode { self.proxyMode = latestProxyMode }
            if let gp = gatePort, gp > 0 { Self.knownGatePort = gp }
            if let activeID, let expectedProfileID, activeID != expectedProfileID {
                self.lockForProfileChange("控制台已切换身份空间，请重启 Aegis 以进入独立环境")
                callbacks.forEach { $0(result) }
                return
            }
            if self.integrity != AegisEngine.shared.integrity {
                self.integrity = AegisEngine.shared.integrity
            }
            guard AegisEngine.shared.hasCompiledRules else {
                self.pause("本地防探测规则加载失败，已暂停联网")
                callbacks.forEach { $0(result) }
                return
            }
            if needRt { self.needsRuntime = true }
            if waitGate { self.waitingForGate = true }
            if let blocked {
                self.pause(blocked)
                callbacks.forEach { $0(result) }
                return
            }
            if self.integrity.selfTest != nil,
               let expectedTZ = self.runtime?.identity.timezone,
               !expectedTZ.isEmpty,
               !self.integrity.isCoherent(expectedTimezone: expectedTZ) {
                self.pause("环境一致性自检未通过，已暂停联网以保护隐私")
                callbacks.forEach { $0(result) }
                return
            }
            self.recoveryTask?.cancel()
            self.recoveryTask = nil
            self.recoveryAttempt = 0
            self.lastVerifiedAt = Date()
            if self.phase != .ready { self.phase = .ready }
            callbacks.forEach { $0(result) }
        }
    }

    private nonisolated static func checkGateStateOffMain(expectedPort: Int?, mayReopenCut: Bool) -> (String?, Bool, Bool, Int?) {
        guard let expectedPort, expectedPort > 0 else {
            return ("缺少有效代理端口，已阻止联网", true, false, nil)
        }
        guard var gate = AegisCore.gateState() else {
            return ("无法连接断线保护服务，正在重试", true, false, nil)
        }
        // Gate disabled (Aegis directly targets proxy_port != gate_port): do not block on gate daemon.
        guard expectedPort == gate.gate_port else {
            return (nil, false, false, gate.gate_port)
        }
        if !gate.running {
            return ("断线保护服务正在重启", true, false, gate.gate_port)
        }
        if gate.isAutoCut, !mayReopenCut {
            return ("出口刚发生变化，正在重新核验", false, false, gate.gate_port)
        }
        if gate.isAutoCut, let reopened = AegisCore.controlGate("open") {
            gate = reopened
        }
        if gate.isOpen { return (nil, false, false, gate.gate_port) }
        return (Self.describeCut(gate), false, true, gate.gate_port)
    }

    private func enterReconnecting(_ reason: String) {
        guard !isProfileChanged else { return }
        phaseEpoch &+= 1
        phase = .reconnecting(reason)
        scheduleRecovery()
    }

    private func pause(_ reason: String) {
        guard !isProfileChanged else { return }
        phaseEpoch &+= 1
        phase = .paused(reason)
        scheduleRecovery()
    }

    private func scheduleRecovery() {
        recoveryTask?.cancel()
        guard !isProfileChanged else { return }
        // Don't burn CPU/network while completely offline or all windows are hidden.
        guard lastPathSatisfied, !NSApp.windows.allSatisfy({ !$0.isVisible }) else {
            recoveryTask = nil
            return
        }
        let backoffSecs: UInt64 = waitingForGate
            ? 2
            : [3, 6, 12, 30][min(recoveryAttempt, 3)]
        if !waitingForGate { recoveryAttempt = min(recoveryAttempt + 1, 3) }
        recoveryTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: backoffSecs * 1_000_000_000)
            guard let self, !Task.isCancelled, !self.isProfileChanged else { return }
            guard self.lastPathSatisfied, !NSApp.windows.allSatisfy({ !$0.isVisible }) else {
                self.recoveryTask = nil
                return
            }
            if self.waitingForGate {
                let gate = await Task.detached(priority: .utility) { AegisCore.gateState() }.value
                if let gate, gate.running, !gate.isOpen, !gate.isAutoCut {
                    self.scheduleRecovery()
                    return
                }
                self.waitingForGate = false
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
        guard !isProfileChanged, let expectedPort = runtime?.proxy_port else { return }
        Task.detached(priority: .utility) {
            let gate = AegisCore.gateState()
            await MainActor.run {
                guard !self.isProfileChanged else { return }
                guard let gate else {
                    self.needsRuntime = true
                    self.pause("无法连接断线保护服务")
                    return
                }
                guard expectedPort == gate.gate_port else { return }
                if !gate.running {
                    self.needsRuntime = true
                    self.pause("保护通道正在重启")
                } else if !gate.isOpen {
                    self.waitingForGate = !gate.isAutoCut
                    self.pause(Self.describeCut(gate))
                }
            }
        }
    }

    nonisolated static func describeCut(_ gate: AegisGateStateModel) -> String {
        switch gate.mode {
        case "frozen_sleep": return "系统休眠期间已自动断网"
        case "tripped_drift": return "检测到出口 IP 或网络变化，已自动断网保护"
        case "paused": return "断线保护已暂停联网"
        default: return "保护通道暂不可用"
        }
    }

    func systemWillSleep() {
        phaseEpoch &+= 1
        Task.detached(priority: .userInitiated) {
            AegisCore.controlGate("freeze", reason: "system_sleep")
        }
        recoveryTask?.cancel()
        recoveryTask = nil
        AegisEngine.shared.releaseStandbyWebView()
        if !isProfileChanged {
            phase = .paused("系统休眠期间已自动断网")
        }
    }

    func systemDidWake() {
        guard !isProfileChanged else { return }
        recoveryAttempt = 0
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
                let changed = self.lastPathSignature != nil && self.lastPathSignature != sig
                self.lastPathSignature = sig
                guard changed else { return }
                self.networkSettlingUntil = Date().addingTimeInterval(6.0)
                // 0ms fail-closed cut the instant TUN disappears or network drops.
                if !satisfied || (hadUtun && !hasUtun) {
                    Task.detached(priority: .userInitiated) {
                        AegisCore.controlGate("trip", reason: "tun_lost")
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

    /// Lightweight 4s local Unix-socket IPC heartbeat (<0.5ms, zero network): pauses immediately
    /// if the gate trips OR locks permanently if the active identity profile was switched from Console.
    private func startGateWatchdog() {
        guard gateWatchdogTask == nil else { return }
        gateWatchdogTask = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 4_000_000_000)
                guard let self, !Task.isCancelled else { return }
                guard self.phase == .ready, let rt = self.runtime, rt.configured else { continue }
                // Zero idle wakeups when Aegis has no visible windows open.
                if NSApp.windows.allSatisfy({ !$0.isVisible }) { continue }
                let expectedPort = rt.proxy_port
                let expectedProfileID = rt.identity.profile_id
                let expectedTZ = rt.identity.timezone
                let (gate, profStore) = await Task.detached(priority: .utility) {
                    (AegisCore.gateState(), AegisCore.profiles())
                }.value
                if let profStore {
                    if profStore.active_profile_id != expectedProfileID {
                        self.lockForProfileChange("控制台已切换身份空间，请重启 Aegis 以进入独立环境")
                        continue
                    }
                    if let active = profStore.profiles.first(where: { $0.id == expectedProfileID }),
                       active.target_tz != expectedTZ {
                        self.lockForProfileChange("当前空间的时区设置已变更，请重启 Aegis 以重新锁定")
                        continue
                    }
                }
                guard let gate else {
                    self.needsRuntime = true
                    self.pause("无法连接断线保护服务")
                    continue
                }
                Self.knownGatePort = gate.gate_port
                guard gate.gate_port == expectedPort else { continue }
                if !gate.running {
                    self.needsRuntime = true
                    self.pause("断线保护服务正在重启")
                } else if !gate.isOpen {
                    self.waitingForGate = !gate.isAutoCut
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
        switch phase {
        case .preparing: return "正在建立安全通道"
        case .verifying: return "正在检测出口"
        case .ready: return "已受保护"
        case .reconnecting: return "网络切换中"
        case .paused: return "已暂停访问"
        case .profileChanged: return "身份空间已切换"
        case .notConfigured: return "尚未配置"
        }
    }

    var statusDetail: String {
        switch phase {
        case .preparing: return "正在准备独立隔离环境与网络检测…"
        case .verifying: return "核对出口节点与时区，通过后自动打开页面"
        case .ready:
            if let e = exit {
                let loc = [e.claude_loc, e.claude_colo].compactMap { $0 }.joined(separator: " · ")
                return loc.isEmpty ? e.proxy_ip : "\(e.proxy_ip) · \(loc)"
            }
            return "出口已确认"
        case .reconnecting(let why): return why
        case .paused(let why): return why
        case .profileChanged(let why): return why
        case .notConfigured(let why): return why
        }
    }
}
