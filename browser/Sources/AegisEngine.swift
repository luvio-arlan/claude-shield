import Cocoa
import WebKit
import Network

// MARK: - Aegis Engine: Native WebKit Identity + 0ms C++ Anti-Detect Hardening + Parallel Pre-Warm
//
// Invariants (enforced by scripts/garden-guard.py):
//  • Timezone      — `_WKProcessPoolConfiguration.timeZoneOverride` (pages, iframes, Web Workers).
//                    Never a JavaScript Date/Intl shim.
//  • Language      — `AppleLanguages` pinned before AppKit/WebKit start.
//  • Network       — 0ms gate via `proxyConfigurations`, `allowFailover = false` (fail-closed).
//  • WebRTC        — `RTCPeerConnection` removed at the engine level (`peerConnectionEnabled = false`).
//  • Storage       — per-identity persistent `WKWebsiteDataStore(forIdentifier:)`, isolated from Safari/Chrome.
//  • Anti-Detect   — 0ms compiled `WKContentRuleList` blocking local-port scans (127.0.0.1/LAN probes
//                    from remote sites) and third-party telemetry/session-replay trackers.

enum AegisIdentityPin {
    static let languages = ["en-US"]

    /// Must run before NSApplication/WebKit initialise (see main.swift).
    static func pinLanguage() {
        let defaults = UserDefaults.standard
        var changed = false
        if defaults.stringArray(forKey: "AppleLanguages") != languages {
            defaults.set(languages, forKey: "AppleLanguages")
            changed = true
        }
        if defaults.string(forKey: "AppleLocale") != "en_US" {
            defaults.set("en_US", forKey: "AppleLocale")
            changed = true
        }
        if changed {
            defaults.synchronize()
        }
    }
}

/// Strict IANA synonyms: engines may report ICU legacy names (`Asia/Saigon`) for the modern
/// zone geolocation stored (`Asia/Ho_Chi_Minh`). Only true synonyms — Aegis pins exactly.
/// Lockstep with windows/aegis/src/tz_alias.rs (garden-guard AEGIS_TZ_ALIAS_PARITY).
enum AegisTimezone {
    static let aliases: [(String, String)] = [
        ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
        ("Asia/Calcutta", "Asia/Kolkata"),
        ("Asia/Katmandu", "Asia/Kathmandu"),
        ("Asia/Rangoon", "Asia/Yangon"),
        ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
        ("Asia/Dacca", "Asia/Dhaka"),
        ("Asia/Thimbu", "Asia/Thimphu"),
        ("Europe/Kiev", "Europe/Kyiv"),
        ("Atlantic/Faeroe", "Atlantic/Faroe"),
        ("America/Godthab", "America/Nuuk"),
        ("America/Buenos_Aires", "America/Argentina/Buenos_Aires"),
        ("Etc/UTC", "UTC"),
        ("Etc/GMT", "UTC"),
        ("Etc/UCT", "UTC"),
        ("Etc/Universal", "UTC"),
        ("Etc/Zulu", "UTC"),
        ("GMT", "UTC"),
        ("UCT", "UTC"),
    ]

    static func canonical(_ tz: String) -> String {
        let t = tz.trimmingCharacters(in: .whitespaces)
        return aliases.first(where: { $0.0 == t })?.1 ?? t
    }

    static func same(_ a: String, _ b: String) -> Bool {
        let ca = canonical(a), cb = canonical(b)
        return !ca.isEmpty && !cb.isEmpty && ca == cb
    }
}

struct AegisSelfTest: Equatable, Sendable {
    let timezone: String
    let workerTimezone: String
    let language: String
    let languages: [String]
    let intlLocale: String
    let mainTzOffset: Int
    let workerTzOffset: Int
    let webrtcPresent: Bool
}

struct AegisIntegrity: Equatable {
    var timezonePinned = false
    var proxyPinned = false
    var localPortScanBlocked = false
    var trackerBlockerActive = false
    var httpsFirstEnabled = true
    var selfTest: AegisSelfTest?

    /// WebRTC is only "off" once the in-engine self test saw no `RTCPeerConnection` — the selector
    /// existing is not proof.
    var webrtcVerifiedOff: Bool { selfTest.map { !$0.webrtcPresent } ?? false }

