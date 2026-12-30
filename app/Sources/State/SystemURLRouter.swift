import Cocoa
import os

enum SystemURLRouter {
    static let shieldBundleID = "com.local.claude.shield"
    static let aegisBundleID = "com.local.claude.shield.aegis"
    static let claudeDesktopBundleID = "com.anthropic.claudefordesktop"

    enum URLRouteTarget: Equatable {
        case claudeOAuth
        case explicitAegis
        case dailyBrowser
    }

    struct URLRoutingContext {
        let isDefaultBrowser: Bool
        let dailyBrowserBundleID: String?
        let senderBundleID: String?
        let optionKeyHeld: Bool
    }

    private static let fallbackBrowserBundleIDs = [
        "com.apple.Safari",
        "com.google.Chrome",
        "company.thebrowser.Browser",
        "com.microsoft.edgemac",
        "org.mozilla.firefox",
        "com.brave.Browser",
        "com.operasoftware.Opera",
        "com.vivaldi.Vivaldi",
        "app.zen-browser.zen",
        "org.chromium.Chromium",
        "com.kagi.kagimacOS",
    ]

    private static let knownWebBrowserBundleIDs: Set<String> = Set(fallbackBrowserBundleIDs)

    private static let oauthRedirectQueryKeys: Set<String> = [
        "redirect_uri", "redirect", "redir", "continue", "return_to", "returnurl",
        "next", "url", "callback", "target", "goto", "service", "surl", "state",
    ]

