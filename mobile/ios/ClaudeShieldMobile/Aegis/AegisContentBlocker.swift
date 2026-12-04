import Foundation
import WebKit

/// Native C++ WebKit content blocker (`WKContentRuleList`) for iOS 17+ Aegis.
/// Blocks Anthropic telemetry beacons, third-party session-replay trackers, and remote
/// localhost/RFC1918/IPv6-ULA port-scanning with zero JavaScript injection.
public enum AegisContentBlocker {
    public static let identifier = "com.local.claude.shield.mobile.aegis.rules.v2"
    private static let obsoleteIdentifiers = ["com.local.claude.shield.mobile.aegis.rules.v1"]

    /// Patterns without `|` disjunctions or `{n}` repetition quantifiers (WebKit DFA constraint).
    private static let localScanPrefixes: [String] = [
        "^[^:]+://([^/@]+@)?localhost[:/]",
        "^[^:]+://([^/@]+@)?localhost$",
        "^[^:]+://([^/@]+@)?[^/]+\\.localhost[:/]",
        "^[^:]+://([^/@]+@)?[^/]+\\.local[:/]",
        "^[^:]+://([^/@]+@)?127\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?0\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?\\[::1\\]",
        "^[^:]+://([^/@]+@)?\\[::\\]",
        "^[^:]+://([^/@]+@)?\\[fe80:",
        "^[^:]+://([^/@]+@)?\\[fc[0-9a-f][0-9a-f]:",
        "^[^:]+://([^/@]+@)?\\[fd[0-9a-f][0-9a-f]:",
        "^[^:]+://([^/@]+@)?10\\.[0-9]+\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.6[4-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.[7-9][0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.1[0-1][0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?100\\.12[0-7]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?192\\.168\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?169\\.254\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?172\\.1[6-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?172\\.2[0-9]\\.[0-9]+\\.[0-9]+",
        "^[^:]+://([^/@]+@)?172\\.3[0-1]\\.[0-9]+\\.[0-9]+",
    ]

    private static let localTopWhitelist: [String] = [
        "^https?://localhost[:/]",
        "^https?://localhost$",
        "^https?://127\\.0\\.0\\.1[:/]",
        "^https?://127\\.0\\.0\\.1$",
    ]

    public static let blockedTelemetryDomains: [String] = [
        "statsig.anthropic.com",
        "telemetry.anthropic.com",
        "statsig.com",
        "statsigapi.net",
        "growthbook.io",
        "sentry.io",
        "o1158394.ingest.sentry.io",
        "browser-intake-datadoghq.com",
    ]

    private static let thirdPartyTrackers: [String] = [
        "datadoghq.com",
        "segment.io",
        "segment.com",
        "amplitude.com",
        "mixpanel.com",
        "hotjar.com",
        "fullstory.com",
        "logrocket.io",
        "statsigapi.net",
        "posthog.com",
        "clarity.ms",
        "googletagmanager.com",
        "google-analytics.com",
    ]

    public static let encodedRulesJSON: String = {
        var rules: [[String: Any]] = []
        let subresourceTypes = [
            "image", "style-sheet", "script", "font", "raw", "svg-document",
            "media", "popup", "ping", "fetch", "websocket", "other",
        ]

        for pattern in localScanPrefixes {
            rules.append([
                "trigger": [
                    "url-filter": pattern,
                    "resource-type": subresourceTypes,
                    "unless-top-url": localTopWhitelist,
                ],
                "action": ["type": "block"],
            ])
            rules.append([
                "trigger": [
                    "url-filter": pattern,
                    "resource-type": ["document"],
                    "load-context": ["child-frame"],
                    "unless-top-url": localTopWhitelist,
                ],
                "action": ["type": "block"],
            ])
        }

        // O(1) WebKit C++ if-domain rules for Anthropic telemetry & crash beacons.
        rules.append([
            "trigger": [
                "url-filter": ".*",
                "if-domain": blockedTelemetryDomains.map { "*\($0)" },
            ],
            "action": ["type": "block"],
        ])

        // O(1) third-party session-replay and analytics trackers.
        rules.append([
            "trigger": [
                "url-filter": ".*",
                "if-domain": thirdPartyTrackers.map { "*\($0)" },
                "load-type": ["third-party"],
            ],
            "action": ["type": "block"],
        ])

        guard let data = try? JSONSerialization.data(withJSONObject: rules, options: []),
              let json = String(data: data, encoding: .utf8) else {
            return "[]"
        }
        return json
    }()

    @MainActor
    public static func loadOrCompileRuleList() async -> WKContentRuleList? {
        guard let store = WKContentRuleListStore.default() else {
            return nil
        }
        if let cached = try? await store.contentRuleList(forIdentifier: identifier) {
            return cached
        }
        let compiled = try? await store.compileContentRuleList(
            forIdentifier: identifier,
            encodedContentRuleList: encodedRulesJSON
        )
        if compiled != nil {
            for old in obsoleteIdentifiers {
                try? await store.removeContentRuleList(forIdentifier: old)
            }
        }
        return compiled
    }
}