    var activeShieldCount: Int {
        [
            timezonePinned,
            webrtcVerifiedOff,
            proxyPinned,
            localPortScanBlocked,
            trackerBlockerActive,
            httpsFirstEnabled
        ].filter { $0 }.count
    }

    func isCoherent(expectedTimezone: String) -> Bool {
        guard let t = selfTest else { return false }
        let localeOK = !t.intlLocale.isEmpty && t.intlLocale.lowercased().hasPrefix("en-us")
        let langsOK = t.languages.first == AegisIdentityPin.languages[0]
        let offsetOK = t.mainTzOffset != Int.min && t.mainTzOffset == t.workerTzOffset
        return !t.timezone.isEmpty
            && AegisTimezone.same(t.timezone, expectedTimezone)
            && AegisTimezone.same(t.workerTimezone, expectedTimezone)
            && t.language == AegisIdentityPin.languages[0]
            && langsOK
            && localeOK
            && offsetOK
            && !t.webrtcPresent
    }
}

/// Native C++ WebKit content-blocker rules (zero JS shims, zero runtime overhead).
/// IMPORTANT: WebKit's WKContentRuleList DFA regex engine does NOT support `|` disjunctions
/// OR `{n}` repetition quantifiers (`Arbitrary atom repetitions are not supported`).
private enum AegisContentRules {
    static let identifier = "com.local.claude.shield.aegis.rules.v11"
    static let obsoleteIdentifiers = [
        "com.local.claude.shield.aegis.rules.v1",
        "com.local.claude.shield.aegis.rules.v2",
        "com.local.claude.shield.aegis.rules.v3",
        "com.local.claude.shield.aegis.rules.v4",
        "com.local.claude.shield.aegis.rules.v5",
        "com.local.claude.shield.aegis.rules.v6",
        "com.local.claude.shield.aegis.rules.v7",
        "com.local.claude.shield.aegis.rules.v8",
        "com.local.claude.shield.aegis.rules.v9",
        "com.local.claude.shield.aegis.rules.v10"
    ]

    private static let localPrefixes: [String] = [
        "^[^:]+://([^/@]+@)?localhost[:/]",
        "^[^:]+://([^/@]+@)?localhost$",
        "^[^:]+://([^/@]+@)?localhost\\.[:/]",
        "^[^:]+://([^/@]+@)?localhost\\.$",
        "^[^:]+://([^/@]+@)?[^/]+\\.localhost[:/]",
        "^[^:]+://([^/@]+@)?[^/]+\\.localhost$",
        "^[^:]+://([^/@]+@)?[^/]+\\.localhost\\.[:/]",
        "^[^:]+://([^/@]+@)?[^/]+\\.localhost\\.$",
        "^[^:]+://([^/@]+@)?[^/]+\\.local[:/]",
        "^[^:]+://([^/@]+@)?[^/]+\\.local$",
        "^[^:]+://([^/@]+@)?[^/]+\\.local\\.[:/]",
        "^[^:]+://([^/@]+@)?[^/]+\\.local\\.$",
        "^[^:]+://([^/@]+@)?127\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?0\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?\\[::1\\]",
        "^[^:]+://([^/@]+@)?\\[::\\]",
        "^[^:]+://([^/@]+@)?\\[::[0-9]+\\.",
        "^[^:]+://([^/@]+@)?\\[::[0-9a-f]+:",
        "^[^:]+://([^/@]+@)?\\[::ffff:",
        "^[^:]+://([^/@]+@)?\\[64:ff9b:",
        "^[^:]+://([^/@]+@)?\\[fe[89ab][0-9a-f]:",
        "^[^:]+://([^/@]+@)?\\[fe[cdef][0-9a-f]:",
        "^[^:]+://([^/@]+@)?\\[fc[0-9a-f][0-9a-f]:",
        "^[^:]+://([^/@]+@)?\\[fd[0-9a-f][0-9a-f]:",
        "^[^:]+://([^/@]+@)?\\[ff[0-9a-f][0-9a-f]:",
        "^[^:]+://([^/@]+@)?10\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.6[4-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.[7-9][0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.1[0-1][0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.12[0-7]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?192\\.0\\.0\\.[0-9]+",
        "^[^:]+://([^/@]+@)?192\\.168\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?169\\.254\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?172\\.1[6-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?172\\.2[0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?172\\.3[0-1]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?198\\.18\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?198\\.19\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?22[4-9]\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?23[0-9]\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?24[0-9]\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?25[0-5]\\.[0-9]+\\.[0-9]+\\.[0-9]+"
    ]

