import Foundation

/// Display language for Aegis browser UI chrome ONLY.
/// Never alters WebKit's pinned `Accept-Language: en-US,en;q=0.9`, `AppleLanguages`, or `AppleLocale`.
public enum AegisMobileUILanguage: String, CaseIterable, Identifiable, Sendable {
    case zhCN = "zh-CN"
    case en = "en"

    public var id: String { rawValue }

    public var displayLabel: String {
        switch self {
        case .zhCN: return "简体中文"
        case .en: return "English"
        }
    }

    public static func from(raw: String?) -> Self {
        guard let raw = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            return .zhCN
        }
        if let exact = Self(rawValue: raw) {
            return exact
        }
        let lower = raw.lowercased()
        if lower == "en" || lower.hasPrefix("en-") || lower.hasPrefix("en_") {
            return .en
        }
        return .zhCN
    }
}

/// Default search engine for non-URL omnibox queries in iOS Aegis.
public enum AegisMobileSearchEngine: String, CaseIterable, Identifiable, Sendable {
    case google
    case bing
    case perplexity

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .google: return "Google"
        case .bing: return "Bing"
        case .perplexity: return "Perplexity"
        }
    }

    public var iconName: String {
        switch self {
        case .google: return "magnifyingglass"
        case .bing: return "globe"
        case .perplexity: return "sparkles"
        }
    }

    public func subtitle(for lang: AegisMobileUILanguage) -> String {
        switch (self, lang) {
        case (.google, .zhCN): return "通用网页搜索 · 默认推荐"
        case (.google, .en): return "General web search · Recommended"
        case (.bing, .zhCN): return "微软必应网页搜索"
        case (.bing, .en): return "Microsoft Bing web search"
        case (.perplexity, .zhCN): return "AI 联网问答与引用检索"
        case (.perplexity, .en): return "AI-powered web search with citations"
        }
    }

    public func searchURL(for query: String) -> URL? {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let base: String
        switch self {
        case .google:
            base = "https://www.google.com/search"
        case .bing:
            base = "https://www.bing.com/search"
        case .perplexity:
            base = "https://www.perplexity.ai/search"
        }
        var comps = URLComponents(string: base)
        comps?.queryItems = [URLQueryItem(name: "q", value: trimmed)]
        return comps?.url
    }

    public static func from(raw: String?) -> Self {
        guard let raw = raw?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(),
              let match = Self(rawValue: raw) else {
            return .google
        }
        return match
    }
}

/// Built-in default home page presets for iOS Aegis.
public enum AegisMobileHomePreset: String, CaseIterable, Identifiable, Sendable {
    case claude
    case console
    case docs

    public var id: String { rawValue }

    public var url: URL {
        switch self {
        case .claude:
            return URL(string: "https://claude.ai/")!
        case .console:
            return URL(string: "https://console.anthropic.com/")!
        case .docs:
            return URL(string: "https://docs.claude.com/")!
        }
    }

    public var iconName: String {
        switch self {
        case .claude: return "sparkle"
        case .console: return "terminal"
        case .docs: return "book"
        }
    }

    public func label(for lang: AegisMobileUILanguage) -> String {
        switch (self, lang) {
        case (.claude, .zhCN): return "Claude"
        case (.claude, .en): return "Claude"
        case (.console, .zhCN): return "Console 控制台"
        case (.console, .en): return "Console"
        case (.docs, .zhCN): return "Claude 文档"
        case (.docs, .en): return "Docs"
        }
    }

    public static func from(raw: String?) -> Self {
        guard let raw = raw?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(),
              let match = Self(rawValue: raw) else {
            return .claude
        }
        return match
    }
}

