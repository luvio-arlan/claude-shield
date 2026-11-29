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
        case paused(String)
        case notConfigured(String)
    }

    @Published private(set) var phase: Phase = .preparing
    @Published private(set) var runtime: AegisRuntimeModel?
    @Published private(set) var exit: AegisExitCheckModel?
    @Published private(set) var integrity = AegisIntegrity()
    @Published private(set) var profiles: [AegisProfileSummaryModel] = []
    @Published private(set) var lastVerifiedAt: Date?
    @Published private(set) var isRefreshing = false

    var isReady: Bool { phase == .ready }
    var identity: AegisIdentityModel? { runtime?.identity }

    private var verifying = false
    private var queuedResetVerify = false
    private var verifyCompletions: [(AegisExitCheckModel?) -> Void] = []
    private var preparing = false
    private var needsRuntime = false
    private var waitingForGate = false
    private var recoveryTask: Task<Void, Never>?
    private var gateWatchdogTask: Task<Void, Never>?
    private var pathMonitor: NWPathMonitor?
    private var pathDebounce: Task<Void, Never>?
    private var lastPathSignature: String?
    private var lastHadUtun = false
    private var integrityObserver: NSObjectProtocol?

    init() {
        integrityObserver = NotificationCenter.default.addObserver(
            forName: .aegisIntegrityChanged, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                let next = AegisEngine.shared.integrity
                self.integrity = next
                if next.selfTest != nil,
                   let expectedTZ = self.runtime?.identity.timezone,
                   !expectedTZ.isEmpty,
                   !next.isCoherent(expectedTimezone: expectedTZ) {
                    self.pause("环境一致性自检未通过（时区、语言或 WebRTC 未对齐），已暂停联网以保护隐私")
                }
            }
        }
    }

    func start() {
        guard !preparing else { return }
        preparing = true
        if case .ready = phase {} else { phase = .preparing }
        Task.detached(priority: .userInitiated) {
            let rt = AegisCore.runtime()
            let profStore = AegisCore.profiles()
            await MainActor.run {
                if let profStore { self.profiles = profStore.profiles }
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
                if let profStore { self.profiles = profStore.profiles }
            }
        }
    }

    /// Switch the active identity space and cleanly relaunch Aegis so WebKit initializes the new
    /// isolated `WKWebsiteDataStore(forIdentifier:)` & process-pool timezone cleanly.
    func switchProfileAndRelaunch(id: String) {
        guard id != identity?.profile_id else { return }
        Task.detached(priority: .userInitiated) {
            let ok = AegisCore.switchProfile(id: id)
            await MainActor.run {
                guard ok else { return }
                let appURL = Bundle.main.bundleURL
                if appURL.pathExtension == "app" {
                    let proc = Process()
                    proc.executableURL = URL(fileURLWithPath: "/bin/sh")
                    proc.arguments = ["-c", "sleep 0.35; /usr/bin/open -a \"$1\"", "--", appURL.path]
                    try? proc.run()
                }
                NSApp.terminate(nil)
            }
        }
    }

    private func apply(runtime rt: AegisRuntimeModel?) {
        preparing = false
        guard let rt else {
            pause("无法连接 Claude Shield 安全内核")
            return
        }
        runtime = rt
        guard rt.configured else {
            phase = .notConfigured(rt.message)
            return
        }
        AegisStore.shared.load(profileID: rt.identity.profile_id)
        let engine = AegisEngine.shared
        let engineOK = engine.configure(
            timezone: rt.identity.timezone,
            proxyPort: rt.proxy_port,
            storeUUIDString: rt.identity.store_uuid
        )
        integrity = engine.integrity
        guard engineOK else {
            pause("无法锁定隔离通道或时区环境，已阻止联网以防泄露")
            return
        }
        guard rt.ok else {
            pause(rt.message)
            return
        }

        // Fast-path: radar holds a live boot-bound verified exit lease (<= 45s) and 0ms gate is open.
        // Hydrate exit metadata synchronously, await cached C++ content rules (~2-5ms) before `.ready`,
        // then run a silent background live probe (SWR) so any mid-second drift still trips the gate.
        if rt.fast_verified {
            self.exit = AegisExitCheckModel(
                ok: true,
                error: nil,
                expected_ip: rt.expected_ip,
                proxy_ip: rt.expected_ip,
                claude_loc: rt.fast_loc,
                claude_colo: rt.fast_colo,
                elapsed_ms: 0
            )
            self.lastVerifiedAt = Date()
            Task { @MainActor [weak self] in
                await AegisEngine.shared.ensureContentRulesReady()
                guard let self, self.runtime?.identity.profile_id == rt.identity.profile_id else { return }
                self.integrity = AegisEngine.shared.integrity
                self.phase = .ready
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
        Task.detached(priority: .userInitiated) {
            let result = AegisCore.verifyExit(resetPool: resetPool)
            await MainActor.run { self.finishVerify(result) }
        }
    }

    /// Silent recheck when returning to Aegis after an idle window so manual Clash node switches are caught.
    func refreshIfStale(maxAgeSeconds: TimeInterval = 20) {
        guard runtime?.configured == true, phase == .ready, !verifying else { return }
        if let last = lastVerifiedAt, Date().timeIntervalSince(last) < maxAgeSeconds {
            return
        }
        verify(resetPool: false, silent: true)
    }

    private func finishVerify(_ result: AegisExitCheckModel?) {
        verifying = false
        if queuedResetVerify {
            queuedResetVerify = false
            verify(resetPool: true, silent: false)
            return
        }
        isRefreshing = false
        let callbacks = verifyCompletions
        verifyCompletions.removeAll()

        guard let result else {
            pause("出口验证暂不可用，正在自动重试")
            callbacks.forEach { $0(nil) }
            return
        }
        exit = result
        guard result.ok else {
            Task.detached(priority: .userInitiated) {
                AegisCore.controlGate("trip", reason: "aegis_exit_check")
            }
            pause(result.error ?? "当前出口 IP 与已绑定节点不一致")
            callbacks.forEach { $0(result) }
            return
        }
        let expectedPort = runtime?.proxy_port
        Task { @MainActor [weak self] in
            guard let self else { return }
            await AegisEngine.shared.ensureContentRulesReady()
            let (blocked, needRt, waitGate) = await Task.detached(priority: .userInitiated) {
                Self.checkGateStateOffMain(expectedPort: expectedPort)
            }.value
            self.integrity = AegisEngine.shared.integrity
            if needRt { self.needsRuntime = true }
            if waitGate { self.waitingForGate = true }
            if let blocked {
                self.pause(blocked)
                callbacks.forEach { $0(result) }
                return
            }
            if let st = self.integrity.selfTest,
               let expectedTZ = self.runtime?.identity.timezone,
               !expectedTZ.isEmpty,
               !self.integrity.isCoherent(expectedTimezone: expectedTZ),
               !st.timezone.isEmpty {
                self.pause("环境一致性自检未通过，已暂停联网以保护隐私")
                callbacks.forEach { $0(result) }
                return
            }
            self.recoveryTask?.cancel()
            self.recoveryTask = nil
            self.lastVerifiedAt = Date()
            self.phase = .ready
            callbacks.forEach { $0(result) }
        }
    }

    private nonisolated static func checkGateStateOffMain(expectedPort: Int?) -> (String?, Bool, Bool) {
        guard let expectedPort, var gate = AegisCore.gateState(), expectedPort == gate.gate_port else {
            return (nil, false, false)
        }
        if !gate.running {
            return ("断线保护服务正在重启", true, false)
        }
        if gate.isAutoCut, let reopened = AegisCore.controlGate("open") {
            gate = reopened
        }
        if gate.isOpen { return (nil, false, false) }
        return (Self.describeCut(gate), false, true)
    }

    private func pause(_ reason: String) {
        phase = .paused(reason)
        scheduleRecovery()
    }

    private func scheduleRecovery() {
        recoveryTask?.cancel()
        let delay: UInt64 = waitingForGate ? 1_500_000_000 : 3_000_000_000
        recoveryTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: delay)
            guard let self, !Task.isCancelled else { return }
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
                self.verify(resetPool: true)
            }
        }
    }

    func pageLoadFailed() {
        Task.detached(priority: .utility) {
            let gate = AegisCore.gateState()
            await MainActor.run {
                guard let gate else { return }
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
        Task.detached(priority: .userInitiated) {
            AegisCore.controlGate("freeze", reason: "system_sleep")
        }
        recoveryTask?.cancel()
        phase = .paused("系统休眠期间已自动断网")
    }

    func systemDidWake() {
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
                guard let self else { return }
                let hadUtun = self.lastHadUtun
                self.lastHadUtun = hasUtun
                let changed = self.lastPathSignature != nil && self.lastPathSignature != sig
                self.lastPathSignature = sig
                guard changed else { return }
                // 0ms fail-closed cut the instant TUN disappears or network drops.
                if !satisfied || (hadUtun && !hasUtun) {
                    Task.detached(priority: .userInitiated) {
                        AegisCore.controlGate("trip", reason: "tun_lost")
                    }
                    self.pause("检测到网络隧道中断，已立即暂停联网保护")
                }
                self.pathDebounce?.cancel()
                self.pathDebounce = Task { @MainActor [weak self] in
                    try? await Task.sleep(nanoseconds: 650_000_000)
                    guard let self, !Task.isCancelled else { return }
                    self.verify(resetPool: true)
                }
            }
        }
        monitor.start(queue: DispatchQueue.global(qos: .utility))
        pathMonitor = monitor
    }

    /// Lightweight 4s local Unix-socket IPC heartbeat (<0.5ms, zero network): pauses immediately
    /// if the gate trips OR if the active identity profile was switched from Claude Shield Console.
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
                let (gate, activeID) = await Task.detached(priority: .utility) {
                    (AegisCore.gateState(), AegisCore.profiles()?.active_profile_id)
                }.value
                if let activeID, activeID != expectedProfileID {
                    self.pause("控制台已切换身份空间，请重启 Aegis 以切换独立环境")
                    continue
                }
                guard let gate, gate.gate_port == expectedPort else { continue }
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
        case .paused: return "已暂停访问"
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
        case .paused(let why): return why
        case .notConfigured(let why): return why
        }
    }
}
