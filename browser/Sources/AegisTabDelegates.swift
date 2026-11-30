import Cocoa
import WebKit
import UniformTypeIdentifiers

// MARK: - WebKit delegates: navigation policy, popups, dialogs, uploads, media, downloads

extension AegisTab: WKNavigationDelegate, WKUIDelegate {
    private static let inlineSchemes: Set<String> = ["http", "https", "about", "blob", "data"]
    private static let externalSchemes: Set<String> = ["mailto", "tel", "facetime", "claude"]

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationAction: WKNavigationAction,
        preferences: WKWebpagePreferences,
        decisionHandler: @escaping @MainActor (WKNavigationActionPolicy, WKWebpagePreferences) -> Void
    ) {
        guard let target = navigationAction.request.url,
              let scheme = target.scheme?.lowercased() else {
            decisionHandler(.cancel, preferences)
            return
        }
        let isMainFrame = navigationAction.targetFrame?.isMainFrame ?? false
        let sourceHost = Self.resolveSourceHost(navigationAction: navigationAction, webView: webView)

        if !Self.inlineSchemes.contains(scheme) {
            handleExternalScheme(target, scheme: scheme, sourceHost: sourceHost, navigationType: navigationAction.navigationType)
            decisionHandler(.cancel, preferences)
            return
        }
        if (scheme == "http" || scheme == "https"), (host?.guardReady != true || !AegisEngine.shared.isConfigured) {
            if isMainFrame { pendingURL = target }
            decisionHandler(.cancel, preferences)
            return
        }
        if let targetHost = target.host?.lowercased(), Self.isPrivateOrLoopbackHost(targetHost) {
            let explicitAllowed = isMainFrame && explicitUserLoadHost == targetHost
            if isMainFrame { explicitUserLoadHost = nil }
            let oauthCallbackAllowed = isMainFrame && Self.isTrustedClaudeOAuthCallback(target: target, sourceHost: sourceHost)
            let alreadyOnPrivateTop = Self.isPrivateOrLoopbackHost(webView.url?.host?.lowercased() ?? "")
            if !explicitAllowed && !oauthCallbackAllowed && !alreadyOnPrivateTop {
                decisionHandler(.cancel, preferences)
                return
            }
        } else if isMainFrame {
            explicitUserLoadHost = nil
        }
        if navigationAction.shouldPerformDownload {
            decisionHandler(.download, preferences)
            return
        }
        if isMainFrame,
           navigationAction.navigationType == .linkActivated,
           navigationAction.modifierFlags.contains(.command) {
            host?.openTab(url: target, select: navigationAction.modifierFlags.contains(.shift), after: self)
            decisionHandler(.cancel, preferences)
            return
        }
        decisionHandler(.allow, preferences)
    }

    private static func resolveSourceHost(navigationAction: WKNavigationAction, webView: WKWebView) -> String {
        let frameHost = navigationAction.sourceFrame.request.url?.host?.lowercased() ?? ""
        if !frameHost.isEmpty { return frameHost }
        return webView.url?.host?.lowercased() ?? ""
    }

    private static func isTrustedClaudeHost(_ host: String) -> Bool {
        host == "claude.ai"
            || host.hasSuffix(".claude.ai")
            || host == "claude.com"
            || host.hasSuffix(".claude.com")
            || host == "anthropic.com"
            || host.hasSuffix(".anthropic.com")
    }

    /// Allow Claude Code CLI's local OAuth callback (`http://localhost:<ephemeralPort>/callback?code=...`)
    /// strictly when initiated by a trusted Claude/Anthropic host and never targeting proxy/gate ports.
    private static func isTrustedClaudeOAuthCallback(target: URL, sourceHost: String) -> Bool {
        guard isTrustedClaudeHost(sourceHost) else { return false }
        guard target.scheme?.lowercased() == "http",
              let h = target.host?.lowercased(),
              h == "localhost" || h == "127.0.0.1" || h == "[::1]" || h == "::1",
              let port = target.port,
              port >= 1024,
              port != AegisEngine.shared.activeProxyPort,
              port != AegisGuard.knownGatePort else {
            return false
        }
        let path = target.path.lowercased()
        let pathOK = path == "/callback" || path.hasPrefix("/callback/") || path == "/oauth/callback"
        guard pathOK else { return false }
        let query = target.query ?? ""
        return query.contains("code=") || query.contains("state=") || query.contains("error=")
    }

    private func handleExternalScheme(_ target: URL, scheme: String, sourceHost: String, navigationType: WKNavigationType) {
        if scheme == "claude" {
            if navigationType == .linkActivated || Self.isTrustedClaudeHost(sourceHost) {
                deliverClaudeDeepLink(target)
            }
        } else if Self.externalSchemes.contains(scheme), navigationType == .linkActivated {
            // Never silently hand off other schemes; only explicit user clicks leave Aegis.
            NSWorkspace.shared.open(target)
        }
    }

    /// Hand `claude://` OAuth callbacks ONLY to an already-running protected Claude Desktop instance.
    /// Never cold-launch `~/.local/apps/Claude.app` without `--proxy-server`, `TZ`, and `--user-data-dir`.
    private func deliverClaudeDeepLink(_ url: URL) {
        let runningDesktop = NSRunningApplication.runningApplications(withBundleIdentifier: "com.anthropic.claudefordesktop")
            .first(where: { !$0.isTerminated })
        guard let appURL = runningDesktop?.bundleURL else {
            host?.presentToast("请先通过 Claude Shield 安全启动 Claude 桌面版，再完成登录授权", fileURL: nil)
            return
        }
        let config = NSWorkspace.OpenConfiguration()
        config.activates = true
        NSWorkspace.shared.open([url], withApplicationAt: appURL, configuration: config)
    }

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
        // Parse IPv4 including non-dotted decimal (2130706433), hex (0x7f000001), and short (127.1) via inet_aton.
        var addr4 = in_addr()
        if inet_aton(clean, &addr4) != 0 {
            let ip = UInt32(bigEndian: addr4.s_addr)
            let o1 = (ip >> 24) & 0xff
            let o2 = (ip >> 16) & 0xff
            if o1 == 127 || o1 == 10 || o1 == 0 { return true }
            if o1 == 192 && o2 == 168 { return true }
            if o1 == 169 && o2 == 254 { return true }
            if o1 == 172 && (16...31).contains(o2) { return true }
            if o1 == 100 && (64...127).contains(o2) { return true } // CGNAT / Tailscale
            return false
        }
        // Parse IPv6 including ::1, ::, fe80::/10, fc00::/7 (ULA), and ::ffff: mapped IPv4.
        var addr6 = in6_addr()
        if inet_pton(AF_INET6, clean, &addr6) == 1 {
            let bytes = withUnsafeBytes(of: &addr6) { Array($0) }
            if bytes.allSatisfy({ $0 == 0 }) { return true } // ::
            if bytes[0..<15].allSatisfy({ $0 == 0 }) && bytes[15] == 1 { return true } // ::1
            if (bytes[0] & 0xfe) == 0xfc { return true } // fc00::/7 ULA
            if bytes[0] == 0xfe && (bytes[1] & 0xc0) == 0x80 { return true } // fe80::/10 link-local
            if bytes[0..<10].allSatisfy({ $0 == 0 }) && bytes[10] == 0xff && bytes[11] == 0xff {
                let mapped = "\(bytes[12]).\(bytes[13]).\(bytes[14]).\(bytes[15])"
                return isPrivateOrLoopbackHost(mapped)
            }
            return false
        }
        return false
    }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationResponse: WKNavigationResponse,
        decisionHandler: @escaping @MainActor (WKNavigationResponsePolicy) -> Void
    ) {
        decisionHandler(navigationResponse.canShowMIMEType ? .allow : .download)
    }

    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) {
        AegisDownloads.shared.track(download, host: host)
    }

    func webView(_ webView: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) {
        AegisDownloads.shared.track(download, host: host)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        failure = nil
        if let u = webView.url, !isStartPage {
            AegisStore.shared.recordVisit(url: u, title: webView.title ?? title)
        }
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        handleFailure(error, webView: webView)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        handleFailure(error, webView: webView)
    }

    private func handleFailure(_ error: Error, webView: WKWebView) {
        let ns = error as NSError
        // Cancelled loads, policy-driven interruptions and downloads are not page failures.
        if ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCancelled { return }
        if ns.domain == "WebKitErrorDomain" && (ns.code == 102 || ns.code == 204) { return }
        let failedURL = (ns.userInfo[NSURLErrorFailingURLErrorKey] as? URL) ?? webView.url ?? url
        let networkCodes: Set<Int> = [
            NSURLErrorCannotConnectToHost, NSURLErrorNetworkConnectionLost, NSURLErrorTimedOut,
            NSURLErrorNotConnectedToInternet, NSURLErrorCannotFindHost, NSURLErrorDNSLookupFailed,
            NSURLErrorSecureConnectionFailed, NSURLErrorBadServerResponse
        ]
        let posixNetworkCodes: Set<Int> = [Int(ECONNRESET), Int(ECONNREFUSED), Int(ECONNABORTED), Int(ENETDOWN), Int(ENETUNREACH)]
        let isNetwork = (ns.domain == NSURLErrorDomain && networkCodes.contains(ns.code))
            || (ns.domain == NSPOSIXErrorDomain && posixNetworkCodes.contains(ns.code))
        markFailed(AegisPageFailure(
            title: isNetwork ? "暂时无法打开此网页" : "此网页无法显示",
            detail: ns.localizedDescription,
            url: failedURL
        ))
        if isNetwork || ns.domain == (kCFErrorDomainCFNetwork as String) {
            host?.pageLoadFailed(self)
        }
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return }
        webView.reload()
    }

    // MARK: Popups (window.open / target=_blank keep `opener` → OAuth popups work)

    func webView(
        _ webView: WKWebView,
        createWebViewWith configuration: WKWebViewConfiguration,
        for navigationAction: WKNavigationAction,
        windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        let sourceHost = Self.resolveSourceHost(navigationAction: navigationAction, webView: webView)
        if let target = navigationAction.request.url, let scheme = target.scheme?.lowercased() {
            if !Self.inlineSchemes.contains(scheme) {
                handleExternalScheme(target, scheme: scheme, sourceHost: sourceHost, navigationType: navigationAction.navigationType)
                return nil
            }
            if let targetHost = target.host?.lowercased(), Self.isPrivateOrLoopbackHost(targetHost) {
                let openerIsPrivate = Self.isPrivateOrLoopbackHost(sourceHost)
                let oauthAllowed = Self.isTrustedClaudeOAuthCallback(target: target, sourceHost: sourceHost)
                if !openerIsPrivate && !oauthAllowed {
                    return nil
                }
            }
        }
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return nil }
        return host?.adoptPopup(configuration: configuration, opener: self)
    }

    func webViewDidClose(_ webView: WKWebView) {
        host?.closeTab(self)
    }

    // MARK: JavaScript dialogs

    private func sheetAlert(_ text: String, buttons: [String], field: NSTextField? = nil,
                            done: @escaping (NSApplication.ModalResponse) -> Void) {
        let alert = NSAlert()
        alert.messageText = displayHost.isEmpty ? "网页提示" : displayHost
        alert.informativeText = text
        buttons.forEach { alert.addButton(withTitle: $0) }
        alert.accessoryView = field
        if let window = host?.hostWindow {
            alert.beginSheetModal(for: window, completionHandler: done)
        } else {
            done(alert.runModal())
        }
    }

    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor () -> Void) {
        sheetAlert(message, buttons: ["好"]) { _ in completionHandler() }
    }

    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor (Bool) -> Void) {
        sheetAlert(message, buttons: ["确定", "取消"]) { completionHandler($0 == .alertFirstButtonReturn) }
    }

    func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String,
                 defaultText: String?, initiatedByFrame frame: WKFrameInfo,
                 completionHandler: @escaping @MainActor (String?) -> Void) {
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 280, height: 24))
        field.stringValue = defaultText ?? ""
        sheetAlert(prompt, buttons: ["确定", "取消"], field: field) { response in
            completionHandler(response == .alertFirstButtonReturn ? field.stringValue : nil)
        }
    }

    // MARK: File upload (Claude attachments)

    func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor ([URL]?) -> Void) {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = parameters.allowsMultipleSelection
        panel.canChooseDirectories = parameters.allowsDirectories
        panel.canChooseFiles = true
        if let window = host?.hostWindow {
            panel.beginSheetModal(for: window) { completionHandler($0 == .OK ? panel.urls : nil) }
        } else {
            completionHandler(panel.runModal() == .OK ? panel.urls : nil)
        }
    }

    // MARK: Microphone / camera — always ask, per origin, every time

    func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
                 initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
                 decisionHandler: @escaping @MainActor (WKPermissionDecision) -> Void) {
        let what: String
        switch type {
        case .camera: what = "摄像头"
        case .microphone: what = "麦克风"
        default: what = "摄像头和麦克风"
        }
        sheetAlert("\(origin.host) 请求使用你的\(what)。", buttons: ["允许", "拒绝"]) { response in
            decisionHandler(response == .alertFirstButtonReturn ? .grant : .deny)
        }
    }
}

