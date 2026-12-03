package com.claudeshield.mobile.aegis

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import com.claudeshield.mobile.ClaudeShieldApp
import com.claudeshield.mobile.core.FailClosedGatePolicy
import com.claudeshield.mobile.service.NetworkRadarService
import com.claudeshield.mobile.ui.theme.ClaudeShieldTheme
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

internal data class AegisRoute(val vpnActive: Boolean, val activeHandle: Long?, val transportMask: Int)

internal class AegisNetworkTransitionGuard(knownNetworkIds: Set<Long>, private var last: AegisRoute) {
    private val known = knownNetworkIds.toMutableSet()
    data class Trip(val vpnDropped: Boolean)

    fun onAvailable(handle: Long, route: AegisRoute): Trip? =
        if (known.add(handle)) transition(route) else null

    fun onCapabilitiesChanged(handle: Long, route: AegisRoute): Trip? {
        known.add(handle)
        return transition(route)
    }

    fun onLost(handle: Long, wasVpnNetwork: Boolean, route: AegisRoute): Trip? {
        known.remove(handle)
        return transition(route, force = wasVpnNetwork || !route.vpnActive || handle == last.activeHandle)
    }

    private fun transition(route: AegisRoute, force: Boolean = false): Trip? {
        val trip = if (force || last != route) Trip(last.vpnActive && !route.vpnActive) else null
        last = route
        return trip
    }
}

/**
 * Isolated Aegis Browser Activity.
 *
 * Enforces fail-closed pre-open exit verification & live session network watching:
 * 1. Registers its OWN mandatory `ConnectivityManager.NetworkCallback` (`#002`) before opening
 *    the gate; if callback registration fails, keeps the gate closed and intercepts honestly.
 * 2. Binds/starts Rust `MobileProxyGate` on `127.0.0.1:<ephemeral>` (FrozenSleep) and captures
 *    `gateStatus.generation` BEFORE probing (`#001`).
 * 3. Applies `androidx.webkit.ProxyController` override with `.removeImplicitRules()` (`#023`).
 * 4. Runs `runQuickGateCheck` (and checks any recent matching full-audit against `minPurityScore`,
 *    `#022`) and opens ONLY via `openGateVerified(space.id, expectedGeneration, ...)` (`#001`).
 * 5. On Space Purify (`#005`), freezes gate and waits for live WebView detachment/destruction
 *    BEFORE calling `ProfileStore.deleteProfile`, never falls back to global cookie wipes, and
 *    retains failed deletions in pending-reclaim storage with honest UI feedback.
 */
class AegisBrowserActivity : ComponentActivity() {

    private var uiState by mutableStateOf(AegisUiState())
    private var requestedSpaceId: String? = null
    private var connectivityManager: ConnectivityManager? = null
    private var sessionNetworkCallback: ConnectivityManager.NetworkCallback? = null
    private var verificationJob: Job? = null
    @Volatile
    private var sessionWatcherRegistered: Boolean = false
    private val watcherLock = Any()
    private lateinit var transitionGuard: AegisNetworkTransitionGuard
    private val vpnHandles = mutableSetOf<Long>()
    @Volatile
    private var pendingWebViewDispose: CompletableDeferred<Unit>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        requestedSpaceId = intent.getStringExtra(EXTRA_SPACE_ID)
        connectivityManager = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager

        // Reclaim any old profile names deferred from a previous Purify retry.
        AegisProxyController.drainPendingReclaims(this)

        val savedPrefs = AegisSettingsStore.load(this)
        uiState = uiState.copy(prefs = savedPrefs)

