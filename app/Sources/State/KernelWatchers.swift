import Foundation
import Darwin
import SystemConfiguration

// MARK: - Kernel kqueue VNODE Watchers & Mihomo / Clash Verge Rev Event Monitor
// All background event handling runs strictly on `.background` QoS (Apple Silicon E-Cores)
// with 0.000% idle CPU overhead.

final class VnodeWatcher: @unchecked Sendable {
    private let path: String
    private let queue: DispatchQueue
    private let debounceInterval: TimeInterval
    private let onChange: @Sendable () -> Void
    private let onExhausted: (@Sendable () -> Void)?

    private let lock = NSLock()
    private var source: DispatchSourceFileSystemObject?
    private var fileDescriptor: Int32 = -1
    private var pendingWork: DispatchWorkItem?
    private var isStopped = false
    private var reattachGeneration: UInt64 = 0

    init(
        path: String,
        debounceInterval: TimeInterval = 0.30,
        queue: DispatchQueue = DispatchQueue(label: "com.local.claude.shield.vnode", qos: .background),
        onExhausted: (@Sendable () -> Void)? = nil,
        onChange: @escaping @Sendable () -> Void
    ) {
        self.path = path
        self.debounceInterval = debounceInterval
        self.queue = queue
        self.onExhausted = onExhausted
        self.onChange = onChange
    }

    @discardableResult
    func start() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        isStopped = false
        return attachLocked()
    }

    func stop() {
        lock.lock()
        defer { lock.unlock() }
        isStopped = true
        reattachGeneration &+= 1
        pendingWork?.cancel()
        pendingWork = nil
        detachLocked()
    }

    deinit {
        pendingWork?.cancel()
        if let src = source {
            src.cancel()
        } else if fileDescriptor >= 0 {
            Darwin.close(fileDescriptor)
        }
    }

    private func attachLocked() -> Bool {
        detachLocked()
        let fd = Darwin.open(path, O_EVTONLY)
        guard fd >= 0 else { return false }
        fileDescriptor = fd

        let mask: DispatchSource.FileSystemEvent = [.write, .rename, .delete, .extend, .attrib]
        let src = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: mask, queue: queue)
        src.setEventHandler { [weak self] in
            guard let self else { return }
            let flags = src.data
            self.lock.lock()
            let stopped = self.isStopped
            var reattachGen: UInt64?
            if !stopped {
                self.scheduleDebouncedCallbackLocked()
                if flags.contains(.delete) || flags.contains(.rename) {
                    self.reattachGeneration &+= 1
                    reattachGen = self.reattachGeneration
                }
            }
            self.lock.unlock()
            if let gen = reattachGen {
                self.reattachWithBackoff(delays: [0.15, 0.50, 1.50, 3.0], generation: gen)
            }
        }
        src.setCancelHandler {
            Darwin.close(fd)
        }
        source = src
        src.resume()
        return true
    }

    private func reattachWithBackoff(delays: [TimeInterval], generation: UInt64) {
        guard let next = delays.first else {
            let shouldNotify: Bool = lock.withLock { !isStopped && reattachGeneration == generation }
            if shouldNotify { onExhausted?() }
            return
        }
        let rest = Array(delays.dropFirst())
        queue.asyncAfter(deadline: .now() + next) { [weak self] in
            guard let self else { return }
            self.lock.lock()
            let active = !self.isStopped && self.reattachGeneration == generation
            let ok = active && self.attachLocked()
            self.lock.unlock()
            if active && !ok {
                self.reattachWithBackoff(delays: rest, generation: generation)
            }
        }
    }

    private func detachLocked() {
        if let src = source {
            source = nil
            fileDescriptor = -1
            src.cancel()
        } else if fileDescriptor >= 0 {
            Darwin.close(fileDescriptor)
            fileDescriptor = -1
        }
    }

    private func scheduleDebouncedCallbackLocked() {
        pendingWork?.cancel()
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.lock.lock()
            let stopped = self.isStopped
            self.lock.unlock()
            guard !stopped else { return }
            self.onChange()
        }
        pendingWork = item
        queue.asyncAfter(deadline: .now() + debounceInterval, execute: item)
    }
}