    /// Strict host+port boundary whitelist: rejects `localhost:x@evil.com` and `localhost.evil.com`.
    private static let localTopWhitelist: [String] = [
        "^https?://localhost/",
        "^https?://localhost$",
        "^https?://localhost:[0-9]+/",
        "^https?://localhost:[0-9]+$",
        "^https?://127\\.0\\.0\\.1/",
        "^https?://127\\.0\\.0\\.1$",
        "^https?://127\\.0\\.0\\.1:[0-9]+/",
        "^https?://127\\.0\\.0\\.1:[0-9]+$",
        "^https?://\\[::1\\]/",
        "^https?://\\[::1\\]$",
        "^https?://\\[::1\\]:[0-9]+/",
        "^https?://\\[::1\\]:[0-9]+$"
    ]

    private static let alwaysBlockedTelemetry: [String] = [
        "statsig.anthropic.com",
        "telemetry.anthropic.com"
    ]

    private static let trackerDomains: [String] = [
        "sentry.io",
        "datadoghq.com",
        "segment.io",
        "segment.com",
        "amplitude.com",
        "mixpanel.com",
        "hotjar.com",
        "fullstory.com",
        "logrocket.io",
        "logrocket.com",
        "r.lr-ingest.io",
        "events.launchdarkly.com",
        "crashlytics.com",
        "googletagmanager.com",
        "google-analytics.com",
        "doubleclick.net",
        "connect.facebook.net",
        "clarity.ms",
        "statsig.com",
        "statsigapi.net",
        "posthog.com",
        "heapanalytics.com",
        "bugsnag.com",
        "nr-data.net",
        "mouseflow.com",
        "smartlook.com",
        "analytics.tiktok.com",
        "bat.bing.com",
        "px.ads.linkedin.com"
    ]

    static let jsonRules: String = {
        var rules: [[String: Any]] = []
        // 1) Block remote pages from port-scanning localhost / RFC1918 / IPv6 ULA / CGNAT via any
        //    subresource or child iframe. Top-level navigations are enforced strictly in decidePolicyFor
        //    so verified Claude Code CLI OAuth callbacks (http://localhost:<port>/callback) succeed.
        let subresourceTypes = [
            "image", "style-sheet", "script", "font", "raw", "svg-document",
            "media", "popup", "ping", "fetch", "websocket", "other"
        ]
        for pattern in localPrefixes {
            rules.append([
                "trigger": [
                    "url-filter": pattern,
                    "resource-type": subresourceTypes,
                    "unless-top-url": localTopWhitelist
                ],
                "action": ["type": "block"]
            ])
            rules.append([
                "trigger": [
                    "url-filter": pattern,
                    "resource-type": ["document"],
                    "load-context": ["child-frame"],
                    "unless-top-url": localTopWhitelist
                ],
                "action": ["type": "block"]
            ])
        }
        // 2) Always block Anthropic telemetry subdomains (1 O(1) if-domain rule in WebKit C++).
        rules.append([
            "trigger": [
                "url-filter": ".*",
                "if-domain": alwaysBlockedTelemetry.map { "*\($0)" }
            ],
            "action": ["type": "block"]
        ])
        // 3) Block third-party telemetry & session-replay beacons (1 O(1) if-domain rule vs 25 DFA scans).
        rules.append([
            "trigger": [
                "url-filter": ".*",
                "if-domain": trackerDomains.map { "*\($0)" },
                "load-type": ["third-party"]
            ],
            "action": ["type": "block"]
        ])
        guard let data = try? JSONSerialization.data(withJSONObject: rules, options: []),
              let text = String(data: data, encoding: .utf8) else {
            return "[]"
        }
        return text
    }()
}

