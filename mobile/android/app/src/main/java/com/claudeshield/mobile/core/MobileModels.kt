package com.claudeshield.mobile.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator

@Serializable
data class CoreErrorEnvelope(
    val ok: Boolean = true,
    val error: String? = null,
)

@Serializable
data class RiskFactor(
    val severity: String,
    val title: String,
    val detail: String,
    val penalty: Int,
)

@Serializable
data class MobileAuditReport(
    @SerialName("checked_at") val checkedAt: String,
    @SerialName("exit_ip") val exitIp: String,
    @SerialName("expected_ip") val expectedIp: String? = null,
    @SerialName("ip_matched") val ipMatched: Boolean,
    @SerialName("country_code") val countryCode: String,
    val country: String,
    val region: String = "",
    val city: String,
    val isp: String,
    val asn: String,
    @SerialName("ip_type") val ipType: String,
    @SerialName("is_residential") val isResidential: Boolean,
    @SerialName("is_hosting") val isHosting: Boolean,
    @SerialName("is_proxy_or_vpn") val isProxyOrVpn: Boolean,
    @SerialName("is_tor") val isTor: Boolean,
    @SerialName("region_supported") val regionSupported: Boolean,
    @SerialName("ip_timezone") val ipTimezone: String? = null,
    @SerialName("device_timezone") val deviceTimezone: String? = null,
    @SerialName("timezone_aligned") val timezoneAligned: Boolean,
    @SerialName("scamalytics_score") val scamalyticsScore: Long? = null,
    @SerialName("ippure_fraud_score") val ippureFraudScore: Long? = null,
    @SerialName("proxycheck_risk") val proxycheckRisk: Long? = null,
    @SerialName("ipquery_risk") val ipqueryRisk: Long? = null,
    @SerialName("combined_fraud_score") val combinedFraudScore: Long? = null,
    @SerialName("dns_ip") val dnsIp: String? = null,
    @SerialName("dns_geo") val dnsGeo: String? = null,
    @SerialName("dns_leak") val dnsLeak: Boolean,
    @SerialName("dns_ecs_leak") val dnsEcsLeak: Boolean,
    @SerialName("dns_verified") val dnsVerified: Boolean,
    @SerialName("ipv6_leak") val ipv6Leak: Boolean,
    @SerialName("ipv6_exposed_ip") val ipv6ExposedIp: String? = null,
    @SerialName("ipv6_status") val ipv6Status: String = "inconclusive",
    @SerialName("api_latency_ms") val apiLatencyMs: Long? = null,
    @SerialName("purity_score") val purityScore: Int,
    val grade: String,
    val verdict: String,
    @SerialName("risk_headline") val riskHeadline: String,
    val factors: List<RiskFactor> = emptyList(),
    @SerialName("network_only_notice") val networkOnlyNotice: String = "",
)

@Serializable
data class MobileQuickGateCheck(
    val ok: Boolean,
    val reachable: Boolean = false,
    @SerialName("exit_ip") val exitIp: String,
    @SerialName("expected_ip") val expectedIp: String? = null,
    @SerialName("country_code") val countryCode: String? = null,
    @SerialName("region_supported") val regionSupported: Boolean,
    @SerialName("ip_matched") val ipMatched: Boolean,
    @SerialName("latency_ms") val latencyMs: Long? = null,
    val reason: String? = null,
    @SerialName("checked_at") val checkedAt: String,
)

@Serializable
data class GateAuditEntry(
    val timestamp: String,
    val host: String,
    val port: Int,
    val proto: String,
    val action: String,
)

@Serializable
data class MobileGateStatus(
    val running: Boolean,
    val port: Int,
    val mode: String,
    val reason: String? = null,
    @SerialName("active_space_id") val activeSpaceId: String = "",
    @SerialName("upstream_kind") val upstreamKind: String = "none",
    val generation: Long = 0L,
    @SerialName("active_tunnels") val activeTunnels: Int = 0,
    @SerialName("total_allowed") val totalAllowed: Long = 0,
    @SerialName("blocked_telemetry") val blockedTelemetry: Long = 0,
    @SerialName("blocked_fail_closed") val blockedFailClosed: Long = 0,
    @SerialName("recent_audit") val recentAudit: List<GateAuditEntry> = emptyList(),
) {
    val isOpen: Boolean
        get() = running && mode == "open"

    companion object {
        fun stopped(): MobileGateStatus = MobileGateStatus(
            running = false,
            port = 0,
            mode = "stopped",
            reason = null,
            activeSpaceId = "",
            upstreamKind = "none",
        )
    }
}

@Serializable
data class MobileSpaceConfig(
    val id: String,
    val name: String,
    val color: String,
    @SerialName("expected_ip") val expectedIp: String = "",
    @SerialName("target_tz") val targetTz: String,
    @SerialName("country_code") val countryCode: String = "",
    @SerialName("container_uuid") val containerUuid: String,
    @SerialName("is_primary") val isPrimary: Boolean,
    @SerialName("upstream_kind") val upstreamKind: String = "system_tun_direct",
    @SerialName("upstream_host") val upstreamHost: String? = null,
    @SerialName("upstream_port") val upstreamPort: Int? = null,
    @SerialName("credential_ref") val credentialRef: String? = null,
    @SerialName("min_purity_score") val minPurityScore: Int = RiskScale.GRADE_A_MIN,
)

@Serializable
data class MobileSpaceStoreSnapshot(
    @SerialName("active_space_id") val activeSpaceId: String,
    val spaces: List<MobileSpaceConfig> = emptyList(),
) {
    val activeSpace: MobileSpaceConfig?
        get() = spaces.firstOrNull { it.id == activeSpaceId } ?: spaces.firstOrNull()
}

