import Cocoa
import WebKit

// MARK: - Tab model (one WKWebView per tab, created lazily once the Guard is ready)

struct AegisPageFailure: Equatable {
    let title: String
    let detail: String
    let url: URL?
}

@MainActor
protocol AegisTabHost: AnyObject {
    var guardReady: Bool { get }
    var isPrivate: Bool { get }
    var contentFrame: NSRect { get }
    func resolvePrivateDataStore() -> WKWebsiteDataStore?
    func resolvePrivateProcessPool() -> NSObject?
    func isSelectedTab(_ tab: AegisTab) -> Bool
    @discardableResult
    func openTab(url: URL?, select: Bool, after opener: AegisTab?, userInitiated: Bool) -> AegisTab
    func adoptPopup(configuration: WKWebViewConfiguration, opener: AegisTab) -> WKWebView?
    func closeTab(_ tab: AegisTab)
    func tabDidChange(_ tab: AegisTab)
    func tabSessionDidChange(_ tab: AegisTab)
    func tabDidMaterializeWebView()
    func pageLoadFailed(_ tab: AegisTab)
    func presentToast(_ text: String, fileURL: URL?)
    var hostWindow: NSWindow? { get }
}

/// Isolated progress publisher so frequent `estimatedProgress` ticks redraw ONLY the 2.5pt progress bar.
@MainActor
final class AegisTabProgress: ObservableObject {
    @Published var value: Double = 0
}

@MainActor
final class AegisTab: NSObject, ObservableObject, Identifiable {
    let id = UUID()
    let progressModel = AegisTabProgress()
    @Published var title = AegisStrings.current.newTabTitle
    @Published private(set) var url: URL?
    @Published var isLoading = false
    @Published var canGoBack = false
    @Published var canGoForward = false
    @Published var hasOnlySecureContent = false
    @Published var failure: AegisPageFailure?
    @Published private(set) var isStartPage: Bool

    @Published private(set) var webView: WKWebView?
    var pendingURL: URL?
    var pendingIsUserInitiated = false
    /// True for lazy-restored or hibernated background tabs; materializes only when user selects the tab.
    var isDeferredLoad: Bool = false
    var lastActiveAt: Date = Date()
    var httpsUpgradeFallback: (navigation: WKNavigation, request: URLRequest)?
    var bypassedHTTPUpgradeHost: String?
    var webProcessCrashCount: Int = 0
    var lastWebProcessCrashAt: Date = .distantPast
    var needsReloadAfterTermination = false
    var explicitUserLoadURL: URL?
    var explicitUserLoadHost: String? { explicitUserLoadURL?.host?.lowercased() }
    /// True once this tab has entered a trusted Claude host during an active login/OAuth chain
    /// (survives intermediate IdP hops such as accounts.google.com -> claude.ai -> claude://).
    var sawTrustedClaudeInNavChain: Bool = false
    weak var opener: AegisTab?
    private var observations: [NSKeyValueObservation] = []
    weak var host: AegisTabHost?

    init(url: URL?, host: AegisTabHost?, deferred: Bool = false) {
        self.host = host
        let blockedDeferred = deferred && url.map { Self.isPrivateOrLoopbackHost($0.host ?? "") } == true
        self.isStartPage = (url == nil) || blockedDeferred
        super.init()
        if let url, !blockedDeferred {
            self.url = url
            self.title = url.host ?? url.absoluteString
            if deferred {
                self.pendingURL = url
                self.isDeferredLoad = true
            } else {
                load(url, userInitiated: false)
            }
        }
    }

    /// `window.open` / target=_blank: WebKit hands us the configuration it wants (keeps `opener`).
    init(popupConfiguration: WKWebViewConfiguration, host: AegisTabHost?, opener: AegisTab? = nil) {
        self.host = host
        self.opener = opener
        self.isStartPage = false
        self.sawTrustedClaudeInNavChain = opener?.sawTrustedClaudeInNavChain ?? false
        super.init()
        title = AegisStrings.current.openingTabTitle
        let frame = host?.contentFrame ?? NSRect(x: 0, y: 0, width: 1200, height: 760)
        let view = WKWebView(frame: frame, configuration: popupConfiguration)
        AegisEngine.shared.trackPopupWebView(view)
        attach(view)
    }

    var displayHost: String {
        guard let url else { return "" }
        return url.host ?? url.absoluteString
    }

    private nonisolated static func onMain(_ work: @escaping @MainActor () -> Void) {
        if Thread.isMainThread {
            MainActor.assumeIsolated(work)
        } else {
            DispatchQueue.main.async { MainActor.assumeIsolated(work) }
        }
    }