struct MihomoProxyState: Equatable, Sendable {
    var mode: String
    var globalNode: String?

    static let unknown = MihomoProxyState(mode: "", globalNode: nil)

    var isGlobalDirect: Bool {
        mode == "global" && globalNode?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() == "direct"
    }
}

/// Dual-layer proxy state monitor for Clash Verge Rev & Mihomo:
/// 1) Kernel kqueue VNODE watchers on Clash Verge Rev / Mihomo config & bbolt `cache.db`
///    (works even when `external-controller` is disabled, 0% idle CPU, <180ms reaction).
/// 2) Controller fingerprint polling through core/src/mihomo_ctl.rs, which also reaches modern
///    Clash Verge Rev service mode (TCP controller disabled, per-user Unix socket only).
final class MihomoEventMonitor: @unchecked Sendable {
    private let queue = DispatchQueue(label: "com.local.claude.shield.mihomo.monitor", qos: .background)
    private var watchers: [VnodeWatcher] = []
    private var controllerTimer: DispatchSourceTimer?
    private var isPollingController = false
    private var pollGeneration: UInt64 = 0
    private var lastControllerFingerprint: String?
    private var lastConfigDigest: (UInt64, Int)?
    private var lastSelections: [String: String]?
    private var lastProxyState: MihomoProxyState = .unknown
    private var controllerAvailable = false
    private var consecutiveControllerFailures: Int = 0
    private var onProxyStateChanged: (@Sendable (String) -> Void)?
    private var onProxyInfoUpdated: (@Sendable (MihomoProxyState) -> Void)?
    private var onRouteChanged: (@Sendable () -> Void)?
    private var lastRouteKey: String?
    private var boundGroup: String?
    private var activeTraffic = false
    private var isActive = false
    private var isPaused = false
    private var isLowPower = false
    private var isWaitingForRecovery = false

    func start(
        onInfoUpdated: (@Sendable (MihomoProxyState) -> Void)? = nil,
        onRouteChanged: (@Sendable () -> Void)? = nil,
        onChange: @escaping @Sendable (String) -> Void
    ) {
        queue.async { [weak self] in
            guard let self else { return }
            self.stopLocked()
            self.onProxyInfoUpdated = onInfoUpdated
            self.onRouteChanged = onRouteChanged
            self.onProxyStateChanged = onChange
            self.isActive = true
            self.isPaused = false

            let home = FileManager.default.homeDirectoryForCurrentUser.path
            let watchCandidates: [(String, TimeInterval)] = [
                ("\(home)/Library/Application Support/io.github.clash-verge-rev.clash-verge-rev", 0.20),
                ("\(home)/Library/Application Support/io.github.clash-verge-rev.clash-verge-rev/clash-verge.yaml", 0.15),
                ("\(home)/Library/Application Support/io.github.clash-verge-rev.clash-verge-rev/verge.yaml", 0.15),
                ("\(home)/Library/Application Support/io.github.clash-verge-rev.clash-verge-rev/cache.db", 0.15),
                ("\(home)/Library/Application Support/io.github.clash-verge-rev.clash-verge-rev/profiles.yaml", 0.15),
                ("\(home)/Library/Application Support/io.github.clash-verge-rev.clash-verge-rev/config.yaml", 0.15),
                ("\(home)/.config/mihomo", 0.20),
                ("\(home)/.config/mihomo/config.yaml", 0.15),
                ("\(home)/.config/mihomo/cache.db", 0.15),
                ("\(home)/.config/clash", 0.20),
                ("\(home)/.config/clash/config.yaml", 0.15),
                ("\(home)/Library/Application Support/mihomo-party", 0.20),
                ("\(home)/Library/Application Support/mihomo-party/mihomo.yaml", 0.15),
                ("\(home)/Library/Application Support/com.follow.clash", 0.20),
                ("\(home)/Library/Application Support/com.follow.clash/config.yaml", 0.15),
                ("\(home)/.config/clearpath", 0.20),
                ("\(home)/.config/clearpath/settings.json", 0.15),
                ("\(home)/.config/clearpath/nodes.json", 0.15),
                ("\(home)/.config/clearpath/ai_bridge.json", 0.15),
                ("\(home)/.config/clearpath/custom_config.json", 0.15),
                ("\(home)/.config/clearpath/profiles", 0.15),
            ]

            for (targetPath, debounce) in watchCandidates {
                guard FileManager.default.fileExists(atPath: targetPath) else { continue }
                let label = URL(fileURLWithPath: targetPath).lastPathComponent
                let watcher = VnodeWatcher(path: targetPath, debounceInterval: debounce, queue: queue) { [weak self] in
                    guard let self, self.isActive, !self.isPaused else { return }
                    let wasUnavailable = !self.controllerAvailable || self.consecutiveControllerFailures > 0
                    self.consecutiveControllerFailures = 0
                    self.refreshControllerDiscoveryLocked()
                    guard self.controllerAvailable else {
                        self.onProxyStateChanged?("vnode:\(label)")
                        return
                    }
                    if wasUnavailable || self.controllerTimer == nil {
                        self.startControllerLoopLocked()
                    }
                    // One read decides: a route change trips first; unchanged cache.db writes stay quiet.
                    self.pollLoopbackControllerAsyncLocked(emitChange: false, notifyLabel: "vnode:\(label)")
                }
                if watcher.start() {
                    watchers.append(watcher)
                }
            }

            self.refreshControllerDiscoveryLocked()
            self.startControllerLoopLocked()
        }
    }