@Serializable
data class MobileSpaceActionOutcome(
    val ok: Boolean,
    val message: String,
    val store: MobileSpaceStoreSnapshot,
)

@Serializable
data class MobileSpaceUpsertInput(
    val id: String? = null,
    val name: String,
    val color: String = "jade",
    @SerialName("expected_ip") val expectedIp: String = "",
    @SerialName("target_tz") val targetTz: String = "America/Los_Angeles",
    @SerialName("country_code") val countryCode: String = "US",
    @SerialName("upstream_kind") val upstreamKind: String = "system_tun_direct",
    @SerialName("upstream_host") val upstreamHost: String? = null,
    @SerialName("upstream_port") val upstreamPort: Int? = null,
    @SerialName("credential_ref") val credentialRef: String? = null,
    @SerialName("min_purity_score") val minPurityScore: Int = RiskScale.GRADE_A_MIN,
)

@Serializable
data class PurifyRotateResult(
    val ok: Boolean,
    @SerialName("old_uuid") val oldUuid: String,
    @SerialName("new_uuid") val newUuid: String,
    val store: MobileSpaceStoreSnapshot,
)

@Serializable
data class MobileRuleBundle(
    @SerialName("client_id") val clientId: String,
    @SerialName("display_name") val displayName: String,
    val filename: String,
    @SerialName("mime_type") val mimeType: String,
    val content: String,
    @SerialName("install_hint") val installHint: String,
    @SerialName("rules_count") val rulesCount: Int,
)

@Serializable
data class MobileRuleSummary(
    @SerialName("client_id") val clientId: String,
    @SerialName("display_name") val displayName: String,
    val filename: String,
    val platforms: List<String> = emptyList(),
)

@Serializable
data class ShieldEvent(
    val ts: Long,
    val kind: String,
    @SerialName("profile_id") val profileId: String = "",
    val detail: String = "",
    val count: Long = 1,
)

@Serializable
data class ShieldEventsWeeklySummary(
    @SerialName("week_start_ts") val weekStartTs: Long = 0,
    @SerialName("gate_trips") val gateTrips: Long = 0,
    @SerialName("leaks_blocked") val leaksBlocked: Long = 0,
    @SerialName("telemetry_blocked") val telemetryBlocked: Long = 0,
    @SerialName("purity_changes") val purityChanges: Long = 0,
    val protections: Long = 0,
    @SerialName("last_week_protections") val lastWeekProtections: Long = 0,
    @SerialName("last_node_switch_ts") val lastNodeSwitchTs: Long? = null,
    @SerialName("last_node_switch_to") val lastNodeSwitchTo: String? = null,
    @SerialName("guard_since_ts") val guardSinceTs: Long? = null,
    @SerialName("guarded_days") val guardedDays: Long = 0,
)

@Serializable
data class SpaceBenchmarkPayload(
    val version: Int,
    @SerialName("space_name") val spaceName: String,
    @SerialName("expected_ip") val expectedIp: String,
    @SerialName("target_tz") val targetTz: String,
    @SerialName("country_code") val countryCode: String,
    @SerialName("min_purity_score") val minPurityScore: Int,
)

@Serializable
data class CoopExportQrResult(
    val ok: Boolean,
    val uri: String,
    val payload: SpaceBenchmarkPayload,
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("kind")
sealed class CoopQrParseResult {
    @Serializable
    @SerialName("space_benchmark")
    data class SpaceBenchmark(
        val version: Int,
        @SerialName("space_name") val spaceName: String,
        @SerialName("expected_ip") val expectedIp: String,
        @SerialName("target_tz") val targetTz: String,
        @SerialName("country_code") val countryCode: String,
        @SerialName("min_purity_score") val minPurityScore: Int,
    ) : CoopQrParseResult()

    @Serializable
    @SerialName("desktop_phone_check")
    data class DesktopPhoneCheck(
        @SerialName("submit_url") val submitUrl: String,
        val token: String,
        @SerialName("is_lan") val isLan: Boolean,
        val host: String,
        val port: Int,
        @SerialName("trusted_origin") val trustedOrigin: Boolean = false,
        @SerialName("recipient_host") val recipientHost: String = "",
    ) : CoopQrParseResult()
}

@Serializable
data class DesktopPhoneCheckSubmitOutcome(
    val ok: Boolean,
    @SerialName("status_code") val statusCode: Int = 0,
    @SerialName("recipient_host") val recipientHost: String = "",
    @SerialName("trusted_origin") val trustedOrigin: Boolean = false,
    val message: String = "",
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("kind")
sealed class UpstreamSpec {
    @Serializable
    @SerialName("system_tun_direct")
    data object SystemTunDirect : UpstreamSpec()

    @Serializable
    @SerialName("remote_http_connect")
    data class RemoteHttpConnect(
        val host: String,
        val port: Int,
        val username: String? = null,
        val password: String? = null,
        @SerialName("transport_protected") val transportProtected: Boolean = false,
    ) : UpstreamSpec() {
        override fun toString(): String =
            "RemoteHttpConnect(host=$host, port=$port, hasAuth=${username != null || password != null}, transportProtected=$transportProtected)"
    }

    @Serializable
    @SerialName("remote_socks5")
    data class RemoteSocks5(
        val host: String,
        val port: Int,
        val username: String? = null,
        val password: String? = null,
        @SerialName("transport_protected") val transportProtected: Boolean = false,
    ) : UpstreamSpec() {
        override fun toString(): String =
            "RemoteSocks5(host=$host, port=$port, hasAuth=${username != null || password != null}, transportProtected=$transportProtected)"
    }
}