    private func attach(_ view: WKWebView) {
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = true
        view.allowsMagnification = true
        view.isInspectable = false
        view.underPageBackgroundColor = .windowBackgroundColor
        observations = [
            view.observe(\.title, options: [.new]) { [weak self] v, _ in
                Self.onMain { self?.updateTitle(v.title) }
            },
            view.observe(\.url, options: [.new]) { [weak self] v, _ in
                Self.onMain { self?.updateURL(v.url) }
            },
            view.observe(\.isLoading, options: [.new]) { [weak self] v, _ in
                Self.onMain {
                    guard let self, self.isLoading != v.isLoading else { return }
                    self.isLoading = v.isLoading
                    self.notifyHost()
                }
            },
            view.observe(\.estimatedProgress, options: [.new]) { [weak self] v, _ in
                Self.onMain {
                    guard let self, abs(self.progressModel.value - v.estimatedProgress) >= 0.005 || v.estimatedProgress >= 1.0 else { return }
                    self.progressModel.value = v.estimatedProgress
                }
            },
            view.observe(\.canGoBack, options: [.new]) { [weak self] v, _ in
                Self.onMain {
                    guard let self, self.canGoBack != v.canGoBack else { return }
                    self.canGoBack = v.canGoBack
                }
            },
            view.observe(\.canGoForward, options: [.new]) { [weak self] v, _ in
                Self.onMain {
                    guard let self, self.canGoForward != v.canGoForward else { return }
                    self.canGoForward = v.canGoForward
                }
            },
            view.observe(\.hasOnlySecureContent, options: [.new]) { [weak self] v, _ in
                Self.onMain {
                    guard let self, self.hasOnlySecureContent != v.hasOnlySecureContent else { return }
                    self.hasOnlySecureContent = v.hasOnlySecureContent
                }
            }
        ]
        webView = view
    }

    private func ensureWebView() -> WKWebView? {
        if let webView { return webView }
        let frame = host?.contentFrame ?? NSRect(x: 0, y: 0, width: 1200, height: 760)
        let storeOverride: WKWebsiteDataStore?
        let poolOverride: NSObject?
        if host?.isPrivate == true {
            guard let ephemeral = host?.resolvePrivateDataStore(),
                  let privatePool = host?.resolvePrivateProcessPool() else { return nil }
            storeOverride = ephemeral
            poolOverride = privatePool
        } else {
            storeOverride = nil
            poolOverride = nil
        }
        let view = AegisEngine.shared.takeWebView(
            frame: frame,
            dataStoreOverride: storeOverride,
            processPoolOverride: poolOverride
        )
        attach(view)
        host?.tabDidMaterializeWebView()
        return view
    }

    private func updateTitle(_ raw: String?) {
        let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let next: String
        if !trimmed.isEmpty {
            next = trimmed
        } else if let host = url?.host {
            next = host
        } else {
            return
        }
        guard title != next else { return }
        title = next
        notifyHost()
    }

    private func updateURL(_ newURL: URL?) {
        guard let newURL, newURL.absoluteString != "about:blank" else { return }
        let changed = (url != newURL || isStartPage)
        guard changed else { return }
        url = newURL
        isStartPage = false
        notifyHost()
        notifySessionChanged()
    }

    private func notifyHost() {
        host?.tabDidChange(self)
    }

    private func notifySessionChanged() {
        host?.tabSessionDidChange(self)
    }

    /// Navigate. Until the Guard verifies the exit nothing touches the network: the URL waits.
    func load(_ target: URL, userInitiated: Bool = true) {
        let targetHost = target.host?.lowercased()
        let isPrivateTarget = Self.isPrivateOrLoopbackHost(targetHost ?? "")
        let canLoad = host?.guardReady == true && AegisEngine.shared.isConfigured
        guard userInitiated || !isPrivateTarget else { return }
        guard canLoad || !isPrivateTarget else { return }
        url = target
        isDeferredLoad = false
        lastActiveAt = Date()
        httpsUpgradeFallback = nil
        if bypassedHTTPUpgradeHost != targetHost {
            bypassedHTTPUpgradeHost = nil
        }
        explicitUserLoadURL = nil
        isStartPage = false
        failure = nil
        progressModel.value = 0
        guard canLoad else {
            pendingURL = target
            pendingIsUserInitiated = userInitiated
            notifyHost()
            notifySessionChanged()
            return
        }
        pendingURL = nil
        pendingIsUserInitiated = false
        guard let view = ensureWebView() else {
            if !isPrivateTarget {
                pendingURL = target
                pendingIsUserInitiated = userInitiated
            }
            notifyHost()
            return
        }
        if userInitiated && isPrivateTarget { explicitUserLoadURL = target }
        view.load(URLRequest(url: target))
        notifyHost()
        notifySessionChanged()
    }