/// Resolves raw address-bar input into a navigable HTTPS URL or search query URL.
public enum AegisAddressResolver {
    public static func resolve(
        _ raw: String,
        engine: AegisMobileSearchEngine,
        homeURL: URL
    ) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return homeURL.absoluteString
        }

        let lower = trimmed.lowercased()
        if lower.hasPrefix("https://") || lower.hasPrefix("http://") {
            if var comps = URLComponents(string: trimmed) {
                if comps.scheme?.lowercased() == "http" {
                    let host = comps.host?.lowercased() ?? ""
                    if host != "localhost" && host != "127.0.0.1" {
                        comps.scheme = "https"
                    }
                }
                if let upgraded = comps.url?.absoluteString {
                    return upgraded
                }
            }
            if lower.hasPrefix("http://") {
                return "https://" + trimmed.dropFirst("http://".count)
            }
            return trimmed
        }

        let hasWhitespace = trimmed.contains(where: { $0.isWhitespace })
        if !hasWhitespace {
            let hostPart = trimmed.split(separator: "/", maxSplits: 1).first.map(String.init) ?? trimmed
            if hostPart.contains("."),
               !hostPart.hasPrefix("."),
               !hostPart.hasSuffix("."),
               let candidate = URL(string: "https://\(trimmed)"),
               candidate.host != nil {
                return candidate.absoluteString
            }
        }

        return engine.searchURL(for: trimmed)?.absoluteString ?? homeURL.absoluteString
    }
}

/// Persistent Aegis browser UI preferences stored in `UserDefaults`.
@MainActor
public final class AegisMobileSettings: ObservableObject {
    public static let shared = AegisMobileSettings()

    public static let uiLanguageKey = "com.local.claude.shield.aegis.mobile.uiLanguage"
    public static let searchEngineKey = "com.local.claude.shield.aegis.mobile.searchEngine"
    public static let homePresetKey = "com.local.claude.shield.aegis.mobile.homePreset"

    private let defaults: UserDefaults

    @Published public var uiLanguage: AegisMobileUILanguage {
        didSet {
            defaults.set(uiLanguage.rawValue, forKey: Self.uiLanguageKey)
        }
    }

    @Published public var searchEngine: AegisMobileSearchEngine {
        didSet {
            defaults.set(searchEngine.rawValue, forKey: Self.searchEngineKey)
        }
    }

    @Published public var homePreset: AegisMobileHomePreset {
        didSet {
            defaults.set(homePreset.rawValue, forKey: Self.homePresetKey)
        }
    }

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        self.uiLanguage = AegisMobileUILanguage.from(raw: defaults.string(forKey: Self.uiLanguageKey))
        self.searchEngine = AegisMobileSearchEngine.from(raw: defaults.string(forKey: Self.searchEngineKey))
        self.homePreset = AegisMobileHomePreset.from(raw: defaults.string(forKey: Self.homePresetKey))
    }

    public var strings: AegisMobileStrings {
        AegisMobileStrings.of(uiLanguage)
    }
}

/// Bilingual copy table for iOS Aegis browser chrome and settings sheet.
public struct AegisMobileStrings: Equatable, Sendable {
    public let defaultSpaceName: String
    public let gateOpenChip: String
    public let gateBlockedChip: String
    public let openSettingsA11y: String
    public let closeBrowserA11y: String
    public let goHomeA11y: String
    public let addressPlaceholderPrefix: String
    public let addressPlaceholderSuffix: String
    public let dismissError: String
    public let initializingContainer: String

    // Launch guard banner
    public let launchGuardTitle: String
    public let launchGuardSubtitle: String
    public let guardTrippedDrift: String
    public let guardAuditRequired: String
    public let guardUnverifiedFallback: String
    public let detectedExitLabel: String
    public let spaceAnchorLabel: String
    public let recheckingExit: String
    public let recheckExit: String
    public let backToRadar: String

    // Bottom bar & purify confirmation
    public let backA11y: String
    public let forwardA11y: String
    public let reloadA11y: String
    public let stopA11y: String
    public let spacePurifyButton: String
    public let purifyConfirmTitle: String
    public let purifyConfirmAction: String
    public let purifyConfirmMessage: String
    public let cancel: String

    // Space switcher sheet
    public let switchSpaceTitle: String
    public let done: String
    public let followCurrentProxy: String
    public let anchorPrefix: String

    // Settings sheet
    public let settingsTitle: String
    public let uiLanguageSectionTitle: String
    public let uiLanguageEngineLockNotice: String
    public let searchEngineSectionTitle: String
    public let searchEngineSectionSubtitle: String
    public let homePageSectionTitle: String
    public let homePageSectionSubtitle: String
    public let lockedProtectionSectionTitle: String
    public let lockedProtectionBadge: String
    public let protectionEngineLangLabel: String
    public let protectionEngineLangValue: String
    public let protectionGateLabel: String
    public let protectionGateOpenValue: String
    public let protectionGateStandbyValue: String
    public let protectionStoreLabel: String
    public let protectionStoreValue: String
    public let protectionBlockerLabel: String
    public let protectionBlockerReadyValue: String
    public let protectionBlockerPreparingValue: String
    public let networkBoundaryNote: String
    public let purifySectionTitle: String
    public let purifyActionTitle: String
    public let purifyActionHint: String

