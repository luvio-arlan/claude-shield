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
    @discardableResult
    func openTab(url: URL?, select: Bool, after opener: AegisTab?) -> AegisTab
    func adoptPopup(configuration: WKWebViewConfiguration, opener: AegisTab) -> WKWebView?
    func closeTab(_ tab: AegisTab)
    func tabDidChange(_ tab: AegisTab)
    func tabSessionDidChange(_ tab: AegisTab)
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
    @Published var title = "新标签页"
    @Published private(set) var url: URL?
    @Published var isLoading = false
    @Published var canGoBack = false
    @Published var canGoForward = false
    @Published var hasOnlySecureContent = false
    @Published var failure: AegisPageFailure?
    @Published private(set) var isStartPage: Bool

    @Published private(set) var webView: WKWebView?
    var pendingURL: URL?
    /// True for lazy-restored or hibernated background tabs; materializes only when user selects the tab.
    var isDeferredLoad: Bool = false
    var lastActiveAt: Date = Date()
    /// Original `http://` URL saved during HTTPS-First upgrade so a one-shot fallback works for HTTP-only sites.
    var httpsUpgradeFallbackURL: URL?
    var bypassedHTTPUpgradeHost: String?
    var webProcessCrashCount: Int = 0
    var lastWebProcessCrashAt: Date = .distantPast
    /// Host explicitly requested via omnibox/user navigation so decidePolicyFor distinguishes
    /// intentional local dev URLs from remote-initiated popups/redirects.
    var explicitUserLoadHost: String?
    /// True once this tab has entered a trusted Claude host during an active login/OAuth chain
    /// (survives intermediate IdP hops such as accounts.google.com -> claude.ai -> claude://).
    var sawTrustedClaudeInNavChain: Bool = false
    weak var opener: AegisTab?
    private var observations: [NSKeyValueObservation] = []
    weak var host: AegisTabHost?

    init(url: URL?, host: AegisTabHost?, deferred: Bool = false) {
        self.host = host
        self.isStartPage = (url == nil)
        super.init()
        if let url {
            self.url = url
            self.title = url.host ?? url.absoluteString
            if deferred {
                self.pendingURL = url
                self.isDeferredLoad = true
            } else {
                load(url)
            }
        }
    }

    /// `window.open` / target=_blank: WebKit hands us the configuration it wants (keeps `opener`).
    init(popupConfiguration: WKWebViewConfiguration, host: AegisTabHost?, opener: AegisTab? = nil) {
        self.host = host
        self.opener = opener
        self.isStartPage = false
        super.init()
        title = "正在打开…"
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
        if host?.isPrivate == true {
            guard let ephemeral = host?.resolvePrivateDataStore() else { return nil }
            storeOverride = ephemeral
        } else {
            storeOverride = nil
        }
        let view = AegisEngine.shared.takeWebView(frame: frame, dataStoreOverride: storeOverride)
        attach(view)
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
    func load(_ target: URL) {
        url = target
        isDeferredLoad = false
        lastActiveAt = Date()
        httpsUpgradeFallbackURL = nil
        if bypassedHTTPUpgradeHost != target.host?.lowercased() {
            bypassedHTTPUpgradeHost = nil
        }
        explicitUserLoadHost = target.host?.lowercased()
        isStartPage = false
        failure = nil
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else {
            pendingURL = target
            notifyHost()
            notifySessionChanged()
            return
        }
        pendingURL = nil
        guard let view = ensureWebView() else {
            pendingURL = target
            notifyHost()
            return
        }
        view.load(URLRequest(url: target))
        notifyHost()
        notifySessionChanged()
    }

    func activateIfSelected() {
        lastActiveAt = Date()
        guard isDeferredLoad else { return }
        isDeferredLoad = false
        activatePendingIfReady()
    }

    func activatePendingIfReady() {
        guard !isDeferredLoad, let target = pendingURL,
              host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        pendingURL = nil
        failure = nil
        explicitUserLoadHost = target.host?.lowercased()
        guard let view = ensureWebView() else {
            pendingURL = target
            return
        }
        view.load(URLRequest(url: target))
    }

    /// Release WebContent memory for long-idle background tabs when >8 live tabs are open.
    @discardableResult
    func hibernateIfEligible(now: Date, idleThreshold: TimeInterval) -> Bool {
        guard webView != nil, !isLoading, !sawTrustedClaudeInNavChain,
              now.timeIntervalSince(lastActiveAt) >= idleThreshold,
              let savedURL = sessionURL else { return false }
        tearDown()
        url = savedURL
        pendingURL = savedURL
        isDeferredLoad = true
        isLoading = false
        progressModel.value = 0
        return true
    }

    func retryAfterRecovery() {
        guard failure != nil else { return }
        reload()
    }

    func reload() {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        let failedURL = failure?.url
        failure = nil
        if let pendingURL {
            load(pendingURL)
        } else if let failedURL, webView?.url != failedURL {
            load(failedURL)
        } else if let webView, webView.url != nil {
            webView.reload()
        } else if let url {
            load(url)
        }
    }

    func stop() { webView?.stopLoading() }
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
        explicitUserLoadHost = nil
        failure = nil
        isLoading = false
        canGoBack = false
        canGoForward = false
        hasOnlySecureContent = false
        progressModel.value = 0
        title = "新标签页"
        isStartPage = true
        notifyHost()
        notifySessionChanged()
    }

    @Published var zoomPercent: Int = 100

    func setZoom(_ factor: CGFloat?) {
        guard let webView else { return }
        if let factor {
            webView.pageZoom = min(3.0, max(0.5, webView.pageZoom * factor))
        } else {
            webView.pageZoom = 1.0
        }
        zoomPercent = Int(round(webView.pageZoom * 100))
    }

    func find(_ text: String, backwards: Bool = false) {
        guard let webView, !text.isEmpty else { return }
        let cfg = WKFindConfiguration()
        cfg.backwards = backwards
        cfg.wraps = true
        cfg.caseSensitive = false
        webView.find(text, configuration: cfg) { _ in }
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

    static func isPrivateOrLoopbackHost(_ host: String) -> Bool {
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
            if o1 == 127 || o1 == 10 || o1 == 0 { return true }
            if o1 == 192 && o2 == 168 { return true }
            if o1 == 169 && o2 == 254 { return true }
            if o1 == 172 && (16...31).contains(o2) { return true }
            if o1 == 100 && (64...127).contains(o2) { return true }
            return false
        }
        var addr6 = in6_addr()
        if inet_pton(AF_INET6, clean, &addr6) == 1 {
            let bytes = withUnsafeBytes(of: &addr6) { Array($0) }
            if bytes.allSatisfy({ $0 == 0 }) { return true }
            if bytes[0..<15].allSatisfy({ $0 == 0 }) && bytes[15] == 1 { return true }
            if (bytes[0] & 0xfe) == 0xfc { return true }
            if bytes[0] == 0xfe && (bytes[1] & 0xc0) == 0x80 { return true }
            if bytes[0..<10].allSatisfy({ $0 == 0 }) && bytes[10] == 0xff && bytes[11] == 0xff {
                return isPrivateOrLoopbackHost("\(bytes[12]).\(bytes[13]).\(bytes[14]).\(bytes[15])")
            }
            return false
        }
        return false
    }
}
