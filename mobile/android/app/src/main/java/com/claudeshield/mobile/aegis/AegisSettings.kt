package com.claudeshield.mobile.aegis

import android.content.Context

enum class AegisUiLanguage(
    val id: String,
    val displayLabel: String,
) {
    ZH_CN("zh-CN", "简体中文"),
    EN("en", "English");

    companion object {
        fun fromId(raw: String?): AegisUiLanguage {
            val normalized = raw?.trim().orEmpty()
            return when {
                normalized.equals(EN.id, ignoreCase = true) ||
                    normalized.startsWith("en-", ignoreCase = true) -> EN
                else -> ZH_CN
            }
        }
    }
}

enum class AegisSearchEngine(
    val id: String,
    val title: String,
    private val searchBaseUrl: String,
) {
    GOOGLE("google", "Google", "https://www.google.com/search?q="),
    BING("bing", "Bing", "https://www.bing.com/search?q="),
    PERPLEXITY("perplexity", "Perplexity", "https://www.perplexity.ai/search?q=");

    fun searchUrl(query: String): String = searchBaseUrl + percentEncodeQuery(query.trim())

    companion object {
        fun fromId(raw: String?): AegisSearchEngine {
            val normalized = raw?.trim().orEmpty()
            return entries.firstOrNull { it.id.equals(normalized, ignoreCase = true) } ?: GOOGLE
        }
    }
}

enum class AegisHomePreset(
    val id: String,
    val url: String,
    val labelZh: String,
    val labelEn: String,
) {
    CLAUDE("claude", "https://claude.ai/", "Claude 主页", "Claude Home"),
    CONSOLE("console", "https://console.anthropic.com/", "Console 控制台", "Console"),
    DOCS("docs", "https://docs.claude.com/", "官方文档", "Docs");

    fun label(language: AegisUiLanguage): String =
        if (language == AegisUiLanguage.EN) labelEn else labelZh

    companion object {
        fun fromId(raw: String?): AegisHomePreset {
            val normalized = raw?.trim().orEmpty()
            return entries.firstOrNull { it.id.equals(normalized, ignoreCase = true) } ?: CLAUDE
        }
    }
}

data class AegisBrowserPrefs(
    val uiLanguage: AegisUiLanguage = AegisUiLanguage.ZH_CN,
    val searchEngine: AegisSearchEngine = AegisSearchEngine.GOOGLE,
    val homePreset: AegisHomePreset = AegisHomePreset.CLAUDE,
)

object AegisSettingsStore {
    private const val PREFS_NAME = "aegis_browser_prefs"
    private const val KEY_UI_LANGUAGE = "ui_language"
    private const val KEY_SEARCH_ENGINE = "search_engine"
    private const val KEY_HOME_PRESET = "home_preset"

    fun load(context: Context): AegisBrowserPrefs {
        val prefs = (context.applicationContext ?: context)
            .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return AegisBrowserPrefs(
            uiLanguage = AegisUiLanguage.fromId(prefs.getString(KEY_UI_LANGUAGE, null)),
            searchEngine = AegisSearchEngine.fromId(prefs.getString(KEY_SEARCH_ENGINE, null)),
            homePreset = AegisHomePreset.fromId(prefs.getString(KEY_HOME_PRESET, null)),
        )
    }

    fun save(context: Context, browserPrefs: AegisBrowserPrefs) {
        val prefs = (context.applicationContext ?: context)
            .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        prefs.edit()
            .putString(KEY_UI_LANGUAGE, browserPrefs.uiLanguage.id)
            .putString(KEY_SEARCH_ENGINE, browserPrefs.searchEngine.id)
            .putString(KEY_HOME_PRESET, browserPrefs.homePreset.id)
            .apply()
    }
}

/**
 * Pure JVM-testable omnibox resolver:
 * - blank -> [homeUrl]
 * - explicit `https://` or `http://` (upgraded to `https://`) -> normalized HTTPS URL
 * - bare host/path with no whitespace and containing '.' -> `https://<trimmed>`
 * - otherwise -> [engine].searchUrl(trimmed)
 */
