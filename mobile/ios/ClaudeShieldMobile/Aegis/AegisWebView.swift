import SwiftUI
import WebKit

/// Navigation command controller bridged from SwiftUI toolbar to the mounted `WKWebView`.
@MainActor
public final class AegisWebController: ObservableObject {
    @Published public var currentURLString: String = AegisSpaceSession.defaultClaudeURL.absoluteString
    @Published public var pageTitle: String = "Claude"
    @Published public var canGoBack = false
    @Published public var canGoForward = false
    @Published public var isLoading = false
    @Published public var estimatedProgress: Double = 0
    @Published public var lastNavigationError: String?

    fileprivate weak var webView: WKWebView?

    public init() {}

    public func load(urlString: String) {
        let trimmed = urlString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let normalized: String
        if trimmed.hasPrefix("https://") || trimmed.hasPrefix("http://") {
            normalized = trimmed
        } else {
            normalized = "https://\(trimmed)"
        }
        guard var components = URLComponents(string: normalized) else { return }
        if components.scheme?.lowercased() == "http",
           let host = components.host?.lowercased(),
           host != "localhost" && host != "127.0.0.1" {
            components.scheme = "https"
        }
        guard let url = components.url else { return }
        var req = URLRequest(url: url)
        req.setValue(AegisSpaceSession.pinnedAcceptLanguage, forHTTPHeaderField: "Accept-Language")
        lastNavigationError = nil
        webView?.load(req)
    }

    public func goBack() {
        webView?.goBack()
    }

    public func goForward() {
        webView?.goForward()
    }

    public func reloadOrStop() {
        guard let webView else { return }
        if webView.isLoading {
            webView.stopLoading()
        } else {
            webView.reload()
        }
    }

    public func stopImmediately() {
        webView?.stopLoading()
    }
}

/// Native iOS 17+ `WKWebView` with per-space isolated `WKWebsiteDataStore`,
/// fail-closed local proxy pinning, HTTPS-First upgrade, `Accept-Language: en-US,en;q=0.9`,
/// and ZERO JavaScript anti-detect shims.
public struct AegisWebView: UIViewRepresentable {
    public let configuration: WKWebViewConfiguration
    public let initialURL: URL
    public let controller: AegisWebController
    public let isGateOpen: () -> Bool

    public init(
        configuration: WKWebViewConfiguration,
        initialURL: URL,
        controller: AegisWebController,
        isGateOpen: @escaping () -> Bool
    ) {
        self.configuration = configuration
        self.initialURL = initialURL
        self.controller = controller
        self.isGateOpen = isGateOpen
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(controller: controller, isGateOpen: isGateOpen)
    }

    public func makeUIView(context: Context) -> WKWebView {
        let webView = WKWebView(frame: .zero, configuration: configuration)
        webView.navigationDelegate = context.coordinator
        webView.uiDelegate = context.coordinator
        webView.allowsBackForwardNavigationGestures = true
        webView.scrollView.contentInsetAdjustmentBehavior = .automatic

        context.coordinator.bind(webView)
        controller.webView = webView

        var req = URLRequest(url: initialURL)
        req.setValue(AegisSpaceSession.pinnedAcceptLanguage, forHTTPHeaderField: "Accept-Language")
        webView.load(req)
        return webView
    }

    public func updateUIView(_ uiView: WKWebView, context: Context) {
        context.coordinator.isGateOpen = isGateOpen
        if controller.webView !== uiView {
            controller.webView = uiView
        }
    }

    public static func dismantleUIView(_ uiView: WKWebView, coordinator: Coordinator) {
        coordinator.unbind()
        uiView.stopLoading()
        uiView.navigationDelegate = nil
        uiView.uiDelegate = nil
    }

