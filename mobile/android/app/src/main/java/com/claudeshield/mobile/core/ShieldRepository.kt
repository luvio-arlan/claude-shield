package com.claudeshield.mobile.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import java.util.Locale
import java.util.TimeZone
import java.util.UUID

/**
 * Pure fail-closed gate decision helper shared by repository, Aegis browser, and JVM tests.
 */
object FailClosedGatePolicy {
    const val MODE_OPEN = "open"
    const val MODE_FROZEN_SLEEP = "frozen_sleep"
    const val MODE_TRIPPED_DRIFT = "tripped_drift"
    const val MODE_PAUSED = "paused"

    const val REASON_VPN_DROPPED = "vpn_dropped"
    const val REASON_NETWORK_CHANGED = "network_changed"
    const val REASON_IP_DRIFT = "ip_drift"
    const val REASON_REGION_BANNED = "region_banned"
    const val REASON_UNVERIFIED = "mobile_unverified"
    const val REASON_PURITY_BELOW_THRESHOLD = "purity_below_threshold"
    const val REASON_AUDIT_REQUIRED = "full_audit_required"
    const val REASON_GENERATION_STALE = "generation_stale"

    data class GateDecision(
        val nextMode: String,
        val reason: String?,
        val allowTraffic: Boolean,
    )

    fun decideAfterQuickCheck(
        vpnActive: Boolean,
        upstreamIsRemote: Boolean,
        check: MobileQuickGateCheck?,
    ): GateDecision {
        if (!vpnActive && !upstreamIsRemote) {
            return GateDecision(MODE_TRIPPED_DRIFT, REASON_VPN_DROPPED, allowTraffic = false)
        }
        if (check == null || !check.reachable) {
            return GateDecision(
                MODE_FROZEN_SLEEP,
                check?.reason ?: REASON_UNVERIFIED,
                allowTraffic = false,
            )
        }
        if (!check.countryCode.isNullOrBlank() && !check.regionSupported) {
            return GateDecision(MODE_TRIPPED_DRIFT, REASON_REGION_BANNED, allowTraffic = false)
        }
        if (!check.regionSupported) {
            return GateDecision(
                MODE_FROZEN_SLEEP,
                check.reason ?: REASON_UNVERIFIED,
                allowTraffic = false,
            )
        }
        if (!check.ipMatched) {
            return GateDecision(MODE_TRIPPED_DRIFT, REASON_IP_DRIFT, allowTraffic = false)
        }
        if (!check.ok) {
            return GateDecision(
                MODE_FROZEN_SLEEP,
                check.reason ?: REASON_UNVERIFIED,
                allowTraffic = false,
            )
        }
        return GateDecision(MODE_OPEN, null, allowTraffic = true)
    }

    /**
     * Evaluates a full [MobileAuditReport] against a space's admission rules, including
     * `space.minPurityScore`. Only allows opening when exit is reachable, region is supported,
     * anchor IP matches, and purity score meets `minPurityScore`.
     */
    fun decideAfterFullAudit(
        vpnActive: Boolean,
        upstreamIsRemote: Boolean,
        space: MobileSpaceConfig,
        audit: MobileAuditReport?,
    ): GateDecision {
        if (!vpnActive && !upstreamIsRemote) {
            return GateDecision(MODE_TRIPPED_DRIFT, REASON_VPN_DROPPED, allowTraffic = false)
        }
        if (audit == null || audit.grade == "?" || audit.exitIp == "无法连通") {
            return GateDecision(MODE_FROZEN_SLEEP, REASON_UNVERIFIED, allowTraffic = false)
        }
        if (audit.countryCode != "??" && audit.countryCode.isNotBlank() && !audit.regionSupported) {
            return GateDecision(MODE_TRIPPED_DRIFT, REASON_REGION_BANNED, allowTraffic = false)
        }
        if (!audit.ipMatched) {
            return GateDecision(MODE_TRIPPED_DRIFT, REASON_IP_DRIFT, allowTraffic = false)
        }
        if (audit.purityScore < space.minPurityScore) {
            return GateDecision(
                MODE_FROZEN_SLEEP,
                REASON_PURITY_BELOW_THRESHOLD,
                allowTraffic = false,
            )
        }
        return GateDecision(MODE_OPEN, null, allowTraffic = true)
    }