fun resolveAddressOrSearch(
    raw: String,
    engine: AegisSearchEngine,
    homeUrl: String = DEFAULT_CLAUDE_URL,
): String {
    val trimmed = raw.trim()
    val fallbackHome = homeUrl.trim().ifEmpty { DEFAULT_CLAUDE_URL }
    if (trimmed.isEmpty()) return fallbackHome

    val hasWhitespace = trimmed.any { it.isWhitespace() }
    if (!hasWhitespace && trimmed.startsWith("https://", ignoreCase = true)) {
        val rest = trimmed.substring(8)
        return if (extractHost(rest).isNotEmpty()) "https://$rest" else fallbackHome
    }
    if (!hasWhitespace && trimmed.startsWith("http://", ignoreCase = true)) {
        val rest = trimmed.substring(7)
        return if (extractHost(rest).isNotEmpty()) "https://$rest" else fallbackHome
    }
    if (!hasWhitespace && trimmed.contains('.')) {
        val host = extractHost(trimmed)
        if (host.contains('.') && !host.startsWith('.') && !host.endsWith('.')) {
            return "https://$trimmed"
        }
    }
    return engine.searchUrl(trimmed)
}

private fun extractHost(afterScheme: String): String {
    val authorityEnd = afterScheme.indexOfAny(charArrayOf('/', '?', '#'))
    val authority = if (authorityEnd == -1) afterScheme else afterScheme.substring(0, authorityEnd)
    val hostPort = authority.substringAfterLast('@')
    return hostPort.substringBefore(':').trim()
}

private fun percentEncodeQuery(value: String): String {
    val bytes = value.toByteArray(Charsets.UTF_8)
    val out = StringBuilder(bytes.size * 2)
    for (byte in bytes) {
        val b = byte.toInt() and 0xFF
        val isUnreserved = (b in 'A'.code..'Z'.code) ||
            (b in 'a'.code..'z'.code) ||
            (b in '0'.code..'9'.code) ||
            b == '-'.code || b == '_'.code || b == '.'.code || b == '~'.code
        if (isUnreserved) {
            out.append(b.toChar())
        } else {
            out.append('%')
            out.append(HEX_DIGITS[b ushr 4])
            out.append(HEX_DIGITS[b and 0x0F])
        }
    }
    return out.toString()
}

private val HEX_DIGITS = charArrayOf(
    '0', '1', '2', '3', '4', '5', '6', '7',
    '8', '9', 'A', 'B', 'C', 'D', 'E', 'F',
)

