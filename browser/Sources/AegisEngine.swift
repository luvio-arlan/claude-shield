import Cocoa
import WebKit
import Network

// MARK: - Aegis Engine: one WebKit identity, pinned at the ENGINE level
//
// Invariants (enforced by scripts/garden-guard.py):
//  • Timezone  — `_WKProcessPoolConfiguration.timeZoneOverride` (process-wide: pages, iframes,
//                Web Workers). Never a JavaScript Date/Intl shim.
//  • Language  — `AppleLanguages` pinned before AppKit/WebKit start (navigator, Intl, Date strings).
//  • Network   — every byte goes through the 0ms gate via `proxyConfigurations`, `allowFailover = false`
//                (gate down ⇒ page fails; it never falls back to a direct connection).
//  • WebRTC    — `RTCPeerConnection` removed at the engine level (`peerConnectionEnabled = false`).
//  • Storage   — one persistent `WKWebsiteDataStore(forIdentifier:)`, isolated from Safari/Chrome.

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
    var selfTest: AegisSelfTest?

    func isCoherent(expectedTimezone: String) -> Bool {
        guard let t = selfTest else { return false }
        return t.timezone == expectedTimezone
            && t.workerTimezone == expectedTimezone
            && t.language == AegisIdentityPin.languages[0]
            && !t.webrtcPresent
    }
}

@MainActor
final class AegisEngine {
    static let shared = AegisEngine()

    /// Stable identity store id (one Aegis identity per Mac).
    static let storeIdentifier = UUID(uuid: (0x6A, 0x3E, 0x61, 0x5C, 0xAE, 0x61, 0x4C, 0x1D,
                                            0x9E, 0x3A, 0x5A, 0x1D, 0x00, 0x00, 0xA3, 0x61))

    private(set) var isConfigured = false
    private(set) var integrity = AegisIntegrity()
    private(set) var timezone = TimeZone.current.identifier
    /// Timezone-pinned `WKProcessPool`, held as NSObject and applied via KVC (the class is
    /// deprecated for *multiple* pools, yet its configuration is what carries the override).
    private var processPool: NSObject?
    private let dataStore = WKWebsiteDataStore(forIdentifier: AegisEngine.storeIdentifier)
    private var selfTestView: WKWebView?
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

    /// One-time configuration (before the first WKWebView): timezone pool + fail-closed proxy.
    func configure(timezone tz: String, proxyPort: Int) {
        guard !isConfigured else { return }
        timezone = tz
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
        isConfigured = true
        runSelfTest()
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
        if !integrity.webrtcDisabled {
            // Fallback only when the engine switch is unavailable on this macOS build.
            let js = "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel']) { try { delete window[k]; } catch (e) {} }"
            cfg.userContentController.addUserScript(
                WKUserScript(source: js, injectionTime: .atDocumentStart, forMainFrameOnly: false)
            )
        }
        return cfg
    }

    /// Prove the pinned identity from inside the engine (main thread + Web Worker), offline.
    private func runSelfTest() {
        let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 8, height: 8), configuration: makeConfiguration())
        selfTestView = view
        let html = """
        <script>
        const w = new Worker(URL.createObjectURL(new Blob(["postMessage(Intl.DateTimeFormat().resolvedOptions().timeZone)"], {type: 'text/javascript'})));
        w.onmessage = e => { window.__aegis = JSON.stringify({tz: Intl.DateTimeFormat().resolvedOptions().timeZone, wtz: e.data, lang: navigator.language, rtc: typeof RTCPeerConnection !== 'undefined'}); };
        </script>
        """
        view.loadHTMLString(html, baseURL: URL(string: "https://aegis.invalid/"))
        pollSelfTest(attempt: 0)
    }

    private func pollSelfTest(attempt: Int) {
        guard let view = selfTestView, attempt < 40 else {
            selfTestView = nil
            return
        }
        view.evaluateJavaScript("window.__aegis || null") { [weak self] result, _ in
            Task { @MainActor in
                guard let self else { return }
                guard let text = result as? String,
                      let data = text.data(using: .utf8),
                      let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { self.pollSelfTest(attempt: attempt + 1) }
                    return
                }
                self.integrity.selfTest = AegisSelfTest(
                    timezone: obj["tz"] as? String ?? "",
                    workerTimezone: obj["wtz"] as? String ?? "",
                    language: obj["lang"] as? String ?? "",
                    webrtcPresent: obj["rtc"] as? Bool ?? true
                )
                self.selfTestView = nil
                NotificationCenter.default.post(name: .aegisIntegrityChanged, object: nil)
            }
        }
    }
}

extension Notification.Name {
    static let aegisIntegrityChanged = Notification.Name("com.local.claude.shield.aegis.integrity")
}
