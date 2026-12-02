package com.claudeshield.mobile

import com.claudeshield.mobile.core.AndroidCredentialVault
import com.claudeshield.mobile.core.FailClosedGatePolicy
import com.claudeshield.mobile.core.MobileAuditReport
import com.claudeshield.mobile.core.MobileQuickGateCheck
import com.claudeshield.mobile.core.MobileSpaceConfig
import com.claudeshield.mobile.core.MobileSpaceUpsertInput
import com.claudeshield.mobile.core.ShieldRepository
import com.claudeshield.mobile.core.UpstreamSpec
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CredentialVaultAndGateStateTest {

    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    @Test
    fun credentialAliasLifecycleAndZeroSecretsInSpaceConfigJson() {
        val store = InMemoryCredentialStore()
        val alias = AndroidCredentialVault.makeAlias("ms-jp01")
        assertTrue(store.save(alias, "alice-user", "top-secret-token"))
        assertTrue(store.has(alias))

        val loaded = store.load(alias)
        assertNotNull(loaded)
        assertEquals("alice-user", loaded?.username)
        assertEquals("top-secret-token", loaded?.secret)
        // Redacted toString never leaks credentials
        assertFalse(loaded.toString().contains("alice-user"))
        assertFalse(loaded.toString().contains("top-secret-token"))

        // Space config only references alias, never secret fields
        val space = MobileSpaceConfig(
            id = "ms-jp01",
            name = "东京备用",
            color = "indigo",
            expectedIp = "104.28.1.9",
            targetTz = "Asia/Tokyo",
            countryCode = "JP",
            containerUuid = "33333333-3333-4333-8333-333333333333",
            isPrimary = false,
            upstreamKind = "remote_socks5",
            upstreamHost = "jp.proxy.example",
            upstreamPort = 1080,
            credentialRef = alias,
            minPurityScore = 78,
        )
        val encodedSpace = json.encodeToString(space)
        assertFalse(encodedSpace.contains("alice-user"))
        assertFalse(encodedSpace.contains("top-secret-token"))
        assertFalse(encodedSpace.contains("\"password\""))
        assertTrue(encodedSpace.contains(alias))

        // Repository hydrates in-memory UpstreamSpec strictly from CredentialStore and propagates VPN transport flag
        val repo = ShieldRepository(store, "/tmp/nonexistent-shield-test", isVpnActiveProvider = { true })
        val spec = repo.buildUpstreamSpec(space)
        assertTrue(spec is UpstreamSpec.RemoteSocks5)
        val s5 = spec as UpstreamSpec.RemoteSocks5
        assertEquals("alice-user", s5.username)
        assertEquals("top-secret-token", s5.password)
        assertTrue(s5.transportProtected)
        assertFalse(s5.toString().contains("top-secret-token"))

        val unprotectedSpec = repo.buildUpstreamSpec(space, transportProtected = false) as UpstreamSpec.RemoteSocks5
        assertFalse(unprotectedSpec.transportProtected)

        store.delete(alias)
        assertFalse(store.has(alias))
        assertNull(store.load(alias))
    }

    @Test
    fun stagedCredentialRollbackPreservesPreviousAliasWhenRustReturnsOkFalse() {
        val store = InMemoryCredentialStore()
        val oldAlias = "cred_old_existing_alias"
        assertTrue(store.save(oldAlias, "old-user", "old-secret"))
        val repo = ShieldRepository(store, "/tmp/nonexistent-shield-test")

        val capturedPayloads = mutableListOf<String>()
        val failedOutcomeJson = """
            {
              "ok": false,
              "message": "上游代理主机地址格式无效",
              "store": {
                "active_space_id": "primary",
                "spaces": []
              }
            }
        """.trimIndent()

        // 1. Update with new credentials -> Rust returns ok=false -> staged alias rolled back, old alias intact!
        val resFail = repo.upsertSpaceWithExecutor(
            input = MobileSpaceUpsertInput(
                id = "ms-jp01",
                name = "东京备用",
                upstreamKind = "remote_socks5",
                upstreamHost = "bad host!",
                upstreamPort = 1080,
                credentialRef = oldAlias,
            ),
            proxyUsername = "new-user",
            proxySecret = "new-secret",
            clearCredentials = false,
            executor = { payload ->
                capturedPayloads.add(payload)
                failedOutcomeJson
            },
        )
        assertTrue(resFail.isSuccess)
        assertFalse(resFail.getOrThrow().ok)

        val stagedPayload = json.decodeFromString<MobileSpaceUpsertInput>(capturedPayloads.single())
        val stagedAlias = stagedPayload.credentialRef
        assertNotNull(stagedAlias)
        assertNotEquals(oldAlias, stagedAlias)
        // Staged alias must have been deleted on rollback
        assertFalse(store.has(stagedAlias!!))
        // Previous alias must still be untouched with original credentials
        assertTrue(store.has(oldAlias))
        assertEquals("old-secret", store.load(oldAlias)?.secret)

        // 2. Clear credentials -> Rust returns ok=false -> old alias must NOT be deleted!
        val resClearFail = repo.upsertSpaceWithExecutor(
            input = MobileSpaceUpsertInput(
                id = "ms-jp01",
                name = "东京备用",
                upstreamKind = "remote_socks5",
                upstreamHost = "jp.proxy.example",
                upstreamPort = 1080,
                credentialRef = oldAlias,
            ),
            clearCredentials = true,
            executor = { failedOutcomeJson },
        )
        assertTrue(resClearFail.isSuccess)
        assertFalse(resClearFail.getOrThrow().ok)
        assertTrue(store.has(oldAlias))

        // 3. Commit with Rust ok=true -> staged alias kept, previous alias cleaned up!
        val okOutcomeJson = """
            {
              "ok": true,
              "message": "已保存身份空间",
              "store": {
                "active_space_id": "ms-jp01",
                "spaces": [
                  {
                    "id": "ms-jp01",
                    "name": "东京备用",
                    "color": "indigo",
                    "expected_ip": "104.28.1.9",
                    "target_tz": "Asia/Tokyo",
                    "country_code": "JP",
                    "container_uuid": "33333333-3333-4333-8333-333333333333",
                    "is_primary": false,
                    "upstream_kind": "remote_socks5",
                    "upstream_host": "jp.proxy.example",
                    "upstream_port": 1080,
                    "credential_ref": "cred_committed_snapshot",
                    "min_purity_score": 78
                  }
                ]
              }
            }
        """.trimIndent()
        var committedAlias: String? = null
        val resOk = repo.upsertSpaceWithExecutor(
            input = MobileSpaceUpsertInput(
                id = "ms-jp01",
                name = "东京备用",
                upstreamKind = "remote_socks5",
                upstreamHost = "jp.proxy.example",
                upstreamPort = 1080,
                credentialRef = oldAlias,
            ),
            proxyUsername = "final-user",
            proxySecret = "final-secret",
            clearCredentials = false,
            executor = { payload ->
                committedAlias = json.decodeFromString<MobileSpaceUpsertInput>(payload).credentialRef
                okOutcomeJson
            },
        )
        assertTrue(resOk.isSuccess)
        assertTrue(resOk.getOrThrow().ok)
        assertNotNull(committedAlias)
        assertTrue(store.has(committedAlias!!))
        assertEquals("final-secret", store.load(committedAlias!!)?.secret)
        assertFalse(store.has(oldAlias))

        // 4. #017: Subsequent failed upsert preserves the last committed snapshot (not a bogus failed store)
        val rolledBackOutcomeJson = """
            {
              "ok": false,
              "message": "保存失败：端口非法",
              "store": {
                "active_space_id": "ms-jp01",
                "spaces": [
                  {
                    "id": "ms-jp01",
                    "name": "东京备用",
                    "color": "indigo",
                    "expected_ip": "104.28.1.9",
                    "target_tz": "Asia/Tokyo",
                    "country_code": "JP",
                    "container_uuid": "33333333-3333-4333-8333-333333333333",
                    "is_primary": false,
                    "upstream_kind": "remote_socks5",
                    "upstream_host": "jp.proxy.example",
                    "upstream_port": 1080,
                    "credential_ref": "cred_rolled_back_phantom",
                    "min_purity_score": 78
                  }
                ]
              }
            }
        """.trimIndent()
        val resSubsequentFail = repo.upsertSpaceWithExecutor(
            input = MobileSpaceUpsertInput(
                id = "ms-jp01",
                name = "东京备用",
                upstreamKind = "remote_socks5",
                upstreamHost = "jp.proxy.example",
                upstreamPort = 1080,
                credentialRef = committedAlias,
            ),
            proxyUsername = "bad-user",
            proxySecret = "bad-secret",
            clearCredentials = false,
            executor = { rolledBackOutcomeJson },
        )
        assertTrue(resSubsequentFail.isSuccess)
        val failOutcome = resSubsequentFail.getOrThrow()
        assertFalse(failOutcome.ok)
        assertEquals("cred_committed_snapshot", failOutcome.store.activeSpace?.credentialRef)
        assertEquals("cred_committed_snapshot", repo.lastCommittedSpacesSnapshot()?.activeSpace?.credentialRef)
    }

    @Test
    fun failClosedGatePolicyHandlesUnreachableRegionAndMinPurityScoreHonestly() {
        // 1. VPN dropped with SystemTunDirect -> tripped_drift
        val vpnDropped = FailClosedGatePolicy.decideAfterQuickCheck(
            vpnActive = false,
            upstreamIsRemote = false,
            check = MobileQuickGateCheck(
                ok = true,
                reachable = true,
                exitIp = "45.77.12.34",
                countryCode = "US",
                regionSupported = true,
                ipMatched = true,
                checkedAt = "18:00:00",
            ),
        )
        assertFalse(vpnDropped.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_TRIPPED_DRIFT, vpnDropped.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_VPN_DROPPED, vpnDropped.reason)

        // 2. #020: Unreachable probe MUST freeze as unverified (NOT mislabeled as region_banned!)
        val unreachable = FailClosedGatePolicy.decideAfterQuickCheck(
            vpnActive = true,
            upstreamIsRemote = false,
            check = MobileQuickGateCheck(
                ok = false,
                reachable = false,
                exitIp = "无法连通",
                countryCode = null,
                regionSupported = false,
                ipMatched = false,
                reason = "无法连通 Claude 边缘节点，已按安全优先阻止放行",
                checkedAt = "18:00:00",
            ),
        )
        assertFalse(unreachable.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_FROZEN_SLEEP, unreachable.nextMode)
        assertNotEquals(FailClosedGatePolicy.REASON_REGION_BANNED, unreachable.reason)

        // 3. Confirmed reachable + unsupported region -> tripped_drift + region_banned
        val bannedRegion = FailClosedGatePolicy.decideAfterQuickCheck(
            vpnActive = true,
            upstreamIsRemote = false,
            check = MobileQuickGateCheck(
                ok = false,
                reachable = true,
                exitIp = "1.2.3.4",
                countryCode = "CN",
                regionSupported = false,
                ipMatched = true,
                reason = "不支持地区",
                checkedAt = "18:00:01",
            ),
        )
        assertFalse(bannedRegion.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_TRIPPED_DRIFT, bannedRegion.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_REGION_BANNED, bannedRegion.reason)

        // 4. IP drifted from space anchor -> tripped_drift
        val drifted = FailClosedGatePolicy.decideAfterQuickCheck(
            vpnActive = true,
            upstreamIsRemote = false,
            check = MobileQuickGateCheck(
                ok = false,
                reachable = true,
                exitIp = "99.88.77.66",
                expectedIp = "45.77.12.34",
                countryCode = "US",
                regionSupported = true,
                ipMatched = false,
                reason = "出口漂移",
                checkedAt = "18:00:02",
            ),
        )
        assertFalse(drifted.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_TRIPPED_DRIFT, drifted.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_IP_DRIFT, drifted.reason)

        // 5. Verified remote upstream allowed even without OS VPN
        val verifiedRemote = FailClosedGatePolicy.decideAfterQuickCheck(
            vpnActive = false,
            upstreamIsRemote = true,
            check = MobileQuickGateCheck(
                ok = true,
                reachable = true,
                exitIp = "104.28.1.9",
                expectedIp = "104.28.1.9",
                countryCode = "JP",
                regionSupported = true,
                ipMatched = true,
                latencyMs = 95,
                checkedAt = "18:00:03",
            ),
        )
        assertTrue(verifiedRemote.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_OPEN, verifiedRemote.nextMode)
        assertNull(verifiedRemote.reason)

        // 6. #022: decideAfterFullAudit enforces space.minPurityScore
        val space = MobileSpaceConfig(
            id = "primary",
            name = "主力身份",
            color = "jade",
            expectedIp = "45.77.12.34",
            targetTz = "America/Los_Angeles",
            countryCode = "US",
            containerUuid = "11111111-1111-4111-8111-111111111111",
            isPrimary = true,
            minPurityScore = 82,
        )
        val baseAudit = MobileAuditReport(
            checkedAt = "2026-12-02 18:10:00",
            exitIp = "45.77.12.34",
            expectedIp = "45.77.12.34",
            ipMatched = true,
            countryCode = "US",
            country = "United States",
            city = "Los Angeles",
            isp = "NTT",
            asn = "AS2914",
            ipType = "原生静态 ISP",
            isResidential = true,
            isHosting = false,
            isProxyOrVpn = false,
            isTor = false,
            regionSupported = true,
            timezoneAligned = true,
            dnsLeak = false,
            dnsEcsLeak = false,
            dnsVerified = true,
            ipv6Leak = false,
            ipv6Status = "unreachable",
            purityScore = 75,
            grade = "B",
            verdict = "中等风险",
            riskHeadline = "有几处细节露了破绽",
        )
        val belowThreshold = FailClosedGatePolicy.decideAfterFullAudit(
            vpnActive = true,
            upstreamIsRemote = false,
            space = space,
            audit = baseAudit,
        )
        assertFalse(belowThreshold.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_FROZEN_SLEEP, belowThreshold.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_PURITY_BELOW_THRESHOLD, belowThreshold.reason)

        val meetsThreshold = FailClosedGatePolicy.decideAfterFullAudit(
            vpnActive = true,
            upstreamIsRemote = false,
            space = space,
            audit = baseAudit.copy(purityScore = 85, grade = "A"),
        )
        assertTrue(meetsThreshold.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_OPEN, meetsThreshold.nextMode)

        // 6b. #022: decideGateOpenWithFullAudit requires qualifying full audit on EVERY gate-opening path
        val passingQuickCheck = MobileQuickGateCheck(
            ok = true,
            reachable = true,
            exitIp = "45.77.12.34",
            expectedIp = "45.77.12.34",
            countryCode = "US",
            regionSupported = true,
            ipMatched = true,
            checkedAt = "18:10:01",
        )
        // Quick check alone without a full audit MUST stay closed (cannot bypass space.minPurityScore)
        val noAudit = FailClosedGatePolicy.decideGateOpenWithFullAudit(
            vpnActive = true,
            upstreamIsRemote = false,
            space = space,
            check = passingQuickCheck,
            audit = null,
        )
        assertFalse(noAudit.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_FROZEN_SLEEP, noAudit.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_AUDIT_REQUIRED, noAudit.reason)

        // Stale audit for a different exit IP MUST NOT authorize the new exit IP
        val mismatchedIpAudit = FailClosedGatePolicy.decideGateOpenWithFullAudit(
            vpnActive = true,
            upstreamIsRemote = false,
            space = space,
            check = passingQuickCheck,
            audit = baseAudit.copy(exitIp = "88.77.66.55", purityScore = 95, grade = "S"),
        )
        assertFalse(mismatchedIpAudit.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_FROZEN_SLEEP, mismatchedIpAudit.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_AUDIT_REQUIRED, mismatchedIpAudit.reason)

        // Matching exit IP but purityScore < space.minPurityScore MUST be rejected
        val lowPurityOnGateOpen = FailClosedGatePolicy.decideGateOpenWithFullAudit(
            vpnActive = true,
            upstreamIsRemote = false,
            space = space,
            check = passingQuickCheck,
            audit = baseAudit.copy(purityScore = 75, grade = "B"),
        )
        assertFalse(lowPurityOnGateOpen.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_FROZEN_SLEEP, lowPurityOnGateOpen.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_PURITY_BELOW_THRESHOLD, lowPurityOnGateOpen.reason)

        // System TUN space with VPN dropped MUST be rejected even with high-score matching audit
        val vpnLostOnGateOpen = FailClosedGatePolicy.decideGateOpenWithFullAudit(
            vpnActive = false,
            upstreamIsRemote = false,
            space = space,
            check = passingQuickCheck,
            audit = baseAudit.copy(purityScore = 90, grade = "A"),
        )
        assertFalse(vpnLostOnGateOpen.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_TRIPPED_DRIFT, vpnLostOnGateOpen.nextMode)
        assertEquals(FailClosedGatePolicy.REASON_VPN_DROPPED, vpnLostOnGateOpen.reason)

        // Matching exit IP + compliant region + VPN active + score >= minPurityScore -> OPEN
        val qualifiedGateOpen = FailClosedGatePolicy.decideGateOpenWithFullAudit(
            vpnActive = true,
            upstreamIsRemote = false,
            space = space,
            check = passingQuickCheck,
            audit = baseAudit.copy(purityScore = 88, grade = "A"),
        )
        assertTrue(qualifiedGateOpen.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_OPEN, qualifiedGateOpen.nextMode)
        assertNull(qualifiedGateOpen.reason)

        // 7. Network loss transitions fail-closed immediately
        val lostVpn = FailClosedGatePolicy.decideOnNetworkLoss(vpnLost = true)
        assertFalse(lostVpn.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_TRIPPED_DRIFT, lostVpn.nextMode)

        val wifiTo5g = FailClosedGatePolicy.decideOnNetworkLoss(vpnLost = false)
        assertFalse(wifiTo5g.allowTraffic)
        assertEquals(FailClosedGatePolicy.MODE_FROZEN_SLEEP, wifiTo5g.nextMode)
    }
}
