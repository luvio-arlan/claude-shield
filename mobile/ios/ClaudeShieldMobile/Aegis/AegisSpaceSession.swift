import Foundation
import Network
import WebKit

public enum AegisSessionError: LocalizedError {
    case invalidGatePort
    case spaceNotFound

    public var errorDescription: String? {
        switch self {
        case .invalidGatePort:
            return "本地 0ms 安全闸门尚未监听有效端口，已按安全优先阻止启动浏览器。"
        case .spaceNotFound:
            return "未找到目标身份空间。"
        }
    }
}

/// Manages physical per-space iOS 17+ `WKWebsiteDataStore(forIdentifier:)` containers,
/// fail-closed `ProxyConfiguration` pinning to the in-process Rust `MobileProxyGate`,
/// compiled C++ content rules, and 1-tap Space Purify UUID rotation.
@MainActor
public final class AegisSpaceSession: ObservableObject {
    public static let pinnedAcceptLanguage = "en-US,en;q=0.9"
    public static let defaultClaudeURL = URL(string: "https://claude.ai/")!

    @Published public private(set) var activeSpace: MobileSpaceConfig?
    @Published public private(set) var boundGatePort: UInt16 = 0
    @Published public private(set) var contentBlockerReady = false
    @Published public private(set) var sessionRevision = UUID()

    private let bridge: MobileCoreBridge
    private var compiledRuleList: WKContentRuleList?
    private var activeDataStore: WKWebsiteDataStore?

    public init(bridge: MobileCoreBridge = .shared) {
        self.bridge = bridge
    }

    public func ensureContentBlockerCompiled() async {
        if compiledRuleList != nil {
            contentBlockerReady = true
            return
        }
        compiledRuleList = await AegisContentBlocker.loadOrCompileRuleList()
        contentBlockerReady = (compiledRuleList != nil)
    }

    /// Build a strictly fail-closed `WKWebViewConfiguration` pinned to `space.containerUUID`
    /// and the local Rust `127.0.0.1:<gatePort>` HTTP CONNECT proxy (stripping QUIC/UDP).
    public func makeConfiguration(for space: MobileSpaceConfig, gatePort: UInt16) throws -> WKWebViewConfiguration {
        guard gatePort > 0, let nwPort = NWEndpoint.Port(rawValue: gatePort) else {
            throw AegisSessionError.invalidGatePort
        }

        let dataStore = WKWebsiteDataStore(forIdentifier: space.containerUUID)
        var proxyConfig = ProxyConfiguration(
            httpCONNECTProxy: NWEndpoint.hostPort(host: .ipv4(.loopback), port: nwPort)
        )
        proxyConfig.allowFailover = false
        dataStore.proxyConfigurations = [proxyConfig]

        let prefs = WKPreferences()
        // Disable SafeBrowsing direct lookups that could bypass proxyConfigurations.
        prefs.isFraudulentWebsiteWarningEnabled = false
        prefs.javaScriptCanOpenWindowsAutomatically = false
        // Disable WebRTC at the WebKit engine level (zero JS shims, guarded by responds(to:)).
        if prefs.responds(to: NSSelectorFromString("_setPeerConnectionEnabled:")) {
            prefs.setValue(false, forKey: "peerConnectionEnabled")
        }

        let config = WKWebViewConfiguration()
        config.websiteDataStore = dataStore
        config.preferences = prefs
        config.defaultWebpagePreferences.allowsContentJavaScript = true
        config.allowsInlineMediaPlayback = true
        config.allowsAirPlayForMediaPlayback = false
        config.upgradeKnownHostsToHTTPS = true

        if let compiledRuleList {
            config.userContentController.add(compiledRuleList)
        }

        activeSpace = space
        boundGatePort = gatePort
        activeDataStore = dataStore
        return config
    }

    /// Space Purify: destroys the space's physical iOS 17 `WKWebsiteDataStore` container and
    /// rotates to a fresh CSPRNG v4 UUID inside the Rust store, then bumps `sessionRevision`
    /// so the mounted `WKWebView` rebuilds on a brand-new virgin storage container.
    public func purifySpace(_ space: MobileSpaceConfig) async throws -> PurifyRotateOutcome {
        let oldUUID = space.containerUUID
        let outcome = try await bridge.purifyRotateSpace(spaceId: space.id)

        // Release active references before asking WebKit to remove the old container.
        if activeSpace?.id == space.id {
            activeDataStore = nil
        }

        do {
            try await WKWebsiteDataStore.remove(forIdentifier: oldUUID)
        } catch {
            // Fallback wipe if container had not yet been materialized on disk.
            let oldStore = WKWebsiteDataStore(forIdentifier: oldUUID)
            let allTypes = WKWebsiteDataStore.allWebsiteDataTypes()
            await oldStore.removeData(ofTypes: allTypes, modifiedSince: .distantPast)
        }

        if let updated = outcome.store.spaces.first(where: { $0.id == space.id }) {
            activeSpace = updated
        }
        sessionRevision = UUID()
        return outcome
    }

    public func invalidateMountedWebView() {
        activeDataStore = nil
        sessionRevision = UUID()
    }
}
