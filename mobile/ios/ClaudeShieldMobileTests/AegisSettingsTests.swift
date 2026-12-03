import XCTest
@testable import ClaudeShieldMobile

final class AegisSettingsTests: XCTestCase {
    func testUILanguageFromRawDefaultsToZhCNAndMapsEnglish() {
        XCTAssertEqual(AegisMobileUILanguage.from(raw: nil), .zhCN)
        XCTAssertEqual(AegisMobileUILanguage.from(raw: ""), .zhCN)
        XCTAssertEqual(AegisMobileUILanguage.from(raw: "   "), .zhCN)
        XCTAssertEqual(AegisMobileUILanguage.from(raw: "zh-CN"), .zhCN)
        XCTAssertEqual(AegisMobileUILanguage.from(raw: "fr-FR"), .zhCN)
        XCTAssertEqual(AegisMobileUILanguage.from(raw: "en"), .en)
        XCTAssertEqual(AegisMobileUILanguage.from(raw: "en-US"), .en)
        XCTAssertEqual(AegisMobileUILanguage.from(raw: "EN"), .en)

        XCTAssertEqual(AegisMobileUILanguage.zhCN.displayLabel, "简体中文")
        XCTAssertEqual(AegisMobileUILanguage.en.displayLabel, "English")
        XCTAssertEqual(AegisMobileUILanguage.allCases, [.zhCN, .en])
    }

    func testSearchEngineBuildsExpectedHTTPSQueryURLs() throws {
        XCTAssertEqual(AegisMobileSearchEngine.google.title, "Google")
        XCTAssertEqual(AegisMobileSearchEngine.bing.title, "Bing")
        XCTAssertEqual(AegisMobileSearchEngine.perplexity.title, "Perplexity")

        let gURL = try XCTUnwrap(AegisMobileSearchEngine.google.searchURL(for: "claude code"))
        XCTAssertEqual(gURL.scheme, "https")
        XCTAssertEqual(gURL.host, "www.google.com")
        XCTAssertEqual(gURL.path, "/search")
        XCTAssertEqual(URLComponents(url: gURL, resolvingAgainstBaseURL: false)?.queryItems?.first?.name, "q")
        XCTAssertEqual(URLComponents(url: gURL, resolvingAgainstBaseURL: false)?.queryItems?.first?.value, "claude code")

        let bURL = try XCTUnwrap(AegisMobileSearchEngine.bing.searchURL(for: "anthropic"))
        XCTAssertEqual(bURL.host, "www.bing.com")
        XCTAssertEqual(URLComponents(url: bURL, resolvingAgainstBaseURL: false)?.queryItems?.first?.value, "anthropic")

        let pURL = try XCTUnwrap(AegisMobileSearchEngine.perplexity.searchURL(for: "swift ui"))
        XCTAssertEqual(pURL.host, "www.perplexity.ai")
        XCTAssertEqual(URLComponents(url: pURL, resolvingAgainstBaseURL: false)?.queryItems?.first?.value, "swift ui")

        XCTAssertNil(AegisMobileSearchEngine.google.searchURL(for: "   "))
    }

    func testHomePresetsExposeExpectedURLsAndLocalizedLabels() {
        XCTAssertEqual(AegisMobileHomePreset.claude.url.absoluteString, "https://claude.ai/")
        XCTAssertEqual(AegisMobileHomePreset.console.url.absoluteString, "https://console.anthropic.com/")
        XCTAssertEqual(AegisMobileHomePreset.docs.url.absoluteString, "https://docs.claude.com/")

        for preset in AegisMobileHomePreset.allCases {
            XCTAssertFalse(preset.label(for: .zhCN).isEmpty)
            XCTAssertFalse(preset.label(for: .en).isEmpty)
        }
    }

    func testAddressResolverHandlesBlankHTTPBareDomainAndSearchQueries() {
        let home = AegisMobileHomePreset.console.url

        // Blank -> homeURL
        XCTAssertEqual(
            AegisAddressResolver.resolve("", engine: .google, homeURL: home),
            "https://console.anthropic.com/"
        )
        XCTAssertEqual(
            AegisAddressResolver.resolve("   \n ", engine: .bing, homeURL: home),
            "https://console.anthropic.com/"
        )

        // http:// -> HTTPS-upgraded URL; https:// preserved
        XCTAssertEqual(
            AegisAddressResolver.resolve("http://example.com/path?a=1", engine: .google, homeURL: home),
            "https://example.com/path?a=1"
        )
        XCTAssertEqual(
            AegisAddressResolver.resolve("https://docs.claude.com/en/home", engine: .google, homeURL: home),
            "https://docs.claude.com/en/home"
        )

        // Bare domain -> https://<trimmed>
        XCTAssertEqual(
            AegisAddressResolver.resolve("claude.ai", engine: .google, homeURL: home),
            "https://claude.ai"
        )
        XCTAssertEqual(
            AegisAddressResolver.resolve("docs.claude.com/api", engine: .perplexity, homeURL: home),
            "https://docs.claude.com/api"
        )

        // Keywords / phrases -> search engine URL
        let queryResolved = AegisAddressResolver.resolve("claude opus pricing", engine: .perplexity, homeURL: home)
        XCTAssertTrue(queryResolved.hasPrefix("https://www.perplexity.ai/search?q="))

        let singleWord = AegisAddressResolver.resolve("anthropic", engine: .bing, homeURL: home)
        XCTAssertEqual(singleWord, "https://www.bing.com/search?q=anthropic")

        // Dotted phrase with space is a search query, not a bare domain
        let dottedPhrase = AegisAddressResolver.resolve("hello world.test", engine: .google, homeURL: home)
        XCTAssertTrue(dottedPhrase.hasPrefix("https://www.google.com/search?q="))
    }