@MainActor
final class AegisEngine {
    static let shared = AegisEngine()

    /// Legacy v4.0 primary store UUID (preserved so upgrading users never lose logins).
    static let defaultStoreIdentifier = UUID(uuid: (0x6A, 0x3E, 0x61, 0x5C, 0xAE, 0x61, 0x4C, 0x1D,
                                                    0x9E, 0x3A, 0x5A, 0x1D, 0x00, 0x00, 0xA3, 0x61))

    private(set) var isConfigured = false
    private(set) var integrity = AegisIntegrity()
    private(set) var timezone = TimeZone.current.identifier
    private(set) var activeProxyPort: Int = 0
    private(set) var activeStoreUUID: UUID = AegisEngine.defaultStoreIdentifier
    private(set) var selfTestTimedOut = false
    private var selfTestInFlight = false
    private var networkCut = false
    private var liveProxyConfig: ProxyConfiguration?
    private let trackedPrivateStores = NSHashTable<WKWebsiteDataStore>.weakObjects()
    private var processPool: NSObject?
    private var dataStore: WKWebsiteDataStore?
    private var compiledRules: WKContentRuleList?
    private var rulesCompileTask: Task<Void, Never>?
    private let trackedWebViews = NSHashTable<WKWebView>.weakObjects()
    private var warmWebView: WKWebView?
    private var warmHasRules = false
    private var replenishTask: Task<Void, Never>?
    private var selfTestView: WKWebView?
    private var selfTestHandler: SelfTestScriptBridge?
    private var selfTestWaiters: [CheckedContinuation<Void, Never>] = []
    private lazy var cachedUserAgentSuffix: String = "Version/\(Self.safariVersion()) Safari/605.1.15"

    var hasCompiledRules: Bool { compiledRules != nil }
    var userAgentSuffix: String { cachedUserAgentSuffix }

    private init() {}

    /// Exact Safari UA token for this Mac so Google OAuth & Cloudflare see a stock Safari.
    private static func safariVersion() -> String {
        let plist = URL(fileURLWithPath: "/Applications/Safari.app/Contents/Info.plist")
        if let dict = NSDictionary(contentsOf: plist),
           let v = dict["CFBundleShortVersionString"] as? String,
           !v.isEmpty {
            return v
        }
        let os = ProcessInfo.processInfo.operatingSystemVersion
        return "\(os.majorVersion).\(os.minorVersion)"
    }

    /// One-time fail-closed configuration before the first WKWebView: requires BOTH timezone pin
    /// and fail-closed proxy pin before marking `isConfigured = true`. Refuses silent identity drift.
    @discardableResult
    func configure(timezone tz: String, proxyPort: Int, storeUUIDString: String? = nil) -> Bool {
        if isConfigured {
            let expectedUUID: UUID
            if let raw = storeUUIDString {
                guard let parsed = UUID(uuidString: raw) else { return false }
                expectedUUID = parsed
            } else {
                expectedUUID = activeStoreUUID
            }
            return tz == timezone && proxyPort == activeProxyPort && expectedUUID == activeStoreUUID
        }
        guard (1...65535).contains(proxyPort), let port = NWEndpoint.Port(rawValue: UInt16(proxyPort)) else { return false }
        if let raw = storeUUIDString {
            guard let parsed = UUID(uuidString: raw) else { return false }
            activeStoreUUID = parsed
        }
        timezone = tz
        activeProxyPort = proxyPort
        let store = WKWebsiteDataStore(forIdentifier: activeStoreUUID)
        dataStore = store
        if let pool = Self.makeTimezonePinnedPool(tz) {
            processPool = pool
            integrity.timezonePinned = true
        }
        var proxy = ProxyConfiguration(httpCONNECTProxy: .hostPort(host: "127.0.0.1", port: port), tlsOptions: nil)
        proxy.allowFailover = false
        // OAuth callbacks stay on loopback; navigation policy controls access.
        proxy.excludedDomains = ["localhost", "127.0.0.1", "::1"]
        liveProxyConfig = proxy
        store.proxyConfigurations = networkCut ? Self.closedProxyList : [proxy]
        integrity.proxyPinned = true
        integrity.httpsFirstEnabled = true

        // Fail-closed: never mark engine ready if proxy or engine-level timezone pinning failed.
        guard integrity.proxyPinned && integrity.timezonePinned else {
            isConfigured = false
            NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
            return false
        }
        isConfigured = true

        installNativeContentBlocker()
        runSelfTest()
        return true
    }

