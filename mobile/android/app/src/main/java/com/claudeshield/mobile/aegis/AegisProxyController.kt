package com.claudeshield.mobile.aegis

import android.content.Context
import android.webkit.CookieManager
import android.webkit.WebStorage
import android.webkit.WebView
import androidx.webkit.ProfileStore
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import com.claudeshield.mobile.core.FailClosedGatePolicy
import com.claudeshield.mobile.core.MobileGateStatus
import com.claudeshield.mobile.core.MobileSpaceConfig
import com.claudeshield.mobile.core.ShieldRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.util.concurrent.Executor
import kotlin.coroutines.resume

data class AegisWebViewCapabilities(
    val proxyOverrideSupported: Boolean,
    val multiProfileSupported: Boolean,
    val webViewVersion: String,
)

data class AegisGateBindResult(
    val gateStatus: MobileGateStatus,
    val proxyConfigured: Boolean,
    val error: String? = null,
)

/**
 * Explicit outcome of attaching a WebView to a space's storage profile (`#004`).
 * Never silently falls back to the default profile when `WebViewFeature.MULTI_PROFILE` is supported.
 */
sealed class ProfileMode {
    data class IsolatedAttached(val name: String) : ProfileMode()
    data class AttachmentFailed(val reason: String) : ProfileMode()
    data object UnsupportedSharedProvider : ProfileMode()
}

/**
 * Explicit outcome of deleting a named WebView `ProfileStore` profile (`#005`).
 */
enum class ProfileDeleteResult {
    DELETED,
    ABSENT,
    FAILED,
}

/**
 * Controls AndroidX WebKit `ProxyController` & `ProfileStore` for Aegis Browser.
 *
 * Guarantees:
 * - Routes every Aegis request strictly through `127.0.0.1:<rust_gate_port>` with implicit local
 *   bypass rules removed (`.removeImplicitRules()`).
 * - Atomically freezes & rebinds the Rust `MobileProxyGate` on space switches (firing 0ms TCP RST).
 * - Checks `WebViewFeature.MULTI_PROFILE` honestly; on supported devices fails closed if
 *   `WebViewCompat.setProfile` fails instead of silently falling back to the default profile.
 * - Never wipes global cookies/WebStorage when deleting a named profile.
 */
object AegisProxyController {

    private const val RECLAIM_PREFS_NAME = "claude_shield_pending_reclaim"
    private const val KEY_PENDING_PROFILES = "pending_profile_names"

    /**
     * Tracks the space ID currently attached to a live Aegis WebView session (`#005`).
     * Set/cleared by [AegisBrowserActivity] so dashboard Purify defers reclamation instead of
     * attempting to delete an in-use WebView profile.
     */
    @Volatile
    var activeAttachedSpaceId: String? = null