    public func addressPlaceholder(for engine: AegisMobileSearchEngine) -> String {
        "\(addressPlaceholderPrefix)\(engine.title)\(addressPlaceholderSuffix)"
    }

    public func spaceSubtitle(expectedIP: String, targetTZ: String) -> String {
        if expectedIP.isEmpty {
            return "\(followCurrentProxy) · \(targetTZ)"
        }
        return "\(anchorPrefix) \(expectedIP) · \(targetTZ)"
    }

    public static func of(_ lang: AegisMobileUILanguage) -> AegisMobileStrings {
        switch lang {
        case .zhCN:
            return zhCN
        case .en:
            return en
        }
    }

    private static let zhCN = AegisMobileStrings(
        defaultSpaceName: "主力身份",
        gateOpenChip: "0ms 闸门放行",
        gateBlockedChip: "闸门已拦截",
        openSettingsA11y: "打开 Aegis 设置",
        closeBrowserA11y: "关闭 Aegis 浏览器",
        goHomeA11y: "前往默认主页",
        addressPlaceholderPrefix: "输入网址，或用 ",
        addressPlaceholderSuffix: " 搜索",
        dismissError: "关闭",
        initializingContainer: "正在初始化物理隔离容器与 0ms 安全闸门…",
        launchGuardTitle: "出行前安全拦截",
        launchGuardSubtitle: "Aegis 默认安全优先 · 未复核前拒绝发出任何请求",
        guardTrippedDrift: "检测到网络切换或出口漂移，0ms 本地闸门已熔断所有连接，请重新复核后再继续。",
        guardAuditRequired: "当前空间或出口尚未通过完整纯净度体检，已阻止加载页面。请点击「重新复核」执行完整核验。",
        guardUnverifiedFallback: "出口尚未通过完整纯净度复核，已阻止加载页面。请确认代理节点已开启后点击「重新复核」。",
        detectedExitLabel: "当前检测出口",
        spaceAnchorLabel: "空间绑定锚点",
        recheckingExit: "正在复核…",
        recheckExit: "重新复核出口",
        backToRadar: "返回雷达",
        backA11y: "后退",
        forwardA11y: "前进",
        reloadA11y: "重新加载",
        stopA11y: "停止加载",
        spacePurifyButton: "空间净尘",
        purifyConfirmTitle: "确认执行空间净尘？",
        purifyConfirmAction: "立即净尘并分配新容器",
        purifyConfirmMessage: "将彻底销毁当前空间的独立 Cookie、缓存与 IndexedDB，并轮换全新物理容器标识。其他身份空间不受影响。",
        cancel: "取消",
        switchSpaceTitle: "切换独立身份空间",
        done: "完成",
        followCurrentProxy: "跟随当前代理出口",
        anchorPrefix: "锚点",
        settingsTitle: "Aegis 设置",
        uiLanguageSectionTitle: "界面显示语言",
        uiLanguageEngineLockNotice: "仅切换浏览器界面显示语言，网页内核始终锁定 English (US)，不会影响防关联环境。",
        searchEngineSectionTitle: "默认搜索引擎",
        searchEngineSectionSubtitle: "在地址栏输入关键词时使用所选搜索引擎",
        homePageSectionTitle: "默认主页",
        homePageSectionSubtitle: "点击主页按钮或空白提交地址栏时打开",
        lockedProtectionSectionTitle: "已锁定的内核防护",
        lockedProtectionBadge: "只读锁定",
        protectionEngineLangLabel: "网页内核语言",
        protectionEngineLangValue: "English (US)",
        protectionGateLabel: "0ms 安全闸门",
        protectionGateOpenValue: "放行中 · 失败即断流",
        protectionGateStandbyValue: "待复核 · 拒绝直连",
        protectionStoreLabel: "空间数据隔离",
        protectionStoreValue: "独立 WKWebsiteDataStore 容器",
        protectionBlockerLabel: "原生追踪拦截",
        protectionBlockerReadyValue: "C++ Content Blocker 已生效",
        protectionBlockerPreparingValue: "C++ Content Blocker 准备中",
        networkBoundaryNote: "Aegis 仅提供网络路由与本地容器隔离，不涉及付款卡、手机号或账号行为。",
        purifySectionTitle: "空间净尘",
        purifyActionTitle: "执行空间净尘",
        purifyActionHint: "将关闭设置并弹出二次确认，彻底清除当前空间的独立 Cookie 与缓存并轮换容器标识。"
    )

