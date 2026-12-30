import Cocoa
import WebKit
import UniformTypeIdentifiers
import os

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
        let isTopLevel = isMainFrame || navigationAction.targetFrame == nil
        let sourceHost = Self.resolveSourceHost(navigationAction: navigationAction, webView: webView)

        if !Self.inlineSchemes.contains(scheme) {
            handleExternalScheme(target, scheme: scheme, sourceHost: sourceHost, navigationType: navigationAction.navigationType)
            decisionHandler(.cancel, preferences)
            return
        }
        if isTopLevel && scheme == "data" {
            decisionHandler(.cancel, preferences)
            return
        }
        if (scheme == "http" || scheme == "https"), (target.user != nil || target.password != nil) {
            decisionHandler(.cancel, preferences)
            return
        }
        let request = navigationAction.request
        let isBodylessGET = (request.httpMethod ?? "GET").uppercased() == "GET"
            && request.httpBody == nil && request.httpBodyStream == nil
        if (scheme == "http" || scheme == "https"), (host?.guardReady != true || !AegisEngine.shared.isConfigured) {
            if isMainFrame {
                explicitUserLoadURL = nil
                if isBodylessGET, !Self.isPrivateOrLoopbackHost(target.host ?? ""), !pendingIsUserInitiated {
                    pendingURL = target
                    pendingIsUserInitiated = false
                }
            }
            decisionHandler(.cancel, preferences)
            return
        }
        if let targetHost = target.host?.lowercased(), Self.isPrivateOrLoopbackHost(targetHost) {
            let targetPort = target.port
            let hitsShieldPort = Self.hitsShieldLocalPort(targetPort)
            let explicitAllowed = !hitsShieldPort && isMainFrame && explicitUserLoadHost == targetHost
                && explicitUserLoadURL.flatMap(Self.canonicalPrivateKey) == Self.canonicalPrivateKey(target)
            if isMainFrame { explicitUserLoadURL = nil }
            let oauthCallbackAllowed = isTopLevel && Self.isTrustedClaudeOAuthCallback(
                target: target, sourceHost: sourceHost, sawTrustedClaude: sawTrustedClaudeInNavChain
            )
            let curPort = webView.url?.port ?? (webView.url?.scheme?.lowercased() == "https" ? 443 : 80)
            let dstPort = targetPort ?? (scheme == "https" ? 443 : 80)
            let alreadyOnSamePrivateTop = !hitsShieldPort && webView.url?.host?.lowercased() == targetHost && curPort == dstPort
            if !explicitAllowed && !oauthCallbackAllowed && !alreadyOnSamePrivateTop {
                decisionHandler(.cancel, preferences)
                return
            }
        } else if isMainFrame {
            explicitUserLoadURL = nil
        }
        if isMainFrame {
            if let targetHost = target.host?.lowercased() {
                if Self.isTrustedClaudeHost(targetHost) {
                    sawTrustedClaudeInNavChain = true
                } else if !Self.isKnownOAuthIdPHost(targetHost) {
                    sawTrustedClaudeInNavChain = false
                }
            } else {
                sawTrustedClaudeInNavChain = false
            }
        }
        if isMainFrame, navigationAction.navigationType == .linkActivated,
           navigationAction.modifierFlags.contains(.command) {
            host?.openTab(url: target, select: navigationAction.modifierFlags.contains(.shift), after: self, userInitiated: true)
            decisionHandler(.cancel, preferences)
            return
        }
        if isMainFrame, scheme == "http", isBodylessGET, (target.port == nil || target.port == 80),
           let targetHost = target.host?.lowercased(), !Self.isPrivateOrLoopbackHost(targetHost),
           bypassedHTTPUpgradeHost != targetHost,
           var comps = URLComponents(url: target, resolvingAgainstBaseURL: false) {
            comps.scheme = "https"
            if comps.port == 80 { comps.port = nil }
            if let upgraded = comps.url {
                decisionHandler(.cancel, preferences)
                var upgradedRequest = request
                upgradedRequest.url = upgraded
                httpsUpgradeFallback = webView.load(upgradedRequest).map { ($0, request) }
                return
            }
        }
        if navigationAction.shouldPerformDownload {
            let allowSubframeDL = navigationAction.navigationType == .linkActivated
                || (!sourceHost.isEmpty && sourceHost == webView.url?.host?.lowercased())
            decisionHandler((isMainFrame || allowSubframeDL) ? .download : .cancel, preferences)
            return
        }
        decisionHandler(.allow, preferences)
    }

    private static func hitsShieldLocalPort(_ port: Int?) -> Bool {
        guard let p = port, p > 0 else { return false }
        return p == AegisEngine.shared.activeProxyPort
            || p == AegisGuard.knownGatePort
            || (AegisGuard.knownUpstreamPort > 0 && p == AegisGuard.knownUpstreamPort)
    }

    private static func resolveSourceHost(navigationAction: WKNavigationAction, webView: WKWebView) -> String {
        let originHost = navigationAction.sourceFrame.securityOrigin.host.lowercased()
        if !originHost.isEmpty { return originHost }
        let frameHost = navigationAction.sourceFrame.request.url?.host?.lowercased() ?? ""
        if !frameHost.isEmpty { return frameHost }
        return navigationAction.sourceFrame.isMainFrame ? (webView.url?.host?.lowercased() ?? "") : ""
    }

    private static func isTrustedClaudeHost(_ host: String) -> Bool {
        ["claude.ai", "claude.com", "anthropic.com"].contains { host == $0 || host.hasSuffix(".\($0)") }
    }

    private static func isKnownOAuthIdPHost(_ host: String) -> Bool {
        ["accounts.google.com", "appleid.apple.com", "login.microsoftonline.com", "login.live.com", "auth.anthropic.com"].contains(host)
    }

    /// Allow trusted OAuth callbacks without exposing the proxy, upstream, or gate port.
    private static func isTrustedClaudeOAuthCallback(target: URL, sourceHost: String, sawTrustedClaude: Bool = false) -> Bool {
        let trustedOrigin = isTrustedClaudeHost(sourceHost) || (sawTrustedClaude && isKnownOAuthIdPHost(sourceHost))
        guard trustedOrigin, target.user == nil, target.password == nil,
              target.scheme?.lowercased() == "http",
              let h = target.host?.lowercased(),
              h == "localhost" || h == "127.0.0.1" || h == "[::1]" || h == "::1",
              let port = target.port, port >= 1024, !hitsShieldLocalPort(port) else {
            return false
        }
        let path = target.path.lowercased()
        guard path == "/callback" || path.hasPrefix("/callback/") || path == "/oauth/callback" else { return false }
        let query = target.query ?? ""
        return query.contains("code=") || query.contains("state=") || query.contains("error=")
    }

    private func handleExternalScheme(_ target: URL, scheme: String, sourceHost: String, navigationType: WKNavigationType) {
        if scheme == "claude" {
            guard host?.isPrivate != true else {
                host?.presentToast(AegisStrings.current.privateClaudeDeepLinkBlocked, fileURL: nil)
                return
            }
            if Self.isTrustedClaudeHost(sourceHost) { deliverClaudeDeepLink(target) }
        } else if Self.externalSchemes.contains(scheme), navigationType == .linkActivated {
            let s = AegisStrings.current
            sheetAlert(s.externalAppPrompt(scheme: scheme), originHost: sourceHost, buttons: [s.open, s.cancel]) { resp in
                if resp == .alertFirstButtonReturn { NSWorkspace.shared.open(target) }
            }
        }
    }

    /// Send OAuth callbacks only to the already-running protected app.
    private func deliverClaudeDeepLink(_ url: URL) {
        let s = AegisStrings.current
        let runningDesktop = NSRunningApplication.runningApplications(withBundleIdentifier: "com.anthropic.claudefordesktop")
            .first(where: { !$0.isTerminated })
        guard let appURL = runningDesktop?.bundleURL else {
            host?.presentToast(s.claudeDeepLinkRequireDesktop, fileURL: nil)
            return
        }
        let config = NSWorkspace.OpenConfiguration()
        config.activates = true
        NSWorkspace.shared.open([url], withApplicationAt: appURL, configuration: config)
        host?.presentToast(s.claudeDeepLinkReturning, fileURL: nil)
    }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationResponse: WKNavigationResponse,
        decisionHandler: @escaping @MainActor (WKNavigationResponsePolicy) -> Void
    ) {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else {
            decisionHandler(.cancel)
            return
        }
        if !navigationResponse.isForMainFrame && !navigationResponse.canShowMIMEType {
            let respURL = navigationResponse.response.url
            let sameOrigin = respURL?.scheme?.lowercased() == "blob"
                || (respURL?.host?.lowercased() == webView.url?.host?.lowercased() && respURL?.host != nil)
            decisionHandler(sameOrigin ? .download : .cancel)
            return
        }
        decisionHandler(navigationResponse.canShowMIMEType ? .allow : .download)
    }

    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) {
        AegisDownloads.shared.track(download, host: host, sourceHostFallback: displayHost, isEphemeral: !webView.configuration.websiteDataStore.isPersistent)
    }

    func webView(_ webView: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) {
        AegisDownloads.shared.track(download, host: host, sourceHostFallback: displayHost, isEphemeral: !webView.configuration.websiteDataStore.isPersistent)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        failure = nil
        if httpsUpgradeFallback?.navigation === navigation { httpsUpgradeFallback = nil }
        if let u = webView.url, !isStartPage, host?.isPrivate != true, webView.configuration.websiteDataStore.isPersistent {
            AegisStore.shared.recordVisit(url: u, title: webView.title ?? title)
        }
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        handleFailure(error, webView: webView, navigation: navigation)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        handleFailure(error, webView: webView, navigation: navigation, allowFallback: false)
    }

    private func handleFailure(_ error: Error, webView: WKWebView, navigation: WKNavigation?, allowFallback: Bool = true) {
        let ns = error as NSError
        let upgrade = httpsUpgradeFallback.flatMap { $0.navigation === navigation ? $0.request : nil }
        if upgrade != nil { httpsUpgradeFallback = nil }
        if ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCancelled { return }
        if ns.domain == "WebKitErrorDomain" && (ns.code == 102 || ns.code == 204) { return }
        // Only fall back to HTTP when port 443 actively refuses connections (never on TLS/reset/MITM).
        if let fallback = upgrade, allowFallback, host?.guardReady == true, AegisEngine.shared.isConfigured {
            let connRefusedOnly = (ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCannotConnectToHost)
                || (ns.domain == NSPOSIXErrorDomain && ns.code == Int(ECONNREFUSED))
            if connRefusedOnly {
                bypassedHTTPUpgradeHost = fallback.url?.host?.lowercased()
                webView.load(fallback)
                return
            }
        }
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
            detail: ns.localizedDescription, url: failedURL
        ))
        if isNetwork || ns.domain == (kCFErrorDomainCFNetwork as String) {
            host?.pageLoadFailed(self)
        }
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else {
            needsReloadAfterTermination = true
            return
        }
        let now = Date()
        if now.timeIntervalSince(lastWebProcessCrashAt) > 30 { webProcessCrashCount = 0 }
        lastWebProcessCrashAt = now
        webProcessCrashCount += 1
        if webProcessCrashCount <= 2 {
            webView.reload()
        } else {
            markFailed(AegisPageFailure(title: "页面进程多次异常退出", detail: "请点击重新加载恢复，或关闭此标签页", url: webView.url ?? url))
        }
    }

    func webView(
        _ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
        for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        guard host?.guardReady == true, AegisEngine.shared.isConfigured else { return nil }
        let sourceHost = Self.resolveSourceHost(navigationAction: navigationAction, webView: webView)
        if let target = navigationAction.request.url, let scheme = target.scheme?.lowercased() {
            if !Self.inlineSchemes.contains(scheme) {
                handleExternalScheme(target, scheme: scheme, sourceHost: sourceHost, navigationType: navigationAction.navigationType)
                return nil
            }
            if scheme == "data" || ((scheme == "http" || scheme == "https") && (target.user != nil || target.password != nil)) {
                return nil
            }
            if let targetHost = target.host?.lowercased(), Self.isPrivateOrLoopbackHost(targetHost) {
                let openerIsPrivate = !Self.hitsShieldLocalPort(target.port) && Self.isPrivateOrLoopbackHost(sourceHost)
                let oauthAllowed = Self.isTrustedClaudeOAuthCallback(target: target, sourceHost: sourceHost, sawTrustedClaude: sawTrustedClaudeInNavChain)
                if !openerIsPrivate && !oauthAllowed { return nil }
            }
            if navigationAction.navigationType == .linkActivated,
               navigationAction.modifierFlags.contains(.command),
               scheme == "http" || scheme == "https" {
                host?.openTab(url: target, select: navigationAction.modifierFlags.contains(.shift), after: self, userInitiated: true)
                return nil
            }
        }
        return host?.adoptPopup(configuration: configuration, opener: self)
    }

    func webViewDidClose(_ webView: WKWebView) { host?.closeTab(self) }

    private func sheetAlert(_ text: String, originHost: String? = nil, buttons: [String], field: NSTextField? = nil,
                            done: @escaping (NSApplication.ModalResponse) -> Void) {
        guard host?.isSelectedTab(self) == true, let window = host?.hostWindow, window.attachedSheet == nil else {
            done(.alertSecondButtonReturn)
            return
        }
        let alert = NSAlert()
        let label = (originHost?.isEmpty == false ? originHost! : displayHost)
        alert.messageText = label.isEmpty ? "网页提示" : label
        alert.informativeText = text
        buttons.forEach { alert.addButton(withTitle: $0) }
        alert.accessoryView = field
        alert.beginSheetModal(for: window, completionHandler: done)
    }

    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor () -> Void) {
        sheetAlert(message, originHost: frame.securityOrigin.host, buttons: ["好"]) { _ in completionHandler() }
    }
    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor (Bool) -> Void) {
        sheetAlert(message, originHost: frame.securityOrigin.host, buttons: ["确定", "取消"]) { completionHandler($0 == .alertFirstButtonReturn) }
    }
    func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor (String?) -> Void) {
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 280, height: 24))
        field.stringValue = defaultText ?? ""
        sheetAlert(prompt, originHost: frame.securityOrigin.host, buttons: ["确定", "取消"], field: field) { completionHandler($0 == .alertFirstButtonReturn ? field.stringValue : nil) }
    }
    func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor ([URL]?) -> Void) {
        guard host?.isSelectedTab(self) == true, let window = host?.hostWindow, window.attachedSheet == nil else { completionHandler(nil); return }
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = parameters.allowsMultipleSelection
        panel.canChooseDirectories = parameters.allowsDirectories
        panel.canChooseFiles = true
        panel.beginSheetModal(for: window) { completionHandler($0 == .OK ? panel.urls : nil) }
    }
    func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType, decisionHandler: @escaping @MainActor (WKPermissionDecision) -> Void) {
        let oHost = origin.host.lowercased(), proto = origin.protocol.lowercased()
        guard !oHost.isEmpty, (proto == "https" || oHost == "localhost" || oHost == "127.0.0.1") else { decisionHandler(.deny); return }
        let what = type == .camera ? "摄像头" : (type == .microphone ? "麦克风" : "摄像头和麦克风")
        let crossNote = (!displayHost.isEmpty && oHost != displayHost.lowercased()) ? "（嵌入自 \(displayHost)）" : ""
        sheetAlert("\(origin.host)\(crossNote) 请求使用你的\(what)。", originHost: origin.host, buttons: ["允许", "拒绝"]) { decisionHandler($0 == .alertFirstButtonReturn ? .grant : .deny) }
    }
}

