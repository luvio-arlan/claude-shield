import Foundation

// MARK: - Unified Aegis UI Settings & Bilingual Localization (UI-Only; Engine Stays Locked to en-US)
//
// CRITICAL INVARIANT:
//   `AegisSettings` persists ONLY under `com.local.claude.shield.aegis.uiLanguage`.
//   It NEVER touches `AppleLanguages` or `AppleLocale`, which stay pinned to `["en-US"]` / `"en_US"`
//   inside `AegisEngine.swift` so navigator.language / Intl / Accept-Language never drift.

enum AegisUILanguage: String, CaseIterable, Identifiable {
    case zhCN = "zh-CN"
    case en = "en"

    var id: String { rawValue }

    var displayLabel: String {
        switch self {
        case .zhCN: return "简体中文"
        case .en: return "English"
        }
    }
}

@MainActor
final class AegisSettings: ObservableObject {
    static let shared = AegisSettings()
    static let uiLanguageDefaultsKey = "com.local.claude.shield.aegis.uiLanguage"

    @Published var uiLanguage: AegisUILanguage {
        didSet {
            guard uiLanguage != oldValue else { return }
            UserDefaults.standard.set(uiLanguage.rawValue, forKey: Self.uiLanguageDefaultsKey)
        }
    }

    var strings: AegisStrings { AegisStrings.of(uiLanguage) }

    private init() {
        let saved = UserDefaults.standard.string(forKey: Self.uiLanguageDefaultsKey)
        self.uiLanguage = saved.flatMap(AegisUILanguage.init(rawValue:)) ?? .zhCN
    }
}

struct AegisStrings {
    let language: AegisUILanguage

    static func of(_ language: AegisUILanguage) -> AegisStrings {
        AegisStrings(language: language)
    }

    @MainActor
    static var current: AegisStrings {
        AegisSettings.shared.strings
    }

    private var isEN: Bool { language == .en }
    private func pick(_ zh: String, _ en: String) -> String { isEN ? en : zh }

    // MARK: Brand & Common
    var brandSlogan: String {
        pick(AegisBrand.slogan, "One shield, one identity — quiet protection for every visit")
    }
    var privateModeTitle: String { pick("\(AegisBrand.name) 无痕模式", "\(AegisBrand.name) Private") }
    var privateShort: String { pick("无痕", "Private") }
    var privateModeBadge: String { pick("无痕模式", "Private Mode") }
    var privateModeHeroSubtitle: String {
        pick(
            "本地 Cookie、缓存与浏览历史仅存于内存，关闭窗口即彻底清除",
            "Local cookies, cache, and history stay in memory and are cleared when this window closes"
        )
    }
    var privateModeHelp: String {
        pick(
            "无痕模式：本地数据仅存内存、关窗即毁（共用当前出口 IP）",
            "Private mode: local data lives in memory only and clears on close (shares current exit IP)"
        )
    }
    var cancel: String { pick("取消", "Cancel") }
    var add: String { pick("添加", "Add") }
    var open: String { pick("打开", "Open") }
    var clear: String { pick("清空", "Clear") }
    var defaultIdentityName: String { pick("Aegis 身份", "Aegis Identity") }
    var primaryIdentityFallback: String { pick("主力身份", "Primary Identity") }
    var currentSpaceExitFallback: String { pick("当前空间出口", "current space exit") }
    var newTabTitle: String { pick("新标签页", "New Tab") }
    var openingTabTitle: String { pick("正在打开…", "Opening…") }

