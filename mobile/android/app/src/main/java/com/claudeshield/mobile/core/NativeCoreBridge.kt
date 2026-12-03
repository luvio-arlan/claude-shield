package com.claudeshield.mobile.core

import java.util.concurrent.atomic.AtomicBoolean

/**
 * Panic-safe JNI bridge to `libclaude_shield_mobile_ffi.so` (`mobile/core-ffi/src/jni_bridge.rs`).
 *
 * Loading is guarded so pure JVM unit tests can run without native `.so` binaries present.
 */
object NativeCoreBridge {
    private const val LIBRARY_NAME = "claude_shield_mobile_ffi"

    private val loaded = AtomicBoolean(false)
    @Volatile
    var loadError: String? = null
        private set

    init {
        try {
            System.loadLibrary(LIBRARY_NAME)
            loaded.set(true)
        } catch (err: UnsatisfiedLinkError) {
            loaded.set(false)
            loadError = err.message ?: "无法加载原生核心库 $LIBRARY_NAME"
        } catch (err: SecurityException) {
            loaded.set(false)
            loadError = err.message ?: "安全策略阻止加载原生核心库 $LIBRARY_NAME"
        }
    }

    val isLoaded: Boolean
        get() = loaded.get()

    @JvmStatic
    external fun nativeInit(dataDir: String): Boolean

    @JvmStatic
    external fun nativeVersion(): String

    @JvmStatic
    external fun nativeGateStart(spaceId: String?, upstreamJson: String?): String

    @JvmStatic
    external fun nativeGateStatusJson(): String

    @JvmStatic
    external fun nativeGateSetModeJson(mode: String, reason: String?): String

    @JvmStatic
    external fun nativeGateOpenVerifiedJson(
        spaceId: String,
        expectedGeneration: Long,
        reason: String?,
    ): String

    @JvmStatic
    external fun nativeGateRebindJson(spaceId: String, upstreamJson: String?): String

    @JvmStatic
    external fun nativeGateStop(): Boolean

    @JvmStatic
    external fun nativeAuditJson(
        expectedIp: String?,
        deviceTz: String?,
        upstreamJson: String?,
    ): String

    @JvmStatic
    external fun nativeQuickGateCheckJson(
        expectedIp: String?,
        upstreamJson: String?,
    ): String

    @JvmStatic
    external fun nativeRulesGenerateJson(
        clientId: String,
        proxyGroup: String?,
        blockTelemetry: Boolean,
        blockIpv6: Boolean,
        blockQuic: Boolean,
    ): String

    @JvmStatic
    external fun nativeRulesListJson(): String

    @JvmStatic
    external fun nativeClashProfileJson(
        subscriptionUrl: String,
        blockTelemetry: Boolean,
        blockIpv6: Boolean,
        blockQuic: Boolean,
    ): String

    @JvmStatic
    external fun nativeSpacesJson(): String

    @JvmStatic
    external fun nativeSpaceUpsertJson(payloadJson: String): String

    @JvmStatic
    external fun nativeSpaceSwitchJson(spaceId: String): String

    @JvmStatic
    external fun nativeSpacePurifyRotateJson(spaceId: String): String

    @JvmStatic
    external fun nativeSpaceDeleteJson(spaceId: String): String

    @JvmStatic
    external fun nativeEventsJson(sinceTs: Long): String

    @JvmStatic
    external fun nativeEventsSummaryJson(): String

    @JvmStatic
    external fun nativeCoopParseQrJson(qrText: String): String

    @JvmStatic
    external fun nativeCoopExportSpaceQrJson(spaceId: String): String

    @JvmStatic
    external fun nativeCoopSubmitPhoneCheckJson(
        qrUrl: String,
        reportJson: String,
        languagesCsv: String?,
        allowUntrusted: Boolean,
    ): String
}
