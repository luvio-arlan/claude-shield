package com.claudeshield.mobile.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.claudeshield.mobile.ClaudeShieldApp
import com.claudeshield.mobile.MainActivity
import com.claudeshield.mobile.R
import com.claudeshield.mobile.aegis.AegisNetworkTransitionGuard
import com.claudeshield.mobile.aegis.AegisRoute
import com.claudeshield.mobile.core.FailClosedGatePolicy
import com.claudeshield.mobile.core.MobileQuickGateCheck
import com.claudeshield.mobile.core.RiskScale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

data class RadarServiceSnapshot(
    val running: Boolean = false,
    val watcherHealthy: Boolean = false,
    val vpnActive: Boolean = false,
    val lastExitIp: String = "",
    val lastGrade: String = "?",
    val lastQuickReachable: Boolean? = null,
    val lastReason: String? = null,
    val lastCheckedAt: String = "",
)

/**
 * Low-power foreground network-change radar.
 *
 * Watches system network/VPN transitions via `ConnectivityManager.NetworkCallback`:
 * 1. At 0ms on VPN loss or network switch, freezes/trips the in-process Rust `MobileProxyGate`.
 * 2. Runs a debounced quick exit verification (never fabricating a full-audit grade like `"A"`).
 * 3. If VPN dropped, IP drifted, or region became unsupported, posts a high-priority warning
 *    advising the user NOT to open the official Claude app until exit health recovers.
 * 4. Fails closed and surfaces an honest alert if `registerNetworkCallback` throws (`#002`).
 */
