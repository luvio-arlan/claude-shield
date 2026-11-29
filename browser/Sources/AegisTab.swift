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
    @discardableResult
    func openTab(url: URL?, select: Bool, after opener: AegisTab?) -> AegisTab
    func adoptPopup(configuration: WKWebViewConfiguration, opener: AegisTab) -> WKWebView
    func closeTab(_ tab: AegisTab)
    func tabDidChange(_ tab: AegisTab)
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
    /// Host explicitly requested via omnibox/user navigation so decidePolicyFor distinguishes
    /// intentional local dev URLs from remote-initiated popups/redirects.
    var explicitUserLoadHost: String?
    weak var opener: AegisTab?
    private var observations: [NSKeyValueObservation] = []
    weak var host: AegisTabHost?

    init(url: URL?, host: AegisTabHost?) {
        self.host = host
        self.isStartPage = (url == nil)
        super.init()
        if let url {
            self.url = url
            self.title = url.host ?? url.absoluteString
            load(url)
        }
    }

    /// `window.open` / target=_blank: WebKit hands us the configuration it wants (keeps `opener`).
    init(popupConfiguration: WKWebViewConfiguration, host: AegisTabHost?, opener: AegisTab? = nil) {
        self.host = host
        self.opener = opener
        self.isStartPage = false
        super.init()
        title = "正在打开…"
        let view = WKWebView(frame: .zero, configuration: popupConfiguration)
        AegisEngine.shared.trackPopupWebView(view)
        attach(view)
    }

    var displayHost: String {
        guard let url else { return "" }
        return url.host ?? url.absoluteString
    }

    private func attach(_ view: WKWebView) {
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = true
        view.allowsMagnification = true
        view.isInspectable = false
        observations = [
            view.observe(\.title, options: [.new]) { [weak self] v, _ in
                Task { @MainActor in self?.updateTitle(v.title) }
            },
            view.observe(\.url, options: [.new]) { [weak self] v, _ in
                Task { @MainActor in self?.updateURL(v.url) }
            },
            view.observe(\.isLoading, options: [.new]) { [weak self] v, _ in
                Task { @MainActor in self?.isLoading = v.isLoading; self?.notifyHost() }
            },
            view.observe(\.estimatedProgress, options: [.new]) { [weak self] v, _ in
                Task { @MainActor in self?.progressModel.value = v.estimatedProgress }
            },
            view.observe(\.canGoBack, options: [.new]) { [weak self] v, _ in
                Task { @MainActor in self?.canGoBack = v.canGoBack }
            },
            view.observe(\.canGoForward, options: [.new]) { [weak self] v, _ in
                Task { @MainActor in self?.canGoForward = v.canGoForward }
            },
            view.observe(\.hasOnlySecureContent, options: [.new]) { [weak self] v, _ in
                Task { @MainActor in self?.hasOnlySecureContent = v.hasOnlySecureContent }
            }
        ]
        webView = view
    }

    private func ensureWebView() -> WKWebView {
        if let webView { return webView }
        let view = AegisEngine.shared.takeWebView()
        attach(view)
        return view
    }

    private func updateTitle(_ raw: String?) {
        let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !trimmed.isEmpty {
            title = trimmed
        } else if let host = url?.host {
            title = host
        }
        notifyHost()
    }

    private func updateURL(_ newURL: URL?) {
        guard let newURL, newURL.absoluteString != "about:blank" else { return }
        url = newURL
        isStartPage = false
        notifyHost()
    }

    private func notifyHost() {
        host?.tabDidChange(self)
    }

    /// Navigate. Until the Guard verifies the exit nothing touches the network: the URL waits.
    func load(_ target: URL) {
        url = target
        explicitUserLoadHost = target.host?.lowercased()
        isStartPage = false
        failure = nil
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else {
            pendingURL = target
            notifyHost()
            return
        }
        pendingURL = nil
        ensureWebView().load(URLRequest(url: target))
        notifyHost()
    }

    func activatePendingIfReady() {
        guard let target = pendingURL, host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        pendingURL = nil
        failure = nil
        explicitUserLoadHost = target.host?.lowercased()
        ensureWebView().load(URLRequest(url: target))
    }

    func retryAfterRecovery() {
        guard failure != nil else { return }
        reload()
    }

    func reload() {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        failure = nil
        if let pendingURL {
            load(pendingURL)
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
}