@MainActor
final class AegisDownloads: NSObject, ObservableObject, WKDownloadDelegate {
    private final class WeakHost { weak var value: AegisTabHost?; init(_ value: AegisTabHost) { self.value = value } }
    static let shared = AegisDownloads()
    @Published private(set) var items: [AegisDownloadRecord] = []
    @Published var hasUnreadCompletion = false
    @Published private(set) var missingFileIDs: Set<UUID> = []
    private var profileID = "primary", isLoaded = false, changedBeforeLoad = false, clearedBeforeLoad = false
    private var loadToken: UUID?, saveTask: Task<Void, Never>?, retryWebView: WKWebView?
    private let ioQueue = DispatchQueue(label: "com.claudeshield.aegis.downloads.io", qos: .utility)
    private var hosts: [ObjectIdentifier: WeakHost] = [:], pendingDownloads: [ObjectIdentifier: WKDownload] = [:]
    private var sourceHostFallbacks: [ObjectIdentifier: String] = [:], destinations: [ObjectIdentifier: URL] = [:]
    private var recordIDs: [ObjectIdentifier: UUID] = [:], activeDownloads: [UUID: WKDownload] = [:]
    private var privateDownloadFlags: [ObjectIdentifier: Bool] = [:], privateDownloadIDs: Set<UUID> = []
    private var privateHostIDs: [UUID: ObjectIdentifier] = [:], progressObservers: [UUID: [NSKeyValueObservation]] = [:]
    private static let byteFormatter: ByteCountFormatter = {
        let f = ByteCountFormatter(); f.countStyle = .file; f.allowedUnits = [.useKB, .useMB, .useGB]; return f
    }()