class NetworkRadarService : Service() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var connectivityManager: ConnectivityManager? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private val watcherLock = Any()
    private var transitionGuard: AegisNetworkTransitionGuard? = null
    private val vpnHandles = mutableSetOf<Long>()
    private var verifyJob: Job? = null
    @Volatile
    private var lastAlertSignature: String = ""

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        ensureChannels(this)
        connectivityManager = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        val vpnNow = isSystemVpnActive(this)
        val initialNote = buildStatusNotification(
            exitIp = _snapshot.value.lastExitIp,
            grade = _snapshot.value.lastGrade,
            quickReachable = _snapshot.value.lastQuickReachable,
            vpnActive = vpnNow,
            detail = if (vpnNow) "正在低功耗监听网络与出口切换" else "未检测到 VPN 隧道，打开 Claude 前请先确认出口",
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(
                NOTIFICATION_ID_STATUS,
                initialNote,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE,
            )
        } else {
            startForeground(NOTIFICATION_ID_STATUS, initialNote)
        }

        val watcherError = registerNetworkWatcher()
        if (watcherError != null) {
            // #002: Never silently swallow callback registration failures.
            val app = application as? ClaudeShieldApp
            app?.repository?.setGateModeImmediate(
                FailClosedGatePolicy.MODE_TRIPPED_DRIFT,
                "radar_watcher_failed",
            )
            _snapshot.value = _snapshot.value.copy(
                running = false,
                watcherHealthy = false,
                vpnActive = vpnNow,
                lastReason = watcherError,
            )
            updateStatusNotification(
                exitIp = _snapshot.value.lastExitIp,
                grade = "?",
                quickReachable = false,
                vpnActive = vpnNow,
                detail = watcherError,
            )
            postHighPriorityAlert(
                signature = "watcher_reg_failed",
                title = "网络监听注册失败，雷达已安全降级",
                body = watcherError,
            )
            stopSelf()
            return START_NOT_STICKY
        }

        _snapshot.value = _snapshot.value.copy(
            running = true,
            watcherHealthy = true,
            vpnActive = vpnNow,
            lastReason = null,
        )
        scheduleVerification(triggerReason = "radar_start", immediateAlertIfNoVpn = false)
        return START_STICKY
    }

    override fun onDestroy() {
        unregisterNetworkWatcher()
        verifyJob?.cancel()
        scope.cancel()
        _snapshot.value = _snapshot.value.copy(running = false, watcherHealthy = false)
        super.onDestroy()
    }

    private fun registerNetworkWatcher(): String? = synchronized(watcherLock) {
        if (networkCallback != null) return@synchronized null
        val cm = connectivityManager
            ?: return@synchronized "无法获取系统 ConnectivityManager，无法启动网络异动监听，本地闸门已保持锁定。"

        fun route(network: Network? = null, caps: NetworkCapabilities? = null): AegisRoute {
            val active = cm.activeNetwork
            val activeCaps = if (active == network && caps != null) caps else active?.let(cm::getNetworkCapabilities)
            val mask = WATCHED_TRANSPORTS.fold(0) { bits, transport ->
                if (activeCaps?.hasTransport(transport) == true) bits or (1 shl transport) else bits
            }
            return AegisRoute(isVpnActive(cm), active?.networkHandle, mask)
        }

        try {
            @Suppress("DEPRECATION")
            val networks = cm.allNetworks
            vpnHandles.clear()
            networks.filter { cm.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true }
                .mapTo(vpnHandles) { it.networkHandle }
            transitionGuard = AegisNetworkTransitionGuard(networks.map { it.networkHandle }.toSet(), route())
        } catch (err: Throwable) {
            return@synchronized "读取当前网络状态失败（${err.message ?: "系统限制"}），本地安全闸门已保持冻结。"
        }

        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            .build()

        val callback = object : ConnectivityManager.NetworkCallback() {
            private fun observe(event: () -> AegisNetworkTransitionGuard.Trip?) {
                val trip = synchronized(watcherLock) {
                    if (networkCallback !== this) return@synchronized null
                    try {
                        event()
                    } catch (_: RuntimeException) {
                        AegisNetworkTransitionGuard.Trip(vpnDropped = !isVpnActive(cm))
                    }
                } ?: return
                onNetworkTransition(cm, lostVpn = trip.vpnDropped)
            }

            override fun onAvailable(network: Network) = observe {
                transitionGuard?.onAvailable(network.networkHandle, route())
            }

            override fun onLost(network: Network) = observe {
                val handle = network.networkHandle
                transitionGuard?.onLost(handle, vpnHandles.remove(handle), route())
            }

            override fun onCapabilitiesChanged(network: Network, networkCapabilities: NetworkCapabilities) = observe {
                val handle = network.networkHandle
                if (networkCapabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
                    vpnHandles.add(handle)
                } else {
                    vpnHandles.remove(handle)
                }
                transitionGuard?.onCapabilitiesChanged(handle, route(network, networkCapabilities))
            }
        }
        try {
            cm.registerNetworkCallback(request, callback)
            networkCallback = callback
            null
        } catch (err: Throwable) {
            networkCallback = null
            transitionGuard = null
            "注册后台网络监听失败（${err.message ?: "系统限制"}），本地安全闸门已保持冻结。"
        }
    }

    private fun unregisterNetworkWatcher() = synchronized(watcherLock) {
        val cb = networkCallback ?: return@synchronized
        runCatching { connectivityManager?.unregisterNetworkCallback(cb) }
        networkCallback = null
        transitionGuard = null
        vpnHandles.clear()
    }

    private fun onNetworkTransition(cm: ConnectivityManager, lostVpn: Boolean) {
        val app = application as? ClaudeShieldApp ?: return
        val vpnNow = !lostVpn && isVpnActive(cm)
        // 0ms fail-closed cut on the local Rust gate before any further traffic leaks
        val decision = FailClosedGatePolicy.decideOnNetworkLoss(vpnLost = !vpnNow)
        app.repository.setGateModeImmediate(decision.nextMode, decision.reason)

        _snapshot.value = _snapshot.value.copy(
            vpnActive = vpnNow,
            lastQuickReachable = null,
            lastReason = decision.reason,
        )
        updateStatusNotification(
            exitIp = _snapshot.value.lastExitIp,
            grade = _snapshot.value.lastGrade,
            quickReachable = null,
            vpnActive = vpnNow,
            detail = if (!vpnNow) "检测到 VPN 断开，已 0ms 冻结安全闸门" else "网络切换中，正在重新核验出口",
        )
        if (!vpnNow) {
            postHighPriorityAlert(
                signature = "vpn_dropped",
                title = "高危预警：VPN 隧道已断开",
                body = "Claude Shield 已 0ms 熔断本地安全闸门。请勿立即打开官方 Claude App，待重新连上合规节点后再使用。",
            )
        }
        scheduleVerification(
            triggerReason = decision.reason ?: FailClosedGatePolicy.REASON_NETWORK_CHANGED,
            immediateAlertIfNoVpn = true,
        )
    }

    private fun scheduleVerification(triggerReason: String, immediateAlertIfNoVpn: Boolean) {
        verifyJob?.cancel()
        verifyJob = scope.launch {
            delay(DEBOUNCE_MS)
            val app = application as? ClaudeShieldApp ?: return@launch
            val repo = app.repository
            val spaces = repo.loadSpaces().getOrNull()
            val activeSpace = spaces?.activeSpace
            val vpnActive = isSystemVpnActive(this@NetworkRadarService)
            val isRemoteUpstream = activeSpace != null && activeSpace.upstreamKind != "system_tun_direct"

            if (!vpnActive && !isRemoteUpstream) {
                repo.setGateModeImmediate(
                    FailClosedGatePolicy.MODE_TRIPPED_DRIFT,
                    FailClosedGatePolicy.REASON_VPN_DROPPED,
                )
                _snapshot.value = _snapshot.value.copy(
                    vpnActive = false,
                    lastQuickReachable = false,
                    lastReason = FailClosedGatePolicy.REASON_VPN_DROPPED,
                )
                updateStatusNotification(
                    exitIp = _snapshot.value.lastExitIp,
                    grade = _snapshot.value.lastGrade,
                    quickReachable = false,
                    vpnActive = false,
                    detail = "未检测到系统 VPN · 请勿直接打开官方 Claude App",
                )
                if (immediateAlertIfNoVpn) {
                    postHighPriorityAlert(
                        signature = "no_vpn_after_verify",
                        title = "出口未受保护：请勿打开官方 Claude App",
                        body = "当前系统 VPN 未激活且未配置独立上游代理，直连可能暴露真实地区。",
                    )
                }
                return@launch
            }

            // #002: Background radar ONLY observes, trips on drift/VPN loss, and sends alerts —
            // it NEVER opens the Rust proxy gate (only an active Aegis session may open the gate).
            val check = repo.runQuickGateCheck(activeSpace).getOrNull()
            handleQuickCheckResult(
                check = check,
                vpnActive = vpnActive,
                isRemoteUpstream = isRemoteUpstream,
                triggerReason = triggerReason,
            )
        }
    }

    private fun handleQuickCheckResult(
        check: MobileQuickGateCheck?,
        vpnActive: Boolean,
        isRemoteUpstream: Boolean,
        triggerReason: String,
    ) {
        val app = application as? ClaudeShieldApp ?: return
        val decision = FailClosedGatePolicy.decideAfterQuickCheck(vpnActive, isRemoteUpstream, check)

        if (!decision.allowTraffic) {
            app.repository.setGateModeImmediate(decision.nextMode, decision.reason)
        }

        val reachable = check?.reachable == true
        val exitIp = check?.exitIp?.takeIf { it.isNotBlank() && it != "无法连通" }
            ?: _snapshot.value.lastExitIp

        // #020: NEVER substitute "A" from a quick check. Quick-check reachability is tracked
        // independently (`lastQuickReachable`); preserve the last real full-audit grade unless
        // confirmed banned region (F) or confirmed IP drift (C).
        val confirmedBanned = check != null && reachable && !check.countryCode.isNullOrBlank() && !check.regionSupported
        val confirmedDrift = check != null && reachable && !check.ipMatched
        val updatedGrade = when {
            confirmedBanned -> "F"
            confirmedDrift -> "C"
            else -> _snapshot.value.lastGrade
        }

        _snapshot.value = _snapshot.value.copy(
            vpnActive = vpnActive,
            lastExitIp = exitIp,
            lastGrade = updatedGrade,
            lastQuickReachable = reachable,
            lastReason = decision.reason,
            lastCheckedAt = check?.checkedAt.orEmpty(),
        )

        if (decision.allowTraffic) {
            lastAlertSignature = ""
            val country = check?.countryCode?.takeIf { it.isNotBlank() } ?: "--"
            updateStatusNotification(
                exitIp = exitIp,
                grade = updatedGrade,
                quickReachable = true,
                vpnActive = vpnActive,
                detail = "快检连通 ($country) · 出口合规",
            )
        } else {
            val detail = check?.reason ?: "出口核验未通过（$triggerReason），已保持闸门锁定"
            updateStatusNotification(
                exitIp = exitIp,
                grade = updatedGrade,
                quickReachable = reachable,
                vpnActive = vpnActive,
                detail = detail,
            )
            postHighPriorityAlert(
                signature = "${decision.reason}:$exitIp",
                title = if (confirmedBanned) {
                    "出口位于封禁地区：请勿打开 Claude App"
                } else {
                    "出口异动警告：请先勿打开 Claude App"
                },
                body = detail,
            )
        }
    }

    private fun updateStatusNotification(
        exitIp: String,
        grade: String,
        quickReachable: Boolean?,
        vpnActive: Boolean,
        detail: String,
    ) {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        nm.notify(
            NOTIFICATION_ID_STATUS,
            buildStatusNotification(exitIp, grade, quickReachable, vpnActive, detail),
        )
    }

    private fun buildStatusNotification(
        exitIp: String,
        grade: String,
        quickReachable: Boolean?,
        vpnActive: Boolean,
        detail: String,
    ): Notification {
        val openApp = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            },
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val vpnTag = if (vpnActive) "VPN 已连接" else "VPN 未连接"
        val ipPart = if (exitIp.isNotBlank() && exitIp != "无法连通") exitIp else "待核验"
        val statusPart = when {
            grade in setOf("S", "A", "B", "C", "F") -> "$grade 级"
            quickReachable == true -> "快检连通"
            quickReachable == false -> "快检未通"
            else -> "未体检"
        }
        val title = "Claude Shield · $ipPart · $statusPart · $vpnTag"

        return NotificationCompat.Builder(this, CHANNEL_STATUS)
            .setSmallIcon(R.drawable.ic_shield_notification)
            .setContentTitle(title)
            .setContentText(detail)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setContentIntent(openApp)
            .build()
    }

    private fun postHighPriorityAlert(signature: String, title: String, body: String) {
        if (signature == lastAlertSignature) return
        lastAlertSignature = signature
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        val openApp = PendingIntent.getActivity(
            this,
            1,
            Intent(this, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            },
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val note = NotificationCompat.Builder(this, CHANNEL_ALERT)
            .setSmallIcon(R.drawable.ic_shield_notification)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_ALARM)
            .setAutoCancel(true)
            .setContentIntent(openApp)
            .build()
        nm.notify(NOTIFICATION_ID_ALERT, note)
    }

    companion object {
        private val WATCHED_TRANSPORTS = intArrayOf(
            NetworkCapabilities.TRANSPORT_VPN,
            NetworkCapabilities.TRANSPORT_WIFI,
            NetworkCapabilities.TRANSPORT_CELLULAR,
            NetworkCapabilities.TRANSPORT_ETHERNET,
        )
        const val CHANNEL_STATUS = "shield_radar_status"
        const val CHANNEL_ALERT = "shield_radar_alert"
        private const val NOTIFICATION_ID_STATUS = 4501
        private const val NOTIFICATION_ID_ALERT = 4502
        private const val ACTION_START = "com.claudeshield.mobile.radar.START"
        private const val ACTION_STOP = "com.claudeshield.mobile.radar.STOP"
        private const val DEBOUNCE_MS = 1_500L

        private val _snapshot = MutableStateFlow(RadarServiceSnapshot())
        val snapshot: StateFlow<RadarServiceSnapshot> = _snapshot.asStateFlow()

        fun ensureChannels(context: Context) {
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
            val statusCh = NotificationChannel(
                CHANNEL_STATUS,
                context.getString(R.string.radar_channel_status_name),
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = context.getString(R.string.radar_channel_status_desc)
                setShowBadge(false)
            }
            val alertCh = NotificationChannel(
                CHANNEL_ALERT,
                context.getString(R.string.radar_channel_alert_name),
                NotificationManager.IMPORTANCE_HIGH,
            ).apply {
                description = context.getString(R.string.radar_channel_alert_desc)
                enableVibration(true)
            }
            nm.createNotificationChannel(statusCh)
            nm.createNotificationChannel(alertCh)
        }

        fun start(context: Context) {
            ensureChannels(context)
            val intent = Intent(context, NetworkRadarService::class.java).apply {
                action = ACTION_START
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, NetworkRadarService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }

        fun syncAuditSnapshot(exitIp: String, grade: String) {
            val tone = RiskScale.toneForGrade(grade)
            _snapshot.value = _snapshot.value.copy(
                lastExitIp = exitIp,
                lastGrade = grade,
                lastReason = if (tone == com.claudeshield.mobile.core.RiskTone.DANGER) "purity_degraded" else _snapshot.value.lastReason,
            )
        }

        fun isSystemVpnActive(context: Context): Boolean {
            val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return false
            return isVpnActive(cm)
        }

        internal fun isVpnActive(cm: ConnectivityManager): Boolean {
            val active = cm.activeNetwork
            val activeCaps = active?.let { cm.getNetworkCapabilities(it) }
            if (activeCaps?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true) {
                return true
            }
            @Suppress("DEPRECATION")
            return cm.allNetworks.any { net ->
                cm.getNetworkCapabilities(net)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
            }
        }
    }
}