    // MARK: Settings Popover
    var settingsTitle: String { pick("Aegis 设置", "Aegis Settings") }
    var settingsTooltip: String { pick("Aegis 设置 (⌘,)", "Aegis Settings (⌘,)") }
    var settingsSubtitle: String {
        pick("浏览器界面与本地偏好", "Browser interface & local preferences")
    }
    var settingsLanguageSection: String { pick("界面语言", "UI Language") }
    var settingsLanguageNotice: String {
        pick(
            "仅切换浏览器界面显示语言，网页内核始终锁定 English (US)，不会影响防关联环境。",
            "Changes browser UI text only. The web engine stays locked to English (US) to protect your isolated environment."
        )
    }
    var settingsSearchEngineSection: String { pick("默认搜索引擎", "Default Search Engine") }
    var settingsStartPageDataSection: String { pick("主页与数据", "Start Page & Data") }
    var settingsStoreReadFailed: String {
        pick(
            "无法读取本地数据。已保留原文件并暂停保存，请检查文件权限后重试。",
            "Local data could not be read. The original file is intact and saving is paused. Check file permissions and retry."
        )
    }
    var settingsRestoreShortcuts: String { pick("恢复默认快捷方式", "Restore Default Shortcuts") }
    var settingsShortcutsAlreadyDefault: String { pick("默认快捷方式已完整", "Default Shortcuts Active") }
    var settingsClearHistory: String { pick("清空本地浏览历史", "Clear Local History") }
    var settingsClearHistoryPrivateDisabled: String {
        pick("无痕窗口不记录浏览历史", "Private Windows Don't Save History")
    }
    var settingsProtectedSection: String { pick("内核锁定防线", "Locked Engine Protection") }
    var settingsProtectedFootnote: String {
        pick(
            "仅作用于浏览器与网络层隔离；账号状态仍取决于节点、付款方式与使用行为。",
            "Covers browser & network isolation only; account standing still depends on IP, billing, and usage."
        )
    }
    var settingsRowEngineLanguage: String { pick("网页内核语言", "Web Engine Language") }
    var settingsRowWebRTC: String { pick("WebRTC 防漏", "WebRTC") }
    var settingsRowProxyGate: String { pick("0ms 代理闸门", "0ms Proxy Gate") }
    var settingsRowPortScanTracker: String {
        pick("本地端口探测与追踪器拦截", "Local Port Scan & Tracker Block")
    }
    var settingsProxyGatePinned: String { pick("已锁定（阻断直连）", "Locked (Fail-Closed)") }
    var settingsProxyGatePending: String { pick("等待配置", "Pending") }
    var settingsPortScanActive: String { pick("已开启", "Active") }
    var settingsPortScanPreparing: String { pick("准备中", "Preparing") }
    var toastShortcutsRestored: String { pick("已恢复默认快捷方式", "Default shortcuts restored") }
    var toastHistoryCleared: String { pick("已清空本地浏览历史", "Local browsing history cleared") }

    // MARK: Toolbar & Omnibox
    var toolbarBackHelp: String { pick("后退 (⌘[)", "Back (⌘[)") }
    var toolbarForwardHelp: String { pick("前进 (⌘])", "Forward (⌘])") }
    var toolbarRecheckHelp: String {
        pick("重新检测出口与身份状态 (⌘R)", "Recheck Exit & Identity Status (⌘R)")
    }
    var toolbarStopHelp: String { pick("停止加载 (⌘.)", "Stop Loading (⌘.)") }
    var toolbarReloadHelp: String { pick("重新加载页面 (⌘R)", "Reload Page (⌘R)") }
    var toolbarHomeHelp: String { pick("返回主页 (⇧⌘H)", "Return to Start Page (⇧⌘H)") }
    var toolbarResetZoomHelp: String { pick("恢复 100% 缩放 (⌘0)", "Reset Zoom to 100% (⌘0)") }
    var toolbarNewPrivateHelp: String { pick("新建无痕窗口 (⇧⌘N)", "New Private Window (⇧⌘N)") }
    var toolbarSwitchEngineHelp: String { pick("切换默认搜索引擎", "Switch Default Search Engine") }
    var toolbarSecurityIdentityHelp: String {
        pick("查看连接安全与隔离身份", "View Connection Security & Isolated Identity")
    }
    var toolbarClearInputHelp: String { pick("清空", "Clear") }
    var toolbarRemoveBookmarkHelp: String { pick("移除本地书签 (⌘D)", "Remove Local Bookmark (⌘D)") }
    var toolbarAddBookmarkHelp: String { pick("加入本地书签 (⌘D)", "Add Local Bookmark (⌘D)") }
    var toolbarShieldHelp: String {
        pick("查看身份与隐私防线详情 (⇧⌘I)", "View Identity & Privacy Shield Details (⇧⌘I)")
    }
    func omniboxPlaceholder(engineTitle: String) -> String {
        pick("用 \(engineTitle) 搜索，或输入网址", "Search with \(engineTitle) or enter URL")
    }
    func searchEngineSubtitle(_ engine: AegisSearchEngine) -> String {
        switch engine {
        case .google: return pick("通用网页搜索 · 默认推荐", "General web search · Recommended")
        case .bing: return pick("微软必应网页搜索", "Microsoft Bing web search")
        case .perplexity: return pick("AI 联网问答与引用检索", "AI web answers with citations")
        }
    }
    func suggestionDirectURL(_ url: String) -> String {
        pick("直达网址 · \(url)", "Go to URL · \(url)")
    }
    func suggestionSearchWith(_ engineTitle: String) -> String {
        pick("用 \(engineTitle) 搜索", "Search with \(engineTitle)")
    }
    func suggestionSwitchTab(_ host: String) -> String {
        pick("切换到已开标签 · \(host)", "Switch to open tab · \(host)")
    }
    func suggestionBookmark(_ host: String) -> String {
        pick("本地书签 · \(host)", "Local bookmark · \(host)")
    }
    func suggestionFavorite(_ host: String) -> String {
        pick("快捷方式 · \(host)", "Shortcut · \(host)")
    }