    func isFileMissing(_ item: AegisDownloadRecord) -> Bool { missingFileIDs.contains(item.id) }

    func refreshFileAvailability() {
        let snapshot = items.filter { $0.status == .completed }.map { ($0.id, $0.destinationPath) }
        Task.detached(priority: .utility) {
            var missing = Set<UUID>()
            let fm = FileManager.default
            for (id, path) in snapshot where !fm.fileExists(atPath: path) {
                missing.insert(id)
            }
            let result = missing
            await MainActor.run {
                if self.missingFileIDs != result { self.missingFileIDs = result }
            }
        }
    }

    /// Retry a failed/cancelled download via `WKWebView.startDownload` without clobbering the active tab.
    func retry(_ item: AegisDownloadRecord, in model: AegisWindowModel) {
        guard !model.isPrivate, !privateDownloadIDs.contains(item.id),
              items.contains(where: { $0.id == item.id }),
              AegisGuard.active?.isReady == true, AegisEngine.shared.isConfigured,
              let raw = item.sourceURL, let url = URL(string: raw),
              url.user == nil, url.password == nil,
              let host = url.host, !AegisTab.isPrivateOrLoopbackHost(host),
              let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else { return }
        let driver = model.selected?.webView ?? retryWebView ?? {
            let v = WKWebView(frame: .zero, configuration: AegisEngine.shared.makeConfiguration())
            retryWebView = v
            return v
        }()
        driver.startDownload(using: URLRequest(url: url)) { [weak self, weak model] dl in
            self?.track(dl, host: model, sourceHostFallback: item.sourceHost)
        }
    }

