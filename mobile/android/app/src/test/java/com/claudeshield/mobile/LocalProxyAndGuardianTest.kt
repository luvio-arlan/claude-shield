package com.claudeshield.mobile

import com.claudeshield.mobile.core.GuardianRankEdition
import com.claudeshield.mobile.core.GuardianSerialStore
import com.claudeshield.mobile.core.LocalProxyAppDetector
import com.claudeshield.mobile.core.LocalRuleHandoffServer
import com.claudeshield.mobile.core.ShieldEventsWeeklySummary
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

class LocalProxyAndGuardianTest {

    @After
    fun tearDown() {
        LocalRuleHandoffServer.stopActive()
    }

    @Test
    fun localRuleHandoffServesLoopbackAndRejectsWrongTokenOrPost() {
        val sample = "# Claude Shield test\nDOMAIN-SUFFIX,claude.ai,Claude\n"
        val urlStr = LocalRuleHandoffServer.publish(
            filename = "claude-shield-clash.yaml",
            mimeType = "text/yaml; charset=utf-8",
            content = sample,
            ttlSeconds = 30L,
        )
        assertTrue(urlStr.startsWith("http://127.0.0.1:"))
        assertTrue(urlStr.endsWith("/claude-shield-clash.yaml"))
        assertFalse(LocalRuleHandoffServer.isDelivered(urlStr))

        // 1. Valid GET returns 200 + exact payload + Content-Disposition
        val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 3_000
            readTimeout = 3_000
        }
        assertEquals(200, conn.responseCode)
        val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
        assertEquals(sample, body)
        val deadline = System.currentTimeMillis() + 2_000
        while (!LocalRuleHandoffServer.isDelivered(urlStr) && System.currentTimeMillis() < deadline) {
            Thread.sleep(10)
        }
        assertTrue("a completed GET must count as honest delivery", LocalRuleHandoffServer.isDelivered(urlStr))
        assertTrue(conn.getHeaderField("Content-Disposition").orEmpty().contains("claude-shield-clash.yaml"))
        conn.disconnect()

        // 2. Wrong token path returns 404
        val badUrl = urlStr.replace("/r/", "/r/wrong")
        val badConn = (URL(badUrl).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 3_000
            readTimeout = 3_000
        }
        assertEquals(404, badConn.responseCode)
        badConn.disconnect()

        // 3. POST returns 405
        val postConn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            doOutput = true
            connectTimeout = 3_000
            readTimeout = 3_000
        }
        postConn.outputStream.use { it.write(byteArrayOf()) }
        assertEquals(405, postConn.responseCode)
        postConn.disconnect()
    }

    @Test
    fun handoffSanitizesUnsafeFilenames() {
        assertEquals("claude-shield-clash.yaml", LocalRuleHandoffServer.sanitizeFilename("claude-shield-clash.yaml"))
        assertEquals("claude-shield-rules.txt", LocalRuleHandoffServer.sanitizeFilename("../etc/passwd"))
        assertEquals("claude-shield-rules.txt", LocalRuleHandoffServer.sanitizeFilename("bad name.yaml"))
        assertEquals("claude-shield-rules.txt", LocalRuleHandoffServer.sanitizeFilename(""))
    }

    @Test
    fun buildsExpectedDeepLinksForAllSupportedAndroidProxyClients() {
        val local = "http://127.0.0.1:49152/r/abcdef01/claude-shield-clash.yaml"
        assertTrue(LocalProxyAppDetector.buildDeepLinkUris("flclash", local).first().startsWith("flclash://install-config?url="))
        assertTrue(LocalProxyAppDetector.buildDeepLinkUris("cmfa", local).first().startsWith("clashmeta://install-config?url="))
        assertTrue(LocalProxyAppDetector.buildDeepLinkUris("cfa", local).first().startsWith("clash://install-config?url="))
        assertTrue(LocalProxyAppDetector.buildDeepLinkUris("sfa", local).first().startsWith("sing-box://import-remote-profile?url="))
        assertTrue(LocalProxyAppDetector.buildDeepLinkUris("karing", local).first().startsWith("karing://install-config?url="))
        assertTrue(LocalProxyAppDetector.buildDeepLinkUris("surfboard", local).first().startsWith("surfboard:///install-config?url="))
        assertTrue(LocalProxyAppDetector.buildDeepLinkUris("hiddify", local).first().startsWith("hiddify://import/"))
    }

    @Test
    fun guardianRankCatalogAndSerialPoWMatchContract() {
        assertEquals(9, GuardianRankEdition.all.size)
        assertEquals("秉烛巡夜", GuardianRankEdition.resolve(0).title)
        assertEquals("听雨司更", GuardianRankEdition.resolve(40).title)
        assertEquals("天青执盾", GuardianRankEdition.resolve(200).title)
        assertEquals("海晏河清", GuardianRankEdition.resolve(1800).title)

        val power = GuardianRankEdition.computePower(
            ShieldEventsWeeklySummary(guardedDays = 10, protections = 5, telemetryBlocked = 80),
            totalEvents = 10,
        )
        assertEquals(10 * 12 + 5 * 15 + 80 / 4 + 10 * 2, power)

        assertEquals("NO.0042", GuardianSerialStore.formatSerial(42))
        assertEquals("NO.····", GuardianSerialStore.formatSerial(0))

        val digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        val nonce = GuardianSerialStore.solvePoW(digest)
        val powHash = MessageDigest.getInstance("SHA-256").digest("$digest:$nonce".toByteArray(Charsets.UTF_8))
        assertEquals(0.toByte(), powHash[0])
        assertEquals(0.toByte(), powHash[1])
    }
}