    private static let en = AegisMobileStrings(
        defaultSpaceName: "Primary Space",
        gateOpenChip: "0ms Gate Open",
        gateBlockedChip: "Gate Blocked",
        openSettingsA11y: "Open Aegis Settings",
        closeBrowserA11y: "Close Aegis Browser",
        goHomeA11y: "Go to Default Home Page",
        addressPlaceholderPrefix: "Enter URL or search with ",
        addressPlaceholderSuffix: "",
        dismissError: "Dismiss",
        initializingContainer: "Initializing isolated storage container and 0ms gate…",
        launchGuardTitle: "Pre-Flight Safety Block",
        launchGuardSubtitle: "Fail-closed by default · No traffic is sent before verification",
        guardTrippedDrift: "Network change or exit drift detected. The 0ms local gate closed all connections. Recheck before continuing.",
        guardAuditRequired: "This space or exit has not passed a full purity audit. Page loads are blocked until you tap Recheck.",
        guardUnverifiedFallback: "Exit has not passed a full purity check. Verify your proxy node is active and tap Recheck.",
        detectedExitLabel: "Detected Exit",
        spaceAnchorLabel: "Space Anchor",
        recheckingExit: "Rechecking…",
        recheckExit: "Recheck Exit",
        backToRadar: "Back to Radar",
        backA11y: "Back",
        forwardA11y: "Forward",
        reloadA11y: "Reload",
        stopA11y: "Stop Loading",
        spacePurifyButton: "Purify",
        purifyConfirmTitle: "Purify This Space?",
        purifyConfirmAction: "Purify & Rotate Container",
        purifyConfirmMessage: "Permanently deletes this space's isolated cookies, cache, and IndexedDB, then rotates to a fresh physical container identifier. Other spaces remain untouched.",
        cancel: "Cancel",
        switchSpaceTitle: "Switch Identity Space",
        done: "Done",
        followCurrentProxy: "Follow active proxy exit",
        anchorPrefix: "Anchor",
        settingsTitle: "Aegis Settings",
        uiLanguageSectionTitle: "Interface Language",
        uiLanguageEngineLockNotice: "Changes browser UI text only. The web engine stays locked to English (US) to protect your isolated environment.",
        searchEngineSectionTitle: "Default Search Engine",
        searchEngineSectionSubtitle: "Used when searching keywords from the address bar",
        homePageSectionTitle: "Default Home Page",
        homePageSectionSubtitle: "Opened when tapping Home or submitting an empty address bar",
        lockedProtectionSectionTitle: "Locked Engine Protection",
        lockedProtectionBadge: "Read-Only",
        protectionEngineLangLabel: "Web Engine Language",
        protectionEngineLangValue: "English (US)",
        protectionGateLabel: "0ms Fail-Closed Gate",
        protectionGateOpenValue: "Open · No direct failover",
        protectionGateStandbyValue: "Armed · Fail-closed",
        protectionStoreLabel: "Per-Space Isolation",
        protectionStoreValue: "Physical WKWebsiteDataStore",
        protectionBlockerLabel: "Tracker & Scan Blocker",
        protectionBlockerReadyValue: "C++ Content Blocker Active",
        protectionBlockerPreparingValue: "C++ Content Blocker Preparing",
        networkBoundaryNote: "Aegis isolates network routing and local storage only; it does not cover payment cards, phone numbers, or account activity.",
        purifySectionTitle: "Space Purify",
        purifyActionTitle: "Purify Current Space",
        purifyActionHint: "Dismisses Settings and opens confirmation to wipe this space's isolated cookies & cache and rotate its container."
    )
}