    func activateIfSelected() {
        lastActiveAt = Date()
        if needsReloadAfterTermination, host?.guardReady == true, AegisEngine.shared.isConfigured {
            needsReloadAfterTermination = false
            reload(userInitiated: false)
            return
        }
        guard isDeferredLoad else { return }
        isDeferredLoad = false
        activatePendingIfReady()
    }

    func activatePendingIfReady() {
        guard !isDeferredLoad, let target = pendingURL,
              host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        let userInitiated = pendingIsUserInitiated
        pendingURL = nil
        pendingIsUserInitiated = false
        load(target, userInitiated: userInitiated)
    }

    /// Release WebContent memory for long-idle background tabs when >8 live tabs are open.
    @discardableResult
    func hibernateIfEligible(now: Date, idleThreshold: TimeInterval) -> Bool {
        guard let view = webView, !isLoading, !sawTrustedClaudeInNavChain,
              view.cameraCaptureState == .none, view.microphoneCaptureState == .none,
              now.timeIntervalSince(lastActiveAt) >= idleThreshold,
              let savedURL = sessionURL, Self.canAutoSave(savedURL) else { return false }
        let userInitiated = pendingIsUserInitiated
        tearDown()
        url = savedURL
        pendingURL = savedURL
        pendingIsUserInitiated = userInitiated
        isDeferredLoad = true
        isLoading = false
        canGoBack = false
        canGoForward = false
        hasOnlySecureContent = false
        zoomPercent = 100
        progressModel.value = 0
        return true
    }

    func retryAfterRecovery() {
        if needsReloadAfterTermination, host?.isSelectedTab(self) == true {
            needsReloadAfterTermination = false
            reload(userInitiated: false)
            return
        }
        guard failure != nil else { return }
        reload(userInitiated: false)
    }

    func reload() {
        reload(userInitiated: true)
    }

    private func reload(userInitiated: Bool) {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        let failedURL = failure?.url
        failure = nil
        if let pendingURL {
            load(pendingURL, userInitiated: pendingIsUserInitiated)
        } else if let failedURL, webView?.url != failedURL {
            load(failedURL, userInitiated: userInitiated)
        } else if let webView, webView.url != nil {
            webView.reload()
        } else if let url {
            load(url, userInitiated: userInitiated)
        }
    }

    func stop() { webView?.stopLoading() }
    func suspendForCut() {
        webView?.stopLoading()
        webView?.setAllMediaPlaybackSuspended(true)
    }
    func resumeAfterCut() {
        webView?.setAllMediaPlaybackSuspended(false)
    }
    func goBack() {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        failure = nil
        webView?.goBack()
    }
    func goForward() {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        failure = nil
        webView?.goForward()
    }

    func showStartPage() {
        tearDown()
        url = nil
        pendingURL = nil
        pendingIsUserInitiated = false
        explicitUserLoadURL = nil
        failure = nil
        isLoading = false
        canGoBack = false
        canGoForward = false
        hasOnlySecureContent = false
        zoomPercent = 100
        progressModel.value = 0
        title = AegisStrings.current.newTabTitle
        isStartPage = true
        notifyHost()
        notifySessionChanged()
    }