data class AegisStrings(
    val defaultSpaceName: String,
    val gateAllowedSuffix: String,
    val gateIntercepted: String,
    val gateVerifying: String,
    val closeAegisDesc: String,
    val purifyButton: String,
    val purifyingButton: String,
    val backDesc: String,
    val forwardDesc: String,
    val reloadDesc: String,
    val settingsDesc: String,
    val addressPlaceholder: String,
    val multiProfileWarningTemplate: String,
    val verifyingTitleTemplate: String,
    val verifyingSubtitle: String,
    val interceptionBadge: String,
    val interceptionDefaultTitle: String,
    val interceptionDefaultDetail: String,
    val measuredExitLabel: String,
    val spaceAnchorLabel: String,
    val unknownLabel: String,
    val backToConsoleButton: String,
    val retryVerificationButton: String,
    val purifySharedTitle: String,
    val purifyIsolatedTitle: String,
    val purifySharedBodyTemplate: String,
    val purifyIsolatedBody: String,
    val cancelButton: String,
    val confirmPurifySharedButton: String,
    val confirmPurifyIsolatedButton: String,
    val settingsTitle: String,
    val settingsSubtitle: String,
    val closeSettingsDesc: String,
    val languageSectionTitle: String,
    val engineLanguageLockNotice: String,
    val searchEngineSectionTitle: String,
    val homePageSectionTitle: String,
    val lockedProtectionSectionTitle: String,
    val lockedBadge: String,
    val webEngineLanguageLabel: String,
    val webEngineLanguageValue: String,
    val proxyGateLabel: String,
    val proxyGateValue: String,
    val containerIsolationLabel: String,
    val containerIsolationIsolated: String,
    val containerIsolationSharedTemplate: String,
    val privacySectionTitle: String,
    val privacyPurifyButton: String,
    val privacyPurifyHint: String,
    val networkOnlyNote: String,
) {
    fun formatMultiProfileWarning(webViewVersion: String): String =
        multiProfileWarningTemplate.replace("%s", webViewVersion)

    fun formatVerifyingTitle(spaceName: String): String =
        verifyingTitleTemplate.replace("%s", spaceName)

    fun formatPurifySharedBody(webViewVersion: String): String =
        purifySharedBodyTemplate.replace("%s", webViewVersion)

    fun formatContainerIsolationShared(webViewVersion: String): String =
        containerIsolationSharedTemplate.replace("%s", webViewVersion)

    companion object {
        const val ENGINE_LOCK_NOTICE_ZH =
            "仅切换浏览器界面显示语言，网页内核始终锁定 English (US)，不会影响防关联环境。"
        const val ENGINE_LOCK_NOTICE_EN =
            "Changes browser UI text only. The web engine stays locked to English (US) to protect your isolated environment."

        private val ZH_CN_STRINGS = AegisStrings(
            defaultSpaceName = "主力身份",
            gateAllowedSuffix = "闸门放行",
            gateIntercepted = "已拦截",
            gateVerifying = "核验中",
            closeAegisDesc = "关闭 Aegis",
            purifyButton = "空间净尘",
            purifyingButton = "净尘中",
            backDesc = "后退",
            forwardDesc = "前进",
            reloadDesc = "刷新",
            settingsDesc = "Aegis 设置",
            addressPlaceholder = "输入网址或搜索内容",
            multiProfileWarningTemplate =
                "系统 WebView（%s）低于 Chromium 119，不支持多容器物理隔离（ProfileStore）。当前仍受 0ms 安全闸门保护，但多空间共享同一浏览器存储；升级 Android System WebView 后即可启用独立容器。",
            verifyingTitleTemplate = "正在核验「%s」出口与 0ms 闸门…",
            verifyingSubtitle = "未确认合规且匹配锚点前，本地闸门默认保持冻结拦截",
            interceptionBadge = "启动拦截 · 已阻止直连放行",
            interceptionDefaultTitle = "当前出口未通过安全闸门核验",
            interceptionDefaultDetail =
                "请确认代理软件（Clash / Sing-box / Shadowrocket）已切换到合规节点，再重新核验放行。",
            measuredExitLabel = "实测出口",
            spaceAnchorLabel = "空间锚点",
            unknownLabel = "未知",
            backToConsoleButton = "返回控制台",
            retryVerificationButton = "重新核验放行",
            purifySharedTitle = "确认清空共享默认 WebView 存储",
            purifyIsolatedTitle = "确认执行空间净尘",
            purifySharedBodyTemplate =
                "当前系统 WebView（%s）不支持多容器物理隔离。本次净尘将清空本应用共享的默认 WebView Cookie 与本地存储（会影响所有依赖默认存储的页面），并轮换该空间 UUID。是否确认继续？",
            purifyIsolatedBody =
                "将先冻结 0ms 安全闸门、销毁当前 WebView 会话，再彻底删除该空间的独立隔离容器并轮换至全新 UUID；不会影响其他空间的登录态。",
            cancelButton = "取消",
            confirmPurifySharedButton = "确认清空共享存储",
            confirmPurifyIsolatedButton = "确认净尘",
            settingsTitle = "Aegis 浏览器设置",
            settingsSubtitle = "界面偏好即时生效，防关联内核策略始终锁定",
            closeSettingsDesc = "关闭设置",
            languageSectionTitle = "界面显示语言",
            engineLanguageLockNotice = ENGINE_LOCK_NOTICE_ZH,
            searchEngineSectionTitle = "默认搜索引擎",
            homePageSectionTitle = "默认起始页",
            lockedProtectionSectionTitle = "锁定内核防护",
            lockedBadge = "已锁定",
            webEngineLanguageLabel = "网页内核语言",
            webEngineLanguageValue = "English (US) · en-US",
            proxyGateLabel = "本地代理闸门",
            proxyGateValue = "0ms Fail-Closed 代理闸门",
            containerIsolationLabel = "WebView 容器隔离",
            containerIsolationIsolated = "独立容器隔离已启用（ProfileStore）",
            containerIsolationSharedTemplate = "共享默认存储（WebView %s 低于 119）",
            privacySectionTitle = "隐私与空间清理",
            privacyPurifyButton = "执行当前空间净尘",
            privacyPurifyHint = "点击后仍需二次确认，不会静默清除其他空间数据。",
            networkOnlyNote = "仅防护网络与浏览器隔离层，不涉及账号行为或支付风控。",
        )

        private val EN_STRINGS = AegisStrings(
            defaultSpaceName = "Primary Space",
            gateAllowedSuffix = "Gate Open",
            gateIntercepted = "Blocked",
            gateVerifying = "Verifying",
            closeAegisDesc = "Close Aegis",
            purifyButton = "Purify",
            purifyingButton = "Purifying",
            backDesc = "Back",
            forwardDesc = "Forward",
            reloadDesc = "Reload",
            settingsDesc = "Aegis Settings",
            addressPlaceholder = "Enter URL or search",
            multiProfileWarningTemplate =
                "System WebView (%s) is below Chromium 119 and does not support multi-profile isolation (ProfileStore). Traffic is still protected by the 0ms gate, but spaces share browser storage. Update Android System WebView to enable isolated containers.",
            verifyingTitleTemplate = "Verifying exit & 0ms gate for \"%s\"…",
            verifyingSubtitle =
                "The local gate stays fail-closed until the exit is verified and matches the space anchor.",
            interceptionBadge = "Launch Guard · Direct Traffic Blocked",
            interceptionDefaultTitle = "Current exit failed safety gate verification",
            interceptionDefaultDetail =
                "Make sure your proxy app (Clash / Sing-box / Shadowrocket) is on a supported node, then retry verification.",
            measuredExitLabel = "Measured Exit",
            spaceAnchorLabel = "Space Anchor",
            unknownLabel = "Unknown",
            backToConsoleButton = "Back to Console",
            retryVerificationButton = "Retry Verification",
            purifySharedTitle = "Confirm Clearing Shared WebView Storage",
            purifyIsolatedTitle = "Confirm Space Purify",
            purifySharedBodyTemplate =
                "System WebView (%s) does not support multi-profile isolation. Purifying will clear this app's shared default WebView cookies and storage (affecting all pages using default storage) and rotate this space's UUID. Continue?",
            purifyIsolatedBody =
                "This will freeze the 0ms gate, destroy the active WebView session, permanently delete this space's isolated container, and rotate to a fresh UUID without affecting other spaces.",
            cancelButton = "Cancel",
            confirmPurifySharedButton = "Clear Shared Storage",
            confirmPurifyIsolatedButton = "Confirm Purify",
            settingsTitle = "Aegis Browser Settings",
            settingsSubtitle = "UI preferences apply immediately; isolated engine protections stay locked",
            closeSettingsDesc = "Close settings",
            languageSectionTitle = "UI Language",
            engineLanguageLockNotice = ENGINE_LOCK_NOTICE_EN,
            searchEngineSectionTitle = "Default Search Engine",
            homePageSectionTitle = "Default Home Page",
            lockedProtectionSectionTitle = "Locked Engine Protection",
            lockedBadge = "Locked",
            webEngineLanguageLabel = "Web Engine Language",
            webEngineLanguageValue = "English (US) · en-US",
            proxyGateLabel = "Local Proxy Gate",
            proxyGateValue = "0ms Fail-Closed Proxy Gate",
            containerIsolationLabel = "WebView Container Isolation",
            containerIsolationIsolated = "Isolated Per-Space Profile (ProfileStore)",
            containerIsolationSharedTemplate = "Shared Default Storage (WebView %s < 119)",
            privacySectionTitle = "Privacy & Space Cleanup",
            privacyPurifyButton = "Purify Current Space",
            privacyPurifyHint = "Requires confirmation and never silently clears other spaces.",
            networkOnlyNote = "Network and browser isolation layer only; does not cover account or billing risk.",
        )

        fun forLanguage(lang: AegisUiLanguage): AegisStrings = when (lang) {
            AegisUiLanguage.ZH_CN -> ZH_CN_STRINGS
            AegisUiLanguage.EN -> EN_STRINGS
        }
    }
}