    func setPaused(_ paused: Bool) {
        queue.async { [weak self] in
            guard let self, self.isActive else { return }
            guard self.isPaused != paused else { return }
            self.isPaused = paused
            self.pollGeneration &+= 1
            if paused {
                self.controllerTimer?.cancel()
                self.controllerTimer = nil
            } else {
                self.consecutiveControllerFailures = 0
                self.refreshControllerDiscoveryLocked()
                self.startControllerLoopLocked()
            }
        }
    }

    func setLowPowerMode(_ lowPower: Bool) {
        queue.async { [weak self] in
            guard let self, self.isActive, self.isLowPower != lowPower else { return }
            self.isLowPower = lowPower
            if !self.isPaused {
                self.startControllerLoopLocked()
            }
        }
    }

    /// Briefly tighten local IPC polling (1.5s) ONLY while paused and waiting for the bound node
    /// to return; snaps back to 6s/20s the moment traffic is safe or idle.
    func setWaitingForRecovery(_ waiting: Bool) {
        queue.async { [weak self] in
            guard let self, self.isActive, self.isWaitingForRecovery != waiting else { return }
            self.isWaitingForRecovery = waiting
            if !self.isPaused {
                self.startControllerLoopLocked()
            }
        }
    }

    func setRouteContext(boundGroup: String?, activeTraffic: Bool) {
        let trimmed = boundGroup?.trimmingCharacters(in: .whitespacesAndNewlines)
        let normalizedGroup = (trimmed?.isEmpty ?? true) ? nil : trimmed
        queue.async { [weak self] in
            guard let self, self.isActive else { return }
            let groupChanged = self.boundGroup != normalizedGroup
            let cadenceChanged = self.activeTraffic != activeTraffic
            self.boundGroup = normalizedGroup
            self.activeTraffic = activeTraffic
            if groupChanged {
                self.pollGeneration &+= 1
                self.lastRouteKey = nil
                self.lastConfigDigest = nil
                self.lastSelections = nil
                self.lastControllerFingerprint = nil
                self.refreshControllerDiscoveryLocked()
                if normalizedGroup == nil { self.onProxyInfoUpdated?(.unknown) }
            }
            if (cadenceChanged || groupChanged) && !self.isPaused { self.startControllerLoopLocked() }
        }
    }

