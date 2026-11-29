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
        if defaults.stringArray(forKey: "AppleLanguages") != languages {
            defaults.set(languages, forKey: "AppleLanguages")
        }
        if defaults.string(forKey: "AppleLocale") != "en_US" {
            defaults.set("en_US", forKey: "AppleLocale")
        }
    }
}

struct AegisSelfTest: Equatable, Sendable {
    let timezone: String
    let workerTimezone: String
    let language: String
    let webrtcPresent: Bool
}

struct AegisIntegrity: Equatable {
    var timezonePinned = false
    var webrtcDisabled = false
    var proxyPinned = false
    var localPortScanBlocked = false
    var trackerBlockerActive = false
    var httpsFirstEnabled = true
    var geolocationBlocked = true
    var selfTest: AegisSelfTest?

    var activeShieldCount: Int {
        [
            timezonePinned,
            webrtcDisabled,
            proxyPinned,
            localPortScanBlocked,
            trackerBlockerActive,
            httpsFirstEnabled
        ].filter { $0 }.count
    }

    func isCoherent(expectedTimezone: String) -> Bool {
        guard let t = selfTest else { return false }
        return t.timezone == expectedTimezone
            && t.workerTimezone == expectedTimezone
            && t.language == AegisIdentityPin.languages[0]
            && !t.webrtcPresent
    }
}

/// Native C++ WebKit content-blocker rules (zero JS shims, zero runtime overhead).
/// IMPORTANT: WebKit's WKContentRuleList DFA regex engine does NOT support `|` disjunctions
/// OR `{n}` repetition quantifiers (`Arbitrary atom repetitions are not supported`).
private enum AegisContentRules {
    static let identifier = "com.local.claude.shield.aegis.rules.v5"

    private static let localPrefixes: [String] = [
        "^[^:]+://localhost[:/]",
        "^[^:]+://localhost$",
        "^[^:]+://[^/]+\\.local[:/]",
        "^[^:]+://[^/]+\\.local$",
        "^[^:]+://127\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://0\\.0\\.0\\.0",
        "^[^:]+://\\[::1\\]",
        "^[^:]+://\\[::\\]",
        "^[^:]+://\\[::ffff:",
        "^[^:]+://\\[fe80:",
        "^[^:]+://\\[fc[0-9a-f][0-9a-f]:",
        "^[^:]+://\\[fd[0-9a-f][0-9a-f]:",
        "^[^:]+://10\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://100\\.6[4-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://100\\.[7-9][0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://100\\.1[0-1][0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://100\\.12[0-7]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://192\\.168\\.[0-9]+\\.[0-9]+",
        "^[^:]+://169\\.254\\.[0-9]+\\.[0-9]+",
        "^[^:]+://172\\.1[6-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://172\\.2[0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://172\\.3[0-1]\\.[0-9]+\\.[0-9]+"
    ]

    private static let localTopWhitelist: [String] = [
        "^https?://localhost",
        "^https?://127\\.0\\.0\\.1",
        "^https?://\\[::1\\]"
    ]

    private static let trackerDomains: [String] = [
        "statsig\\.anthropic\\.com",
        "telemetry\\.anthropic\\.com",
        "sentry\\.io",
        "datadoghq\\.com",
        "segment\\.io",
        "segment\\.com",
        "amplitude\\.com",
        "mixpanel\\.com",
        "hotjar\\.com",
        "fullstory\\.com",
        "logrocket\\.io",
        "logrocket\\.com",
        "googletagmanager\\.com",
        "google-analytics\\.com",
        "doubleclick\\.net",
        "connect\\.facebook\\.net",
        "clarity\\.ms",
        "statsigapi\\.net",
        "posthog\\.com",
        "heapanalytics\\.com",
        "bugsnag\\.com",
        "nr-data\\.net",
        "mouseflow\\.com",
        "smartlook\\.com",
        "analytics\\.tiktok\\.com",
        "bat\\.bing\\.com",
        "px\\.ads\\.linkedin\\.com"
    ]

    static let jsonRules: String = {
        var rules: [[String: Any]] = []
        // 1) Block remote pages from port-scanning localhost / RFC1918 / IPv6 ULA / CGNAT / Clash & gate ports.
        for pattern in localPrefixes {
            rules.append([
                "trigger": [
                    "url-filter": pattern,
                    "unless-top-url": localTopWhitelist
                ],
                "action": ["type": "block"]
            ])
        }
        // 2) Block third-party telemetry & session-replay beacons (covers http/https/ws/wss and explicit ports).
        for domain in trackerDomains {
            rules.append([
                "trigger": [
                    "url-filter": "^[^:]+://([^/]+\\.)?\(domain)[:/]",
                    "load-type": ["third-party"]
                ],
                "action": ["type": "block"]
            ])
        }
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
    private(set) var activeStoreUUID: UUID = AegisEngine.defaultStoreIdentifier
    private var processPool: NSObject?
    private var dataStore: WKWebsiteDataStore = WKWebsiteDataStore(forIdentifier: AegisEngine.defaultStoreIdentifier)
    private var compiledRules: WKContentRuleList?
    private var rulesCompileTask: Task<Void, Never>?
    private let trackedWebViews = NSHashTable<WKWebView>.weakObjects()
    private var warmWebView: WKWebView?
    private var replenishTask: Task<Void, Never>?
    private var selfTestView: WKWebView?
    private var selfTestHandler: SelfTestScriptBridge?
    let userAgentSuffix: String

    private init() {
        userAgentSuffix = "Version/\(Self.safariVersion()) Safari/605.1.15"
    }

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
    /// and fail-closed proxy pin before marking `isConfigured = true`.
    @discardableResult
    func configure(timezone tz: String, proxyPort: Int, storeUUIDString: String? = nil) -> Bool {
        if isConfigured { return true }
        timezone = tz
        if let raw = storeUUIDString, let parsed = UUID(uuidString: raw) {
            activeStoreUUID = parsed
            dataStore = WKWebsiteDataStore(forIdentifier: parsed)
        }
        if let pool = Self.makeTimezonePinnedPool(tz) {
            processPool = pool
            integrity.timezonePinned = true
        }
        if let port = NWEndpoint.Port(rawValue: UInt16(clamping: proxyPort)), proxyPort > 0 {
            var proxy = ProxyConfiguration(httpCONNECTProxy: .hostPort(host: "127.0.0.1", port: port), tlsOptions: nil)
            proxy.allowFailover = false
            dataStore.proxyConfigurations = [proxy]
            integrity.proxyPinned = true
        }
        integrity.webrtcDisabled = WKPreferences().responds(to: NSSelectorFromString("_setPeerConnectionEnabled:"))
        integrity.httpsFirstEnabled = true
        integrity.geolocationBlocked = true

        // Fail-closed: never mark engine ready if proxy or engine-level timezone pinning failed.
        guard integrity.proxyPinned && integrity.timezonePinned else {
            isConfigured = false
            NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
            return false
        }
        isConfigured = true

        installNativeContentBlocker()
        prewarmStandbyWebView()
        Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 120_000_000)
            self?.runSelfTest()
        }
        return true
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