// MARK: - Downloads → ~/Downloads (unique names, Dock stack bounce, toast with reveal)

@MainActor
final class AegisDownloads: NSObject, WKDownloadDelegate {
    private final class WeakHost {
        weak var value: AegisTabHost?
        init(_ value: AegisTabHost) { self.value = value }
    }

    static let shared = AegisDownloads()
    private var hosts: [ObjectIdentifier: WeakHost] = [:]
    private var destinations: [ObjectIdentifier: URL] = [:]

    func track(_ download: WKDownload, host: AegisTabHost?) {
        download.delegate = self
        if let host { hosts[ObjectIdentifier(download)] = WeakHost(host) }
    }

    func download(
        _ download: WKDownload,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        decisionHandler: @escaping @MainActor (WKDownload.RedirectPolicy) -> Void
    ) {
        let key = ObjectIdentifier(download)
        guard hosts[key]?.value?.guardReady == true, AegisEngine.shared.isConfigured else {
            decisionHandler(.cancel)
            return
        }
        if let target = request.url,
           let scheme = target.scheme?.lowercased(),
           (scheme == "http" || scheme == "https"),
           let h = target.host?.lowercased(),
           AegisTab.isPrivateOrLoopbackHost(h) {
            decisionHandler(.cancel)
            return
        }
        decisionHandler(.allow)
    }