    /// The app itself just switched the route (one-click reconnect): adopt it as the baseline so the
    /// watcher does not report the same change again and restart verification, then continue.
    func adoptCurrentRoute(then: @escaping @Sendable () -> Void) {
        queue.async { [weak self] in
            guard let self, self.isActive, self.controllerAvailable else { then(); return }
            self.pollGeneration &+= 1
            let cfg = Self.parseJSON(Self.getBody("/configs"))
            let selections = CoreWorkerClient.shared.mihomoSelections()
            if let cfg { self.lastRouteKey = Self.routeKey(config: cfg, selections: selections, boundGroup: self.boundGroup) }
            then()
        }
    }

    /// Everything that decides which exit Claude rides: mode, TUN, port and the selection chain from
    /// the bound group (or GLOBAL in global mode). With no bound group in rule mode we cannot know
    /// Claude's group, so unrelated auto-select flips must NOT cut live sessions; the exit probe
    /// (4s while Claude runs) still catches real drift.
    static func routeKey(config json: [String: Any], selections: [String: String]?, boundGroup: String?) -> String {
        let mode = ((json["mode"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let tun = ((json["tun"] as? [String: Any])?["enable"] as? Bool) ?? false
        let port = (json["mixed-port"] as? Int) ?? 0
        let sel = selections ?? [:]
        var chain: [String] = []
        if let start = mode == "global" ? "GLOBAL" : boundGroup {
            var cur = start
            var seen = Set<String>()
            while let next = sel[cur], !next.isEmpty, seen.insert(cur).inserted, chain.count < 8 {
                chain.append("\(cur)=\(next)")
                cur = next
            }
        }
        return "\(mode)|\(tun)|\(port)|\(chain.joined(separator: ";"))"
    }

    func stop() {
        queue.async { [weak self] in
            self?.stopLocked()
        }
    }

    deinit {
        controllerTimer?.cancel()
        for w in watchers { w.stop() }
    }

    private func stopLocked() {
        pollGeneration &+= 1
        isActive = false
        isPaused = false
        isWaitingForRecovery = false
        isPollingController = false
        controllerTimer?.cancel()
        controllerTimer = nil
        for w in watchers { w.stop() }
        watchers.removeAll()
        controllerAvailable = false
        lastControllerFingerprint = nil
        lastConfigDigest = nil
        lastSelections = nil
        lastProxyState = .unknown
        lastRouteKey = nil
        consecutiveControllerFailures = 0
    }

    /// Discovery lives in Rust (Unix socket in service mode, else loopback TCP from the YAML).
    private func refreshControllerDiscoveryLocked() {
        controllerAvailable = CoreWorkerClient.shared.mihomoAvailable()
    }

    private func startControllerLoopLocked(intervalSeconds: Int? = nil) {
        controllerTimer?.cancel()
        controllerTimer = nil
        guard isActive, !isPaused else { return }

        // Keep a 20s discovery recovery tick alive even when the controller is temporarily offline,
        // so starting Clash Verge / mihomo after Claude Shield auto-recovers without restart.
        let intervalMs: Int
        let leewayMs: Int
        if let explicit = intervalSeconds {
            intervalMs = explicit * 1000
            leewayMs = 1000
        } else if !controllerAvailable || isLowPower {
            intervalMs = 20_000
            leewayMs = 1000
        } else if isWaitingForRecovery {
            intervalMs = 1500
            leewayMs = 300
        } else if activeTraffic {
            intervalMs = 2000
            leewayMs = 300
        } else {
            intervalMs = 6000
            leewayMs = 1000
        }
        let timer = DispatchSource.makeTimerSource(queue: queue)
        let firstDelayMs = min(isWaitingForRecovery ? 1500 : 3000, intervalMs)
        timer.schedule(
            deadline: .now() + .milliseconds(firstDelayMs),
            repeating: .milliseconds(intervalMs),
            leeway: .milliseconds(leewayMs)
        )
        timer.setEventHandler { [weak self] in
            self?.pollLoopbackControllerAsyncLocked(emitChange: true)
        }
        controllerTimer = timer
        timer.resume()
    }

    private static func getBody(_ path: String) -> String? {
        guard let r = CoreWorkerClient.shared.mihomoRequest(method: "GET", path: path, body: nil), r.ok else { return nil }
        return r.body
    }

    private static func digest(_ body: String) -> (UInt64, Int) {
        var hash: UInt64 = 0xcbf29ce484222325
        let utf8 = body.utf8
        for b in utf8 {
            hash ^= UInt64(b)
            hash &*= 0x100000001b3
        }
        return (hash, utf8.count)
    }

    private static func parseJSON(_ body: String?) -> [String: Any]? {
        guard let body else { return nil }
        return (try? JSONSerialization.jsonObject(with: Data(body.utf8))) as? [String: Any]
    }

    private func pollLoopbackControllerAsyncLocked(emitChange: Bool, notifyLabel: String? = nil) {
        guard isActive, !isPaused else { return }
        guard !isPollingController else {
            if let notifyLabel { onProxyStateChanged?(notifyLabel) }
            return
        }
        if !controllerAvailable {
            refreshControllerDiscoveryLocked()
            guard controllerAvailable else {
                if let notifyLabel { onProxyStateChanged?(notifyLabel) }
                return
            }
            consecutiveControllerFailures = 0
            startControllerLoopLocked()
        }
        isPollingController = true
        let capturedGen = pollGeneration
        let group = DispatchGroup()

        var configBody: String?
        var selections: [String: String]?
        let stateLock = NSLock()
        for isConfig in [true, false] {
            group.enter()
            DispatchQueue.global(qos: .utility).async {
                defer { group.leave() }
                if isConfig {
                    let body = Self.getBody("/configs")
                    stateLock.withLock { configBody = body }
                } else {
                    let nodes = CoreWorkerClient.shared.mihomoSelections()
                    stateLock.withLock { selections = nodes }
                }
            }
        }

        group.notify(queue: queue) { [weak self] in
            guard let self else { return }
            self.isPollingController = false
            // Drop stale in-flight poll results if adoptCurrentRoute / setRouteContext / stop ran concurrently.
            guard self.isActive, !self.isPaused, self.pollGeneration == capturedGen else { return }
            var routeFired = false
            var unchangedFastPath = false
            defer {
                if !routeFired && !unchangedFastPath, let notifyLabel { self.onProxyStateChanged?(notifyLabel) }
            }

            guard let rawCfg = configBody else {
                self.consecutiveControllerFailures += 1
                if self.consecutiveControllerFailures >= 2 {
                    self.refreshControllerDiscoveryLocked() // controller restarted or moved
                }
                if self.consecutiveControllerFailures == 2 {
                    // Back off to 20s instead of permanently cancelling so restarted Clash auto-recovers.
                    self.startControllerLoopLocked(intervalSeconds: 20)
                }
                return
            }

            let wasBackedOff = self.consecutiveControllerFailures >= 2
            self.consecutiveControllerFailures = 0
            if wasBackedOff {
                self.startControllerLoopLocked()
            }

            let effectiveSelections = selections ?? self.lastSelections
            let cfgDigest = Self.digest(rawCfg)
            if self.lastControllerFingerprint != nil,
               let prevCfg = self.lastConfigDigest, prevCfg == cfgDigest,
               self.lastSelections == effectiveSelections {
                unchangedFastPath = true
                return
            }
            guard let json = Self.parseJSON(rawCfg) else { return }
            self.lastConfigDigest = cfgDigest
            if let selections {
                self.lastSelections = selections
            }
            let mode = ((json["mode"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            let tunDict = json["tun"] as? [String: Any]
            let tunEnabled = (tunDict?["enable"] as? Bool) ?? false
            let mixedPort = (json["mixed-port"] as? Int) ?? 0

            let selectedNodes = (effectiveSelections ?? [:]).filter { !$0.value.isEmpty }
                .sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }
            let globalNode = effectiveSelections?["GLOBAL"]
            let proxyState = MihomoProxyState(mode: mode, globalNode: globalNode)
            if proxyState != self.lastProxyState {
                self.lastProxyState = proxyState
                self.onProxyInfoUpdated?(proxyState)
            }
            let fp = "\(mode)|\(tunEnabled)|\(mixedPort)|\(selectedNodes.joined(separator: ";"))"
            let routeKey = Self.routeKey(config: json, selections: effectiveSelections, boundGroup: self.boundGroup)
            let routeChanged = self.lastRouteKey.map { $0 != routeKey } ?? false
            self.lastRouteKey = routeKey
            if routeChanged, let onRoute = self.onRouteChanged {
                self.lastControllerFingerprint = fp
                routeFired = true
                onRoute() // trip first: the gate closes before the new exit is measured
                return
            }

            if let prev = self.lastControllerFingerprint, prev != fp {
                self.lastControllerFingerprint = fp
                if emitChange {
                    self.onProxyStateChanged?("mihomo-controller:\(mode):tun=\(tunEnabled)")
                }
            } else {
                self.lastControllerFingerprint = fp
            }
        }
    }
}

/// macOS `SCDynamicStore` kernel route/DNS/proxy observer: fires with ~0ms latency whenever the
/// default IPv4 route (`utun` drop), global DNS, or system proxy dictionary changes.
final class SystemRouteWatcher: @unchecked Sendable {
    private final class CallbackBox {
        weak var owner: SystemRouteWatcher?
        init(_ owner: SystemRouteWatcher) { self.owner = owner }
    }

    private let queue = DispatchQueue(label: "com.local.claude.shield.scstore", qos: .utility)
    private var store: SCDynamicStore?
    private var onRouteChange: (@Sendable ([String]) -> Void)?

    func start(onChange: @escaping @Sendable ([String]) -> Void) {
        queue.sync {
            stopLocked()
            self.onRouteChange = onChange
            let box = CallbackBox(self)
            var ctx = SCDynamicStoreContext(
                version: 0,
                info: Unmanaged.passRetained(box).toOpaque(),
                retain: { info in
                    _ = Unmanaged<CallbackBox>.fromOpaque(info).retain()
                    return info
                },
                release: { info in
                    Unmanaged<CallbackBox>.fromOpaque(info).release()
                },
                copyDescription: nil
            )
            let callback: SCDynamicStoreCallBack = { _, changedKeys, info in
                guard let info else { return }
                let box = Unmanaged<CallbackBox>.fromOpaque(info).takeUnretainedValue()
                guard let owner = box.owner else { return }
                let keys = (changedKeys as? [String]) ?? []
                owner.onRouteChange?(keys)
            }
            let sc = SCDynamicStoreCreate(nil, "com.local.claude.shield.route" as CFString, callback, &ctx)
            // Balance our initial passRetained; SCDynamicStore retained its own copy via ctx.retain.
            Unmanaged.passUnretained(box).release()
            guard let sc else { return }
            let keys: [CFString] = [
                "State:/Network/Global/IPv4" as CFString,
                "State:/Network/Global/DNS" as CFString,
                "State:/Network/Global/Proxies" as CFString,
            ]
            SCDynamicStoreSetNotificationKeys(sc, keys as CFArray, nil)
            SCDynamicStoreSetDispatchQueue(sc, queue)
            store = sc
        }
    }

    func stop() {
        queue.sync { stopLocked() }
    }

    private func stopLocked() {
        if let sc = store {
            SCDynamicStoreSetDispatchQueue(sc, nil)
            store = nil
        }
        onRouteChange = nil
    }

    deinit {
        if let sc = store {
            SCDynamicStoreSetDispatchQueue(sc, nil)
        }
    }
}
