package com.claudeshield.mobile

import com.claudeshield.mobile.core.CoopQrParseResult
import com.claudeshield.mobile.core.DesktopPhoneCheckSubmitOutcome
import com.claudeshield.mobile.core.GuardianClaimRequest
import com.claudeshield.mobile.core.MobileAuditReport
import com.claudeshield.mobile.core.MobileGateStatus
import com.claudeshield.mobile.core.MobileQuickGateCheck
import com.claudeshield.mobile.core.MobileRuleBundle
import com.claudeshield.mobile.core.MobileSpaceStoreSnapshot
import com.claudeshield.mobile.core.RiskScale
import com.claudeshield.mobile.core.RiskTone
import com.claudeshield.mobile.core.UpstreamSpec
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MobileModelsAndRiskScaleTest {

    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    @Test
    fun deserializesExactRustMobileAuditReportPayloadIncludingIpv6Status() {
        val raw = """
            {
              "checked_at": "2026-12-02 18:10:00",
              "exit_ip": "45.77.12.34",
              "expected_ip": "45.77.12.34",
              "ip_matched": true,
              "country_code": "US",
              "country": "United States",
              "region": "California",
              "city": "Los Angeles",
              "isp": "NTT America",
              "asn": "AS2914",
              "ip_type": "原生静态 ISP",
              "is_residential": true,
              "is_hosting": false,
              "is_proxy_or_vpn": false,
              "is_tor": false,
              "region_supported": true,
              "ip_timezone": "America/Los_Angeles",
              "device_timezone": "Asia/Shanghai",
              "timezone_aligned": false,
              "scamalytics_score": 5,
              "ippure_fraud_score": 10,
              "proxycheck_risk": 0,
              "ipquery_risk": 2,
              "combined_fraud_score": 5,
              "dns_ip": "1.1.1.1",
              "dns_geo": "United States - Cloudflare",
              "dns_leak": false,
              "dns_ecs_leak": false,
              "dns_verified": true,
              "ipv6_leak": false,
              "ipv6_exposed_ip": null,
              "ipv6_status": "inconclusive",
              "api_latency_ms": 142,
              "purity_score": 90,
              "grade": "S",
              "verdict": "极低风险 · 环境几乎无懈可击",
              "risk_headline": "放心用吧：网络环境几乎挑不出毛病，从网络这一层看，被风控的可能性很低。",
              "factors": [
                {
                  "severity": "warn",
                  "title": "手机系统时区与出口不一致",
                  "detail": "设备当前时区 Asia/Shanghai ≠ 出口时区 America/Los_Angeles",
                  "penalty": -10
                }
              ],
              "network_only_notice": "仅检测网络层（出口 IP、归属地、DNS/IPv6 泄露与时区对齐），不涉及支付卡、手机号或账号行为。"
            }
        """.trimIndent()

        val report = json.decodeFromString<MobileAuditReport>(raw)
        assertEquals("45.77.12.34", report.exitIp)
        assertEquals("US", report.countryCode)
        assertTrue(report.regionSupported)
        assertFalse(report.timezoneAligned)
        assertEquals("inconclusive", report.ipv6Status)
        assertEquals(90, report.purityScore)
        assertEquals("S", report.grade)
        assertEquals(142L, report.apiLatencyMs)
        assertEquals(1, report.factors.size)
        assertEquals(-10, report.factors.first().penalty)
    }

    @Test
    fun deserializesExactRustMobileGateStatusGenerationQuickCheckAndRuleBundle() {
        val gateJson = """
            {
              "running": true,
              "port": 49152,
              "mode": "frozen_sleep",
              "reason": "mobile_unverified",
              "active_space_id": "primary",
              "upstream_kind": "system_tun_direct",
              "generation": 7,
              "active_tunnels": 0,
              "total_allowed": 12,
              "blocked_telemetry": 3,
              "blocked_fail_closed": 1,
              "recent_audit": [
                {
                  "timestamp": "18:10:01",
                  "host": "statsig.anthropic.com",
                  "port": 443,
                  "proto": "CONNECT",
                  "action": "blocked_telemetry"
                }
              ]
            }
        """.trimIndent()

        val gate = json.decodeFromString<MobileGateStatus>(gateJson)
        assertTrue(gate.running)
        assertFalse(gate.isOpen)
        assertEquals(49152, gate.port)
        assertEquals(7L, gate.generation)
        assertEquals("frozen_sleep", gate.mode)
        assertEquals("mobile_unverified", gate.reason)
        assertEquals(1, gate.recentAudit.size)
        assertEquals("blocked_telemetry", gate.recentAudit.first().action)

        val quickJson = """
            {
              "ok": false,
              "reachable": false,
              "exit_ip": "无法连通",
              "expected_ip": "45.77.12.34",
              "country_code": null,
              "region_supported": false,
              "ip_matched": false,
              "latency_ms": null,
              "reason": "无法连通 Claude 边缘节点，已按安全优先阻止放行",
              "checked_at": "18:10:05"
            }
        """.trimIndent()
        val quick = json.decodeFromString<MobileQuickGateCheck>(quickJson)
        assertFalse(quick.ok)
        assertFalse(quick.reachable)

        val ruleJson = """
            {
              "client_id": "singbox",
              "display_name": "Sing-box",
              "filename": "claude-shield-singbox.json",
              "mime_type": "application/json; charset=utf-8",
              "content": "{\"dns\":{\"strategy\":\"ipv4_only\"}}",
              "install_hint": "合并到 Sing-box 配置",
              "rules_count": 5
            }
        """.trimIndent()
        val rule = json.decodeFromString<MobileRuleBundle>(ruleJson)
        assertEquals("singbox", rule.clientId)
        assertEquals("claude-shield-singbox.json", rule.filename)
        assertEquals(5, rule.rulesCount)
    }

    @Test
    fun deserializesSpaceStoreSnapshotCoopQrTrustedOriginAndUpstreamTransportProtected() {
        val spacesJson = """
            {
              "active_space_id": "ms-1234abcd",
              "spaces": [
                {
                  "id": "primary",
                  "name": "主力身份",
                  "color": "jade",
                  "expected_ip": "",
                  "target_tz": "America/Los_Angeles",
                  "country_code": "US",
                  "container_uuid": "11111111-1111-4111-8111-111111111111",
                  "is_primary": true,
                  "upstream_kind": "system_tun_direct",
                  "upstream_host": null,
                  "upstream_port": null,
                  "credential_ref": null,
                  "min_purity_score": 78
                },
                {
                  "id": "ms-1234abcd",
                  "name": "东京工作",
                  "color": "indigo",
                  "expected_ip": "104.28.1.9",
                  "target_tz": "Asia/Tokyo",
                  "country_code": "JP",
                  "container_uuid": "22222222-2222-4222-8222-222222222222",
                  "is_primary": false,
                  "upstream_kind": "remote_socks5",
                  "upstream_host": "jp.proxy.example",
                  "upstream_port": 1080,
                  "credential_ref": "ks_space_ms-1234abcd",
                  "min_purity_score": 80
                }
              ]
            }
        """.trimIndent()

        val snap = json.decodeFromString<MobileSpaceStoreSnapshot>(spacesJson)
        assertEquals(2, snap.spaces.size)
        assertEquals("ms-1234abcd", snap.activeSpace?.id)
        assertEquals("ks_space_ms-1234abcd", snap.activeSpace?.credentialRef)

        val spaceQrJson = """
            {
              "kind": "space_benchmark",
              "version": 1,
              "space_name": "主力 · 洛杉矶",
              "expected_ip": "45.77.12.34",
              "target_tz": "America/Los_Angeles",
              "country_code": "US",
              "min_purity_score": 78
            }
        """.trimIndent()
        val parsedSpace = json.decodeFromString<CoopQrParseResult>(spaceQrJson)
        assertTrue(parsedSpace is CoopQrParseResult.SpaceBenchmark)
        assertEquals("45.77.12.34", (parsedSpace as CoopQrParseResult.SpaceBenchmark).expectedIp)

        val phoneCheckTrustedJson = """
            {
              "kind": "desktop_phone_check",
              "submit_url": "http://192.168.1.42:54321/c/0123456789abcdef0123456789abcdef",
              "token": "0123456789abcdef0123456789abcdef",
              "is_lan": true,
              "host": "192.168.1.42",
              "port": 54321,
              "trusted_origin": true,
              "recipient_host": "192.168.1.42:54321"
            }
        """.trimIndent()
        val parsedTrusted = json.decodeFromString<CoopQrParseResult>(phoneCheckTrustedJson)
        assertTrue(parsedTrusted is CoopQrParseResult.DesktopPhoneCheck)
        val trusted = parsedTrusted as CoopQrParseResult.DesktopPhoneCheck
        assertTrue(trusted.isLan)
        assertTrue(trusted.trustedOrigin)
        assertEquals("192.168.1.42:54321", trusted.recipientHost)

        val phoneCheckUntrustedJson = """
            {
              "kind": "desktop_phone_check",
              "submit_url": "https://evil.example.com/c/0123456789abcdef0123456789abcdef",
              "token": "0123456789abcdef0123456789abcdef",
              "is_lan": false,
              "host": "evil.example.com",
              "port": 443,
              "trusted_origin": false,
              "recipient_host": "evil.example.com"
            }
        """.trimIndent()
        val parsedUntrusted = json.decodeFromString<CoopQrParseResult>(phoneCheckUntrustedJson)
            as CoopQrParseResult.DesktopPhoneCheck
        assertFalse(parsedUntrusted.trustedOrigin)
        assertEquals("evil.example.com", parsedUntrusted.recipientHost)

        val submitOutcomeJson = """
            {
              "ok": true,
              "status_code": 200,
              "recipient_host": "192.168.1.42:54321",
              "trusted_origin": true,
              "message": "已将移动端网络体检结果发送至 192.168.1.42:54321"
            }
        """.trimIndent()
        val submitOutcome = json.decodeFromString<DesktopPhoneCheckSubmitOutcome>(submitOutcomeJson)
        assertTrue(submitOutcome.ok)
        assertEquals(200, submitOutcome.statusCode)

        val upstreamEncoded = json.encodeToString(
            UpstreamSpec.serializer(),
            UpstreamSpec.RemoteSocks5(
                host = "proxy.example.com",
                port = 1080,
                username = "u",
                password = "p",
                transportProtected = true,
            ),
        )
        assertTrue(upstreamEncoded.contains("\"transport_protected\":true"))
    }

    @Test
    fun guardianClaimRequestEncodesRegistryShortKeysHAndN() {
        val req = GuardianClaimRequest(
            hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            nonce = 42195L,
        )
        val encoded = json.encodeToString(GuardianClaimRequest.serializer(), req)
        val obj = json.parseToJsonElement(encoded).jsonObject
        assertEquals(req.hash, obj["h"]?.jsonPrimitive?.content)
        assertEquals("42195", obj["n"]?.jsonPrimitive?.content)
        assertFalse(obj.containsKey("hash"))
        assertFalse(obj.containsKey("nonce"))
    }

    @Test
    fun riskScaleMatchesExactSharedRustThresholds() {
        val samples = listOf(100, 90, 89, 78, 77, 60, 59, 40, 39, 0)
        val grades = samples.map { RiskScale.levelFor(it).grade }
        assertEquals(listOf("S", "S", "A", "A", "B", "B", "C", "C", "F", "F"), grades)

        assertEquals(RiskTone.GOOD, RiskScale.levelFor(RiskScale.GRADE_A_MIN).tone)
        assertEquals(RiskTone.WARN, RiskScale.levelFor(RiskScale.GRADE_A_MIN - 1).tone)
        assertEquals(RiskTone.WARN, RiskScale.levelFor(RiskScale.GRADE_B_MIN).tone)
        assertEquals(RiskTone.DANGER, RiskScale.levelFor(RiskScale.GRADE_B_MIN - 1).tone)
        assertEquals(RiskTone.UNKNOWN, RiskScale.unknownLevel().tone)
        assertEquals("?", RiskScale.unknownLevel().grade)
        assertNotNull(RiskScale.NETWORK_ONLY_DISCLAIMER)
    }
}