    private static var closedProxyList: [ProxyConfiguration] {
        guard let deadPort = NWEndpoint.Port(rawValue: 1) else { return [] }
        var deadProxy = ProxyConfiguration(httpCONNECTProxy: .hostPort(host: "127.0.0.1", port: deadPort), tlsOptions: nil)
        deadProxy.allowFailover = false
        return [deadProxy]
    }

    /// Actively cut or restore WebKit proxy configs when running without the 0ms gate daemon.
    func setNetworkCut(_ cut: Bool) {
        guard networkCut != cut else { return }
        networkCut = cut
        let activeList = liveProxyConfig.map { [$0] } ?? Self.closedProxyList
        let target = cut ? Self.closedProxyList : activeList
        dataStore?.proxyConfigurations = target
        for store in trackedPrivateStores.allObjects {
            store.proxyConfigurations = target
        }
    }

    func retrySelfTestIfNeeded() {
        guard isConfigured, selfTestTimedOut, !selfTestInFlight else { return }
        selfTestTimedOut = false
        integrity.selfTest = nil
        runSelfTest()
    }

    private func installNativeContentBlocker() {
        guard rulesCompileTask == nil else { return }
        guard let store = WKContentRuleListStore.default() else { return }
        rulesCompileTask = Task { @MainActor [weak self] in
            guard let self else { return }
            if let existing = try? await store.contentRuleList(forIdentifier: AegisContentRules.identifier) {
                self.applyCompiledRuleList(existing)
                return
            }
            if let compiled = try? await store.compileContentRuleList(
                forIdentifier: AegisContentRules.identifier,
                encodedContentRuleList: AegisContentRules.jsonRules
            ) {
                self.applyCompiledRuleList(compiled)
                for old in AegisContentRules.obsoleteIdentifiers {
                    try? await store.removeContentRuleList(forIdentifier: old)
                }
            } else {
                self.rulesCompileTask = nil
                self.integrity.localPortScanBlocked = false
                self.integrity.trackerBlockerActive = false
                NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
            }
        }
    }

    /// Await compiled C++ content-blocker rules before opening the first network load so the
    /// primary tab never races ahead without localhost/tracker blocking (~2-5ms when cached).
    func ensureContentRulesReady() async {
        if compiledRules != nil { return }
        if rulesCompileTask == nil { installNativeContentBlocker() }
        await rulesCompileTask?.value
    }

    func ensureSelfTestReady() async {
        if integrity.selfTest != nil { return }
        await withCheckedContinuation { cont in
            if integrity.selfTest != nil {
                cont.resume()
            } else {
                selfTestWaiters.append(cont)
            }
        }
    }

    private func resumeSelfTestWaiters() {
        let waiters = selfTestWaiters
        selfTestWaiters.removeAll()
        waiters.forEach { $0.resume() }
    }

    private func applyCompiledRuleList(_ list: WKContentRuleList) {
        compiledRules = list
        if let warm = warmWebView, !warmHasRules {
            warm.configuration.userContentController.add(list)
            warmHasRules = true
        }
        for view in trackedWebViews.allObjects {
            view.configuration.userContentController.removeAllContentRuleLists()
            view.configuration.userContentController.add(list)
        }
        integrity.localPortScanBlocked = true
        integrity.trackerBlockerActive = true
        NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
    }