    @MainActor
    func testMobileSettingsPersistsToIsolatedUserDefaultsSuite() throws {
        let suiteName = "com.local.claude.shield.tests.aegis.settings.\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        defaults.removePersistentDomain(forName: suiteName)
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let initial = AegisMobileSettings(defaults: defaults)
        XCTAssertEqual(initial.uiLanguage, .zhCN)
        XCTAssertEqual(initial.searchEngine, .google)
        XCTAssertEqual(initial.homePreset, .claude)

        initial.uiLanguage = .en
        initial.searchEngine = .perplexity
        initial.homePreset = .docs

        XCTAssertEqual(defaults.string(forKey: AegisMobileSettings.uiLanguageKey), "en")
        XCTAssertEqual(defaults.string(forKey: AegisMobileSettings.searchEngineKey), "perplexity")
        XCTAssertEqual(defaults.string(forKey: AegisMobileSettings.homePresetKey), "docs")

        // Reload in a fresh instance backed by the same suite
        let reloaded = AegisMobileSettings(defaults: defaults)
        XCTAssertEqual(reloaded.uiLanguage, .en)
        XCTAssertEqual(reloaded.searchEngine, .perplexity)
        XCTAssertEqual(reloaded.homePreset, .docs)

        // Engine Accept-Language constant remains untouched regardless of UI language toggle
        XCTAssertEqual(AegisSpaceSession.pinnedAcceptLanguage, "en-US,en;q=0.9")
    }

    func testMobileStringsBilingualParityEngineLockNoticeAndHonestCopy() {
        let zh = AegisMobileStrings.of(.zhCN)
        let en = AegisMobileStrings.of(.en)

        XCTAssertEqual(
            zh.uiLanguageEngineLockNotice,
            "仅切换浏览器界面显示语言，网页内核始终锁定 English (US)，不会影响防关联环境。"
        )
        XCTAssertEqual(
            en.uiLanguageEngineLockNotice,
            "Changes browser UI text only. The web engine stays locked to English (US) to protect your isolated environment."
        )

        let zhFields = [
            zh.defaultSpaceName, zh.gateOpenChip, zh.gateBlockedChip,
            zh.openSettingsA11y, zh.closeBrowserA11y, zh.goHomeA11y,
            zh.dismissError, zh.initializingContainer,
            zh.launchGuardTitle, zh.launchGuardSubtitle,
            zh.guardTrippedDrift, zh.guardAuditRequired, zh.guardUnverifiedFallback,
            zh.detectedExitLabel, zh.spaceAnchorLabel,
            zh.recheckingExit, zh.recheckExit, zh.backToRadar,
            zh.spacePurifyButton, zh.purifyConfirmTitle, zh.purifyConfirmAction, zh.purifyConfirmMessage,
            zh.cancel, zh.switchSpaceTitle, zh.done,
            zh.settingsTitle, zh.uiLanguageSectionTitle, zh.uiLanguageEngineLockNotice,
            zh.searchEngineSectionTitle, zh.homePageSectionTitle,
            zh.lockedProtectionSectionTitle, zh.protectionEngineLangValue,
            zh.protectionGateLabel, zh.protectionStoreLabel, zh.protectionBlockerLabel,
            zh.networkBoundaryNote, zh.purifyActionTitle, zh.purifyActionHint,
        ]
        let enFields = [
            en.defaultSpaceName, en.gateOpenChip, en.gateBlockedChip,
            en.openSettingsA11y, en.closeBrowserA11y, en.goHomeA11y,
            en.dismissError, en.initializingContainer,
            en.launchGuardTitle, en.launchGuardSubtitle,
            en.guardTrippedDrift, en.guardAuditRequired, en.guardUnverifiedFallback,
            en.detectedExitLabel, en.spaceAnchorLabel,
            en.recheckingExit, en.recheckExit, en.backToRadar,
            en.spacePurifyButton, en.purifyConfirmTitle, en.purifyConfirmAction, en.purifyConfirmMessage,
            en.cancel, en.switchSpaceTitle, en.done,
            en.settingsTitle, en.uiLanguageSectionTitle, en.uiLanguageEngineLockNotice,
            en.searchEngineSectionTitle, en.homePageSectionTitle,
            en.lockedProtectionSectionTitle, en.protectionEngineLangValue,
            en.protectionGateLabel, en.protectionStoreLabel, en.protectionBlockerLabel,
            en.networkBoundaryNote, en.purifyActionTitle, en.purifyActionHint,
        ]

        XCTAssertEqual(zhFields.count, enFields.count)
        for field in zhFields + enFields {
            XCTAssertFalse(field.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            for forbidden in ["永不封号", "100% 防封", "不会封号", "绝不封号", "100% 安全"] {
                XCTAssertFalse(field.contains(forbidden), "Found forbidden over-promising copy: \(forbidden)")
            }
        }

        XCTAssertNotEqual(zh.settingsTitle, en.settingsTitle)
        XCTAssertEqual(zh.protectionEngineLangValue, "English (US)")
        XCTAssertEqual(en.protectionEngineLangValue, "English (US)")
    }
}