    @MainActor
    public final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate {
        private let controller: AegisWebController
        var isGateOpen: () -> Bool
        private var observations: [NSKeyValueObservation] = []

        init(controller: AegisWebController, isGateOpen: @escaping () -> Bool) {
            self.controller = controller
            self.isGateOpen = isGateOpen
        }

        func bind(_ webView: WKWebView) {
            unbind()
            observations = [
                webView.observe(\.canGoBack, options: [.new]) { [weak self] view, _ in
                    Task { @MainActor in self?.controller.canGoBack = view.canGoBack }
                },
                webView.observe(\.canGoForward, options: [.new]) { [weak self] view, _ in
                    Task { @MainActor in self?.controller.canGoForward = view.canGoForward }
                },
                webView.observe(\.isLoading, options: [.new]) { [weak self] view, _ in
                    Task { @MainActor in self?.controller.isLoading = view.isLoading }
                },
                webView.observe(\.estimatedProgress, options: [.new]) { [weak self] view, _ in
                    Task { @MainActor in self?.controller.estimatedProgress = view.estimatedProgress }
                },
                webView.observe(\.title, options: [.new]) { [weak self] view, _ in
                    Task { @MainActor in
                        if let title = view.title, !title.isEmpty {
                            self?.controller.pageTitle = title
                        }
                    }
                },
                webView.observe(\.url, options: [.new]) { [weak self] view, _ in
                    Task { @MainActor in
                        if let abs = view.url?.absoluteString {
                            self?.controller.currentURLString = abs
                        }
                    }
                },
            ]
        }

        func unbind() {
            observations.forEach { $0.invalidate() }
            observations.removeAll()
        }

        public func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
        ) {
            guard isGateOpen() else {
                controller.lastNavigationError = "0ms 安全闸门处于冻结或熔断状态，已阻止发出网络请求。"
                decisionHandler(.cancel)
                return
            }

            guard let url = navigationAction.request.url else {
                decisionHandler(.cancel)
                return
            }

            let scheme = url.scheme?.lowercased() ?? ""
            guard scheme == "https" || scheme == "http" || scheme == "about" else {
                decisionHandler(.cancel)
                return
            }

            // HTTPS-First upgrade for remote HTTP navigations.
            if scheme == "http",
               navigationAction.targetFrame?.isMainFrame == true,
               let host = url.host?.lowercased(),
               host != "localhost" && host != "127.0.0.1",
               var comps = URLComponents(url: url, resolvingAgainstBaseURL: false) {
                comps.scheme = "https"
                if let httpsURL = comps.url {
                    var upgraded = URLRequest(url: httpsURL)
                    upgraded.setValue(AegisSpaceSession.pinnedAcceptLanguage, forHTTPHeaderField: "Accept-Language")
                    decisionHandler(.cancel)
                    webView.load(upgraded)
                    return
                }
            }

            // Align Accept-Language on main-frame GET navigations without JS shims.
            if navigationAction.targetFrame?.isMainFrame == true,
               scheme == "https",
               (navigationAction.request.httpMethod ?? "GET").uppercased() == "GET",
               navigationAction.request.value(forHTTPHeaderField: "Accept-Language") != AegisSpaceSession.pinnedAcceptLanguage {
                var aligned = navigationAction.request
                aligned.setValue(AegisSpaceSession.pinnedAcceptLanguage, forHTTPHeaderField: "Accept-Language")
                decisionHandler(.cancel)
                webView.load(aligned)
                return
            }

            decisionHandler(.allow)
        }

        public func webView(
            _ webView: WKWebView,
            createWebViewWith configuration: WKWebViewConfiguration,
            for navigationAction: WKNavigationAction,
            windowFeatures: WKWindowFeatures
        ) -> WKWebView? {
            if navigationAction.targetFrame == nil, let url = navigationAction.request.url {
                var req = URLRequest(url: url)
                req.setValue(AegisSpaceSession.pinnedAcceptLanguage, forHTTPHeaderField: "Accept-Language")
                webView.load(req)
            }
            return nil
        }

        public func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            let nsErr = error as NSError
            if nsErr.domain == NSURLErrorDomain && nsErr.code == NSURLErrorCancelled {
                return
            }
            controller.lastNavigationError = "页面加载被拦截或超时：\(error.localizedDescription)"
        }

        public func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            let nsErr = error as NSError
            if nsErr.domain == NSURLErrorDomain && nsErr.code == NSURLErrorCancelled {
                return
            }
            controller.lastNavigationError = "网络连接中断：\(error.localizedDescription)"
        }
    }
}