    /// Pre-warm a single offline WebContent process in parallel with Guard exit verification so the
    /// very first webpage opens with zero XPC spawn delay (still 100% fail-closed: zero network).
    private func prewarmStandbyWebView() {
        guard warmWebView == nil else { return }
        let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 1200, height: 760), configuration: makeConfiguration())
        view.loadHTMLString("", baseURL: nil)
        warmWebView = view
        warmHasRules = (compiledRules != nil)
        replenishTask?.cancel()
        replenishTask = Task { @MainActor [weak self] in
            // Reclaim idle standby WebContent XPC (~30-60 MB RAM) after 45s of single-tab browsing.
            try? await Task.sleep(nanoseconds: 45_000_000_000)
            guard let self, !Task.isCancelled, self.warmWebView === view else { return }
            self.releaseStandbyWebView()
        }
    }

    func releaseStandbyWebView() {
        replenishTask?.cancel()
        replenishTask = nil
        warmWebView?.stopLoading()
        warmWebView = nil
        warmHasRules = false
    }

    func trackPopupWebView(_ view: WKWebView) {
        // Popups inherit the opener's WKUserContentController (which already holds compiledRules);
        // avoid calling removeAllContentRuleLists() on it or we briefly strip rules from the opener tab.
        if let rules = compiledRules, !trackedWebViews.contains(view) {
            view.configuration.userContentController.add(rules)
        }
        trackedWebViews.add(view)
    }

    private func scheduleStandbyReplenish() {
        replenishTask?.cancel()
        replenishTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 550_000_000)
            guard let self, !Task.isCancelled, self.isConfigured, self.warmWebView == nil else { return }
            guard !NSApp.windows.allSatisfy({ !$0.isVisible }) else { return }
            self.prewarmStandbyWebView()
        }
    }

    /// Create a fail-closed, memory-only `WKWebsiteDataStore` bound to the exact same 0ms proxy gate.
    /// Returns nil if the engine is not yet configured with a live proxy, so a private tab can never
    /// leak traffic directly or fall back to the persistent profile container.
    func makePrivateDataStore() -> WKWebsiteDataStore? {
        guard isConfigured, let proxies = dataStore?.proxyConfigurations, !proxies.isEmpty else {
            return nil
        }
        let ephemeral = WKWebsiteDataStore.nonPersistent()
        ephemeral.proxyConfigurations = proxies
        trackedPrivateStores.add(ephemeral)
        return ephemeral
    }

    /// Create an isolated, timezone-pinned `WKProcessPool` for Private Windows so WebContent
    /// processes are never shared with the persistent identity container.
    func makePrivateProcessPool() -> NSObject? {
        guard isConfigured, !timezone.isEmpty else { return nil }
        return Self.makeTimezonePinnedPool(timezone)
    }

    /// Take the pre-warmed WebView for instant tab load (normal windows) or build a fresh WebView
    /// backed by `dataStoreOverride` (private windows never consume the persistent standby WebView).
    func takeWebView(
        frame initialFrame: NSRect = NSRect(x: 0, y: 0, width: 1200, height: 760),
        dataStoreOverride: WKWebsiteDataStore? = nil,
        processPoolOverride: NSObject? = nil
    ) -> WKWebView {
        let targetFrame = (initialFrame.width > 100 && initialFrame.height > 100)
            ? initialFrame
            : NSRect(x: 0, y: 0, width: 1200, height: 760)
        if let overrideStore = dataStoreOverride {
            let cfg = makeConfiguration(dataStoreOverride: overrideStore, processPoolOverride: processPoolOverride)
            let view = WKWebView(frame: targetFrame, configuration: cfg)
            trackedWebViews.add(view)
            return view
        }
        let view: WKWebView
        if let warm = warmWebView {
            let hadRules = warmHasRules
            warmWebView = nil
            warmHasRules = false
            if !hadRules, let rules = compiledRules {
                warm.configuration.userContentController.add(rules)
            }
            warm.frame = targetFrame
            view = warm
        } else {
            view = WKWebView(frame: targetFrame, configuration: makeConfiguration())
        }
        trackedWebViews.add(view)
        scheduleStandbyReplenish()
        return view
    }

    /// Private SPI, guarded: `-[WKProcessPool _initWithConfiguration:]` + `timeZoneOverride`.
    private static func makeTimezonePinnedPool(_ tz: String) -> NSObject? {
        guard let cfgType = NSClassFromString("_WKProcessPoolConfiguration") as? NSObject.Type else { return nil }
        let poolCfg = cfgType.init()
        guard poolCfg.responds(to: NSSelectorFromString("setTimeZoneOverride:")) else { return nil }
        poolCfg.setValue(tz, forKey: "timeZoneOverride")

        typealias AllocFn = @convention(c) (AnyClass, Selector) -> Unmanaged<AnyObject>
        typealias InitFn = @convention(c) (AnyObject, Selector, AnyObject) -> Unmanaged<AnyObject>?
        let allocSel = NSSelectorFromString("alloc")
        let initSel = NSSelectorFromString("_initWithConfiguration:")
        guard let poolClass: AnyClass = NSClassFromString("WKProcessPool"),
              let allocMethod = class_getClassMethod(poolClass, allocSel),
              class_respondsToSelector(poolClass, initSel),
              let initImp = class_getMethodImplementation(poolClass, initSel) else {
            return nil
        }
        let alloc = unsafeBitCast(method_getImplementation(allocMethod), to: AllocFn.self)
        let initWith = unsafeBitCast(initImp, to: InitFn.self)
        let raw = alloc(poolClass, allocSel)
        return initWith(raw.takeUnretainedValue(), initSel, poolCfg)?.takeRetainedValue() as? NSObject
    }

    private static func setPrivateBoolPref(_ prefs: WKPreferences, selectorName: String, value: Bool) {
        let sel = NSSelectorFromString(selectorName)
        guard prefs.responds(to: sel),
              let cls = object_getClass(prefs),
              let method = class_getInstanceMethod(cls, sel) else { return }
        typealias SetBoolFn = @convention(c) (AnyObject, Selector, ObjCBool) -> Void
        let fn = unsafeBitCast(method_getImplementation(method), to: SetBoolFn.self)
        fn(prefs, sel, ObjCBool(value))
    }

    private func makePreferences() -> WKPreferences {
        let prefs = WKPreferences()
        prefs.isElementFullscreenEnabled = true
        // Disable macOS SafeBrowsing.Service XPC: it adds per-navigation latency AND routes hash lookups
        // outside WKWebsiteDataStore.proxyConfigurations (direct / CN Tencent Safe Browsing risk).
        prefs.isFraudulentWebsiteWarningEnabled = false
        prefs.javaScriptCanOpenWindowsAutomatically = false
        if prefs.responds(to: NSSelectorFromString("_setPeerConnectionEnabled:")) {
            prefs.setValue(false, forKey: "peerConnectionEnabled")
        }
        Self.setPrivateBoolPref(prefs, selectorName: "_setDNSPrefetchingEnabled:", value: false)
        return prefs
    }

    private static func makeClosedFallbackStore() -> WKWebsiteDataStore {
        let closed = WKWebsiteDataStore.nonPersistent()
        closed.proxyConfigurations = Self.closedProxyList
        return closed
    }

    func makeConfiguration(
        dataStoreOverride: WKWebsiteDataStore? = nil,
        processPoolOverride: NSObject? = nil
    ) -> WKWebViewConfiguration {
        let cfg = WKWebViewConfiguration()
        if let pool = processPoolOverride ?? processPool { cfg.setValue(pool, forKey: "processPool") }
        cfg.websiteDataStore = dataStoreOverride ?? dataStore ?? Self.makeClosedFallbackStore()
        cfg.applicationNameForUserAgent = userAgentSuffix
        cfg.preferences = makePreferences()
        cfg.defaultWebpagePreferences.allowsContentJavaScript = true
        cfg.allowsAirPlayForMediaPlayback = false
        cfg.mediaTypesRequiringUserActionForPlayback = .all
        cfg.upgradeKnownHostsToHTTPS = true
        if let compiledRules {
            cfg.userContentController.add(compiledRules)
        }
        return cfg
    }

    /// Prove the pinned identity from inside the engine (main thread + Web Worker), offline,
    /// using an ephemeral dataStore + push WKScriptMessageHandler (zero 80ms polling, zero store pollution).
    private func runSelfTest() {
        guard !selfTestInFlight else { return }
        selfTestInFlight = true
        selfTestTimedOut = false
        let cfg = makeConfiguration()
        let ephemeral = WKWebsiteDataStore.nonPersistent()
        ephemeral.proxyConfigurations = Self.closedProxyList
        cfg.websiteDataStore = ephemeral
        let bridge = SelfTestScriptBridge { [weak self] obj in
            Task { @MainActor in
                guard let self else { return }
                self.selfTestInFlight = false
                self.selfTestTimedOut = false
                let langs = (obj["langs"] as? [String]) ?? []
                let mainOff = (obj["tzOff"] as? NSNumber)?.intValue ?? Int.min
                let workerOff = (obj["wtzOff"] as? NSNumber)?.intValue ?? Int.min
                self.integrity.selfTest = AegisSelfTest(
                    timezone: obj["tz"] as? String ?? "",
                    workerTimezone: obj["wtz"] as? String ?? "",
                    language: obj["lang"] as? String ?? "",
                    languages: langs,
                    intlLocale: obj["locale"] as? String ?? "",
                    mainTzOffset: mainOff,
                    workerTzOffset: workerOff,
                    webrtcPresent: obj["rtc"] as? Bool ?? true
                )
                self.selfTestView?.stopLoading()
                self.selfTestView?.configuration.userContentController.removeScriptMessageHandler(forName: "aegisSelfTest")
                self.selfTestView = nil
                self.selfTestHandler = nil
                self.resumeSelfTestWaiters()
                if !CommandLine.arguments.contains("--private") {
                    self.prewarmStandbyWebView()
                }
                NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
            }
        }
        cfg.userContentController.add(bridge, name: "aegisSelfTest")
        let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 8, height: 8), configuration: cfg)
        selfTestHandler = bridge
        selfTestView = view
        let html = """
        <script>
        function send(wtz, wtzOff) {
            window.webkit.messageHandlers.aegisSelfTest.postMessage({
                tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
                wtz: wtz,
                lang: navigator.language,
                langs: Array.from(navigator.languages || []),
                locale: Intl.DateTimeFormat().resolvedOptions().locale,
                tzOff: new Date().getTimezoneOffset(),
                wtzOff: wtzOff,
                rtc: typeof RTCPeerConnection !== 'undefined' || typeof webkitRTCPeerConnection !== 'undefined' || typeof RTCDataChannel !== 'undefined'
            });
        }
        try {
            const u = URL.createObjectURL(new Blob(["postMessage({tz:Intl.DateTimeFormat().resolvedOptions().timeZone,off:new Date().getTimezoneOffset()})"], {type: 'text/javascript'}));
            const w = new Worker(u);
            w.onmessage = e => { w.terminate(); URL.revokeObjectURL(u); send(e.data && e.data.tz || "", e.data ? e.data.off : null); };
            w.onerror = () => { w.terminate(); URL.revokeObjectURL(u); send("", null); };
        } catch (e) { send("", null); }
        </script>
        """
        view.loadHTMLString(html, baseURL: URL(string: "https://aegis.invalid/"))
        Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 8_000_000_000)
            guard let self, self.selfTestView === view else { return }
            self.selfTestInFlight = false
            self.selfTestTimedOut = true
            view.stopLoading()
            view.configuration.userContentController.removeScriptMessageHandler(forName: "aegisSelfTest")
            self.selfTestView = nil
            self.selfTestHandler = nil
            if self.integrity.selfTest == nil {
                self.integrity.selfTest = AegisSelfTest(
                    timezone: "", workerTimezone: "", language: "", languages: [],
                    intlLocale: "", mainTzOffset: Int.min, workerTzOffset: Int.min, webrtcPresent: true
                )
                NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
            }
            self.resumeSelfTestWaiters()
        }
    }
}

private final class SelfTestScriptBridge: NSObject, WKScriptMessageHandler {
    private let onResult: ([String: Any]) -> Void
    init(onResult: @escaping ([String: Any]) -> Void) { self.onResult = onResult }
    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        if let obj = message.body as? [String: Any] {
            onResult(obj)
        }
    }
}

extension Notification.Name {
    static let aegisIntegrityChanged = Notification.Name("com.local.claude.shield.aegis.integrity")
}
