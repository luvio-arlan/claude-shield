import Foundation
import Network
import UserNotifications

public struct NetworkPathSnapshot: Sendable, Equatable {
    public let isSatisfied: Bool
    public let hasVPNInterface: Bool
    public let usesWifi: Bool
    public let usesCellular: Bool
    public let interfaceFingerprint: String

    public var summaryLabel: String {
        if !isSatisfied { return "网络已断开" }
        let transport = usesWifi ? "Wi-Fi" : (usesCellular ? "蜂窝网络" : "其他网络")
        return hasVPNInterface ? "\(transport) · VPN 隧道在线" : "\(transport) · 未检测到 VPN 隧道"
    }

    public static let unknown = NetworkPathSnapshot(
        isSatisfied: false,
        hasVPNInterface: false,
        usesWifi: false,
        usesCellular: false,
        interfaceFingerprint: ""
    )
}

/// Real-time `NWPathMonitor` watching Wi-Fi / Cellular / `utun` changes.
/// Immediately trips the in-process Rust 0ms proxy gate (`tripped_drift`) on any network
/// switch or VPN interface drop, and posts an optional local alert via `UNUserNotificationCenter`.
public final class NetworkPathWatcher: @unchecked Sendable {
    private let monitor = NWPathMonitor()
    private let queue = DispatchQueue(label: "com.local.claude.shield.mobile.pathwatcher", qos: .userInteractive)
    private let bridge: MobileCoreBridge
    private let lock = NSLock()
    private var started = false
    private var lastSnapshot: NetworkPathSnapshot?
    private var notificationsEnabled = false
    private var onPathEvent: (@Sendable (NetworkPathSnapshot, Bool) -> Void)?

    public init(bridge: MobileCoreBridge = .shared) {
        self.bridge = bridge
    }

    public var currentSnapshot: NetworkPathSnapshot {
        lock.lock()
        defer { lock.unlock() }
        return lastSnapshot ?? .unknown
    }

    public var hasActiveVPN: Bool {
        currentSnapshot.hasVPNInterface
    }

    /// Bounded one-shot `NWPathMonitor` probe for App Intents / headless contexts where the
    /// long-lived watcher may not be running yet.
    public static func sampleCurrentPath(timeoutNanoseconds: UInt64 = 400_000_000) async -> NetworkPathSnapshot {
        await withCheckedContinuation { continuation in
            let monitor = NWPathMonitor()
            let sampleQueue = DispatchQueue(label: "com.local.claude.shield.mobile.pathsample", qos: .userInitiated)
            let stateLock = NSLock()
            var finished = false

            let finish: (NetworkPathSnapshot) -> Void = { snapshot in
                stateLock.lock()
                if finished {
                    stateLock.unlock()
                    return
                }
                finished = true
                stateLock.unlock()
                monitor.cancel()
                continuation.resume(returning: snapshot)
            }

            monitor.pathUpdateHandler = { path in
                finish(NetworkPathWatcher.makeSnapshot(from: path))
            }
            monitor.start(queue: sampleQueue)

            let delaySeconds = Double(timeoutNanoseconds) / 1_000_000_000.0
            sampleQueue.asyncAfter(deadline: .now() + delaySeconds) {
                finish(NetworkPathWatcher.makeSnapshot(from: monitor.currentPath))
            }
        }
    }

    public static func makeSnapshot(from path: NWPath) -> NetworkPathSnapshot {
        let interfaces = path.availableInterfaces
        let names = interfaces.map(\.name).sorted()
        let isSatisfied = path.status == .satisfied
        // Only treat VPN as active when the active route itself traverses a tunnel interface (.other).
        // Merely-listed unused availableInterfaces must never count as an active VPN route.
        let hasVPN = isSatisfied && path.usesInterfaceType(.other)
        let usesWifi = path.usesInterfaceType(.wifi)
        let usesCell = path.usesInterfaceType(.cellular)
        let fp = "\(isSatisfied ? "up" : "down")|\(usesWifi ? "w" : "-")|\(usesCell ? "c" : "-")|\(hasVPN ? "v" : "-")|\(names.joined(separator: ","))"
        return NetworkPathSnapshot(
            isSatisfied: isSatisfied,
            hasVPNInterface: hasVPN,
            usesWifi: usesWifi,
            usesCellular: usesCell,
            interfaceFingerprint: fp
        )
    }

    public func setNotificationsEnabled(_ enabled: Bool) {
        lock.lock()
        notificationsEnabled = enabled
        lock.unlock()
    }

    public func start(onChange: @escaping @Sendable (NetworkPathSnapshot, Bool) -> Void) {
        lock.lock()
        if started {
            onPathEvent = onChange
            lock.unlock()
            return
        }
        started = true
        onPathEvent = onChange
        lock.unlock()

        monitor.pathUpdateHandler = { [weak self] path in
            self?.handlePathUpdate(path)
        }
        monitor.start(queue: queue)
    }

    public func stop() {
        lock.lock()
        guard started else {
            lock.unlock()
            return
        }
        started = false
        onPathEvent = nil
        lock.unlock()
        monitor.cancel()
    }

    private func handlePathUpdate(_ path: NWPath) {
        let current = NetworkPathWatcher.makeSnapshot(from: path)

        lock.lock()
        let previous = lastSnapshot
        lastSnapshot = current
        let callback = onPathEvent
        let shouldNotify = notificationsEnabled
        lock.unlock()

        var didTripGate = false
        if let prev = previous, prev.interfaceFingerprint != current.interfaceFingerprint {
            let reason = (!current.hasVPNInterface && prev.hasVPNInterface) ? "vpn_dropped" : "network_changed"
            let gateBefore = bridge.gateStatus()
            if gateBefore.running {
                _ = bridge.setGateModeSync("tripped_drift", reason: reason)
                didTripGate = true
                if shouldNotify {
                    postDriftNotification(reason: reason, summary: current.summaryLabel)
                }
            }
        }
        callback?(current, didTripGate)
    }

    private func postDriftNotification(reason: String, summary: String) {
        let content = UNMutableNotificationContent()
        content.title = "Claude Shield 已触发 0ms 熔断"
        if reason == "vpn_dropped" {
            content.body = "检测到 VPN 隧道断开，已立即切断 Aegis 浏览器连接，请重新开启代理并复核出口。"
        } else {
            content.body = "检测到网络切换（\(summary)），已自动拦截 Aegis 连接，请复核出口 IP 后继续。"
        }
        content.sound = .default
        let req = UNNotificationRequest(
            identifier: "claude-shield-network-trip-\(Int(Date().timeIntervalSince1970))",
            content: content,
            trigger: nil
        )
        UNUserNotificationCenter.current().add(req)
    }
}
