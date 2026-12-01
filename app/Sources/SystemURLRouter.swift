import Cocoa

// MARK: - System URL Router (Intercepts Claude Desktop & System OAuth -> Aegis)
//
// `Aegis.app` deliberately declares NO URL types so random links never enter the isolated
// Claude identity. Instead, `Claude Shield.app` (LSUIElement, always resident in the menu bar)
// acts as a transparent system http(s) router when enabled:
//   - Claude / Anthropic login & OAuth URLs -> `RustCoreBridge.handleOAuthURL` (Aegis or clipboard)
//   - All other URLs -> forwarded immediately (<5ms) to the user's saved daily browser

enum SystemURLRouter {
    static let shieldBundleID = "com.local.claude.shield"
    static let aegisBundleID = "com.local.claude.shield.aegis"

    private static let fallbackBrowserBundleIDs = [
        "com.apple.Safari",
        "com.google.Chrome",
        "company.thebrowser.Browser",
        "com.microsoft.edgemac",
        "org.mozilla.firefox",
        "com.brave.Browser",
    ]

    private static var previousBrowserFile: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/previous_default_browser")
    }

    private static let embeddedURLHostRegex = try? NSRegularExpression(
        pattern: #"https?://([a-zA-Z0-9.-]+)"#,
        options: [.caseInsensitive]
    )

    static func isClaudeURL(_ url: URL) -> Bool {
        isClaudeURL(url, depth: 0)
    }

    private static func isClaudeURL(_ url: URL, depth: Int) -> Bool {
        guard depth <= 3,
              let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else {
            return false
        }
        let host = (url.host ?? "").trimmingCharacters(in: CharacterSet(charactersIn: ".")).lowercased()
        if isClaudeHost(host) {
            return true
        }
        // Only inspect known SSO/OAuth IdPs when a query/fragment redirect (including nested
        // Google ServiceLogin -> oauth2/auth -> redirect_uri=claude.ai chains) targets a Claude host.
        guard isKnownOAuthIdPHost(host) else {
            return false
        }
        if let components = URLComponents(url: url, resolvingAgainstBaseURL: false) {
            if let items = components.queryItems {
                for item in items {
                    guard let rawVal = item.value, !rawVal.isEmpty else { continue }
                    if valueTargetsClaude(rawVal, depth: depth) {
                        return true
                    }
                }
            }
            if let frag = components.fragment, !frag.isEmpty, valueTargetsClaude(frag, depth: depth) {
                return true
            }
        }
        return false
    }

    private static func valueTargetsClaude(_ rawVal: String, depth: Int) -> Bool {
        // Note: URLComponents.queryItems already percent-decodes once. Try rawVal BEFORE decoding
        // a second time so nested URLs with `%20` (e.g. `scope=openid%20email`) don't break URL(string:).
        var variants: [String] = [rawVal]
        if let once = rawVal.removingPercentEncoding, once != rawVal {
            variants.append(once)
            if let twice = once.removingPercentEncoding, twice != once {
                variants.append(twice)
            }
        }
        for candidate in variants {
            if containsEmbeddedClaudeHost(in: candidate) {
                return true
            }
            if let nested = parseNestedURL(candidate) {
                if let targetHost = nested.host?.trimmingCharacters(in: CharacterSet(charactersIn: ".")).lowercased(),
                   isClaudeHost(targetHost) {
                    return true
                }
                if depth < 3 && isClaudeURL(nested, depth: depth + 1) {
                    return true
                }
            }
        }
        return false
    }

    private static func parseNestedURL(_ raw: String) -> URL? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let direct = URL(string: trimmed) { return direct }
        let escaped = trimmed.replacingOccurrences(of: " ", with: "%20")
        return URL(string: escaped)
    }

    private static func containsEmbeddedClaudeHost(in text: String) -> Bool {
        guard let regex = embeddedURLHostRegex else { return false }
        let range = NSRange(text.startIndex..<text.endIndex, in: text)
        for match in regex.matches(in: text, options: [], range: range) {
            guard match.numberOfRanges > 1,
                  let r = Range(match.range(at: 1), in: text) else { continue }
            let host = String(text[r]).trimmingCharacters(in: CharacterSet(charactersIn: ".")).lowercased()
            if isClaudeHost(host) {
                return true
            }
        }
        return false
    }

    static func isClaudeHost(_ host: String) -> Bool {
        host == "claude.ai" || host.hasSuffix(".claude.ai")
            || host == "anthropic.com" || host.hasSuffix(".anthropic.com")
            || host == "claude.com" || host.hasSuffix(".claude.com")
    }

    static func isKnownOAuthIdPHost(_ host: String) -> Bool {
        host == "accounts.google.com"
            || host == "accounts.youtube.com"
            || host == "appleid.apple.com"
            || host == "login.microsoftonline.com"
            || host == "login.live.com"
            || host == "auth0.com" || host.hasSuffix(".auth0.com")
            || host == "okta.com" || host.hasSuffix(".okta.com")
            || host == "workos.com" || host.hasSuffix(".workos.com")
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
        let dir = previousBrowserFile.deletingLastPathComponent()
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try? (bid + "\n").write(to: previousBrowserFile, atomically: true, encoding: .utf8)
    }

    static func dailyBrowserDisplayName() -> String {
        guard let url = resolveDailyBrowserURL() else { return "日常浏览器" }
        if let bundle = Bundle(url: url),
           let display = (bundle.localizedInfoDictionary?["CFBundleDisplayName"] as? String)
            ?? (bundle.infoDictionary?["CFBundleDisplayName"] as? String)
            ?? (bundle.infoDictionary?["CFBundleName"] as? String),
           !display.isEmpty {
            return display
        }
        let name = FileManager.default.displayName(atPath: url.path)
        return name.hasSuffix(".app") ? String(name.dropLast(4)) : name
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
            // macOS 13+ applies both `http` and `https` once the user confirms the single default-browser sheet;
            // chaining a second `"https"` call while the first dialog is pending causes duplicate system sheets.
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

    static func restorePreviousDefaultBrowser() {
        guard let target = resolveDailyBrowserURL() else { return }
        let sem = DispatchSemaphore(value: 0)
        NSWorkspace.shared.setDefaultApplication(at: target, toOpenURLsWithScheme: "http") { _ in
            NSWorkspace.shared.setDefaultApplication(at: target, toOpenURLsWithScheme: "https") { _ in
                sem.signal()
            }
        }
        _ = sem.wait(timeout: .now() + 2.0)
    }

    static func handleIncomingURLs(_ urls: [URL], onClaudeRouted: (() -> Void)? = nil) {
        var claudeURLs: [URL] = []
        var passthroughURLs: [URL] = []

        for url in urls {
            guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else {
                continue
            }
            if isClaudeURL(url) {
                claudeURLs.append(url)
            } else {
                passthroughURLs.append(url)
            }
        }

        if !passthroughURLs.isEmpty, let browser = resolveDailyBrowserURL() {
            let config = NSWorkspace.OpenConfiguration()
            config.activates = true
            NSWorkspace.shared.open(passthroughURLs, withApplicationAt: browser, configuration: config)
        }

        if !claudeURLs.isEmpty {
            Task.detached(priority: .userInitiated) {
                for url in claudeURLs {
                    _ = RustCoreBridge.handleOAuthURL(url.absoluteString)
                }
                if let onClaudeRouted {
                    await MainActor.run { onClaudeRouted() }
                }
            }
        }
    }

    private static func resolveDailyBrowserURL() -> URL? {
        if let saved = try? String(contentsOf: previousBrowserFile, encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !saved.isEmpty,
           saved != shieldBundleID,
           saved != aegisBundleID,
           let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: saved) {
            return url
        }
        for bid in fallbackBrowserBundleIDs {
            if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bid) {
                return url
            }
        }
        return nil
    }
}