    func visibleItems(isPrivate: Bool) -> [AegisDownloadRecord] { items.filter { privateDownloadIDs.contains($0.id) == isPrivate } }
    func activeCount(isPrivate: Bool = false) -> Int { visibleItems(isPrivate: isPrivate).filter(\.isActive).count }
    func cancelDownloads(for host: AegisTabHost) {
        let targetID = ObjectIdentifier(host)
        for key in hosts.compactMap({ k, wh in wh.value.map(ObjectIdentifier.init) == targetID ? k : nil }) {
            if let id = recordIDs[key] { cancel(id: id) }
            else if let dl = pendingDownloads[key] { dl.cancel { _ in }; cleanupDownload(id: nil, key: key) }
        }
    }
    func purgePrivateRecords(for host: AegisTabHost) {
        cancelDownloads(for: host)
        let targetID = ObjectIdentifier(host)
        let doomed = Set(privateHostIDs.compactMap { $1 == targetID ? $0 : nil })
        for id in doomed { privateHostIDs.removeValue(forKey: id); privateDownloadIDs.remove(id) }
        if !doomed.isEmpty { items.removeAll { doomed.contains($0.id) } }
    }
    func cancelAllActiveDownloads() {
        for id in Array(activeDownloads.keys) { cancel(id: id) }
        for (key, dl) in Array(pendingDownloads) { dl.cancel { _ in }; cleanupDownload(id: nil, key: key) }
    }
    func aggregateProgress(isPrivate: Bool = false) -> Double? {
        let active = visibleItems(isPrivate: isPrivate).filter(\.isActive)
        guard !active.isEmpty else { return nil }
        let known = active.filter { $0.totalBytes > 0 }
        guard !known.isEmpty else { return -1 }
        let received = known.reduce(Int64(0)) { $0 + max(0, $1.receivedBytes) }
        let total = known.reduce(Int64(0)) { $0 + max(1, $1.totalBytes) }
        return min(1.0, max(0.02, Double(received) / Double(total)))
    }
    private func fileURL(for pid: String) -> URL {
        let safe = pid.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
        return AegisSession.directory.appendingPathComponent("profiles", isDirectory: true)
            .appendingPathComponent(safe.isEmpty ? "primary" : safe, isDirectory: true).appendingPathComponent("downloads.json")
    }