    // MARK: Find Bar
    var findPlaceholder: String { pick("在页面中查找", "Find in page") }
    var findPreviousHelp: String { pick("上一个 (⇧⌘G)", "Previous Match (⇧⌘G)") }
    var findNextHelp: String { pick("下一个 (⌘G)", "Next Match (⌘G)") }
    var findCloseHelp: String { pick("关闭查找 (Esc)", "Close Find (Esc)") }

    // MARK: Identity Panel & Guard Status
    var statusPreparing: String { pick("正在建立安全通道", "Preparing Secure Tunnel") }
    var statusVerifying: String { pick("正在检测出口", "Verifying Exit") }
    var statusReady: String { pick("已受保护", "Protected") }
    var statusReconnecting: String { pick("网络切换中", "Reconnecting") }
    var statusPaused: String { pick("已暂停访问", "Access Paused") }
    var statusProfileChanged: String { pick("身份空间已切换", "Identity Space Switched") }
    var statusNotConfigured: String { pick("尚未配置", "Not Configured") }
    var statusPreparingDetail: String {
        pick("正在准备独立隔离环境与网络检测…", "Preparing isolated environment & network check…")
    }
    var statusVerifyingDetail: String {
        pick("核对出口节点与时区，通过后自动打开页面", "Verifying exit node & timezone before loading")
    }
    var statusExitConfirmed: String { pick("出口已确认", "Exit verified") }
    var checkingExit: String { pick("正在检测出口…", "Checking exit…") }
    var checkingShort: String { pick("检测中", "Checking") }
    var checkingEllipsis: String { pick("检测中…", "Checking…") }
    var recheck: String { pick("重新检测", "Recheck") }
    var openConsole: String { pick("打开控制台", "Open Console") }
    var openClaudeShield: String { pick("打开 Claude Shield", "Open Claude Shield") }

    func proxyModeLabel(_ normalized: String?) -> String? {
        switch normalized {
        case "global": return pick("全局模式（全流量锁定）", "Global (All Traffic Locked)")
        case "rule": return pick("规则模式（推荐切全局）", "Rule Mode (Global Recommended)")
        case "direct": return pick("直连模式（请切全局）", "Direct Mode (Switch to Global)")
        case "script": return pick("脚本模式（推荐切全局）", "Script Mode (Global Recommended)")
        default: return nil
        }
    }

    var rowSessionContainer: String { pick("会话容器", "Session Container") }
    var rowSessionContainerPrivate: String {
        pick("无痕内存（关窗即毁）", "In-Memory Only (Clears on Close)")
    }
    var rowExitNode: String { pick("出口节点", "Exit Node") }
    var rowProxyMode: String { pick("代理模式", "Proxy Mode") }
    var rowTimezone: String { pick("锁定位置与时区", "Locked Timezone") }
    var rowBrowserLanguage: String { pick("浏览器语言", "Engine Language") }
    var rowWebRTC: String { pick("真实 IP 防漏", "WebRTC Protection") }
    var rowLocalPortScan: String { pick("本地防探测", "Local Port Scan") }
    var rowTrackerBlock: String { pick("追踪器拦截", "Tracker Blocker") }
    var rowHTTPSFirst: String { pick("安全连接", "Secure Connection") }
    var rowCoherence: String { pick("环境一致性", "Environment Coherence") }
    var valueWebRTCFailed: String { pick("未能关闭 WebRTC", "WebRTC Still Exposed") }
    var valueWebRTCDisabled: String { pick("已关闭 WebRTC", "WebRTC Disabled") }
    var valueBlocked: String { pick("已拦截", "Blocked") }
    var valueEnabled: String { pick("已开启", "Enabled") }
    var valuePreparing: String { pick("准备中", "Preparing") }
    var valueHTTPSFirstOn: String {
        pick("HTTPS 优先（兼容旧站回落）", "HTTPS-First (HTTP Fallback)")
    }
    var valueOff: String { pick("关闭", "Off") }
    var valueCoherent: String { pick("页面与后台一致", "Page & Worker Aligned") }
    var valueIncoherent: String { pick("检测未通过", "Verification Failed") }

