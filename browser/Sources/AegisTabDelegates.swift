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
        if navigationAction.shouldPerformDownload {
            decisionHandler(.download, preferences)
            return
        }
        guard let target = navigationAction.request.url,
              let scheme = target.scheme?.lowercased() else {
            decisionHandler(.cancel, preferences)
            return
        }
        if !Self.inlineSchemes.contains(scheme) {
            // Never silently hand off; only explicit user clicks on known schemes leave Aegis.
            if Self.externalSchemes.contains(scheme), navigationAction.navigationType == .linkActivated {
                NSWorkspace.shared.open(target)
            }
            decisionHandler(.cancel, preferences)
            return
        }
        let isMainFrame = navigationAction.targetFrame?.isMainFrame ?? false
        if isMainFrame,
           navigationAction.navigationType == .linkActivated,
           navigationAction.modifierFlags.contains(.command) {
            host?.openTab(url: target, select: navigationAction.modifierFlags.contains(.shift), after: self)
            decisionHandler(.cancel, preferences)
            return
        }
        decisionHandler(.allow, preferences)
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
        let isNetwork = ns.domain == NSURLErrorDomain && networkCodes.contains(ns.code)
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
        webView.reload()
    }

    // MARK: Popups (window.open / target=_blank keep `opener` → OAuth popups work)

    func webView(
        _ webView: WKWebView,
        createWebViewWith configuration: WKWebViewConfiguration,
        for navigationAction: WKNavigationAction,
        windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        host?.adoptPopup(configuration: configuration, opener: self)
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
    static let shared = AegisDownloads()
    private var hosts: [ObjectIdentifier: AegisTabHost] = [:]
    private var destinations: [ObjectIdentifier: URL] = [:]

    func track(_ download: WKDownload, host: AegisTabHost?) {
        download.delegate = self
        if let host { hosts[ObjectIdentifier(download)] = host }
    }

    private func uniqueDestination(for suggested: String) -> URL {
        let fm = FileManager.default
        let dir = fm.urls(for: .downloadsDirectory, in: .userDomainMask).first
            ?? fm.homeDirectoryForCurrentUser.appendingPathComponent("Downloads")
        let safe = suggested.replacingOccurrences(of: "/", with: "-").trimmingCharacters(in: .whitespaces)
        let name = safe.isEmpty ? "download" : safe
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
            DistributedNotificationCenter.default().post(name: .init("com.apple.DownloadFileFinished"), object: dst.path)
            hosts[key]?.presentToast("已下载「\(dst.lastPathComponent)」", fileURL: dst)
        }
        hosts[key] = nil
        destinations[key] = nil
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        let key = ObjectIdentifier(download)
        hosts[key]?.presentToast("下载失败：\(error.localizedDescription)", fileURL: nil)
        hosts[key] = nil
        destinations[key] = nil
    }
}
