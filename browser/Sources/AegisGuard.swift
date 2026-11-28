import Cocoa
import Combine
import Network

// MARK: - Aegis Guard: no page loads until the exit is verified (fail-closed by construction)
//
//   preparing ──runtime ok──▶ verifying ──exit ok──▶ ready
//        │                       │  ▲                  │
//        ▼                       ▼  │ (auto, every 3s)  ▼ sleep / network change / page failure
//   notConfigured             paused ◀───────────────────
//
// Users never press anything to "start protection": recovery is automatic.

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
    @Published private(set) var lastVerifiedAt: Date?

    var isReady: Bool { phase == .ready }
    var identity: AegisIdentityModel? { runtime?.identity }

    private var verifying = false
    private var preparing = false
    /// The gate daemon itself is down: recovery must re-run the runtime (which restarts it).
    private var needsRuntime = false
    /// The exit is fine but the gate is not carrying traffic: poll the (cheap) gate state only.
    private var waitingForGate = false
    private var recoveryTask: Task<Void, Never>?
    private var pathMonitor: NWPathMonitor?
    private var pathDebounce: Task<Void, Never>?
    private var lastPathSignature: String?
    private var integrityObserver: NSObjectProtocol?

    init() {
        integrityObserver = NotificationCenter.default.addObserver(
            forName: .aegisIntegrityChanged, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.integrity = AegisEngine.shared.integrity }
        }
    }

    func start() {
        guard !preparing else { return }
        preparing = true
        if case .ready = phase {} else { phase = .preparing }
        Task.detached(priority: .userInitiated) {
            let rt = AegisCore.runtime()
            await MainActor.run { self.apply(runtime: rt) }
        }
        startPathMonitor()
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
        let engine = AegisEngine.shared
        engine.configure(timezone: rt.identity.timezone, proxyPort: rt.proxy_port)
        integrity = engine.integrity
        guard rt.ok else {
            pause(rt.message)
            return
        }
        verify()
    }

    func verify(resetPool: Bool = false) {
        guard runtime?.configured == true else {
            start()
            return
        }
        guard !verifying else { return }
        verifying = true
        // Only the first verification is user-visible; re-checks keep the current (paused/ready) state.
        if phase == .preparing { phase = .verifying }
        Task.detached(priority: .userInitiated) {
            let result = AegisCore.verifyExit(resetPool: resetPool)
            await MainActor.run { self.finishVerify(result) }
        }
    }

    private func finishVerify(_ result: AegisExitCheckModel?) {
        verifying = false
        guard let result else {
            pause("出口验证暂不可用，正在重试")
            return
        }
        exit = result
        guard result.ok else {
            // A verified mismatch cuts every tunnel through the gate (Desktop, CLI and Aegis alike).
            AegisCore.controlGate("trip", reason: "aegis_exit_check")
            pause(result.error ?? "出口 IP 与白名单不一致")
            return
        }
        // "Ready" also requires the gate itself to carry traffic.
        if let blocked = gateBlockReason() {
            pause(blocked)
            return
        }
        recoveryTask?.cancel()
        recoveryTask = nil
        lastVerifiedAt = Date()
        phase = .ready
    }

    /// nil when traffic may flow. Automatic cuts are lifted after a passed verification; a manual
    /// pause is respected; a stopped daemon is restarted through the runtime on recovery.
    private func gateBlockReason() -> String? {
        guard let rt = runtime, var gate = AegisCore.gateState(), rt.proxy_port == gate.gate_port else {
            return nil
        }
        if !gate.running {
            needsRuntime = true
            return "保护通道正在重启"
        }
        if gate.isAutoCut, let reopened = AegisCore.controlGate("open") {
            gate = reopened
        }
        if gate.isOpen { return nil }
        waitingForGate = true
        return Self.describeCut(gate)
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
                if let gate = AegisCore.gateState(), gate.running, !gate.isOpen, !gate.isAutoCut {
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

    /// A page failed to load: if the gate is cutting traffic, explain it and auto-recover.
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

    static func describeCut(_ gate: AegisGateStateModel) -> String {
        switch gate.mode {
        case "frozen_sleep": return "系统休眠期间已自动断网"
        case "tripped_drift": return "检测到网络或 IP 变化，已自动断网保护"
        case "paused": return "保护通道已被手动暂停"
        default: return "保护通道暂不可用"
        }
    }

    func systemWillSleep() {
        // The radar freezes the gate too; doing it here keeps Aegis safe even when it runs alone.
        AegisCore.controlGate("freeze", reason: "system_sleep")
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
            let sig = "\(path.status)|\(path.availableInterfaces.map(\.name).sorted().joined(separator: ","))"
            Task { @MainActor in
                guard let self else { return }
                let changed = self.lastPathSignature != nil && self.lastPathSignature != sig
                self.lastPathSignature = sig
                guard changed else { return }
                self.pathDebounce?.cancel()
                self.pathDebounce = Task { @MainActor [weak self] in
                    try? await Task.sleep(nanoseconds: 900_000_000)
                    guard let self, !Task.isCancelled else { return }
                    self.verify(resetPool: true)
                }
            }
        }
        monitor.start(queue: DispatchQueue.global(qos: .utility))
        pathMonitor = monitor
    }

    var statusTitle: String {
        switch phase {
        case .preparing: return "正在连接保护通道"
        case .verifying: return "正在验证出口"
        case .ready: return "已受保护"
        case .paused: return "已暂停联网"
        case .notConfigured: return "尚未完成部署"
        }
    }

    var statusDetail: String {
        switch phase {
        case .preparing: return "正在启动 0ms 断线保护…"
        case .verifying: return "核对出口 IP 与时区，通过后自动打开网页"
        case .ready:
            if let e = exit {
                let loc = [e.claude_loc, e.claude_colo].compactMap { $0 }.joined(separator: " · ")
                return loc.isEmpty ? e.proxy_ip : "\(e.proxy_ip) · \(loc)"
            }
            return "出口已验证"
        case .paused(let why): return why
        case .notConfigured(let why): return why
        }
    }
}
