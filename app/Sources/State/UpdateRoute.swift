import Foundation
import Network

enum UpdatePreferences {
    private static let key = "automaticUpdateChecks"

    // Launch, wake, settings, reconnect and the periodic timer share this gate.
    // A backward clock adjustment must not suppress checks until the old date.
    static func isDue(now: Date, lastAttempt: Date, lastSuccess: Date?) -> Bool {
        guard !(0..<(10 * 60.0)).contains(now.timeIntervalSince(lastAttempt)) else { return false }
        guard let lastSuccess else { return true }
        return !(0..<(6 * 3600.0)).contains(now.timeIntervalSince(lastSuccess))
    }

    static func automatic(in defaults: UserDefaults = .standard) -> Bool {
        defaults.object(forKey: key) as? Bool ?? true
    }

    static func setAutomatic(_ value: Bool, in defaults: UserDefaults = .standard) {
        defaults.set(value, forKey: key)
    }
}

/// All in-app GitHub requests, including checksums and asset redirects, go through the
/// local gate. The upstream port is *never* a destination here (0 denotes system VPN).
struct UpdateRoute: Sendable, Equatable {
    enum RequestKind { case metadata, archive }
    let port: UInt16
    private let upstream: Int
    private let daemonPID: Int
    private let cutRevision: UInt64

    init?(gate: ProxyGateStatusModel?, upstreamPort: Int) {
        guard let gate, gate.isOpen, !gate.isUpstreamFailing,
              gate.core_version == AppReleaseConfig.currentVersion,
              gate.upstream_port == upstreamPort, UInt16(exactly: upstreamPort) != nil,
              gate.gate_port != upstreamPort,
              let pid = gate.daemon_pid, pid > 0, let cut = gate.cut_revision,
              let port = UInt16(exactly: gate.gate_port), port != 0 else { return nil }
        self.port = port
        upstream = upstreamPort
        daemonPID = pid
        cutRevision = cut
    }

    func configuration(for kind: RequestKind) -> URLSessionConfiguration {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = kind == .metadata ? 12 : 30
        cfg.timeoutIntervalForResource = kind == .metadata ? 24 : 180
        cfg.requestCachePolicy = .reloadIgnoringLocalCacheData
        cfg.urlCache = nil
        cfg.httpCookieStorage = nil
        cfg.httpShouldSetCookies = false
        cfg.urlCredentialStorage = nil
        if #available(macOS 14.0, *) {
            var proxy = ProxyConfiguration(httpCONNECTProxy: .hostPort(host: "127.0.0.1", port: NWEndpoint.Port(integerLiteral: port)))
            proxy.allowFailover = false
            cfg.proxyConfigurations = [proxy]
        } else {
            cfg.connectionProxyDictionary = [
                kCFNetworkProxiesHTTPEnable as String: 1,
                kCFNetworkProxiesHTTPProxy as String: "127.0.0.1",
                kCFNetworkProxiesHTTPPort as String: Int(port),
                kCFNetworkProxiesHTTPSEnable as String: 1,
                kCFNetworkProxiesHTTPSProxy as String: "127.0.0.1",
                kCFNetworkProxiesHTTPSPort as String: Int(port)
            ]
        }
        return cfg
    }
}