    func webrtcSummary(_ integrity: AegisIntegrity) -> String {
        if integrity.selfTest == nil { return checkingEllipsis }
        return integrity.webrtcVerifiedOff ? valueWebRTCDisabled : valueWebRTCFailed
    }

    func privateSharedIPCompact(_ sharedIP: String) -> String {
        pick(
            "与主力空间共用出口 IP（\(sharedIP)）：仅隔离本地 Cookie、缓存与历史，不会更换出口 IP。如需隔离高危号请新建独立空间。",
            "Shares exit IP (\(sharedIP)) with your active space: isolates local cookies, cache, and history only. Create a separate space to isolate distinct accounts."
        )
    }
    var proxyDirectWarning: String {
        pick(
            "当前为直连模式，请切为全局模式以恢复纯净节点全流量保护。",
            "Proxy is in Direct mode. Switch to Global mode to route all traffic through your bound exit."
        )
    }
    var proxyRuleWarning: String {
        pick(
            "当前为规则分流，建议切为全局模式，防止第三方登录或网页串区。",
            "Proxy is in Rule mode. Global mode is recommended to prevent split-routing during OAuth or browsing."
        )
    }
    var proxyGlobalHint: String {
        pick(
            "建议在代理软件中开启全局模式，防止第三方登录或网页分流串区。",
            "Global proxy mode is recommended so third-party logins and web traffic stay on the same exit."
        )
    }
    var switchIdentitySpace: String { pick("切换身份空间", "Switch Identity Space") }
    var closePrivateWindow: String { pick("关闭并销毁无痕窗口", "Close & Clear Private Window") }

    // MARK: Start Page
    func privateSharedIPTitle(_ exitIP: String) -> String {
        pick("与当前空间共用出口 IP（\(exitIP)）", "Shares Current Space Exit IP (\(exitIP))")
    }
    var privateSharedIPDetail: String {
        pick(
            "已继承全套 6 项防泄露护盾且不触碰主力号登录态，但无痕窗口不会更换出口 IP。适合临时使用其他正常账号，如需隔离高危账号请新建独立身份空间。",
            "Inherits all 6 leak shields without touching your primary logins, but does not change your exit IP. Create a dedicated identity space when full IP separation is needed."
        )
    }
    var selectSearchEngineTitle: String { pick("选择默认搜索引擎", "Default Search Engine") }
    func copiedURLToast(_ url: String) -> String { pick("已复制网址：\(url)", "Copied URL: \(url)") }
    var addShortcutTitle: String { pick("添加快捷方式", "Add Shortcut") }
    var addShortcutNamePlaceholder: String { pick("名称，例如 GitHub", "Name, e.g. GitHub") }
    var addShortcutURLPlaceholder: String { pick("网址，例如 github.com", "URL, e.g. github.com") }
    var addShortcutInvalidError: String {
        pick("请填写名称和有效网址，例如 github.com", "Enter a name and valid URL, e.g. github.com")
    }
    var addShortcutDuplicateError: String {
        pick("该网址已在快捷方式中", "This URL is already in shortcuts")
    }
    var removeShortcutHelp: String { pick("移除快捷方式", "Remove Shortcut") }
    var copyURL: String { pick("复制网址", "Copy URL") }
    func privateTempSessionLabel(_ profName: String) -> String {
        pick("无痕临时会话 · \(profName)", "Private Session · \(profName)")
    }
    var recheckExitHelp: String {
        pick("重新检测出口节点与网络一致性 (⌘R)", "Recheck exit node & network consistency (⌘R)")
    }
    func copiedExitIPToast(_ ip: String) -> String {
        pick("已复制出口 IP：\(ip)", "Copied exit IP: \(ip)")
    }
    var copyExitIPHelp: String { pick("点击复制当前出口 IP", "Click to copy current exit IP") }
    var fixedIdentityLabel: String { pick("固定身份", "Pinned Identity") }
    var privacyShieldLabel: String { pick("隐私防线", "Privacy Shield") }
    func activeShieldsCount(_ count: Int) -> String {
        pick("\(count)/6 项已开启", "\(count)/6 Active")
    }
    var privacyShieldHelp: String {
        pick("查看真实 IP 防漏、本地防探测与环境自检详情", "Inspect WebRTC, local scan block & self-test details")
    }
    func builtinFavoriteTitle(_ fav: AegisFavorite) -> String {
        switch fav.id {
        case "docs": return pick("文档", "Docs")
        case "status": return pick("服务状态", "Status")
        default: return fav.title
        }
    }

