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

    private static let oauthRedirectParams: Set<String> = [
        "redirect_uri", "continue", "return_to", "next", "state_url", "callback"
    ]

    static func isClaudeURL(_ url: URL) -> Bool {
        isClaudeURL(url, depth: 0)
    }

    private static func isClaudeURL(_ url: URL, depth: Int) -> Bool {
        guard depth <= 2,
              let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else {
            return false
        }
        let host = (url.host ?? "").trimmingCharacters(in: CharacterSet(charactersIn: ".")).lowercased()
        if isClaudeHost(host) {
            return true
        }
        // Only intercept known SSO/OAuth IdPs when a structured redirect parameter (up to 2 hops,
        // e.g. Google ServiceLogin?continue=oauth2?redirect_uri=claude.ai) targets a Claude host.
        guard isKnownOAuthIdPHost(host),
              let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              let items = components.queryItems else {
            return false
        }
        for item in items where oauthRedirectParams.contains(item.name.lowercased()) {
            guard let rawVal = item.value, !rawVal.isEmpty else { continue }
            let decoded = rawVal.removingPercentEncoding ?? rawVal
            if let nested = URL(string: decoded) {
                if let targetHost = nested.host?.trimmingCharacters(in: CharacterSet(charactersIn: ".")).lowercased(),
                   isClaudeHost(targetHost) {
                    return true
                }
                if depth < 2 && isClaudeURL(nested, depth: depth + 1) {
                    return true
                }
            }
        }
        return false
    }

    private static func isClaudeHost(_ host: String) -> Bool {
        host == "claude.ai" || host.hasSuffix(".claude.ai")
            || host == "anthropic.com" || host.hasSuffix(".anthropic.com")
            || host == "claude.com" || host.hasSuffix(".claude.com")
    }

    private static func isKnownOAuthIdPHost(_ host: String) -> Bool {
        host == "accounts.google.com"
            || host == "appleid.apple.com"
            || host == "login.microsoftonline.com"
            || host == "login.live.com"
            || host == "auth0.com" || host.hasSuffix(".auth0.com")
            || host.hasSuffix(".okta.com")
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

    static func registerAsDefaultRouterIfNeeded() {
        let appURL = Bundle.main.bundleURL
        guard appURL.pathExtension == "app" else { return }
        snapshotCurrentDailyBrowserIfNeeded()
        guard !isDefaultForHTTPS() else { return }

        NSWorkspace.shared.setDefaultApplication(at: appURL, toOpenURLsWithScheme: "http") { _ in
            NSWorkspace.shared.setDefaultApplication(at: appURL, toOpenURLsWithScheme: "https") { _ in }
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