    func load(profileID pid: String) {
        guard pid != profileID || (!isLoaded && loadToken == nil) else { return }
        flushSaveSync()
        profileID = pid
        isLoaded = false
        let token = UUID()
        loadToken = token
        changedBeforeLoad = false
        clearedBeforeLoad = false
        hasUnreadCompletion = false
        let live = items.filter(\.isActive)
        items = live
        let url = fileURL(for: pid)
        ioQueue.async {
            let loaded = Self.read(from: url)
            DispatchQueue.main.async { self.finishLoad(loaded, token: token) }
        }
    }

    private func finishLoad(_ disk: [AegisDownloadRecord], token: UUID) {
        guard loadToken == token else { return }
        loadToken = nil
        isLoaded = true
        let sanitized = (clearedBeforeLoad ? [] : disk).map { rec -> AegisDownloadRecord in
            guard rec.status == .inProgress else { return rec }
            var copy = rec
            copy.status = .cancelled
            copy.errorMessage = "上次退出前未完成"
            return copy
        }
        let earlyIDs = Set(items.map(\.id))
        let merged = items + sanitized.filter { !earlyIDs.contains($0.id) }
        items = Array(merged.prefix(100))
        if changedBeforeLoad || sanitized != disk { scheduleSave() }
    }

    func markRead() { hasUnreadCompletion = false }