    // MARK: Tabs, Interception & Toasts
    var newTabTooltip: String { pick("新建标签页 (⌘T)", "New Tab (⌘T)") }
    var closeTabTooltip: String { pick("关闭标签页 (⌘W)", "Close Tab (⌘W)") }
    var reloadTab: String { pick("重新加载标签页", "Reload Tab") }
    var duplicateTab: String { pick("复制标签页", "Duplicate Tab") }
    var closeOtherTabs: String { pick("关闭其他标签页", "Close Other Tabs") }
    var closeTab: String { pick("关闭标签页", "Close Tab") }
    var loadBlockedBadge: String { pick("加载受阻", "Load Blocked") }
    var currentPageLabel: String { pick("当前页面", "Current Page") }
    var protectedTunnelLabel: String { pick("保护通道", "Protected Tunnel") }
    var reloadAction: String { pick("重新加载", "Reload") }
    var returnHomeAction: String { pick("返回主页", "Start Page") }
    var exitVerifyBadge: String { pick("出口验证", "Exit Check") }
    var boundNodeLabel: String { pick("已绑定节点", "Bound Exit") }
    var pinnedTimezoneLabel: String { pick("固定时区", "Pinned Timezone") }
    var networkSwitchBadge: String { pick("网络切换保护", "Network Switch Guard") }
    var waitingForNetworkTitle: String { pick("正在等待新网络就绪", "Waiting for Network") }
    func waitingForNetworkDetail(_ detail: String) -> String {
        pick(
            "\(detail)。切换期间连接已静默隔离，新网络连通后页面会自动继续。",
            "\(detail). Connections are held closed during network changes and will resume automatically."
        )
    }
    var currentIdentityLabel: String { pick("当前身份", "Identity") }
    var retryNowAction: String { pick("立即重试", "Retry Now") }
    var exitDriftBadge: String { pick("出口变化拦截", "Exit Drift Blocked") }
    var disconnectGuardBadge: String { pick("断线自动保护", "Fail-Closed Guard") }
    var pausedAccessTitle: String {
        pick("已暂停访问，防止暴露真实 IP", "Access Paused to Prevent Real IP Exposure")
    }
    func pausedAccessDetail(_ detail: String) -> String {
        pick(
            "\(detail)。切回已绑定节点并检测通过后，页面会自动继续加载。",
            "\(detail). Switch back to your bound exit node; pages will resume once verified."
        )
    }
    var boundNodeIPLabel: String { pick("绑定节点 IP", "Bound Exit IP") }
    var currentExitLabel: String { pick("当前出口", "Current Exit") }
    var isolationGuardBadge: String { pick("隔离保护", "Isolation Guard") }
    var spaceChangedTitle: String {
        pick("身份空间已切换，请重启 Aegis", "Identity Space Changed — Relaunch Aegis")
    }
    func spaceChangedDetail(_ detail: String) -> String {
        pick(
            "\(detail)。为防止跨账号 Cookie 与出口 IP 关联，当前窗口已永久锁定联网。",
            "\(detail). This window is locked offline to prevent cross-account cookies and exit IPs from mixing."
        )
    }
    var previousSpaceLabel: String { pick("原空间", "Previous Space") }
    var previousBoundNodeLabel: String { pick("原锁定节点", "Previous Bound Exit") }
    var relaunchNewSpaceAction: String { pick("重启并进入新空间", "Relaunch in New Space") }
    var notConfiguredTitle: String {
        pick("请先在 Claude Shield 完成配置", "Finish Setup in Claude Shield First")
    }
    var notConfiguredDetail: String {
        pick("绑定出口节点后，Aegis 会自动为你开启安全访问。", "Bind an exit node in Claude Shield to enable protected browsing in Aegis.")
    }
    var revealInFinder: String { pick("在访达中显示", "Show in Finder") }
    var toastCopiedPageURL: String { pick("已复制页面网址", "Copied page URL") }
    var toastBookmarkAdded: String { pick("已添加到本地书签", "Added to local bookmarks") }
    var toastBookmarkRemoved: String { pick("已从本地书签移除", "Removed from local bookmarks") }
    func toastExitCheckPassed(_ ip: String, elapsedMs: Int) -> String {
        let ms = elapsedMs > 0 ? " · \(elapsedMs)ms" : ""
        return pick("出口检测通过 · \(ip)\(ms)", "Exit check passed · \(ip)\(ms)")
    }
    var toastExitMismatch: String {
        pick("当前出口 IP 与绑定节点不一致", "Current exit IP does not match bound node")
    }
    var toastExitUnavailable: String {
        pick("暂时无法检测出口，请稍后再试", "Unable to check exit right now, please try again")
    }
    var privateClaudeDeepLinkBlocked: String {
        pick("无痕窗口已拦截桌面版授权回跳，避免关联主力空间", "Blocked desktop auth handoff from Private window to keep spaces isolated")
    }
    var claudeDeepLinkRequireDesktop: String {
        pick("请先通过 Claude Shield 安全启动 Claude 桌面版，再完成登录授权", "Launch Claude Desktop via Claude Shield first to complete sign-in")
    }
    var claudeDeepLinkReturning: String {
        pick("已完成授权，正在返回 Claude 桌面版…", "Authorization complete, returning to Claude Desktop…")
    }
    func externalAppPrompt(scheme: String) -> String {
        pick("允许此网页打开外部应用（\(scheme):）？外部应用不受 Aegis 浏览器沙箱保护。", "Open external app (\(scheme):)? External apps run outside Aegis isolation.")
    }