    @Published var zoomPercent: Int = 100
    private static let zoomSteps: [CGFloat] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0]

    func setZoom(_ factor: CGFloat?) {
        guard let webView else { return }
        if let factor {
            let cur = webView.pageZoom
            if factor > 1.0 {
                webView.pageZoom = Self.zoomSteps.first(where: { $0 > cur + 0.01 }) ?? 3.0
            } else {
                webView.pageZoom = Self.zoomSteps.last(where: { $0 < cur - 0.01 }) ?? 0.5
            }
        } else {
            webView.pageZoom = 1.0
            webView.magnification = 1.0
        }
        zoomPercent = Int(round(webView.pageZoom * 100))
    }

    func find(_ text: String, backwards: Bool = false, onResult: ((Bool) -> Void)? = nil) {
        guard let webView, !text.isEmpty else {
            onResult?(true)
            return
        }
        let cfg = WKFindConfiguration()
        cfg.backwards = backwards
        cfg.wraps = true
        cfg.caseSensitive = false
        webView.find(text, configuration: cfg) { result in
            onResult?(result.matchFound)
        }
    }

    func clearFind() {
        guard let webView else { return }
        webView.evaluateJavaScript("window.getSelection && window.getSelection().removeAllRanges()", completionHandler: nil)
    }

    func printPage(in window: NSWindow?) {
        guard let webView, let window else { return }
        let op = webView.printOperation(with: NSPrintInfo.shared)
        op.view?.frame = webView.bounds
        op.runModal(for: window, delegate: nil, didRun: nil, contextInfo: nil)
    }

    func markFailed(_ failure: AegisPageFailure) {
        self.failure = failure
        isLoading = false
        notifyHost()
    }

    func tearDown() {
        httpsUpgradeFallback = nil
        explicitUserLoadURL = nil
        observations.removeAll()
        if let view = webView {
            view.stopLoading()
            view.setAllMediaPlaybackSuspended(true)
            view.closeAllMediaPresentations(completionHandler: nil)
            view.navigationDelegate = nil
            view.uiDelegate = nil
            view.removeFromSuperview()
        }
        webView = nil
    }

    var sessionURL: URL? { pendingURL ?? url }

    nonisolated static func canonicalPrivateKey(_ url: URL) -> String? {
        guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              let host = url.host?.lowercased(), !host.isEmpty else { return nil }
        let port = url.port ?? (scheme == "https" ? 443 : 80)
        var path = url.path
        while path.hasSuffix("/") { path.removeLast() }
        let query = url.query.map { "?\($0)" } ?? ""
        return "\(scheme)://\(host):\(port)\(path)\(query)"
    }

    /// Automatic records must not preserve or replay transient credentials.
    /// Explicit bookmarks and user-selected shortcuts are separate user actions.
    nonisolated static func canAutoSave(_ url: URL) -> Bool {
        guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              url.user == nil, url.password == nil, url.query == nil, url.fragment == nil,
              let host = url.host, !host.isEmpty, !isPrivateOrLoopbackHost(host) else { return false }
        guard let decoded = url.path(percentEncoded: true).removingPercentEncoding else { return false }
        let path = decoded.lowercased() + "/"
        return !["oauth", "authorize", "callback", "login", "token", "signin", "sign-in",
                 "reset-password", "magic-link", "password-reset", "verify-email", "sso/", "auth/"].contains(where: path.contains)
    }

    nonisolated static func isPrivateOrLoopbackHost(_ host: String) -> Bool {
        let clean = host
            .trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
            .trimmingCharacters(in: CharacterSet(charactersIn: "."))
            .lowercased()
        if clean.isEmpty { return false }
        if clean == "localhost"
            || clean.hasSuffix(".localhost")
            || clean == "::1"
            || clean == "::"
            || clean == "0.0.0.0"
            || clean.hasSuffix(".local") {
            return true
        }
        var addr4 = in_addr()
        if inet_aton(clean, &addr4) != 0 {
            let ip = UInt32(bigEndian: addr4.s_addr)
            let o1 = (ip >> 24) & 0xff
            let o2 = (ip >> 16) & 0xff
            let o3 = (ip >> 8) & 0xff
            if o1 == 127 || o1 == 10 || o1 == 0 || o1 >= 224 { return true }
            if o1 == 192 && (o2 == 168 || (o2 == 0 && o3 == 0)) { return true }
            if o1 == 169 && o2 == 254 { return true }
            if o1 == 172 && (16...31).contains(o2) { return true }
            if o1 == 100 && (64...127).contains(o2) { return true }
            if o1 == 198 && (18...19).contains(o2) { return true }
            return false
        }
        var addr6 = in6_addr()
        let v6Clean = clean.split(separator: "%", maxSplits: 1).first.map(String.init) ?? clean
        if inet_pton(AF_INET6, v6Clean, &addr6) == 1 {
            let bytes = withUnsafeBytes(of: &addr6) { Array($0) }
            // Unspecified (::), loopback (::1), and deprecated IPv4-compatible (::/96).
            if bytes[0..<12].allSatisfy({ $0 == 0 }) { return true }
            // ULA (fc00::/7), multicast (ff00::/8), link-local (fe80::/10), site-local (fec0::/10).
            if (bytes[0] & 0xfe) == 0xfc || bytes[0] == 0xff { return true }
            if bytes[0] == 0xfe && ((bytes[1] & 0xc0) == 0x80 || (bytes[1] & 0xc0) == 0xc0) { return true }
            // NAT64 well-known (64:ff9b::/96) and local-use (64:ff9b:1::/48).
            if bytes[0] == 0x00 && bytes[1] == 0x64 && bytes[2] == 0xff && bytes[3] == 0x9b {
                if bytes[4..<12].allSatisfy({ $0 == 0 }) || (bytes[4] == 0x00 && bytes[5] == 0x01) { return true }
            }
            if bytes[0..<10].allSatisfy({ $0 == 0 }) && bytes[10] == 0xff && bytes[11] == 0xff {
                return isPrivateOrLoopbackHost("\(bytes[12]).\(bytes[13]).\(bytes[14]).\(bytes[15])")
            }
            return false
        }
        return false
    }
}
