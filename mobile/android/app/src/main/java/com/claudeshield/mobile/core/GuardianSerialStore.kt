package com.claudeshield.mobile.core

import android.annotation.SuppressLint
import android.content.Context
import android.provider.Settings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.UUID

@Serializable
private data class GuardianSerialRecord(
    val serial: Int,
    val source: String,
    val assignedAt: Long,
)

@Serializable
private data class GuardianWardrobeRecord(
    @SerialName("equipped_level") val equippedLevel: Int,
)

@Serializable
internal data class GuardianClaimRequest(
    @SerialName("h") val hash: String,
    @SerialName("n") val nonce: Long,
)

@Serializable
private data class GuardianClaimResponse(
    val serial: Int,
    val total: Int = 0,
    val created: Boolean? = null,
)

/**
 * Zero-PII Guardian Pass serial manager + cosmetic card wardrobe matching
 * `server/guardian-registry/registry.py` and macOS `app/Sources/GuardianSerialStore.swift`.
 * Only a salted SHA-256 device digest + 16-bit PoW nonce ever leaves the device.
 */
class GuardianSerialStore(
    private val context: Context,
    private val json: Json = Json { ignoreUnknownKeys = true },
) {
    private val recordFile: File
        get() = File(File(context.filesDir, "shield-core"), "guardian-serial.json")

    private val wardrobeFile: File
        get() = File(File(context.filesDir, "shield-core"), "guardian-card.json")

    private val localAnchorFile: File
        get() = File(File(context.filesDir, "shield-core"), "guardian-device-anchor")

    fun loadCachedFormattedSerial(): String {
        val rec = loadRecord() ?: return PLACEHOLDER_SERIAL
        return formatSerial(rec.serial)
    }

    fun isSerialBound(): Boolean {
        val rec = loadRecord() ?: return false
        return rec.serial == 1 || rec.source == SOURCE_REGISTRY
    }

    fun loadEquippedLevel(): Int? = runCatching {
        if (!wardrobeFile.exists()) return null
        val rec = json.decodeFromString<GuardianWardrobeRecord>(wardrobeFile.readText(Charsets.UTF_8))
        rec.equippedLevel.takeIf { it in 1..GuardianRankEdition.all.size }
    }.getOrNull()

    fun saveEquippedLevel(level: Int?) {
        runCatching {
            if (level == null) {
                if (wardrobeFile.exists()) wardrobeFile.delete()
                return
            }
            if (level !in 1..GuardianRankEdition.all.size) return
            wardrobeFile.parentFile?.mkdirs()
            val tmp = File(wardrobeFile.parentFile, "${wardrobeFile.name}.tmp")
            tmp.writeText(
                json.encodeToString(GuardianWardrobeRecord.serializer(), GuardianWardrobeRecord(level)),
                Charsets.UTF_8,
            )
            tmp.renameTo(wardrobeFile)
        }
    }

    suspend fun ensureSerialFormatted(): String = withContext(Dispatchers.IO) {
        val cached = loadRecord()
        if (cached != null && (cached.serial == 1 || cached.source == SOURCE_REGISTRY)) {
            return@withContext formatSerial(cached.serial)
        }
        val digest = computeDeviceDigest()
            ?: return@withContext cached?.let { formatSerial(it.serial) } ?: PLACEHOLDER_SERIAL
        val claimed = REGISTRY_CLAIM_URLS.firstNotNullOfOrNull { claimFromRegistry(it, digest) }
        if (claimed != null && claimed.serial >= 1) {
            val serial = claimed.serial.coerceAtLeast(2)
            saveRecord(GuardianSerialRecord(serial, SOURCE_REGISTRY, System.currentTimeMillis() / 1000))
            return@withContext formatSerial(serial)
        }
        cached?.let { formatSerial(it.serial) } ?: PLACEHOLDER_SERIAL
    }

    private fun loadRecord(): GuardianSerialRecord? = runCatching {
        if (!recordFile.exists()) return null
        val parsed = json.decodeFromString<GuardianSerialRecord>(recordFile.readText(Charsets.UTF_8))
        if (parsed.serial >= 1) parsed else null
    }.getOrNull()

    private fun saveRecord(record: GuardianSerialRecord) {
        runCatching {
            recordFile.parentFile?.mkdirs()
            val tmp = File(recordFile.parentFile, "${recordFile.name}.tmp")
            tmp.writeText(json.encodeToString(GuardianSerialRecord.serializer(), record), Charsets.UTF_8)
            tmp.renameTo(recordFile)
        }
    }

    @SuppressLint("HardwareIds")
    private fun computeDeviceDigest(): String? {
        val androidId = runCatching {
            Settings.Secure.getString(context.contentResolver, Settings.Secure.ANDROID_ID)
        }.getOrNull()?.trim().orEmpty()
        val seed = if (androidId.isNotEmpty()) {
            androidId
        } else {
            loadOrCreateLocalAnchor()
        }
        if (seed.isEmpty()) return null
        return sha256Hex(DIGEST_SALT + seed)
    }

    private fun loadOrCreateLocalAnchor(): String {
        if (localAnchorFile.exists()) {
            val existing = runCatching { localAnchorFile.readText(Charsets.UTF_8).trim() }.getOrNull()
            if (!existing.isNullOrEmpty()) return existing
        }
        val generated = UUID.randomUUID().toString()
        runCatching {
            localAnchorFile.parentFile?.mkdirs()
            localAnchorFile.writeText(generated, Charsets.UTF_8)
        }
        return generated
    }

    private fun claimFromRegistry(endpoint: String, deviceHash: String): GuardianClaimResponse? = runCatching {
        val nonce = solvePoW(deviceHash)
        val body = json.encodeToString(
            GuardianClaimRequest.serializer(),
            GuardianClaimRequest(hash = deviceHash, nonce = nonce),
        )
        val conn = (URL(endpoint).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            connectTimeout = 6_000
            readTimeout = 6_000
            doOutput = true
            setRequestProperty("Content-Type", "application/json; charset=utf-8")
            setRequestProperty("Accept", "application/json")
            setRequestProperty("User-Agent", "Claude-Shield/5.0.6 (Android)")
        }
        try {
            conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
            if (conn.responseCode in 200..299) {
                val text = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
                json.decodeFromString<GuardianClaimResponse>(text)
            } else {
                null
            }
        } finally {
            conn.disconnect()
        }
    }.getOrNull()

    companion object {
        const val PLACEHOLDER_SERIAL = "NO.····"
        /** Origin first, then the Cloudflare pass-through for networks that cannot reach the origin. */
        private val REGISTRY_CLAIM_URLS = listOf(
            "https://claudeshield.cn/api/guardian/claim",
            "https://check.claudeshield.cn/api/guardian/claim",
        )
        private const val DIGEST_SALT = "claude-shield:guardian:v1:"
        private const val SOURCE_REGISTRY = "guardian_registry"

        fun formatSerial(serial: Int): String =
            if (serial > 0) String.format("NO.%04d", serial) else PLACEHOLDER_SERIAL

        internal fun sha256Hex(input: String): String {
            val bytes = MessageDigest.getInstance("SHA-256").digest(input.toByteArray(Charsets.UTF_8))
            val sb = StringBuilder(bytes.size * 2)
            for (b in bytes) {
                sb.append(String.format("%02x", b))
            }
            return sb.toString()
        }

        internal fun solvePoW(deviceHash: String): Long {
            val md = MessageDigest.getInstance("SHA-256")
            var nonce = 0L
            while (nonce < 1_000_000L) {
                md.reset()
                val digest = md.digest("$deviceHash:$nonce".toByteArray(Charsets.US_ASCII))
                if (digest[0] == 0.toByte() && digest[1] == 0.toByte()) {
                    return nonce
                }
                nonce++
            }
            return 0L
        }
    }
}
