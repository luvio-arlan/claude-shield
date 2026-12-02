package com.claudeshield.mobile.ui.viewmodel

import android.app.Application
import android.content.Context
import android.content.Intent
import androidx.core.content.FileProvider
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.claudeshield.mobile.ClaudeShieldApp
import com.claudeshield.mobile.aegis.AegisProxyController
import com.claudeshield.mobile.aegis.AegisWebViewCapabilities
import com.claudeshield.mobile.aegis.ProfileDeleteResult
import com.claudeshield.mobile.core.CoopExportQrResult
import com.claudeshield.mobile.core.CoopQrParseResult
import com.claudeshield.mobile.core.FailClosedGatePolicy
import com.claudeshield.mobile.core.GuardianRankEdition
import com.claudeshield.mobile.core.MobileAuditReport
import com.claudeshield.mobile.core.MobileGateStatus
import com.claudeshield.mobile.core.MobileRuleBundle
import com.claudeshield.mobile.core.MobileRuleSummary
import com.claudeshield.mobile.core.MobileSpaceConfig
import com.claudeshield.mobile.core.MobileSpaceStoreSnapshot
import com.claudeshield.mobile.core.MobileSpaceUpsertInput
import com.claudeshield.mobile.core.ShieldEvent
import com.claudeshield.mobile.core.ShieldEventsWeeklySummary
import com.claudeshield.mobile.service.NetworkRadarService
import com.claudeshield.mobile.service.RadarServiceSnapshot
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.File

data class ShieldUiState(
    val coreVersion: String = "4.5.8",
    val coreReady: Boolean = false,
    val spacesStore: MobileSpaceStoreSnapshot = MobileSpaceStoreSnapshot("primary", emptyList()),
    val auditReport: MobileAuditReport? = null,
    val auditLoading: Boolean = false,
    val gateStatus: MobileGateStatus = MobileGateStatus.stopped(),
    val vpnActive: Boolean = false,
    val radarSnapshot: RadarServiceSnapshot = RadarServiceSnapshot(),
    val webViewCaps: AegisWebViewCapabilities = AegisWebViewCapabilities(
        proxyOverrideSupported = false,
        multiProfileSupported = false,
        webViewVersion = "未知",
    ),
    val ruleClients: List<MobileRuleSummary> = emptyList(),
    val selectedRuleClientId: String = "clash",
    val ruleProxyGroup: String = "Claude",
    val ruleBlockTelemetry: Boolean = true,
    val ruleBlockIpv6: Boolean = true,
    val ruleBlockQuic: Boolean = true,
    val currentRuleBundle: MobileRuleBundle? = null,
    val events: List<ShieldEvent> = emptyList(),
    val eventsSummary: ShieldEventsWeeklySummary = ShieldEventsWeeklySummary(),
    val guardianSerial: String = "NO.····",
    val guardianPower: Int = 0,
    val guardianRank: GuardianRankEdition = GuardianRankEdition.all.first(),
    val exportedSpaceQr: CoopExportQrResult? = null,
    val pendingImportedBenchmark: CoopQrParseResult.SpaceBenchmark? = null,
    val pendingUntrustedPhoneCheck: CoopQrParseResult.DesktopPhoneCheck? = null,
    val errorMessage: String? = null,
    val toastMessage: String? = null,
) {
    val activeSpace: MobileSpaceConfig?
        get() = spacesStore.activeSpace
}

class ShieldViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application as ClaudeShieldApp
    private val repo = app.repository
    private val serialStore = app.guardianSerialStore

    private val _uiState = MutableStateFlow(
        ShieldUiState(
            coreVersion = repo.coreVersion(),
            coreReady = repo.ensureInitialized(),
            vpnActive = NetworkRadarService.isSystemVpnActive(application),
            webViewCaps = AegisProxyController.inspectCapabilities(application),
            guardianSerial = serialStore.loadCachedFormattedSerial(),
        )
    )
    val uiState: StateFlow<ShieldUiState> = _uiState.asStateFlow()

    init {
        observeRadarService()
        bootstrap()
    }

    private fun observeRadarService() {
        viewModelScope.launch {
            NetworkRadarService.snapshot.collect { snap ->
                _uiState.update { st ->
                    st.copy(
                        radarSnapshot = snap,
                        vpnActive = if (snap.running) snap.vpnActive else NetworkRadarService.isSystemVpnActive(app),
                    )
                }
            }
        }
    }

    /**
     * Sequential startup bootstrap (`#019`):
     * Loads spaces FIRST inside this single coroutine, captures the loaded active space, and THEN
     * runs `runFullAudit(loadedSpace)` so the first audit always uses the real persisted space
     * (never racing ahead of `loadSpaces()` with a null/stale space).
     */
    private fun bootstrap() {
        viewModelScope.launch {
            val ready = repo.ensureInitialized()
            _uiState.update {
                it.copy(
                    coreReady = ready,
                    coreVersion = repo.coreVersion(),
                    vpnActive = NetworkRadarService.isSystemVpnActive(app),
                    webViewCaps = AegisProxyController.inspectCapabilities(app),
                )
            }
            if (!ready) {
                val msg = "原生防护核心库未加载（需先编译 JNI .so）"
                _uiState.update { it.copy(errorMessage = msg) }
                showToast(msg)
                return@launch
            }
            val loadedStore = refreshSpacesSync()
            if (loadedStore == null) {
                // #019: Stop bootstrap immediately on space-load failure; NEVER fall through to
                // an unanchored direct-route executeFullAuditFor(null).
                val msg = "读取身份空间配置失败，已停止自动体检，请检查核心引擎状态后重试"
                _uiState.update { it.copy(errorMessage = msg) }
                showToast(msg)
                return@launch
            }
            _uiState.update { it.copy(errorMessage = null) }
            refreshGateStatus()
            loadRuleClients()
            refreshEvents()
            refreshGuardianSerial()
            executeFullAuditFor(loadedStore.activeSpace)
        }
    }

    fun refreshVpnAndGate() {
        viewModelScope.launch {
            _uiState.update { it.copy(vpnActive = NetworkRadarService.isSystemVpnActive(app)) }
            refreshGateStatus()
        }
    }

    private suspend fun refreshSpacesSync(): MobileSpaceStoreSnapshot? {
        val store = repo.loadSpaces().getOrNull() ?: return null
        _uiState.update { it.copy(spacesStore = store) }
        return store
    }

    fun refreshSpaces() {
        viewModelScope.launch {
            refreshSpacesSync()
        }
    }

    fun refreshGateStatus() {
        viewModelScope.launch {
            repo.gateStatus().onSuccess { status ->
                _uiState.update { it.copy(gateStatus = status) }
            }
        }
    }

    fun runFullAudit() {
        val targetSpace = _uiState.value.activeSpace
        viewModelScope.launch {
            executeFullAuditFor(targetSpace)
        }
    }

    /**
     * Runs a full audit against [targetSpace] and publishes the result ONLY if the active space
     * ID has not changed while the audit was in flight (`#019`).
     */
    private suspend fun executeFullAuditFor(targetSpace: MobileSpaceConfig?) {
        if (_uiState.value.auditLoading) return
        val targetId = targetSpace?.id
        _uiState.update {
            it.copy(
                auditLoading = true,
                vpnActive = NetworkRadarService.isSystemVpnActive(app),
            )
        }
        val result = repo.runFullAudit(targetSpace)
        result.onSuccess { report ->
            val currentActiveId = _uiState.value.activeSpace?.id
            if (targetId != null && currentActiveId != null && currentActiveId != targetId) {
                _uiState.update { it.copy(auditLoading = false) }
                return@onSuccess
            }
            if (targetId != null) {
                app.recordAuditReport(targetId, report)
            }
            NetworkRadarService.syncAuditSnapshot(report.exitIp, report.grade)
            _uiState.update {
                it.copy(
                    auditReport = report,
                    auditLoading = false,
                    vpnActive = NetworkRadarService.isSystemVpnActive(app),
                )
            }
            refreshEvents()
        }.onFailure { err ->
            _uiState.update { it.copy(auditLoading = false) }
            showToast(err.message ?: "纯净度检测失败")
        }
    }

    fun toggleForegroundRadar(enable: Boolean) {
        if (enable) {
            NetworkRadarService.start(app)
            showToast("已开启低功耗后台网络雷达")
        } else {
            NetworkRadarService.stop(app)
            showToast("已停止后台网络雷达")
        }
    }

    fun switchSpace(spaceId: String) {
        viewModelScope.launch {
            repo.switchSpace(spaceId).onSuccess { outcome ->
                _uiState.update { it.copy(spacesStore = outcome.store) }
                val target = outcome.store.activeSpace
                if (target != null && _uiState.value.gateStatus.running) {
                    repo.rebindGate(target).onSuccess { gateSt ->
                        _uiState.update { it.copy(gateStatus = gateSt) }
                    }.onFailure { err ->
                        showToast(err.message ?: "切换空间时重绑闸门失败")
                    }
                }
                showToast(outcome.message)
                refreshEvents()
                executeFullAuditFor(target)
            }.onFailure { err ->
                showToast(err.message ?: "切换身份空间失败")
            }
        }
    }

    fun saveSpace(
        input: MobileSpaceUpsertInput,
        proxyUsername: String?,
        proxySecret: String?,
        clearCredentials: Boolean,
    ) {
        viewModelScope.launch {
            repo.upsertSpace(
                input = input,
                proxyUsername = proxyUsername,
                proxySecret = proxySecret,
                clearCredentials = clearCredentials,
            ).onSuccess { outcome ->
                if (outcome.ok) {
                    _uiState.update { it.copy(spacesStore = outcome.store, errorMessage = null) }
                    showToast(outcome.message)
                    val active = outcome.store.activeSpace
                    if (active != null && active.id == input.id && _uiState.value.gateStatus.running) {
                        repo.rebindGate(active).onSuccess { st ->
                            _uiState.update { it.copy(gateStatus = st) }
                        }.onFailure { err ->
                            showToast(err.message ?: "重绑安全闸门失败")
                        }
                    }
                } else {
                    // #017: Reload or keep the last committed snapshot from Rust on write failure
                    // so UI never retains a rolled-back credential alias.
                    val committed = repo.loadSpaces().getOrNull() ?: repo.lastCommittedSpacesSnapshot()
                    if (committed != null) {
                        _uiState.update { it.copy(spacesStore = committed, errorMessage = outcome.message) }
                    } else {
                        _uiState.update { it.copy(errorMessage = outcome.message) }
                    }
                    showToast(outcome.message)
                }
            }.onFailure { err ->
                val committed = repo.loadSpaces().getOrNull() ?: repo.lastCommittedSpacesSnapshot()
                val msg = err.message ?: "保存身份空间失败"
                if (committed != null) {
                    _uiState.update { it.copy(spacesStore = committed, errorMessage = msg) }
                } else {
                    _uiState.update { it.copy(errorMessage = msg) }
                }
                showToast(msg)
            }
        }
    }

    fun deleteSpace(space: MobileSpaceConfig) {
        viewModelScope.launch {
            repo.deleteSpace(space).onSuccess { outcome ->
                if (outcome.ok) {
                    val profileName = AegisProxyController.profileNameFor(space)
                    if (AegisProxyController.deleteProfile(profileName) == ProfileDeleteResult.FAILED) {
                        AegisProxyController.enqueuePendingReclaim(app, profileName)
                    }
                }
                _uiState.update { it.copy(spacesStore = outcome.store) }
                showToast(outcome.message)
            }.onFailure { err ->
                showToast(err.message ?: "删除身份空间失败")
            }
        }
    }

    fun purifySpace(space: MobileSpaceConfig, sharedStoreConsent: Boolean = false) {
        viewModelScope.launch {
            if (_uiState.value.gateStatus.running && _uiState.value.gateStatus.activeSpaceId == space.id) {
                repo.setGateMode(FailClosedGatePolicy.MODE_FROZEN_SLEEP, "space_purify")
            }
            val caps = AegisProxyController.inspectCapabilities(app)
            if (!caps.multiProfileSupported && !sharedStoreConsent) {
                showToast("当前系统 WebView 不支持独立多容器，请先确认是否清空共享默认存储")
                return@launch
            }
            repo.rotateSpaceForPurify(space.id).onSuccess { res ->
                val message = if (caps.multiProfileSupported) {
                    val oldProfile = AegisProxyController.profileNameForUuid(res.oldUuid)
                    if (AegisProxyController.activeAttachedSpaceId == space.id) {
                        // #005: Defer reclamation while Aegis has a live WebView attached to this space.
                        AegisProxyController.enqueuePendingReclaim(app, oldProfile)
                        "空间「${space.name}」已轮换 UUID，但 Aegis 浏览器当前正在使用旧容器，已加入待回收队列；请关闭或刷新 Aegis 后自动清理"
                    } else {
                        when (AegisProxyController.deleteProfile(oldProfile)) {
                            ProfileDeleteResult.DELETED ->
                                "空间「${space.name}」已完成净尘并销毁旧 WebView 容器"
                            ProfileDeleteResult.ABSENT ->
                                "空间「${space.name}」已完成净尘并轮换全新隔离 UUID"
                            ProfileDeleteResult.FAILED -> {
                                AegisProxyController.enqueuePendingReclaim(app, oldProfile)
                                "空间「${space.name}」已轮换 UUID，但旧容器正在占用中，将在下次启动自动回收"
                            }
                        }
                    }
                } else {
                    val wiped = AegisProxyController.wipeSharedDefaultWebViewStore(
                        explicitUserConsent = sharedStoreConsent,
                    )
                    if (wiped) {
                        "空间「${space.name}」已按确认清空共享默认存储并轮换 UUID"
                    } else {
                        "空间「${space.name}」已轮换 UUID，但共享默认存储清理失败，请重启后重试"
                    }
                }
                _uiState.update { it.copy(spacesStore = res.store) }
                showToast(message)
                refreshEvents()
            }.onFailure { err ->
                showToast(err.message ?: "空间净尘失败")
            }
        }
    }

    fun loadRuleClients() {
        viewModelScope.launch {
            repo.listRuleClients().onSuccess { list ->
                val defaultId = list.firstOrNull { it.clientId == _uiState.value.selectedRuleClientId }?.clientId
                    ?: list.firstOrNull()?.clientId
                    ?: "clash"
                _uiState.update { it.copy(ruleClients = list, selectedRuleClientId = defaultId) }
                regenerateRules()
            }
        }
    }

    fun updateRuleOptions(
        clientId: String = _uiState.value.selectedRuleClientId,
        proxyGroup: String = _uiState.value.ruleProxyGroup,
        blockTelemetry: Boolean = _uiState.value.ruleBlockTelemetry,
        blockIpv6: Boolean = _uiState.value.ruleBlockIpv6,
        blockQuic: Boolean = _uiState.value.ruleBlockQuic,
    ) {
        _uiState.update {
            it.copy(
                selectedRuleClientId = clientId,
                ruleProxyGroup = proxyGroup,
                ruleBlockTelemetry = blockTelemetry,
                ruleBlockIpv6 = blockIpv6,
                ruleBlockQuic = blockQuic,
            )
        }
        regenerateRules()
    }

    private fun regenerateRules() {
        viewModelScope.launch {
            val st = _uiState.value
            repo.generateRules(
                clientId = st.selectedRuleClientId,
                proxyGroup = st.ruleProxyGroup,
                blockTelemetry = st.ruleBlockTelemetry,
                blockIpv6 = st.ruleBlockIpv6,
                blockQuic = st.ruleBlockQuic,
            ).onSuccess { bundle ->
                _uiState.update { it.copy(currentRuleBundle = bundle) }
            }.onFailure { err ->
                showToast(err.message ?: "生成防泄露规则失败")
            }
        }
    }

    fun buildRuleShareIntent(context: Context): Intent? {
        val bundle = _uiState.value.currentRuleBundle ?: return null
        return runCatching {
            val dir = File(context.cacheDir, "rules").apply { mkdirs() }
            val outFile = File(dir, bundle.filename)
            outFile.writeText(bundle.content, Charsets.UTF_8)
            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                outFile,
            )
            Intent(Intent.ACTION_SEND).apply {
                type = bundle.mimeType.substringBefore(';').ifBlank { "text/plain" }
                putExtra(Intent.EXTRA_STREAM, uri)
                putExtra(Intent.EXTRA_SUBJECT, "Claude Shield 防泄露规则 · ${bundle.displayName}")
                putExtra(Intent.EXTRA_TEXT, bundle.installHint)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        }.getOrNull()
    }

    fun refreshEvents() {
        viewModelScope.launch {
            val eventsRes = repo.loadEvents(0L)
            val summaryRes = repo.loadEventsSummary()
            val list = eventsRes.getOrDefault(_uiState.value.events).sortedByDescending { it.ts }
            val summary = summaryRes.getOrDefault(_uiState.value.eventsSummary)
            val power = GuardianRankEdition.computePower(summary, list.size)
            val rank = GuardianRankEdition.resolve(power)
            _uiState.update {
                it.copy(
                    events = list,
                    eventsSummary = summary,
                    guardianPower = power,
                    guardianRank = rank,
                )
            }
        }
    }

    private fun refreshGuardianSerial() {
        viewModelScope.launch {
            val formatted = serialStore.ensureSerialFormatted()
            _uiState.update { it.copy(guardianSerial = formatted) }
        }
    }

    fun exportSpaceQr(spaceId: String) {
        viewModelScope.launch {
            repo.exportSpaceQr(spaceId).onSuccess { result ->
                _uiState.update { it.copy(exportedSpaceQr = result) }
            }.onFailure { err ->
                showToast(err.message ?: "生成空间基准二维码失败（请先设置合法出口 IP）")
            }
        }
    }

    fun dismissExportQr() {
        _uiState.update { it.copy(exportedSpaceQr = null) }
    }

    fun handleScannedQr(rawText: String) {
        viewModelScope.launch {
            repo.parseCoopQr(rawText).onSuccess { parsed ->
                when (parsed) {
                    is CoopQrParseResult.SpaceBenchmark -> {
                        _uiState.update { it.copy(pendingImportedBenchmark = parsed) }
                    }

                    is CoopQrParseResult.DesktopPhoneCheck -> {
                        // #007: Never auto-submit to an untrusted HTTPS origin!
                        if (!parsed.trustedOrigin) {
                            _uiState.update { it.copy(pendingUntrustedPhoneCheck = parsed) }
                        } else {
                            submitPhoneCheckNow(parsed, allowUntrusted = false)
                        }
                    }
                }
            }.onFailure { err ->
                showToast(err.message ?: "未能识别的协同二维码")
            }
        }
    }

    fun confirmUntrustedPhoneCheck() {
        val target = _uiState.value.pendingUntrustedPhoneCheck ?: return
        _uiState.update { it.copy(pendingUntrustedPhoneCheck = null) }
        viewModelScope.launch {
            submitPhoneCheckNow(target, allowUntrusted = true)
        }
    }

    fun dismissUntrustedPhoneCheck() {
        _uiState.update { it.copy(pendingUntrustedPhoneCheck = null) }
    }

    private suspend fun submitPhoneCheckNow(
        target: CoopQrParseResult.DesktopPhoneCheck,
        allowUntrusted: Boolean,
    ) {
        val hostLabel = target.recipientHost.ifBlank { target.host }
        showToast("已识别体检码（$hostLabel），正在执行本机纯净度实测并回传…")
        val space = _uiState.value.activeSpace
        val reportResult = repo.runFullAudit(space)
        val report = reportResult.getOrNull()
        if (report == null) {
            showToast(reportResult.exceptionOrNull()?.message ?: "本机实测失败，无法回传至桌面端")
            return
        }
        if (space != null) {
            app.recordAuditReport(space.id, report)
        }
        _uiState.update { it.copy(auditReport = report) }
        repo.submitDesktopPhoneCheck(target, report, allowUntrusted = allowUntrusted).onSuccess { outcome ->
            showToast(outcome.message.ifBlank { "已将本机体检结果发送至 $hostLabel" })
        }.onFailure { err ->
            showToast(err.message ?: "回传桌面端失败")
        }
    }

    fun confirmImportSpaceBenchmark() {
        val bench = _uiState.value.pendingImportedBenchmark ?: return
        _uiState.update { it.copy(pendingImportedBenchmark = null) }
        saveSpace(
            input = MobileSpaceUpsertInput(
                id = null,
                name = bench.spaceName,
                color = "indigo",
                expectedIp = bench.expectedIp,
                targetTz = bench.targetTz,
                countryCode = bench.countryCode,
                upstreamKind = "system_tun_direct",
                minPurityScore = bench.minPurityScore,
            ),
            proxyUsername = null,
            proxySecret = null,
            clearCredentials = false,
        )
    }

    fun dismissImportedBenchmark() {
        _uiState.update { it.copy(pendingImportedBenchmark = null) }
    }

    fun showToast(message: String) {
        _uiState.update { it.copy(toastMessage = message) }
    }

    fun clearToast() {
        _uiState.update { it.copy(toastMessage = null) }
    }
}
