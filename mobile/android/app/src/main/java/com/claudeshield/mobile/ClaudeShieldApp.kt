package com.claudeshield.mobile

import android.app.Application
import com.claudeshield.mobile.aegis.AegisProxyController
import com.claudeshield.mobile.core.AndroidCredentialVault
import com.claudeshield.mobile.core.GuardianSerialStore
import com.claudeshield.mobile.core.MobileAuditReport
import com.claudeshield.mobile.core.ShieldRepository
import com.claudeshield.mobile.service.NetworkRadarService
import java.io.File
import java.util.concurrent.ConcurrentHashMap

class ClaudeShieldApp : Application() {

    lateinit var credentialVault: AndroidCredentialVault
        private set

    lateinit var repository: ShieldRepository
        private set

    lateinit var guardianSerialStore: GuardianSerialStore
        private set

    private val latestAuditsBySpace = ConcurrentHashMap<String, MobileAuditReport>()

    fun recordAuditReport(spaceId: String, report: MobileAuditReport) {
        if (spaceId.isNotBlank()) {
            latestAuditsBySpace[spaceId] = report
        }
    }

    fun lastAuditReportFor(spaceId: String): MobileAuditReport? =
        latestAuditsBySpace[spaceId]

    override fun onCreate() {
        super.onCreate()
        val dataDir = File(filesDir, "shield-core").apply { mkdirs() }
        credentialVault = AndroidCredentialVault(this)
        repository = ShieldRepository(
            credentialStore = credentialVault,
            dataDirPath = dataDir.absolutePath,
            isVpnActiveProvider = { NetworkRadarService.isSystemVpnActive(this) },
        )
        guardianSerialStore = GuardianSerialStore(this)
        repository.ensureInitialized()
        NetworkRadarService.ensureChannels(this)
        AegisProxyController.drainPendingReclaims(this)
    }
}