    // MARK: Downloads Popover
    var downloadsTitle: String { pick("下载记录", "Downloads") }
    var downloadsHelp: String { pick("下载记录 (⌥⌘L)", "Downloads (⌥⌘L)") }
    func downloadsActiveHelp(_ count: Int) -> String {
        pick("正在下载 \(count) 个文件 (⌥⌘L)", "Downloading \(count) file\(count == 1 ? "" : "s") (⌥⌘L)")
    }
    func downloadsInProgressChip(_ count: Int) -> String {
        pick("\(count) 项进行中", "\(count) Active")
    }
    var downloadsSubtitle: String {
        pick("当前空间独立记录 · 保存至「下载」目录", "Isolated per space · Saved to Downloads")
    }
    var downloadsOpenFolderHelp: String {
        pick("在访达中打开「下载」文件夹", "Open Downloads Folder in Finder")
    }
    var downloadsClearHelp: String {
        pick("仅清空列表记录，不会删除已下载的本地文件", "Clears history list only; downloaded files remain on disk")
    }
    var downloadsSearchPlaceholder: String {
        pick("搜索文件名或来源站点…", "Filter by filename or site…")
    }
    var downloadsEmptyTitle: String { pick("暂无下载记录", "No Downloads Yet") }
    var downloadsNoMatchTitle: String { pick("没有匹配的下载文件", "No Matching Downloads") }
    var downloadsEmptyDetail: String {
        pick(
            "在 Aegis 下载的安装包、文档或导出文件都会实时显示进度并留存记录",
            "Files downloaded in Aegis appear here with live progress and per-space history"
        )
    }
    var downloadsNoMatchDetail: String {
        pick("换个关键词试试，或清空搜索条件", "Try a different keyword or clear the search filter")
    }
    func downloadsReceivedOnly(_ size: String) -> String {
        pick("正在下载 · 已接收 \(size)", "Downloading · \(size) received")
    }
    var downloadsConnecting: String { pick("正在建立下载连接…", "Connecting to download…") }
    func downloadsFileMissing(_ host: String, _ time: String) -> String {
        pick("文件已移动或删除 · \(host) · \(time)", "File moved or removed · \(host) · \(time)")
    }
    func downloadsFailed(_ detail: String) -> String {
        pick("下载失败 · \(detail)", "Failed · \(detail)")
    }
    func downloadsCancelled(_ host: String) -> String {
        pick("已取消 · \(host)", "Cancelled · \(host)")
    }
    var downloadsOpenFileHelp: String { pick("点击打开文件", "Click to open file") }
    var downloadsCancelHelp: String { pick("取消下载", "Cancel Download") }
    var downloadsRetryHelp: String { pick("重新下载", "Retry Download") }
    var downloadsRemoveRecordHelp: String { pick("从记录移除", "Remove from History") }
    var timeJustNow: String { pick("刚刚", "Just now") }
    func timeMinutesAgo(_ mins: Int) -> String {
        pick("\(mins) 分钟前", "\(mins)m ago")
    }
    func timeToday(_ hhmm: String) -> String {
        pick("今天 \(hhmm)", "Today \(hhmm)")
    }