    /// Mark the file as downloaded from the web, exactly like Safari: Gatekeeper then checks a
    /// downloaded app / script / disk image before it first runs. Without it Aegis downloads would
    /// bypass Gatekeeper completely (the app does not set `LSFileQuarantineEnabled`).
    static func quarantine(_ file: URL, source: URL?) {
        var props: [String: Any] = [
            kLSQuarantineAgentNameKey as String: "Aegis",
            kLSQuarantineTypeKey as String: kLSQuarantineTypeWebDownload as String,
        ]
        if let source, ["http", "https"].contains(source.scheme?.lowercased() ?? "") {
            props[kLSQuarantineDataURLKey as String] = source
        }
        var values = URLResourceValues()
        values.quarantineProperties = props
        var target = file
        try? target.setResourceValues(values)
    }

    private func uniqueDestination(for suggested: String) -> URL {
        let fm = FileManager.default
        let dir = fm.urls(for: .downloadsDirectory, in: .userDomainMask).first
            ?? fm.homeDirectoryForCurrentUser.appendingPathComponent("Downloads")
        let leaf = URL(fileURLWithPath: suggested).lastPathComponent
        let cleaned = leaf
            .replacingOccurrences(of: "/", with: "-")
            .replacingOccurrences(of: ":", with: "-")
            .trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(.controlCharacters))
            .drop(while: { $0 == "." })
        let name = cleaned.isEmpty ? "download" : String(cleaned)
        var candidate = dir.appendingPathComponent(name)
        let base = candidate.deletingPathExtension().lastPathComponent
        let ext = candidate.pathExtension
        var n = 2
        while fm.fileExists(atPath: candidate.path) {
            candidate = dir.appendingPathComponent(ext.isEmpty ? "\(base) \(n)" : "\(base) \(n).\(ext)")
            n += 1
        }
        return candidate
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse,
                  suggestedFilename: String, completionHandler: @escaping @MainActor (URL?) -> Void) {
        let dst = uniqueDestination(for: suggestedFilename)
        destinations[ObjectIdentifier(download)] = dst
        completionHandler(dst)
    }

    func downloadDidFinish(_ download: WKDownload) {
        let key = ObjectIdentifier(download)
        if let dst = destinations[key] {
            Self.quarantine(dst, source: download.originalRequest?.url)
            DistributedNotificationCenter.default().post(name: .init("com.apple.DownloadFileFinished"), object: dst.path)
            hosts[key]?.value?.presentToast("已下载「\(dst.lastPathComponent)」", fileURL: dst)
        }
        hosts[key] = nil
        destinations[key] = nil
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        let key = ObjectIdentifier(download)
        hosts[key]?.value?.presentToast("下载失败：\(error.localizedDescription)", fileURL: nil)
        hosts[key] = nil
        destinations[key] = nil
    }
}
