package com.claudeshield.mobile

import com.claudeshield.mobile.aegis.AegisBrowserPrefs
import com.claudeshield.mobile.aegis.AegisHomePreset
import com.claudeshield.mobile.aegis.AegisSearchEngine
import com.claudeshield.mobile.aegis.AegisStrings
import com.claudeshield.mobile.aegis.AegisUiLanguage
import com.claudeshield.mobile.aegis.DEFAULT_CLAUDE_URL
import com.claudeshield.mobile.aegis.resolveAddressOrSearch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AegisSettingsTest {

    @Test
    fun uiLanguageFromIdParsesKnownAndDefaultsToZhCn() {
        assertEquals(AegisUiLanguage.ZH_CN, AegisUiLanguage.fromId("zh-CN"))
        assertEquals(AegisUiLanguage.ZH_CN, AegisUiLanguage.fromId("zh-cn"))
        assertEquals(AegisUiLanguage.EN, AegisUiLanguage.fromId("en"))
        assertEquals(AegisUiLanguage.EN, AegisUiLanguage.fromId("EN"))
        assertEquals(AegisUiLanguage.EN, AegisUiLanguage.fromId("en-US"))
        assertEquals(AegisUiLanguage.ZH_CN, AegisUiLanguage.fromId(null))
        assertEquals(AegisUiLanguage.ZH_CN, AegisUiLanguage.fromId(""))
        assertEquals(AegisUiLanguage.ZH_CN, AegisUiLanguage.fromId("fr-FR"))
    }

    @Test
    fun searchEngineFromIdAndSearchUrlEncodeSafelyOnJvm() {
        assertEquals(AegisSearchEngine.GOOGLE, AegisSearchEngine.fromId("google"))
        assertEquals(AegisSearchEngine.BING, AegisSearchEngine.fromId("BING"))
        assertEquals(AegisSearchEngine.PERPLEXITY, AegisSearchEngine.fromId("perplexity"))
        assertEquals(AegisSearchEngine.GOOGLE, AegisSearchEngine.fromId("unknown"))
        assertEquals(AegisSearchEngine.GOOGLE, AegisSearchEngine.fromId(null))

        assertEquals(
            "https://www.google.com/search?q=claude%20code%20%26%20docs",
            AegisSearchEngine.GOOGLE.searchUrl("  claude code & docs  "),
        )
        assertEquals(
            "https://www.bing.com/search?q=anthropic%20api",
            AegisSearchEngine.BING.searchUrl("anthropic api"),
        )
        assertEquals(
            "https://www.perplexity.ai/search?q=%E4%B8%AD%E6%96%87%20test",
            AegisSearchEngine.PERPLEXITY.searchUrl("中文 test"),
        )
    }

    @Test
    fun homePresetFromIdAndLabelsMatchExpectedUrls() {
        assertEquals(AegisHomePreset.CLAUDE, AegisHomePreset.fromId("claude"))
        assertEquals(AegisHomePreset.CONSOLE, AegisHomePreset.fromId("console"))
        assertEquals(AegisHomePreset.DOCS, AegisHomePreset.fromId("docs"))
        assertEquals(AegisHomePreset.CLAUDE, AegisHomePreset.fromId("invalid"))

        assertEquals("https://claude.ai/", AegisHomePreset.CLAUDE.url)
        assertEquals("https://console.anthropic.com/", AegisHomePreset.CONSOLE.url)
        assertEquals("https://docs.claude.com/", AegisHomePreset.DOCS.url)
        assertEquals("Claude 主页", AegisHomePreset.CLAUDE.label(AegisUiLanguage.ZH_CN))
        assertEquals("Claude Home", AegisHomePreset.CLAUDE.label(AegisUiLanguage.EN))

        val defaults = AegisBrowserPrefs()
        assertEquals(AegisUiLanguage.ZH_CN, defaults.uiLanguage)
        assertEquals(AegisSearchEngine.GOOGLE, defaults.searchEngine)
        assertEquals(AegisHomePreset.CLAUDE, defaults.homePreset)
    }

    @Test
    fun resolveAddressOrSearchHandlesBlankHttpsHttpUpgradeBareDomainAndQuery() {
        val customHome = AegisHomePreset.CONSOLE.url

        // Blank -> homeUrl
        assertEquals(DEFAULT_CLAUDE_URL, resolveAddressOrSearch("", AegisSearchEngine.GOOGLE))
        assertEquals(customHome, resolveAddressOrSearch("   ", AegisSearchEngine.BING, customHome))

        // Explicit HTTPS -> preserved
        assertEquals(
            "https://docs.claude.com/en/docs",
            resolveAddressOrSearch("https://docs.claude.com/en/docs", AegisSearchEngine.GOOGLE, customHome),
        )

        // Explicit HTTP -> upgraded to HTTPS
        assertEquals(
            "https://claude.ai/chats",
            resolveAddressOrSearch("http://claude.ai/chats", AegisSearchEngine.GOOGLE, customHome),
        )
        assertEquals(
            "https://console.anthropic.com/settings",
            resolveAddressOrSearch("HTTP://console.anthropic.com/settings", AegisSearchEngine.BING, customHome),
        )

        // Bare domain (no whitespace, contains '.') -> https://<trimmed>
        assertEquals(
            "https://claude.ai",
            resolveAddressOrSearch("claude.ai", AegisSearchEngine.GOOGLE, customHome),
        )
        assertEquals(
            "https://docs.claude.com/en",
            resolveAddressOrSearch("  docs.claude.com/en  ", AegisSearchEngine.PERPLEXITY, customHome),
        )

        // Search queries -> routed to selected search engine
        assertEquals(
            "https://www.google.com/search?q=how%20to%20use%20claude",
            resolveAddressOrSearch("how to use claude", AegisSearchEngine.GOOGLE, customHome),
        )
        assertEquals(
            "https://www.bing.com/search?q=anthropic",
            resolveAddressOrSearch("anthropic", AegisSearchEngine.BING, customHome),
        )
        assertEquals(
            "https://www.perplexity.ai/search?q=claude.ai%20pricing",
            resolveAddressOrSearch("claude.ai pricing", AegisSearchEngine.PERPLEXITY, customHome),
        )
    }

    @Test
    fun bilingualStringsParityAndExactEngineLockNotice() {
        val zh = AegisStrings.forLanguage(AegisUiLanguage.ZH_CN)
        val en = AegisStrings.forLanguage(AegisUiLanguage.EN)

        assertEquals(
            "仅切换浏览器界面显示语言，网页内核始终锁定 English (US)，不会影响防关联环境。",
            zh.engineLanguageLockNotice,
        )
        assertEquals(
            "Changes browser UI text only. The web engine stays locked to English (US) to protect your isolated environment.",
            en.engineLanguageLockNotice,
        )

        val zhFields = listOf(
            zh.defaultSpaceName,
            zh.gateAllowedSuffix,
            zh.gateIntercepted,
            zh.gateVerifying,
            zh.closeAegisDesc,
            zh.purifyButton,
            zh.purifyingButton,
            zh.backDesc,
            zh.forwardDesc,
            zh.reloadDesc,
            zh.settingsDesc,
            zh.settingsTitle,
            zh.languageSectionTitle,
            zh.searchEngineSectionTitle,
            zh.homePageSectionTitle,
            zh.lockedProtectionSectionTitle,
            zh.webEngineLanguageLabel,
            zh.proxyGateLabel,
            zh.containerIsolationLabel,
            zh.privacySectionTitle,
            zh.privacyPurifyButton,
            zh.purifySharedTitle,
            zh.purifyIsolatedTitle,
            zh.backToConsoleButton,
            zh.retryVerificationButton,
            zh.networkOnlyNote,
        )
        val enFields = listOf(
            en.defaultSpaceName,
            en.gateAllowedSuffix,
            en.gateIntercepted,
            en.gateVerifying,
            en.closeAegisDesc,
            en.purifyButton,
            en.purifyingButton,
            en.backDesc,
            en.forwardDesc,
            en.reloadDesc,
            en.settingsDesc,
            en.settingsTitle,
            en.languageSectionTitle,
            en.searchEngineSectionTitle,
            en.homePageSectionTitle,
            en.lockedProtectionSectionTitle,
            en.webEngineLanguageLabel,
            en.proxyGateLabel,
            en.containerIsolationLabel,
            en.privacySectionTitle,
            en.privacyPurifyButton,
            en.purifySharedTitle,
            en.purifyIsolatedTitle,
            en.backToConsoleButton,
            en.retryVerificationButton,
            en.networkOnlyNote,
        )

        assertEquals(zhFields.size, enFields.size)
        zhFields.forEach { assertTrue("zh field should not be blank", it.isNotBlank()) }
        enFields.forEach { assertTrue("en field should not be blank", it.isNotBlank()) }
        zhFields.zip(enFields).forEach { (z, e) ->
            assertNotEquals("zh and en strings should differ", z, e)
        }

        // Formatting helpers substitute placeholders cleanly
        assertTrue(zh.formatMultiProfileWarning("118.0").contains("118.0"))
        assertTrue(en.formatMultiProfileWarning("118.0").contains("118.0"))
        assertTrue(zh.formatVerifyingTitle("主力").contains("主力"))
        assertTrue(en.formatVerifyingTitle("Work").contains("Work"))
        assertTrue(zh.formatPurifySharedBody("118.0").contains("118.0"))
        assertTrue(en.formatPurifySharedBody("118.0").contains("118.0"))
        assertTrue(zh.formatContainerIsolationShared("118.0").contains("118.0"))
        assertTrue(en.formatContainerIsolationShared("118.0").contains("118.0"))

        // Honest boundary: never promise ban immunity
        val allText = (zhFields + enFields + zh.engineLanguageLockNotice + en.engineLanguageLockNotice)
            .joinToString("\n")
        assertFalse(allText.contains("永不封号"))
        assertFalse(allText.contains("100% 防封"))
    }
}