    private static var previousBrowserFile: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/previous_default_browser")
    }

    private static func normalizedHost(_ raw: String?) -> String {
        var h = (raw ?? "").trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        while h.hasSuffix(".") { h.removeLast() }
        return h
    }

    static func isClaudeURL(_ url: URL) -> Bool {
        isClaudeURL(url, depth: 0)
    }

    private static func isClaudeURL(_ url: URL, depth: Int) -> Bool {
        guard depth <= 3,
              let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              url.user == nil, url.password == nil else {
            return false
        }
        let host = normalizedHost(url.host)
        guard !host.isEmpty else { return false }
        if isClaudeHost(host) {
            return true
        }
        guard isKnownOAuthIdPHost(host) else {
            return false
        }
        guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              let items = components.queryItems else {
            return false
        }
        for item in items {
            let key = item.name.lowercased()
            guard oauthRedirectQueryKeys.contains(key),
                  let rawVal = item.value, !rawVal.isEmpty else { continue }
            if valueTargetsClaude(rawVal, depth: depth) {
                return true
            }
        }
        return false
    }

    private static func valueTargetsClaude(_ rawVal: String, depth: Int) -> Bool {
        var variants: [String] = [rawVal]
        if let once = rawVal.removingPercentEncoding, once != rawVal {
            variants.append(once)
            if let twice = once.removingPercentEncoding, twice != once {
                variants.append(twice)
            }
        }
        for candidate in variants {
            guard let nested = parseNestedURL(candidate),
                  let comps = URLComponents(url: nested, resolvingAgainstBaseURL: false),
                  let scheme = comps.scheme?.lowercased(), scheme == "http" || scheme == "https",
                  comps.user == nil, comps.password == nil else {
                continue
            }
            let targetHost = normalizedHost(comps.host)
            if !targetHost.isEmpty && isClaudeHost(targetHost) {
                return true
            }
            if depth < 3 && isClaudeURL(nested, depth: depth + 1) {
                return true
            }
        }
        return false
    }

    private static func parseNestedURL(_ raw: String) -> URL? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let direct = URL(string: trimmed) { return direct }
        return URL(string: trimmed.replacingOccurrences(of: " ", with: "%20"))
    }

    static func isClaudeHost(_ host: String) -> Bool {
        host == "claude.ai" || host.hasSuffix(".claude.ai")
            || host == "anthropic.com" || host.hasSuffix(".anthropic.com")
            || host == "claude.com" || host.hasSuffix(".claude.com")
            || host == "clau.de" || host.hasSuffix(".clau.de")
    }

    static func isKnownOAuthIdPHost(_ host: String) -> Bool {
        host == "accounts.google.com"
            || host == "appleid.apple.com"
            || host == "login.microsoftonline.com"
            || host == "login.live.com"
            || host == "auth.anthropic.com"
    }

    static func isDefaultForHTTPS() -> Bool {
        guard let probe = URL(string: "https://example.com"),
              let appURL = NSWorkspace.shared.urlForApplication(toOpen: probe),
              let bid = Bundle(url: appURL)?.bundleIdentifier else {
            return false
        }
        return bid == shieldBundleID
    }

    static func snapshotCurrentDailyBrowserIfNeeded() {
        guard let probe = URL(string: "https://example.com"),
              let appURL = NSWorkspace.shared.urlForApplication(toOpen: probe),
              let bid = Bundle(url: appURL)?.bundleIdentifier,
              bid != shieldBundleID,
              bid != aegisBundleID else {
            return
        }
        let content = bid + "\n"
        if let existing = try? String(contentsOf: previousBrowserFile, encoding: .utf8), existing == content {
            return
        }
        let dir = previousBrowserFile.deletingLastPathComponent()
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try? content.write(to: previousBrowserFile, atomically: true, encoding: .utf8)
        try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: previousBrowserFile.path)
    }

    static func openDefaultBrowserSettings() {
        let candidates = [
            "x-apple.systempreferences:com.apple.Desktop-Settings.extension",
            "x-apple.systempreferences:com.apple.preference.general"
        ]
        for raw in candidates {
            if let url = URL(string: raw), NSWorkspace.shared.open(url) {
                return
            }
        }
    }

    static func registerAsDefaultRouterIfNeeded(activateApp: Bool = false, completion: ((Bool) -> Void)? = nil) {
        let appURL = Bundle.main.bundleURL
        guard appURL.pathExtension == "app" else {
            DispatchQueue.main.async { completion?(false) }
            return
        }
        snapshotCurrentDailyBrowserIfNeeded()
        if isDefaultForHTTPS() {
            DispatchQueue.main.async { completion?(true) }
            return
        }
        let performRegistration = {
            if activateApp {
                NSApp.activate(ignoringOtherApps: true)
            }
            // macOS 13+ applies both http/https from a single "http" prompt.
            NSWorkspace.shared.setDefaultApplication(at: appURL, toOpenURLsWithScheme: "http") { _ in
                DispatchQueue.main.async { completion?(isDefaultForHTTPS()) }
            }
        }
        if Thread.isMainThread {
            performRegistration()
        } else {
            DispatchQueue.main.async(execute: performRegistration)
        }
    }

    static func restorePreviousDefaultBrowser() async {
        guard let target = resolveDailyBrowserURL() else { return }
        guard isDefaultForHTTPS() else { return }
        await withCheckedContinuation { (cont: CheckedContinuation<Void, Never>) in
            let done = OSAllocatedUnfairLock(initialState: false)
            let finish: @Sendable () -> Void = {
                let first = done.withLock { flag -> Bool in
                    if flag { return false }
                    flag = true
                    return true
                }
                if first { cont.resume() }
            }
            DispatchQueue.main.async {
                NSApp.activate(ignoringOtherApps: true)
                // macOS 13+ updates both http and https from a single "http" confirmation sheet.
                NSWorkspace.shared.setDefaultApplication(at: target, toOpenURLsWithScheme: "http") { _ in
                    finish()
                }
            }
            DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + 15.0) {
                finish()
            }
        }
    }

    static func isHTTPURL(_ url: URL) -> Bool {
        guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              url.user == nil, url.password == nil,
              let host = url.host, !host.isEmpty else {
            return false
        }
        return true
    }

    static func isKnownWebBrowser(bundleID: String?, dailyBrowserBundleID: String?) -> Bool {
        guard let bid = bundleID?.trimmingCharacters(in: .whitespacesAndNewlines),
              !bid.isEmpty,
              bid != shieldBundleID,
              bid != aegisBundleID else {
            return false
        }
        if let daily = dailyBrowserBundleID, !daily.isEmpty, bid == daily {
            return true
        }
        return knownWebBrowserBundleIDs.contains(bid)
    }

    static func isClaudeDesktop(bundleID: String?) -> Bool {
        guard let bid = bundleID?.trimmingCharacters(in: .whitespacesAndNewlines), !bid.isEmpty else {
            return false
        }
        return bid == claudeDesktopBundleID || bid.hasPrefix(claudeDesktopBundleID + ".")
    }

    static func routeTarget(for url: URL, context: URLRoutingContext) -> URLRouteTarget {
        if !context.isDefaultBrowser
            || context.optionKeyHeld
            || isKnownWebBrowser(bundleID: context.senderBundleID, dailyBrowserBundleID: context.dailyBrowserBundleID) {
            return .explicitAegis
        }
        if isClaudeURL(url) {
            return .claudeOAuth
        }
        if isClaudeDesktop(bundleID: context.senderBundleID) {
            return .explicitAegis
        }
        return .dailyBrowser
    }

    private static let systemEventBrokerBundleIDs: Set<String> = [
        shieldBundleID,
        "com.apple.dock",
        "com.apple.CoreServicesUIAgent",
        "com.apple.SystemUIServer",
    ]

    static func currentIncomingSenderBundleID() -> String? {
        let selfPID = ProcessInfo.processInfo.processIdentifier
        if let ae = NSAppleEventManager.shared().currentAppleEvent,
           let pidDesc = ae.attributeDescriptor(forKeyword: AEKeyword(keySenderPIDAttr)),
           pidDesc.int32Value > 0,
           pidDesc.int32Value != selfPID,
           let bid = NSRunningApplication(processIdentifier: pidDesc.int32Value)?.bundleIdentifier,
           !bid.isEmpty,
           !systemEventBrokerBundleIDs.contains(bid) {
            return bid
        }
        // Only fall back to frontmost app for Claude Desktop; never escalate arbitrary background links to Aegis.
        if let front = NSWorkspace.shared.frontmostApplication?.bundleIdentifier, isClaudeDesktop(bundleID: front) {
            return front
        }
        return nil
    }

    static func extractHTTPURLs(from pasteboard: NSPasteboard, limit: Int = 5) -> [URL] {
        var found: [URL] = []
        var seen: Set<String> = []
        let appendIfValid: (URL) -> Void = { url in
            guard found.count < limit, isHTTPURL(url), seen.insert(url.absoluteString).inserted else { return }
            found.append(url)
        }

        for item in pasteboard.pasteboardItems ?? [] {
            if let raw = item.string(forType: .URL)?.trimmingCharacters(in: .whitespacesAndNewlines),
               let url = URL(string: raw) {
                appendIfValid(url)
            }
        }
        if !found.isEmpty { return found }

        if let rtfData = pasteboard.data(forType: .rtf),
           let attributed = NSAttributedString(rtf: rtfData, documentAttributes: nil) {
            let fullRange = NSRange(location: 0, length: attributed.length)
            attributed.enumerateAttribute(.link, in: fullRange, options: []) { value, _, stop in
                if let url = value as? URL {
                    appendIfValid(url)
                } else if let raw = value as? String, let url = URL(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)) {
                    appendIfValid(url)
                }
                if found.count >= limit { stop.pointee = true }
            }
        }
        if !found.isEmpty { return found }

        if let text = pasteboard.string(forType: .string) {
            return extractHTTPURLs(fromText: text, limit: limit)
        }
        return []
    }

    static func extractHTTPURLs(fromText text: String, limit: Int = 5) -> [URL] {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return [] }
        if !trimmed.contains(where: { $0.isWhitespace }),
           let direct = URL(string: trimmed),
           isHTTPURL(direct) {
            return [direct]
        }
        guard let detector = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue) else {
            return []
        }
        var found: [URL] = []
        var seen: Set<String> = []
        let range = NSRange(trimmed.startIndex..<trimmed.endIndex, in: trimmed)
        for match in detector.matches(in: trimmed, options: [], range: range) {
            guard let url = match.url, isHTTPURL(url), seen.insert(url.absoluteString).inserted else { continue }
            found.append(url)
            if found.count >= limit { break }
        }
        return found
    }

    static func openInAegisExplicitly(
        _ urls: [URL],
        onRouted: (() -> Void)? = nil,
        onBlocked: ((String) -> Void)? = nil
    ) {
        let valid = urls.filter(isHTTPURL)
        guard !valid.isEmpty else { return }
        Task.detached(priority: .userInitiated) {
            var anyOpened = false
            var firstError: String?
            for url in valid {
                let outcome = RustCoreBridge.openAegis(url: url.absoluteString)
                if outcome?.ok == true {
                    anyOpened = true
                } else if firstError == nil {
                    firstError = outcome?.message ?? "无法在 Aegis 中打开链接"
                }
            }
            let opened = anyOpened
            let blockedMessage = firstError
            await MainActor.run {
                if opened { onRouted?() }
                if let err = blockedMessage, !opened { onBlocked?(err) }
            }
        }
    }

    static func handleIncomingURLs(
        _ urls: [URL],
        onClaudeRouted: (() -> Void)? = nil,
        onAegisBlocked: ((String) -> Void)? = nil
    ) {
        let daily = resolveDailyBrowser()
        let context = URLRoutingContext(
            isDefaultBrowser: isDefaultForHTTPS(),
            dailyBrowserBundleID: daily?.bundleID,
            senderBundleID: currentIncomingSenderBundleID(),
            optionKeyHeld: NSEvent.modifierFlags.contains(.option)
        )

        var claudeURLs: [URL] = []
        var explicitAegisURLs: [URL] = []
        var passthroughURLs: [URL] = []

        for url in urls where isHTTPURL(url) {
            switch routeTarget(for: url, context: context) {
            case .claudeOAuth:
                claudeURLs.append(url)
            case .explicitAegis:
                explicitAegisURLs.append(url)
            case .dailyBrowser:
                passthroughURLs.append(url)
            }
        }

        if !passthroughURLs.isEmpty, let browser = daily?.url {
            let config = NSWorkspace.OpenConfiguration()
            config.activates = true
            NSWorkspace.shared.open(passthroughURLs, withApplicationAt: browser, configuration: config)
        }

        if !explicitAegisURLs.isEmpty {
            openInAegisExplicitly(explicitAegisURLs, onRouted: onClaudeRouted, onBlocked: onAegisBlocked)
        }

        if !claudeURLs.isEmpty {
            Task.detached(priority: .userInitiated) {
                var anyOK = false
                var firstErr: String?
                for url in claudeURLs {
                    let outcome = RustCoreBridge.handleOAuthURL(url.absoluteString)
                    if outcome?.ok == true {
                        anyOK = true
                    } else if firstErr == nil {
                        firstErr = outcome?.message ?? "无法通过 Aegis 打开 Claude 登录链接"
                    }
                }
                let routed = anyOK
                let errMsg = firstErr
                await MainActor.run {
                    if routed { onClaudeRouted?() }
                    if let errMsg, !routed { onAegisBlocked?(errMsg) }
                }
            }
        }
    }

    private static func resolveDailyBrowserURL() -> URL? {
        resolveDailyBrowser()?.url
    }

    private static func isValidBrowserApp(_ appURL: URL, bundleID: String) -> Bool {
        guard bundleID != shieldBundleID, bundleID != aegisBundleID,
              bundleID.range(of: #"^[A-Za-z0-9._-]{3,128}$"#, options: .regularExpression) != nil,
              let bundle = Bundle(url: appURL),
              bundle.bundleIdentifier == bundleID else {
            return false
        }
        if knownWebBrowserBundleIDs.contains(bundleID) { return true }
        guard let urlTypes = bundle.object(forInfoDictionaryKey: "CFBundleURLTypes") as? [[String: Any]] else {
            return false
        }
        return urlTypes.contains { dict in
            let schemes = (dict["CFBundleURLSchemes"] as? [String] ?? []).map { $0.lowercased() }
            return schemes.contains("https")
        }
    }

    private static func resolveDailyBrowser() -> (bundleID: String, url: URL)? {
        if let saved = try? String(contentsOf: previousBrowserFile, encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !saved.isEmpty,
           let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: saved),
           isValidBrowserApp(url, bundleID: saved) {
            return (saved, url)
        }
        for bid in fallbackBrowserBundleIDs {
            if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bid) {
                return (bid, url)
            }
        }
        return nil
    }
}