    /**
     * Enforces `space.minPurityScore` on EVERY gate-opening path (`#022`):
     * Requires BOTH a passing quick-check AND a qualifying full [MobileAuditReport] matching the
     * current space's verified exit IP, compliant region, active VPN (when `system_tun_direct`),
     * and `audit.purityScore >= space.minPurityScore`. Never opens Aegis on quick-check alone.
     */
    fun decideGateOpenWithFullAudit(
        vpnActive: Boolean,
        upstreamIsRemote: Boolean,
        space: MobileSpaceConfig,
        check: MobileQuickGateCheck?,
        audit: MobileAuditReport?,
    ): GateDecision {
        val quickDecision = decideAfterQuickCheck(vpnActive, upstreamIsRemote, check)
        if (!quickDecision.allowTraffic) {
            return quickDecision
        }
        val verifiedExitIp = check?.exitIp?.trim().orEmpty()
        if (audit == null || verifiedExitIp.isEmpty() || audit.exitIp.trim() != verifiedExitIp) {
            return GateDecision(
                MODE_FROZEN_SLEEP,
                REASON_AUDIT_REQUIRED,
                allowTraffic = false,
            )
        }
        return decideAfterFullAudit(
            vpnActive = vpnActive,
            upstreamIsRemote = upstreamIsRemote,
            space = space,
            audit = audit,
        )
    }

    fun decideOnNetworkLoss(vpnLost: Boolean): GateDecision =
        if (vpnLost) {
            GateDecision(MODE_TRIPPED_DRIFT, REASON_VPN_DROPPED, allowTraffic = false)
        } else {
            GateDecision(MODE_FROZEN_SLEEP, REASON_NETWORK_CHANGED, allowTraffic = false)
        }
}

/**
 * Coroutine-based repository wrapping [NativeCoreBridge], [CredentialStore], and desktop LAN co-op.
 */