    // MARK: Main Menu
    var menuFile: String { pick("文件", "File") }
    var menuEdit: String { pick("编辑", "Edit") }
    var menuView: String { pick("显示", "View") }
    var menuHistory: String { pick("历史记录", "History") }
    var menuWindow: String { pick("窗口", "Window") }
    var menuAboutAegis: String { pick("关于 Aegis", "About Aegis") }
    var menuSettings: String { pick("设置…", "Settings…") }
    var menuHideAegis: String { pick("隐藏 Aegis", "Hide Aegis") }
    var menuHideOthers: String { pick("隐藏其他", "Hide Others") }
    var menuShowAll: String { pick("全部显示", "Show All") }
    var menuQuitAegis: String { pick("退出 Aegis", "Quit Aegis") }
    var menuNewTab: String { pick("新建标签页", "New Tab") }
    var menuNewWindow: String { pick("新建窗口", "New Window") }
    var menuNewPrivateWindow: String { pick("新建无痕窗口", "New Private Window") }
    var menuOpenLocation: String { pick("打开网址…", "Open Location…") }
    var menuCloseTab: String { pick("关闭标签页", "Close Tab") }
    var menuCloseWindow: String { pick("关闭窗口", "Close Window") }
    var menuReopenClosedTab: String { pick("重新打开关闭的标签页", "Reopen Closed Tab") }
    var menuPrint: String { pick("打印…", "Print…") }
    var menuUndo: String { pick("撤销", "Undo") }
    var menuRedo: String { pick("重做", "Redo") }
    var menuCut: String { pick("剪切", "Cut") }
    var menuCopy: String { pick("拷贝", "Copy") }
    var menuPaste: String { pick("粘贴", "Paste") }
    var menuSelectAll: String { pick("全选", "Select All") }
    var menuFind: String { pick("查找…", "Find…") }
    var menuFindNext: String { pick("查找下一个", "Find Next") }
    var menuFindPrevious: String { pick("查找上一个", "Find Previous") }
    var menuReload: String { pick("重新加载", "Reload Page") }
    var menuStop: String { pick("停止", "Stop") }
    var menuActualSize: String { pick("实际大小", "Actual Size") }
    var menuZoomIn: String { pick("放大", "Zoom In") }
    var menuZoomOut: String { pick("缩小", "Zoom Out") }
    var menuDownloads: String { pick("下载记录", "Downloads") }
    var menuIdentityStatus: String { pick("身份与保护状态", "Identity & Protection") }
    var menuOpenShield: String { pick("打开 Claude Shield", "Open Claude Shield") }
    var menuFullScreen: String { pick("进入全屏幕", "Enter Full Screen") }
    var menuBack: String { pick("后退", "Back") }
    var menuForward: String { pick("前进", "Forward") }
    var menuHome: String { pick("返回主页", "Start Page") }
    var menuToggleBookmark: String { pick("添加 / 移除书签", "Add / Remove Bookmark") }
    var menuClearHistory: String { pick("清空本地浏览历史", "Clear Local History") }
    var menuMinimize: String { pick("最小化", "Minimize") }
    var menuZoomWindow: String { pick("缩放", "Zoom") }
    var menuNextTab: String { pick("下一个标签页", "Show Next Tab") }
    var menuPreviousTab: String { pick("上一个标签页", "Show Previous Tab") }
    var menuLastTab: String { pick("最后一个标签页", "Last Tab") }
    func menuTabNumber(_ n: Int) -> String { pick("标签页 \(n)", "Tab \(n)") }
    var menuBringAllToFront: String { pick("前置全部窗口", "Bring All to Front") }
}