    func cancel(id: UUID) {
        let isPrivate = privateDownloadIDs.contains(id)
        guard let dl = activeDownloads[id] else {
            if let idx = items.firstIndex(where: { $0.id == id && $0.isActive }) {
                items[idx].status = .cancelled; items[idx].finishedAt = Date(); items[idx].errorMessage = "已手动取消"
                if !isPrivate { scheduleSave() }
            }
            return
        }
        dl.cancel { _ in }
        if let idx = items.firstIndex(where: { $0.id == id }) {
            items[idx].status = .cancelled; items[idx].finishedAt = Date(); items[idx].errorMessage = "已手动取消"
        }
        cleanupDownload(id: id, key: ObjectIdentifier(dl))
        if !isPrivate { scheduleSave() }
    }

    func removeRecord(id: UUID) {
        let isPrivate = privateDownloadIDs.remove(id) != nil
        privateHostIDs.removeValue(forKey: id)
        if activeDownloads[id] != nil { cancel(id: id) }
        items.removeAll { $0.id == id }
        if !isPrivate { scheduleSave() }
    }

    func clearHistory(isPrivate: Bool = false) {
        if isPrivate {
            let removable = Set(items.filter { !$0.isActive && privateDownloadIDs.contains($0.id) }.map(\.id))
            for id in removable { privateDownloadIDs.remove(id); privateHostIDs.removeValue(forKey: id) }
            items.removeAll { removable.contains($0.id) }
            return
        }
        if !isLoaded { clearedBeforeLoad = true }
        items.removeAll { !$0.isActive && !privateDownloadIDs.contains($0.id) }
        hasUnreadCompletion = false
        scheduleSave()
    }

    private static var downloadsDirectoryURL: URL {
        let fm = FileManager.default
        return fm.urls(for: .downloadsDirectory, in: .userDomainMask).first
            ?? fm.homeDirectoryForCurrentUser.appendingPathComponent("Downloads")
    }

    func openFile(_ item: AegisDownloadRecord) {
        guard item.fileExists else { return }
        var st = stat()
        guard lstat(item.destinationPath, &st) == 0, (st.st_mode & S_IFMT) != S_IFLNK else { return }
        let root = Self.downloadsDirectoryURL.resolvingSymlinksInPath().standardizedFileURL.path
        let resolved = item.destinationURL.resolvingSymlinksInPath().standardizedFileURL
        guard resolved.path.hasPrefix(root + "/") else { return }
        Self.quarantine(resolved, source: item.sourceURL.flatMap(URL.init(string:)))
        NSWorkspace.shared.open(resolved)
    }
    func revealInFinder(_ item: AegisDownloadRecord) { if item.fileExists { NSWorkspace.shared.activateFileViewerSelecting([item.destinationURL]) } }
    func openDownloadsFolder() { NSWorkspace.shared.open(Self.downloadsDirectoryURL) }

    func flushSaveSync() {
        if let token = loadToken, changedBeforeLoad {
            let url = fileURL(for: profileID)
            let disk = ioQueue.sync { Self.read(from: url) }
            finishLoad(disk, token: token)
        }
        guard saveTask != nil else { ioQueue.sync {}; return }
        saveTask?.cancel()
        saveTask = nil
        let snap = Array(items.filter { !privateDownloadIDs.contains($0.id) }.prefix(100))
        let dst = fileURL(for: profileID)
        ioQueue.sync { Self.write(snap, to: dst) }
    }