class ShieldRepository(
    val credentialStore: CredentialStore,
    private val dataDirPath: String,
    private val isVpnActiveProvider: () -> Boolean = { false },
) {
    val json: Json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        explicitNulls = false
    }

    @Volatile
    private var initialized = false

    @Volatile
    private var lastCommittedSpaces: MobileSpaceStoreSnapshot? = null

    fun lastCommittedSpacesSnapshot(): MobileSpaceStoreSnapshot? = lastCommittedSpaces

    fun ensureInitialized(): Boolean {
        if (initialized) return true
        if (!NativeCoreBridge.isLoaded) return false
        val ok = NativeCoreBridge.nativeInit(dataDirPath)
        initialized = ok
        return ok
    }

    fun coreVersion(): String =
        if (NativeCoreBridge.isLoaded) NativeCoreBridge.nativeVersion() else "5.0.9"

    fun buildUpstreamSpec(
        space: MobileSpaceConfig?,
        transportProtected: Boolean = isVpnActiveProvider(),
    ): UpstreamSpec {
        if (space == null) return UpstreamSpec.SystemTunDirect
        val host = space.upstreamHost?.trim().orEmpty()
        val port = space.upstreamPort ?: 0
        if (host.isEmpty() || port <= 0) return UpstreamSpec.SystemTunDirect
        val cred = space.credentialRef?.let { credentialStore.load(it) }
        return when (space.upstreamKind) {
            "remote_http_connect" -> UpstreamSpec.RemoteHttpConnect(
                host = host,
                port = port,
                username = cred?.username?.takeIf { it.isNotEmpty() },
                password = cred?.secret?.takeIf { it.isNotEmpty() },
                transportProtected = transportProtected,
            )
            "remote_socks5" -> UpstreamSpec.RemoteSocks5(
                host = host,
                port = port,
                username = cred?.username?.takeIf { it.isNotEmpty() },
                password = cred?.secret?.takeIf { it.isNotEmpty() },
                transportProtected = transportProtected,
            )
            else -> UpstreamSpec.SystemTunDirect
        }
    }

    fun encodeUpstream(spec: UpstreamSpec): String =
        json.encodeToString(UpstreamSpec.serializer(), spec)

    suspend fun loadSpaces(): Result<MobileSpaceStoreSnapshot> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        decodeOrError<MobileSpaceStoreSnapshot>(NativeCoreBridge.nativeSpacesJson()).also { res ->
            res.onSuccess { snapshot -> lastCommittedSpaces = snapshot }
        }
    }

    /**
     * Stages new/modified proxy credentials under a fresh alias BEFORE persisting in Rust,
     * verifies `outcome.ok == true`, and rolls back cleanly on any failure without losing the
     * previous alias.
     */
    suspend fun upsertSpace(
        input: MobileSpaceUpsertInput,
        proxyUsername: String? = null,
        proxySecret: String? = null,
        clearCredentials: Boolean = false,
    ): Result<MobileSpaceActionOutcome> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        upsertSpaceWithExecutor(
            input = input,
            proxyUsername = proxyUsername,
            proxySecret = proxySecret,
            clearCredentials = clearCredentials,
            executor = { payload -> NativeCoreBridge.nativeSpaceUpsertJson(payload) },
        )
    }

    internal fun upsertSpaceWithExecutor(
        input: MobileSpaceUpsertInput,
        proxyUsername: String? = null,
        proxySecret: String? = null,
        clearCredentials: Boolean = false,
        executor: (String) -> String,
    ): Result<MobileSpaceActionOutcome> {
        val previousAlias = input.credentialRef?.takeIf { it.isNotBlank() }
        val isRemote = input.upstreamKind != "system_tun_direct"
        val hasNewCreds = !proxyUsername.isNullOrBlank() || !proxySecret.isNullOrBlank()

        var stagedAlias: String? = null
        var deletePreviousOnCommit = false
        val finalInput = if (isRemote) {
            if (clearCredentials) {
                deletePreviousOnCommit = previousAlias != null
                input.copy(credentialRef = null)
            } else if (hasNewCreds) {
                val freshAlias = "cred_${UUID.randomUUID().toString().replace("-", "")}"
                val saved = credentialStore.save(freshAlias, proxyUsername.orEmpty(), proxySecret.orEmpty())
                if (!saved) {
                    return Result.failure(IllegalStateException("Android Keystore 加密凭据保存失败"))
                }
                stagedAlias = freshAlias
                deletePreviousOnCommit = previousAlias != null && previousAlias != freshAlias
                input.copy(credentialRef = freshAlias)
            } else {
                input.copy(credentialRef = previousAlias)
            }
        } else {
            deletePreviousOnCommit = previousAlias != null
            input.copy(upstreamHost = null, upstreamPort = null, credentialRef = null)
        }

        val payload = json.encodeToString(MobileSpaceUpsertInput.serializer(), finalInput)
        val decoded = runCatching { executor(payload) }.fold(
            onSuccess = { raw -> decodeOrError<MobileSpaceActionOutcome>(raw) },
            onFailure = { err -> Result.failure(err) },
        )

        val outcome = decoded.getOrNull()
        if (outcome != null && outcome.ok) {
            lastCommittedSpaces = outcome.store
            if (deletePreviousOnCommit && previousAlias != null) {
                credentialStore.delete(previousAlias)
            }
            return decoded
        } else {
            // Roll back freshly staged credential; keep previousAlias untouched!
            if (stagedAlias != null) {
                credentialStore.delete(stagedAlias)
            }
            // #017: Preserve the last committed snapshot on write failure so UI never retains a
            // rolled-back credential alias or unpersisted space mutation.
            if (outcome != null) {
                val committed = lastCommittedSpaces
                if (committed != null) {
                    return Result.success(outcome.copy(store = committed))
                }
            }
            return decoded
        }
    }

    suspend fun switchSpace(spaceId: String): Result<MobileSpaceActionOutcome> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        decodeOrError<MobileSpaceActionOutcome>(NativeCoreBridge.nativeSpaceSwitchJson(spaceId)).also { res ->
            res.onSuccess { outcome ->
                if (outcome.ok) lastCommittedSpaces = outcome.store
            }
        }
    }

    suspend fun deleteSpace(space: MobileSpaceConfig): Result<MobileSpaceActionOutcome> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        val outcome = decodeOrError<MobileSpaceActionOutcome>(NativeCoreBridge.nativeSpaceDeleteJson(space.id))
        if (outcome.getOrNull()?.ok == true) {
            lastCommittedSpaces = outcome.getOrNull()?.store
            space.credentialRef?.let { credentialStore.delete(it) }
        }
        outcome
    }

    suspend fun rotateSpaceForPurify(spaceId: String): Result<PurifyRotateResult> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        decodeOrError<PurifyRotateResult>(NativeCoreBridge.nativeSpacePurifyRotateJson(spaceId)).also { res ->
            res.onSuccess { rotated ->
                if (rotated.ok) lastCommittedSpaces = rotated.store
            }
        }
    }

    suspend fun startGate(space: MobileSpaceConfig?): Result<MobileGateStatus> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        val upJson = encodeUpstream(buildUpstreamSpec(space))
        decodeOrError(NativeCoreBridge.nativeGateStart(space?.id ?: "primary", upJson))
    }

    suspend fun gateStatus(): Result<MobileGateStatus> = withContext(Dispatchers.IO) {
        if (!NativeCoreBridge.isLoaded) return@withContext Result.success(MobileGateStatus.stopped())
        decodeOrError(NativeCoreBridge.nativeGateStatusJson())
    }

    /**
     * Closes / freezes / trips the Rust gate. Never accepts `"open"` — use [openGateVerified].
     */
    suspend fun setGateMode(mode: String, reason: String? = null): Result<MobileGateStatus> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        if (mode.equals(FailClosedGatePolicy.MODE_OPEN, ignoreCase = true)) {
            return@withContext Result.failure(
                IllegalArgumentException("禁止无世代号放行闸门，请使用 openGateVerified"),
            )
        }
        decodeOrError(NativeCoreBridge.nativeGateSetModeJson(mode, reason))
    }

    fun setGateModeImmediate(mode: String, reason: String? = null) {
        if (mode.equals(FailClosedGatePolicy.MODE_OPEN, ignoreCase = true)) return
        if (NativeCoreBridge.isLoaded) {
            runCatching { NativeCoreBridge.nativeGateSetModeJson(mode, reason) }
        }
    }

    /**
     * Generation-guarded gate open (`#001`): opens the local Rust gate ONLY if it is running
     * and both `spaceId` and `expectedGeneration` still match the snapshot captured BEFORE
     * the exit probe started.
     */
    suspend fun openGateVerified(
        spaceId: String,
        expectedGeneration: Long,
        reason: String? = null,
    ): Result<MobileGateStatus> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        if (expectedGeneration <= 0L) {
            return@withContext Result.failure(IllegalStateException("闸门世代号无效，拒绝放行"))
        }
        decodeOrError(NativeCoreBridge.nativeGateOpenVerifiedJson(spaceId, expectedGeneration, reason))
    }

    suspend fun rebindGate(space: MobileSpaceConfig): Result<MobileGateStatus> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        val upJson = encodeUpstream(buildUpstreamSpec(space))
        decodeOrError(NativeCoreBridge.nativeGateRebindJson(space.id, upJson))
    }

    suspend fun stopGate(): Boolean = withContext(Dispatchers.IO) {
        if (!NativeCoreBridge.isLoaded) return@withContext false
        NativeCoreBridge.nativeGateStop()
    }

    suspend fun runFullAudit(space: MobileSpaceConfig?): Result<MobileAuditReport> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        val deviceTz = TimeZone.getDefault().id
        val expected = space?.expectedIp?.takeIf { it.isNotBlank() }
        val upJson = encodeUpstream(buildUpstreamSpec(space))
        decodeOrError(NativeCoreBridge.nativeAuditJson(expected, deviceTz, upJson))
    }

    suspend fun runQuickGateCheck(space: MobileSpaceConfig?): Result<MobileQuickGateCheck> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        val expected = space?.expectedIp?.takeIf { it.isNotBlank() }
        val upJson = encodeUpstream(buildUpstreamSpec(space))
        decodeOrError(NativeCoreBridge.nativeQuickGateCheckJson(expected, upJson))
    }

    suspend fun listRuleClients(): Result<List<MobileRuleSummary>> = withContext(Dispatchers.IO) {
        if (!NativeCoreBridge.isLoaded) return@withContext Result.failure(coreUnavailableError())
        decodeOrError(NativeCoreBridge.nativeRulesListJson())
    }

    suspend fun generateRules(
        clientId: String,
        proxyGroup: String,
        blockTelemetry: Boolean,
        blockIpv6: Boolean,
        blockQuic: Boolean,
    ): Result<MobileRuleBundle> = withContext(Dispatchers.IO) {
        if (!NativeCoreBridge.isLoaded) return@withContext Result.failure(coreUnavailableError())
        decodeOrError(
            NativeCoreBridge.nativeRulesGenerateJson(
                clientId = clientId,
                proxyGroup = proxyGroup,
                blockTelemetry = blockTelemetry,
                blockIpv6 = blockIpv6,
                blockQuic = blockQuic,
            )
        )
    }

    /** Complete one-tap Clash profile that wraps the user's own airport subscription. */
    suspend fun generateClashProfile(
        subscriptionUrl: String,
        blockTelemetry: Boolean,
        blockIpv6: Boolean,
        blockQuic: Boolean,
    ): Result<MobileRuleBundle> = withContext(Dispatchers.IO) {
        if (!NativeCoreBridge.isLoaded) return@withContext Result.failure(coreUnavailableError())
        decodeOrError(
            NativeCoreBridge.nativeClashProfileJson(
                subscriptionUrl = subscriptionUrl,
                blockTelemetry = blockTelemetry,
                blockIpv6 = blockIpv6,
                blockQuic = blockQuic,
            )
        )
    }

    /** Airport subscription lives only in the Keystore vault, never in plain prefs or logs. */
    fun loadAirportSubscription(): String? =
        credentialStore.load(AIRPORT_SUBSCRIPTION_ALIAS)?.secret?.takeIf { it.isNotBlank() }

    fun saveAirportSubscription(url: String): Boolean =
        credentialStore.save(AIRPORT_SUBSCRIPTION_ALIAS, "", url.trim())

    suspend fun loadEvents(sinceTs: Long = 0L): Result<List<ShieldEvent>> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        decodeOrError(NativeCoreBridge.nativeEventsJson(sinceTs))
    }

    suspend fun loadEventsSummary(): Result<ShieldEventsWeeklySummary> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        decodeOrError(NativeCoreBridge.nativeEventsSummaryJson())
    }

    suspend fun parseCoopQr(qrText: String): Result<CoopQrParseResult> = withContext(Dispatchers.IO) {
        if (!NativeCoreBridge.isLoaded) return@withContext Result.failure(coreUnavailableError())
        decodeOrError(NativeCoreBridge.nativeCoopParseQrJson(qrText))
    }

    suspend fun exportSpaceQr(spaceId: String): Result<CoopExportQrResult> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        decodeOrError(NativeCoreBridge.nativeCoopExportSpaceQrJson(spaceId))
    }

    /**
     * Submits native Rust mobile audit measurements to the desktop's one-time `phone_check`
     * endpoint via the shared Rust submitter (`#007`, `#012`, `#014`):
     * - Redirects disabled (`Policy::none()`)
     * - Works over private LAN IPv4 without relaxing Android cleartext policy
     * - Enforces honest `ipv6_status` & `webrtc_status = "unmeasured"` wire contract
     * - Blocks untrusted HTTPS origins unless [allowUntrusted] is explicitly confirmed by the user.
     */
    suspend fun submitDesktopPhoneCheck(
        target: CoopQrParseResult.DesktopPhoneCheck,
        report: MobileAuditReport,
        allowUntrusted: Boolean = false,
    ): Result<DesktopPhoneCheckSubmitOutcome> = withContext(Dispatchers.IO) {
        if (!ensureInitialized()) return@withContext Result.failure(coreUnavailableError())
        val reportJson = json.encodeToString(MobileAuditReport.serializer(), report)
        val languagesCsv = Locale.getDefault().toLanguageTag()
        decodeOrError(
            NativeCoreBridge.nativeCoopSubmitPhoneCheckJson(
                qrUrl = target.submitUrl,
                reportJson = reportJson,
                languagesCsv = languagesCsv,
                allowUntrusted = allowUntrusted,
            )
        )
    }

    private inline fun <reified T> decodeOrError(rawJson: String): Result<T> {
        val env = runCatching { json.decodeFromString<CoreErrorEnvelope>(rawJson) }.getOrNull()
        if (env != null && !env.ok && !env.error.isNullOrBlank()) {
            return Result.failure(IllegalStateException(env.error))
        }
        return runCatching { json.decodeFromString<T>(rawJson) }
    }

    private fun coreUnavailableError(): IllegalStateException =
        IllegalStateException(NativeCoreBridge.loadError ?: "原生 Rust 防护核心未就绪，请使用完整构建的 APK")

    companion object {
        private const val AIRPORT_SUBSCRIPTION_ALIAS = "airport_subscription"
    }
}