        setContent {
            ClaudeShieldTheme {
                AegisBrowserScreen(
                    state = uiState,
                    onUpdatePrefs = { nextPrefs ->
                        AegisSettingsStore.save(this, nextPrefs)
                        uiState = uiState.copy(prefs = nextPrefs)
                    },
                    onRetryVerification = { verifyAndOpenGate() },
                    onPurifySpace = { sharedConsent -> purifyCurrentSpace(sharedConsent) },
                    onWebViewDisposed = {
                        AegisProxyController.activeAttachedSpaceId = null
                        pendingWebViewDispose?.complete(Unit)
                    },
                    onProfileAttachmentFailed = { reason ->
                        AegisProxyController.activeAttachedSpaceId = null
                        handleProfileAttachmentFailure(reason)
                    },
                    onClose = { finish() },
                )
            }
        }
    }

    override fun onStart() {
        super.onStart()
        verifyAndOpenGate()
    }

    override fun onStop() {
        verificationJob?.cancel()
        verificationJob = null
        unregisterSessionNetworkWatcher()
        AegisProxyController.activeAttachedSpaceId = null
        val app = application as? ClaudeShieldApp
        app?.repository?.setGateModeImmediate(
            FailClosedGatePolicy.MODE_FROZEN_SLEEP,
            "aegis_backgrounded",
        )
        super.onStop()
    }

    override fun onDestroy() {
        verificationJob?.cancel()
        verificationJob = null
        unregisterSessionNetworkWatcher()
        AegisProxyController.activeAttachedSpaceId = null
        val app = application as? ClaudeShieldApp
        app?.repository?.setGateModeImmediate(
            FailClosedGatePolicy.MODE_FROZEN_SLEEP,
            "aegis_closed",
        )
        super.onDestroy()
    }

    /**
     * Registers a mandatory session-scoped [ConnectivityManager.NetworkCallback] (`#002`).
     * Returns `null` on success, or an honest Chinese error message if registration fails
     * (caller MUST keep gate closed).
     */
    private fun ensureSessionNetworkWatcher(): String? = synchronized(watcherLock) {
        val cm = connectivityManager
            ?: return@synchronized "无法监听网络变化，已暂停浏览。"

        fun route(network: Network? = null, caps: NetworkCapabilities? = null): AegisRoute {
            val active = cm.activeNetwork
            val activeCaps = if (active == network && caps != null) caps else active?.let(cm::getNetworkCapabilities)
            val mask = WATCHED_TRANSPORTS.fold(0) { bits, transport ->
                if (activeCaps?.hasTransport(transport) == true) bits or (1 shl transport) else bits
            }
            return AegisRoute(NetworkRadarService.isVpnActive(cm), active?.networkHandle, mask)
        }

        // Refresh the complete baseline before every verification, including retries.
        try {
            @Suppress("DEPRECATION")
            val networks = cm.allNetworks
            vpnHandles.clear()
            networks.filter { cm.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true }
                .mapTo(vpnHandles) { it.networkHandle }
            transitionGuard = AegisNetworkTransitionGuard(networks.map { it.networkHandle }.toSet(), route())
        } catch (_: RuntimeException) {
            return@synchronized "无法读取当前网络状态，已暂停浏览。请检查网络后重新核验。"
        }
        if (sessionWatcherRegistered && sessionNetworkCallback != null) return@synchronized null
        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            .build()

        val callback = object : ConnectivityManager.NetworkCallback() {
            private fun observe(event: () -> AegisNetworkTransitionGuard.Trip?) = synchronized(watcherLock) eventLock@{
                if (sessionNetworkCallback !== this) return@eventLock
                val trip = try { event() } catch (_: RuntimeException) {
                    onLiveSessionNetworkChanged("无法确认当前网络状态，请重新核验通道。")
                    return@eventLock
                } ?: return@eventLock
                onLiveSessionNetworkChanged(if (trip.vpnDropped) "VPN 已断开。请重新连接后核验通道。"
                    else "网络连接已变化，请重新核验通道。")
            }

            override fun onAvailable(network: Network) = observe {
                transitionGuard.onAvailable(network.networkHandle, route())
            }

            override fun onLost(network: Network) = observe {
                val handle = network.networkHandle
                transitionGuard.onLost(handle, vpnHandles.remove(handle), route())
            }

            override fun onCapabilitiesChanged(network: Network, networkCapabilities: NetworkCapabilities) = observe {
                val handle = network.networkHandle
                if (networkCapabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) vpnHandles.add(handle)
                else vpnHandles.remove(handle)
                transitionGuard.onCapabilitiesChanged(handle, route(network, networkCapabilities))
            }
        }

        try {
            cm.registerNetworkCallback(request, callback)
            sessionNetworkCallback = callback
            sessionWatcherRegistered = true
            null
        } catch (_: RuntimeException) {
            sessionNetworkCallback = null
            sessionWatcherRegistered = false
            "系统未允许监听网络变化，已暂停浏览。请检查权限后重试。"
        }
    }

    private fun unregisterSessionNetworkWatcher() = synchronized(watcherLock) {
        val cb = sessionNetworkCallback ?: return@synchronized
        runCatching { connectivityManager?.unregisterNetworkCallback(cb) }
        sessionNetworkCallback = null
        sessionWatcherRegistered = false
    }

    private fun onLiveSessionNetworkChanged(detail: String) {
        val app = application as? ClaudeShieldApp
        AegisProxyController.activeAttachedSpaceId = null
        // 0ms immediate trip on Rust gate -> increments generation + fires TCP RST across live tunnels
        app?.repository?.setGateModeImmediate(
            FailClosedGatePolicy.MODE_TRIPPED_DRIFT,
            FailClosedGatePolicy.REASON_NETWORK_CHANGED,
        )
        runOnUiThread {
            verificationJob?.cancel()
            uiState = uiState.copy(
                phase = AegisGatePhase.INTERCEPTED,
                interceptTitle = "网络已变化，浏览已暂停",
                interceptDetail = detail,
                statusNotice = null,
            )
        }
    }

    private fun tripGateAndIntercept(reason: String, title: String, detail: String) {
        val app = application as? ClaudeShieldApp
        AegisProxyController.activeAttachedSpaceId = null
        app?.repository?.setGateModeImmediate(FailClosedGatePolicy.MODE_TRIPPED_DRIFT, reason)
        uiState = uiState.copy(
            phase = AegisGatePhase.INTERCEPTED,
            interceptTitle = title,
            interceptDetail = detail,
            statusNotice = null,
        )
    }

    private fun handleProfileAttachmentFailure(reason: String) {
        val app = application as? ClaudeShieldApp
        app?.repository?.setGateModeImmediate(
            FailClosedGatePolicy.MODE_FROZEN_SLEEP,
            "webview_profile_attach_failed",
        )
        uiState = uiState.copy(
            phase = AegisGatePhase.INTERCEPTED,
            profileMode = ProfileMode.AttachmentFailed(reason),
            interceptTitle = "独立浏览器容器绑定失败",
            interceptDetail = "$reason。为防止串用默认容器存储与 Cookie，已阻止加载任何页面。",
            statusNotice = null,
        )
    }

    private fun verifyAndOpenGate() {
        val app = application as? ClaudeShieldApp ?: return
        val repo = app.repository
        verificationJob?.cancel()
        if (uiState.phase == AegisGatePhase.ALLOWED) {
            repo.setGateModeImmediate(FailClosedGatePolicy.MODE_FROZEN_SLEEP, FailClosedGatePolicy.REASON_UNVERIFIED)
        }
        val caps = AegisProxyController.inspectCapabilities(this)

        // Fail closed if mandatory session network callback is not active (`#002`).
        val watcherError = ensureSessionNetworkWatcher()
        if (watcherError != null) {
            tripGateAndIntercept(
                reason = "network_watcher_unavailable",
                title = "网络监听注册失败，已拒绝放行",
                detail = watcherError,
            )
            return
        }

        verificationJob = lifecycleScope.launch {
            AegisProxyController.activeAttachedSpaceId = null
            uiState = uiState.copy(
                phase = AegisGatePhase.VERIFYING,
                capabilities = caps,
                profileMode = if (caps.multiProfileSupported) null else ProfileMode.UnsupportedSharedProvider,
                statusNotice = null,
            )

            val store = repo.loadSpaces().getOrElse { err ->
                uiState = uiState.copy(
                    phase = AegisGatePhase.INTERCEPTED,
                    interceptTitle = "核心引擎尚未就绪",
                    interceptDetail = err.message ?: "无法读取身份空间配置，已拒绝放行。",
                )
                return@launch
            }
            val space = requestedSpaceId?.let { id -> store.spaces.firstOrNull { it.id == id } }
                ?: store.activeSpace
            if (space == null) {
                uiState = uiState.copy(
                    phase = AegisGatePhase.INTERCEPTED,
                    interceptTitle = "未找到可用的身份空间",
                    interceptDetail = "请先在控制台初始化至少一个身份空间。",
                )
                return@launch
            }

            uiState = uiState.copy(space = space)

            val bindResult = AegisProxyController.ensureGateAndBindProxy(repo, space)
            if (!bindResult.proxyConfigured || bindResult.error != null) {
                uiState = uiState.copy(
                    phase = AegisGatePhase.INTERCEPTED,
                    gateStatus = bindResult.gateStatus,
                    interceptTitle = "本地 0ms 闸门绑定失败",
                    interceptDetail = bindResult.error ?: "无法接管 WebView 代理通道，已保持阻断。",
                )
                return@launch
            }

            // #001: Capture exact gate generation token BEFORE starting any network probe.
            val capturedGeneration = bindResult.gateStatus.generation
            val vpnActive = NetworkRadarService.isSystemVpnActive(this@AegisBrowserActivity)
            val isRemoteUpstream = space.upstreamKind != "system_tun_direct"
            if (!vpnActive && !isRemoteUpstream) {
                val tripped = repo.setGateMode(
                    FailClosedGatePolicy.MODE_TRIPPED_DRIFT,
                    FailClosedGatePolicy.REASON_VPN_DROPPED,
                ).getOrDefault(bindResult.gateStatus)
                uiState = uiState.copy(
                    phase = AegisGatePhase.INTERCEPTED,
                    gateStatus = tripped,
                    interceptTitle = "未检测到系统 VPN 隧道",
                    interceptDetail = "当前空间使用系统 VPN 出口，但手机未连接任何代理 VPN。为防止暴露真实地区与 IP，已拦截此次启动。",
                )
                return@launch
            }

            val checkResult = repo.runQuickGateCheck(space)
            val check = checkResult.getOrNull()
            val probeError = checkResult.exceptionOrNull()?.message
            val quickDecision = FailClosedGatePolicy.decideAfterQuickCheck(
                vpnActive = vpnActive,
                upstreamIsRemote = isRemoteUpstream,
                check = check,
            )

            if (!quickDecision.allowTraffic) {
                val nextGate = repo.setGateMode(quickDecision.nextMode, quickDecision.reason)
                    .getOrDefault(bindResult.gateStatus)
                val title = when (quickDecision.reason) {
                    FailClosedGatePolicy.REASON_REGION_BANNED -> "出口位于 Claude 封禁地区"
                    FailClosedGatePolicy.REASON_IP_DRIFT -> "出口 IP 与空间锚点不一致"
                    else -> "无法确认出口合规性"
                }
                uiState = uiState.copy(
                    phase = AegisGatePhase.INTERCEPTED,
                    gateStatus = nextGate,
                    quickCheck = check,
                    interceptTitle = title,
                    interceptDetail = probeError
                        ?: check?.reason
                        ?: "出口核验未通过，0ms 闸门已保持冻结拦截。",
                )
                return@launch
            }

            // #022: Enforce space.minPurityScore on EVERY gate-opening path — never open on
            // quick-check alone! Reuse a cached full audit ONLY if it matches this exact space and
            // verified exit IP; otherwise run a live full audit now before deciding admission.
            val verifiedExitIp = check?.exitIp?.trim().orEmpty()
            val cachedAudit = app.lastAuditReportFor(space.id)
                ?.takeIf { verifiedExitIp.isNotEmpty() && it.exitIp.trim() == verifiedExitIp }
            val auditResult = if (cachedAudit != null) {
                Result.success(cachedAudit)
            } else {
                repo.runFullAudit(space).also { res ->
                    res.onSuccess { report ->
                        app.recordAuditReport(space.id, report)
                        NetworkRadarService.syncAuditSnapshot(report.exitIp, report.grade)
                    }
                }
            }
            val effectiveAudit = auditResult.getOrNull()
            val auditError = auditResult.exceptionOrNull()?.message
            val latestVpnActive = NetworkRadarService.isSystemVpnActive(this@AegisBrowserActivity)
            val gateDecision = FailClosedGatePolicy.decideGateOpenWithFullAudit(
                vpnActive = latestVpnActive,
                upstreamIsRemote = isRemoteUpstream,
                space = space,
                check = check,
                audit = effectiveAudit,
            )
            if (!gateDecision.allowTraffic) {
                val locked = repo.setGateMode(gateDecision.nextMode, gateDecision.reason)
                    .getOrDefault(bindResult.gateStatus)
                val (title, detail) = when (gateDecision.reason) {
                    FailClosedGatePolicy.REASON_PURITY_BELOW_THRESHOLD -> Pair(
                        "出口纯净度低于空间门槛（${effectiveAudit?.purityScore ?: 0} < ${space.minPurityScore}）",
                        "当前出口 ${effectiveAudit?.exitIp ?: verifiedExitIp} 实测纯净度为 ${effectiveAudit?.purityScore ?: 0} 分（${effectiveAudit?.grade ?: "?"} 级），低于该空间设定的最低准入门槛 ${space.minPurityScore} 分。请更换更纯净节点后重新核验。",
                    )
                    FailClosedGatePolicy.REASON_VPN_DROPPED -> Pair(
                        "未检测到系统 VPN 隧道",
                        "核验期间系统 VPN 已断开，已 0ms 熔断本地安全闸门。请重连 VPN 后重新核验。",
                    )
                    FailClosedGatePolicy.REASON_REGION_BANNED -> Pair(
                        "出口位于 Claude 封禁地区",
                        "完整纯净度体检确认当前出口地区不受 Claude 支持，已保持拦截。",
                    )
                    FailClosedGatePolicy.REASON_IP_DRIFT -> Pair(
                        "出口 IP 与空间锚点不一致",
                        "完整纯净度体检检测到出口 IP 与空间锚点不一致，已保持拦截。",
                    )
                    else -> Pair(
                        "完整纯净度体检未完成，已拒绝放行",
                        auditError ?: "未能完成与当前出口匹配的完整纯净度实测，无法验证最低纯净度门槛（${space.minPurityScore} 分），0ms 闸门已保持冻结。",
                    )
                }
                uiState = uiState.copy(
                    phase = AegisGatePhase.INTERCEPTED,
                    gateStatus = locked,
                    quickCheck = check,
                    interceptTitle = title,
                    interceptDetail = detail,
                )
                return@launch
            }

            // #002: Abort without opening if session watcher was unregistered or activity stopped.
            if (!sessionWatcherRegistered || !lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
                repo.setGateMode(FailClosedGatePolicy.MODE_FROZEN_SLEEP, "aegis_not_started")
                return@launch
            }

            // #001: Open gate ONLY via generation-guarded `openGateVerified` (NEVER `setGateMode("open")`).
            val openResult = repo.openGateVerified(
                spaceId = space.id,
                expectedGeneration = capturedGeneration,
                reason = null,
            )
            openResult.onSuccess { openedGate ->
                AegisProxyController.activeAttachedSpaceId = space.id
                uiState = uiState.copy(
                    phase = AegisGatePhase.ALLOWED,
                    gateStatus = openedGate,
                    quickCheck = check,
                    statusNotice = null,
                )
            }.onFailure { err ->
                AegisProxyController.activeAttachedSpaceId = null
                val latestGate = repo.gateStatus().getOrDefault(bindResult.gateStatus)
                uiState = uiState.copy(
                    phase = AegisGatePhase.INTERCEPTED,
                    gateStatus = latestGate,
                    quickCheck = check,
                    interceptTitle = "核验期间网络或空间已变化，已拒绝放行",
                    interceptDetail = "${err.message ?: "闸门世代已变化，拒绝使用过期核验结果放行"}。请点击「重新核验放行」再次确认当前出口。",
                )
            }
        }
    }

    /**
     * Safe Space Purify (`#005`):
     * 1. Freeze gate immediately (0ms TCP RST).
     * 2. Detach & destroy the live WebView FIRST (switch out of ALLOWED + bump `containerEpoch`
     *    and wait for Compose `DisposableEffect.onDispose` to finish `WebView.destroy()`).
     * 3. Rotate the space UUID in Rust.
     * 4. Delete ONLY the old named profile via `ProfileStore.deleteProfile`; NEVER fall back to
     *    global CookieManager/WebStorage wipes when `MULTI_PROFILE` is supported.
     * 5. If `ProfileDeleteResult.FAILED`, enqueue the old UUID name in pending-reclaim storage
     *    and display an honest partial/retry notice instead of claiming full completion.
     */
    private fun purifyCurrentSpace(sharedStoreConsent: Boolean) {
        val app = application as? ClaudeShieldApp ?: return
        val repo = app.repository
        val space = uiState.space ?: return

        lifecycleScope.launch {
            verificationJob?.cancel()
            verificationJob = null
            val hadLiveWebView = uiState.phase == AegisGatePhase.ALLOWED
            val disposeSignal = if (hadLiveWebView) CompletableDeferred<Unit>() else null
            pendingWebViewDispose = disposeSignal

            // 1. Freeze gate first to cut any live connections at 0ms.
            repo.setGateMode(FailClosedGatePolicy.MODE_FROZEN_SLEEP, "space_purify")

            // 2. Detach & destroy live WebView BEFORE deleting the ProfileStore profile.
            uiState = uiState.copy(
                phase = AegisGatePhase.VERIFYING,
                purifyInProgress = true,
                containerEpoch = uiState.containerEpoch + 1,
                statusNotice = "正在冻结闸门并销毁当前容器会话…",
            )
            val disposalAcknowledged = if (disposeSignal != null) {
                withTimeoutOrNull(1_500L) { disposeSignal.await() } != null
            } else {
                true
            }
            pendingWebViewDispose = null
            if (disposalAcknowledged) {
                AegisProxyController.activeAttachedSpaceId = null
            }

            // 3. Rotate container UUID in Rust.
            val caps = AegisProxyController.inspectCapabilities(this@AegisBrowserActivity)
            if (!caps.multiProfileSupported && !sharedStoreConsent) {
                uiState = uiState.copy(
                    purifyInProgress = false,
                    statusNotice = "已取消共享默认存储清理，未改动原空间容器",
                )
                verifyAndOpenGate()
                return@launch
            }
            val rotated = repo.rotateSpaceForPurify(space.id)
            rotated.onSuccess { res ->
                val updatedSpace = res.store.spaces.firstOrNull { it.id == space.id } ?: space
                val notice = withContext(Dispatchers.Main) {
                    if (caps.multiProfileSupported) {
                        val oldProfile = AegisProxyController.profileNameForUuid(res.oldUuid)
                        if (!disposalAcknowledged) {
                            // #005: Disposal timed out without acknowledgement — defer deletion cleanly.
                            AegisProxyController.enqueuePendingReclaim(this@AegisBrowserActivity, oldProfile)
                            "容器 UUID 已轮换，但旧 WebView 会话销毁确认超时，已将旧容器加入待回收队列并在下次启动时自动清理"
                        } else {
                            when (AegisProxyController.deleteProfile(oldProfile)) {
                                ProfileDeleteResult.DELETED ->
                                    "空间净尘完成：已彻底销毁旧隔离容器并轮换至全新 UUID"
                                ProfileDeleteResult.ABSENT ->
                                    "空间净尘完成：旧容器无残留数据，已轮换至全新隔离 UUID"
                                ProfileDeleteResult.FAILED -> {
                                    AegisProxyController.enqueuePendingReclaim(this@AegisBrowserActivity, oldProfile)
                                    "容器 UUID 已轮换，但旧容器存储暂被系统占用，已加入待回收队列并在下次启动时自动重试清理"
                                }
                            }
                        }
                    } else {
                        val wiped = AegisProxyController.wipeSharedDefaultWebViewStore(
                            explicitUserConsent = sharedStoreConsent,
                        )
                        if (wiped) {
                            "空间净尘完成：已按您的确认清空共享默认 WebView 存储并轮换 UUID"
                        } else {
                            "容器 UUID 已轮换，但清理共享默认 WebView 存储失败，请重启应用后重试"
                        }
                    }
                }

                uiState = uiState.copy(
                    space = updatedSpace,
                    purifyInProgress = false,
                    statusNotice = notice,
                )
                verifyAndOpenGate()
            }.onFailure { err ->
                uiState = uiState.copy(
                    purifyInProgress = false,
                    phase = AegisGatePhase.INTERCEPTED,
                    interceptTitle = "空间净尘失败",
                    interceptDetail = err.message ?: "无法轮换空间容器标识，请重试。",
                    statusNotice = null,
                )
            }
        }
    }

    companion object {
        private val WATCHED_TRANSPORTS = intArrayOf(NetworkCapabilities.TRANSPORT_VPN,
            NetworkCapabilities.TRANSPORT_WIFI, NetworkCapabilities.TRANSPORT_CELLULAR, NetworkCapabilities.TRANSPORT_ETHERNET)
        private const val EXTRA_SPACE_ID = "extra_space_id"

        fun createIntent(context: Context, spaceId: String? = null): Intent =
            Intent(context, AegisBrowserActivity::class.java).apply {
                if (!spaceId.isNullOrBlank()) {
                    putExtra(EXTRA_SPACE_ID, spaceId)
                }
            }
    }
}