    fun inspectCapabilities(context: Context): AegisWebViewCapabilities {
        val proxySupported = WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)
        val multiProfileSupported = WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)
        val pkg = runCatching { WebViewCompat.getCurrentWebViewPackage(context) }.getOrNull()
        val version = pkg?.versionName ?: "未知"
        return AegisWebViewCapabilities(
            proxyOverrideSupported = proxySupported,
            multiProfileSupported = multiProfileSupported,
            webViewVersion = version,
        )
    }

    fun profileNameFor(space: MobileSpaceConfig): String = profileNameForUuid(space.containerUuid)

    fun profileNameForUuid(uuid: String): String = "space_$uuid"

    /**
     * Attaches the per-space WebView profile strictly (`#004`):
     * - If `MULTI_PROFILE` is unsupported (WebView < 119), returns [ProfileMode.UnsupportedSharedProvider].
     * - If `MULTI_PROFILE` IS supported, calls `WebViewCompat.setProfile`; on failure returns
     *   [ProfileMode.AttachmentFailed] so the caller destroys the WebView and blocks navigation.
     */
    fun attachProfileToWebView(webView: WebView, space: MobileSpaceConfig): ProfileMode {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            return ProfileMode.UnsupportedSharedProvider
        }
        val name = profileNameFor(space)
        return try {
            WebViewCompat.setProfile(webView, name)
            ProfileMode.IsolatedAttached(name)
        } catch (err: Throwable) {
            ProfileMode.AttachmentFailed(
                err.message?.takeIf { it.isNotBlank() }
                    ?: "无法为空间绑定独立 WebView 隔离容器 ($name)",
            )
        }
    }

    /**
     * Deletes a single named WebView profile (`#005`).
     * NEVER touches global `CookieManager.getInstance()` or `WebStorage.getInstance()`.
     */
    fun deleteProfile(profileName: String): ProfileDeleteResult {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            return ProfileDeleteResult.ABSENT
        }
        val cleanName = profileName.trim()
        if (cleanName.isEmpty()) return ProfileDeleteResult.ABSENT
        return try {
            val store = ProfileStore.getInstance()
            val names = store.allProfileNames
            if (cleanName !in names) {
                return ProfileDeleteResult.ABSENT
            }
            if (store.deleteProfile(cleanName)) {
                ProfileDeleteResult.DELETED
            } else {
                ProfileDeleteResult.FAILED
            }
        } catch (_: Throwable) {
            ProfileDeleteResult.FAILED
        }
    }

    /**
     * Explicitly wipes the default shared WebView store ONLY when the device is in
     * [ProfileMode.UnsupportedSharedProvider] mode (WebView < 119) AND the user gave explicit
     * consent in the Purify dialog.
     */
    fun wipeSharedDefaultWebViewStore(explicitUserConsent: Boolean): Boolean {
        if (!explicitUserConsent) return false
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) return false
        return runCatching {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
            WebStorage.getInstance().deleteAllData()
            true
        }.getOrDefault(false)
    }

    /**
     * Records a non-secret profile name (UUID container label) for retry reclamation on next
     * startup/clean if `ProfileStore.deleteProfile` failed while a WebView was still releasing.
     */
    fun enqueuePendingReclaim(context: Context, profileName: String) {
        val clean = profileName.trim()
        if (clean.isEmpty()) return
        val prefs = context.applicationContext.getSharedPreferences(RECLAIM_PREFS_NAME, Context.MODE_PRIVATE)
        val existing = prefs.getStringSet(KEY_PENDING_PROFILES, emptySet())?.toMutableSet() ?: mutableSetOf()
        existing.add(clean)
        prefs.edit().putStringSet(KEY_PENDING_PROFILES, existing).apply()
    }

    /**
     * Retries deletion of any previously pending profile names (non-secret UUID labels only).
     * Returns the number of profiles still awaiting reclamation.
     */
    fun drainPendingReclaims(context: Context): Int {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) return 0
        val prefs = context.applicationContext.getSharedPreferences(RECLAIM_PREFS_NAME, Context.MODE_PRIVATE)
        val existing = prefs.getStringSet(KEY_PENDING_PROFILES, emptySet()).orEmpty()
        if (existing.isEmpty()) return 0
        val remaining = mutableSetOf<String>()
        for (name in existing) {
            if (deleteProfile(name) == ProfileDeleteResult.FAILED) {
                remaining.add(name)
            }
        }
        prefs.edit().putStringSet(KEY_PENDING_PROFILES, remaining).apply()
        return remaining.size
    }

    /**
     * Ensures the Rust `MobileProxyGate` is running & bound to [space] (frozen fail-closed until verified),
     * then overrides WebView proxy settings to `127.0.0.1:<gatePort>`.
     */
    suspend fun ensureGateAndBindProxy(
        repository: ShieldRepository,
        space: MobileSpaceConfig,
    ): AegisGateBindResult {
        val current = repository.gateStatus().getOrElse { MobileGateStatus.stopped() }
        val boundStatus = if (!current.running || current.port <= 0) {
            repository.startGate(space).getOrElse { err ->
                return AegisGateBindResult(
                    gateStatus = MobileGateStatus.stopped(),
                    proxyConfigured = false,
                    error = err.message ?: "无法启动本地 0ms 安全闸门",
                )
            }
        } else if (current.activeSpaceId != space.id) {
            // Atomic freeze + 0ms TCP RST across every live tunnel + upstream swap
            repository.rebindGate(space).getOrElse { err ->
                return AegisGateBindResult(
                    gateStatus = current,
                    proxyConfigured = false,
                    error = err.message ?: "切换空间时重绑安全闸门失败",
                )
            }
        } else {
            // Re-freeze until pre-open check succeeds
            repository.setGateMode(
                FailClosedGatePolicy.MODE_FROZEN_SLEEP,
                FailClosedGatePolicy.REASON_UNVERIFIED,
            ).getOrElse { err ->
                return AegisGateBindResult(
                    gateStatus = current,
                    proxyConfigured = false,
                    error = err.message ?: "冻结安全闸门失败",
                )
            }
        }

        if (!WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            return AegisGateBindResult(
                gateStatus = boundStatus,
                proxyConfigured = false,
                error = "当前系统 WebView 版本过低，不支持 ProxyController 本地 0ms 闸门强制代理，已拒绝放行。",
            )
        }

        val proxyConfigured = applyLocalGateProxy(boundStatus.port)
        return AegisGateBindResult(
            gateStatus = boundStatus,
            proxyConfigured = proxyConfigured,
            error = if (proxyConfigured) null else "无法将 Aegis WebView 绑定至本地 0ms 闸门端口 ${boundStatus.port}",
        )
    }

    private suspend fun applyLocalGateProxy(gatePort: Int): Boolean = withContext(Dispatchers.Main) {
        if (gatePort <= 0) return@withContext false
        suspendCancellableCoroutine { cont ->
            try {
                // #023: removeImplicitRules() removes Chromium's implicit localhost/loopback bypass
                // so every destination (including local/private probes) must traverse MobileProxyGate.
                val config = ProxyConfig.Builder()
                    .addProxyRule("http://127.0.0.1:$gatePort")
                    .removeImplicitRules()
                    .build()
                val directExecutor = Executor { runnable -> runnable.run() }
                ProxyController.getInstance().setProxyOverride(config, directExecutor) {
                    if (cont.isActive) cont.resume(true)
                }
            } catch (_: Throwable) {
                if (cont.isActive) cont.resume(false)
            }
        }
    }

    suspend fun clearProxyOverride(): Boolean = withContext(Dispatchers.Main) {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            return@withContext false
        }
        suspendCancellableCoroutine { cont ->
            try {
                val directExecutor = Executor { runnable -> runnable.run() }
                ProxyController.getInstance().clearProxyOverride(directExecutor) {
                    if (cont.isActive) cont.resume(true)
                }
            } catch (_: Throwable) {
                if (cont.isActive) cont.resume(false)
            }
        }
    }
}
