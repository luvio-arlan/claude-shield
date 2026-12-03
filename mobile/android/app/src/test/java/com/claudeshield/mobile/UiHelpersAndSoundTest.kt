package com.claudeshield.mobile

import com.claudeshield.mobile.core.MobileGateStatus
import com.claudeshield.mobile.ui.audio.ShieldCardSounds
import com.claudeshield.mobile.ui.audio.ShieldSoundDsp
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.components.formatGateStatusHeadline
import com.claudeshield.mobile.ui.viewmodel.extractHttpSubscriptionUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class UiHelpersAndSoundTest {

    @Test
    fun extractHttpSubscriptionUrlAcceptsValidHttpAndRejectsYamlOrGarbage() {
        assertEquals(
            "https://sub.example.com/api/v1/client/subscribe?token=abc123",
            extractHttpSubscriptionUrl("  https://sub.example.com/api/v1/client/subscribe?token=abc123  "),
        )
        assertEquals(
            "http://node.my-airport.io:8443/sub",
            extractHttpSubscriptionUrl("http://node.my-airport.io:8443/sub"),
        )

        // Rejects YAML snippets, whitespace, quotes, non-HTTP schemes, and empty hosts
        assertNull(extractHttpSubscriptionUrl(null))
        assertNull(extractHttpSubscriptionUrl(""))
        assertNull(extractHttpSubscriptionUrl("   "))
        assertNull(extractHttpSubscriptionUrl("# Claude Shield — Clash Meta 防泄露规则\nrules:\n  - DOMAIN-SUFFIX,claude.ai,Claude"))
        assertNull(extractHttpSubscriptionUrl("https://sub.example.com/path with spaces"))
        assertNull(extractHttpSubscriptionUrl("https://sub.example.com/\"quoted\""))
        assertNull(extractHttpSubscriptionUrl("https://sub.example.com/\nsecond-line"))
        assertNull(extractHttpSubscriptionUrl("clash://install-config?url=https://a.com"))
        assertNull(extractHttpSubscriptionUrl("https://"))
        assertNull(extractHttpSubscriptionUrl("https://invalidhost"))
    }

    @Test
    fun formatGateStatusHeadlineNeverExposesRawRustEnumNames() {
        val rawTokens = listOf("frozen_sleep", "tripped_drift", "paused", "stopped")
        val cases = listOf(
            MobileGateStatus.stopped(),
            MobileGateStatus(running = true, port = 17891, mode = "open"),
            MobileGateStatus(running = true, port = 17891, mode = "frozen_sleep"),
            MobileGateStatus(running = true, port = 17891, mode = "tripped_drift"),
            MobileGateStatus(running = true, port = 17891, mode = "paused"),
        )

        for (status in cases) {
            val headline = formatGateStatusHeadline(status)
            assertTrue("headline must be non-blank", headline.isNotBlank())
            for (raw in rawTokens) {
                assertFalse("headline `$headline` leaked raw mode `$raw`", headline.contains(raw, ignoreCase = true))
            }
        }

        assertTrue(formatGateStatusHeadline(MobileGateStatus(running = true, port = 17891, mode = "open")).contains("17891"))
    }

    @Test
    fun soundDspSynthesizesAllUiSoundsAndNineDistinctSongCardSoundscapes() {
        // Every UI sound produces valid non-silent bounded PCM16 audio
        for (sound in ShieldSoundEngine.UiSound.entries) {
            val pcm = ShieldSoundDsp.synthesizeUi(sound)
            assertTrue("UI sound $sound should be non-empty", pcm.size > 400)
            val peak = pcm.maxOf { abs(it.toInt()) }
            assertTrue("UI sound $sound peak ($peak) should be audible", peak > 4_000)
            assertTrue("UI sound $sound peak ($peak) should remain bounded", peak <= Short.MAX_VALUE.toInt())
        }

        // All 9 Song Dynasty Guardian Pass cards synthesize distinct valid PCM16 soundscapes
        val signatures = mutableSetOf<Long>()
        for (level in 1..9) {
            val unlocked = ShieldCardSounds.synthesize(level = level, muted = false)
            val locked = ShieldCardSounds.synthesize(level = level, muted = true)
            assertTrue("LV.$level unlocked buffer should span >= 0.8s", unlocked.size >= (0.8 * ShieldSoundDsp.SAMPLE_RATE_INT).toInt())
            assertEquals("LV.$level locked and unlocked durations should match", unlocked.size, locked.size)

            val peakUnlocked = unlocked.maxOf { abs(it.toInt()) }
            val peakLocked = locked.maxOf { abs(it.toInt()) }
            assertTrue("LV.$level unlocked should be audible", peakUnlocked > 10_000)
            assertTrue("LV.$level locked should be audible", peakLocked > 5_000)

            // Anti-click 3ms fade-in / fade-out keeps start and end near zero
            assertTrue("LV.$level start should be anti-click ramped", abs(unlocked.first().toInt()) < 32)
            assertTrue("LV.$level end should be anti-click ramped", abs(unlocked.last().toInt()) < 32)

            // Hash a stride of samples to prove each level has its own distinct waveform
            var fp = 1469598103934665603L
            for (i in unlocked.indices step 97) {
                fp = (fp xor unlocked[i].toLong()) * 1099511628211L
            }
            signatures.add(fp)
        }
        assertEquals("All 9 card levels must produce distinct acoustic signatures", 9, signatures.size)

        // Calling ShieldSoundEngine without init() must safely no-op in pure JVM tests
        ShieldSoundEngine.play(ShieldSoundEngine.UiSound.PRIMARY_TAP)
        ShieldSoundEngine.playCardSignature(level = 5, unlocked = true)
        assertNotNull(ShieldSoundEngine.enabled.value)
    }
}