    private func applyCompiledRuleList(_ list: WKContentRuleList) {
        compiledRules = list
        warmWebView?.configuration.userContentController.add(list)
        for view in trackedWebViews.allObjects {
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
    }

    private func scheduleStandbyReplenish() {
        replenishTask?.cancel()
        replenishTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 380_000_000)
            guard let self, !Task.isCancelled, self.isConfigured, self.warmWebView == nil else { return }
            self.prewarmStandbyWebView()
        }
    }

    /// Take the pre-warmed WebView for instant tab load and asynchronously replenish 1 standby process.
    func takeWebView() -> WKWebView {
        let view: WKWebView
        if let warm = warmWebView {
            warmWebView = nil
            if let rules = compiledRules {
                warm.configuration.userContentController.add(rules)
            }
            view = warm
        } else {
            view = WKWebView(frame: .zero, configuration: makeConfiguration())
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

    private func makePreferences() -> WKPreferences {
        let prefs = WKPreferences()
        prefs.isElementFullscreenEnabled = true
        prefs.isFraudulentWebsiteWarningEnabled = true
        prefs.javaScriptCanOpenWindowsAutomatically = false
        if prefs.responds(to: NSSelectorFromString("_setPeerConnectionEnabled:")) {
            prefs.setValue(false, forKey: "peerConnectionEnabled")
        }
        return prefs
    }

    func makeConfiguration() -> WKWebViewConfiguration {
        let cfg = WKWebViewConfiguration()
        if let processPool { cfg.setValue(processPool, forKey: "processPool") }
        cfg.websiteDataStore = dataStore
        cfg.applicationNameForUserAgent = userAgentSuffix
        cfg.preferences = makePreferences()
        cfg.defaultWebpagePreferences.allowsContentJavaScript = true
        cfg.allowsAirPlayForMediaPlayback = false
        cfg.upgradeKnownHostsToHTTPS = true
        if let compiledRules {
            cfg.userContentController.add(compiledRules)
        }
        if !integrity.webrtcDisabled {
            // Fallback only when the engine switch is unavailable on this macOS build.
            let js = "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel']) { try { delete window[k]; } catch (e) {} }"
            cfg.userContentController.addUserScript(
                WKUserScript(source: js, injectionTime: .atDocumentStart, forMainFrameOnly: false)
            )
        }
        return cfg
    }

    /// Prove the pinned identity from inside the engine (main thread + Web Worker), offline,
    /// using an ephemeral dataStore + push WKScriptMessageHandler (zero 80ms polling, zero store pollution).
    private func runSelfTest() {
        let cfg = makeConfiguration()
        cfg.websiteDataStore = .nonPersistent()
        let bridge = SelfTestScriptBridge { [weak self] obj in
            Task { @MainActor in
                guard let self else { return }
                self.integrity.selfTest = AegisSelfTest(
                    timezone: obj["tz"] as? String ?? "",
                    workerTimezone: obj["wtz"] as? String ?? "",
                    language: obj["lang"] as? String ?? "",
                    webrtcPresent: obj["rtc"] as? Bool ?? true
                )
                self.selfTestView?.configuration.userContentController.removeScriptMessageHandler(forName: "aegisSelfTest")
                self.selfTestView = nil
                self.selfTestHandler = nil
                NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
            }
        }
        cfg.userContentController.add(bridge, name: "aegisSelfTest")
        let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 8, height: 8), configuration: cfg)
        selfTestHandler = bridge
        selfTestView = view
        let html = """
        <script>
        const w = new Worker(URL.createObjectURL(new Blob(["postMessage(Intl.DateTimeFormat().resolvedOptions().timeZone)"], {type: 'text/javascript'})));
        w.onmessage = e => {
            window.webkit.messageHandlers.aegisSelfTest.postMessage({
                tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
                wtz: e.data,
                lang: navigator.language,
                rtc: typeof RTCPeerConnection !== 'undefined'
            });
        };
        </script>
        """
        view.loadHTMLString(html, baseURL: URL(string: "https://aegis.invalid/"))
        Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 3_500_000_000)
            guard let self, self.selfTestView === view else { return }
            view.configuration.userContentController.removeScriptMessageHandler(forName: "aegisSelfTest")
            self.selfTestView = nil
            self.selfTestHandler = nil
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