    private func scheduleSave() {
        saveTask?.cancel()
        guard isLoaded else {
            changedBeforeLoad = true
            saveTask = nil
            return
        }
        let snap = Array(items.filter { !privateDownloadIDs.contains($0.id) }.prefix(100))
        let dst = fileURL(for: profileID)
        saveTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 400_000_000)
            guard let self, !Task.isCancelled else { return }
            self.saveTask = nil
            self.ioQueue.async { Self.write(snap, to: dst) }
        }
    }

    private nonisolated static func write(_ records: [AegisDownloadRecord], to url: URL) {
        guard let data = try? JSONEncoder().encode(records) else { return }
        let fm = FileManager.default
        try? fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try? data.write(to: url, options: .atomic)
        try? fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
    }

    private nonisolated static func read(from url: URL) -> [AegisDownloadRecord] {
        (try? Data(contentsOf: url)).flatMap { try? JSONDecoder().decode([AegisDownloadRecord].self, from: $0) } ?? []
    }

    private static func resolveSourceHost(url: URL?, fallback: String?) -> String {
        if let url {
            if url.scheme?.lowercased() == "blob",
               let range = url.absoluteString.range(of: "blob:"),
               let inner = URL(string: String(url.absoluteString[range.upperBound...])),
               let host = inner.host, !host.isEmpty { return host }
            if let host = url.host, !host.isEmpty { return host }
        }
        if let fb = fallback, !fb.isEmpty { return fb }
        return "网页下载"
    }

    func track(_ download: WKDownload, host: AegisTabHost?, sourceHostFallback: String? = nil, isEphemeral: Bool = false) {
        guard AegisGuard.active?.isReady == true, AegisEngine.shared.isConfigured else { download.cancel { _ in }; return }
        let isPrivate = host?.isPrivate == true
        let key = ObjectIdentifier(download)
        privateDownloadFlags[key] = isPrivate || isEphemeral || host == nil
        pendingDownloads[key] = download
        if let host { hosts[key] = WeakHost(host) }
        if let sourceHostFallback, !sourceHostFallback.isEmpty { sourceHostFallbacks[key] = sourceHostFallback }
        download.delegate = self
    }

    func download(
        _ download: WKDownload, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, decisionHandler: @escaping @MainActor (WKDownload.RedirectPolicy) -> Void
    ) {
        let key = ObjectIdentifier(download)
        let guardOK = AegisGuard.active?.isReady ?? (hosts[key]?.value?.guardReady == true)
        guard guardOK, AegisEngine.shared.isConfigured,
              let target = request.url, target.user == nil, target.password == nil,
              let scheme = target.scheme?.lowercased(), (scheme == "http" || scheme == "https") else {
            decisionHandler(.cancel)
            return
        }
        if let h = target.host?.lowercased(), AegisTab.isPrivateOrLoopbackHost(h) {
            decisionHandler(.cancel)
            return
        }
        decisionHandler(.allow)
    }

    /// Preserve Gatekeeper checks for downloaded files.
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

    private static func pathExistsLstat(_ path: String) -> Bool {
        var st = stat()
        return lstat(path, &st) == 0
    }

    private func uniqueDestination(for suggested: String) -> URL {
        let dir = Self.downloadsDirectoryURL
        let leaf = URL(fileURLWithPath: suggested).lastPathComponent
        let cleaned = String(leaf.unicodeScalars.filter {
            let v = $0.value
            return !(v < 0x20 || v == 0x7f || (0x200B...0x200F).contains(v)
                || (0x202A...0x202E).contains(v) || (0x2066...0x2069).contains(v) || v == 0xFEFF)
        })
            .replacingOccurrences(of: "/", with: "-")
            .replacingOccurrences(of: ":", with: "-")
            .trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(.controlCharacters))
            .drop(while: { $0 == "." })
        let rawName = cleaned.isEmpty ? "download" : String(cleaned)
        let rawURL = dir.appendingPathComponent(rawName)
        let ext = String(rawURL.pathExtension.prefix(24))
        let baseRaw = rawURL.deletingPathExtension().lastPathComponent
        let base = String((baseRaw.isEmpty ? "download" : baseRaw).prefix(180))
        let candidate = dir.appendingPathComponent(ext.isEmpty ? base : "\(base).\(ext)")
        let reserved = Set(destinations.values.map(\.path))
        if !Self.pathExistsLstat(candidate.path), !reserved.contains(candidate.path) { return candidate }
        for n in 2...1000 {
            let next = dir.appendingPathComponent(ext.isEmpty ? "\(base) \(n)" : "\(base) \(n).\(ext)")
            if !Self.pathExistsLstat(next.path), !reserved.contains(next.path) { return next }
        }
        let fallback = dir.appendingPathComponent(UUID().uuidString)
        return ext.isEmpty ? fallback : fallback.appendingPathExtension(ext)
    }

    private func observeProgress(for download: WKDownload, id: UUID) {
        let prog = download.progress
        let gate = OSAllocatedUnfairLock<TimeInterval>(initialState: 0)
        let update: @Sendable (Progress, NSKeyValueObservedChange<Int64>) -> Void = { [weak self] p, _ in
            let completed = p.completedUnitCount
            let total = p.totalUnitCount
            let now = CFAbsoluteTimeGetCurrent()
            let allow = gate.withLock { last -> Bool in
                if now - last < 0.14 && (total <= 0 || completed < total) { return false }
                last = now
                return true
            }
            guard allow else { return }
            Task { @MainActor in self?.applyProgress(id: id, completed: completed, total: total) }
        }
        progressObservers[id] = [
            prog.observe(\.completedUnitCount, options: [.new], changeHandler: update),
            prog.observe(\.totalUnitCount, options: [.new], changeHandler: update)
        ]
    }

    private func applyProgress(id: UUID, completed: Int64, total: Int64) {
        guard let idx = items.firstIndex(where: { $0.id == id && $0.isActive }) else { return }
        let nextRecv = max(0, completed)
        let nextTotal = total > 0 ? total : items[idx].totalBytes
        guard items[idx].receivedBytes != nextRecv || items[idx].totalBytes != nextTotal else { return }
        items[idx].receivedBytes = nextRecv
        items[idx].totalBytes = nextTotal
    }

    private func cleanupDownload(id: UUID?, key: ObjectIdentifier) {
        hosts[key] = nil; pendingDownloads[key] = nil; sourceHostFallbacks[key] = nil
        destinations[key] = nil; recordIDs[key] = nil; privateDownloadFlags[key] = nil
        if let id { activeDownloads[id] = nil; progressObservers[id] = nil }
        if activeDownloads.isEmpty && pendingDownloads.isEmpty { retryWebView = nil }
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse,
                  suggestedFilename: String, completionHandler: @escaping @MainActor (URL?) -> Void) {
        let key = ObjectIdentifier(download)
        guard pendingDownloads[key] != nil, AegisGuard.active?.isReady == true, AegisEngine.shared.isConfigured else {
            completionHandler(nil); return
        }
        let dst = uniqueDestination(for: suggestedFilename)
        destinations[key] = dst
        let id = UUID()
        recordIDs[key] = id
        activeDownloads[id] = download
        let isPrivate = privateDownloadFlags[key] == true
        if isPrivate {
            privateDownloadIDs.insert(id)
            if let host = hosts[key]?.value { privateHostIDs[id] = ObjectIdentifier(host) }
        }
        let expected = response.expectedContentLength > 0 ? response.expectedContentLength : 0
        let reqURL = download.originalRequest?.url ?? response.url
        let srcString: String? = {
            guard let s = reqURL?.scheme?.lowercased(), s == "http" || s == "https" else { return nil }
            return reqURL?.absoluteString
        }()
        let record = AegisDownloadRecord(
            id: id, filename: dst.lastPathComponent, destinationPath: dst.path, sourceURL: srcString,
            sourceHost: Self.resolveSourceHost(url: reqURL, fallback: sourceHostFallbacks[key]),
            totalBytes: expected, receivedBytes: 0, status: .inProgress,
            errorMessage: nil, startedAt: Date(), finishedAt: nil
        )
        items.insert(record, at: 0)
        if items.count > 100 { items.removeLast(items.count - 100) }
        observeProgress(for: download, id: id)
        if !isPrivate { scheduleSave() }
        completionHandler(dst)
    }

    func downloadDidFinish(_ download: WKDownload) {
        let key = ObjectIdentifier(download), recID = recordIDs[key], isPrivate = privateDownloadFlags[key] == true
        if let dst = destinations[key] {
            Self.quarantine(dst, source: isPrivate ? nil : download.originalRequest?.url)
            if !isPrivate { DistributedNotificationCenter.default().post(name: .init("com.apple.DownloadFileFinished"), object: dst.path) }
            hosts[key]?.value?.presentToast("已下载「\(dst.lastPathComponent)」", fileURL: dst)
            let actualSize = (try? FileManager.default.attributesOfItem(atPath: dst.path)[.size] as? NSNumber)?.int64Value
            if let recID, let idx = items.firstIndex(where: { $0.id == recID }) {
                items[idx].status = .completed; items[idx].finishedAt = Date(); missingFileIDs.remove(recID)
                if let actualSize, actualSize > 0 { items[idx].totalBytes = actualSize; items[idx].receivedBytes = actualSize }
            }
            if !isPrivate { hasUnreadCompletion = true }
        }
        cleanupDownload(id: recID, key: key)
        if !isPrivate { scheduleSave() }
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        let key = ObjectIdentifier(download), recID = recordIDs[key], isPrivate = privateDownloadFlags[key] == true
        let ns = error as NSError, isCancel = ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCancelled
        if let recID, let idx = items.firstIndex(where: { $0.id == recID }), items[idx].status == .inProgress {
            items[idx].status = isCancel ? .cancelled : .failed
            items[idx].finishedAt = Date()
            items[idx].errorMessage = isCancel ? "已取消" : error.localizedDescription
        }
        if !isCancel { hosts[key]?.value?.presentToast("下载失败：\(error.localizedDescription)", fileURL: nil) }
        cleanupDownload(id: recID, key: key)
        if !isPrivate { scheduleSave() }
    }

    static func formatBytes(_ bytes: Int64) -> String { bytes > 0 ? byteFormatter.string(fromByteCount: bytes) : "—" }
}
