package com.claudeshield.mobile.core

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.File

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

/**
 * Guardian Pass serial + cosmetic card wardrobe. Personal-use build: the online registry is
 * retired and nothing here touches the network. A serial already saved on this phone is kept;
 * a phone without one is the owner's, so it gets the founder number `NO.0001` locally
 * (same rule as macOS `app/Sources/GuardianSerialStore.swift`).
 */
class GuardianSerialStore(
    private val context: Context,
    private val json: Json = Json { ignoreUnknownKeys = true },
) {
    private val recordFile: File
        get() = File(File(context.filesDir, "shield-core"), "guardian-serial.json")

    private val wardrobeFile: File
        get() = File(File(context.filesDir, "shield-core"), "guardian-card.json")

    fun loadCachedFormattedSerial(): String {
        val rec = loadRecord() ?: return PLACEHOLDER_SERIAL
        return formatSerial(rec.serial)
    }

    fun isSerialBound(): Boolean = loadRecord() != null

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

    /** Returns the saved serial, or stores the founder number locally the first time. */
    suspend fun ensureSerialFormatted(): String = withContext(Dispatchers.IO) {
        loadRecord()?.let { return@withContext formatSerial(it.serial) }
        val founder = GuardianSerialRecord(FOUNDER_SERIAL, SOURCE_FOUNDER, System.currentTimeMillis() / 1000)
        if (saveRecord(founder)) formatSerial(FOUNDER_SERIAL) else PLACEHOLDER_SERIAL
    }

    private fun loadRecord(): GuardianSerialRecord? = runCatching {
        if (!recordFile.exists()) return null
        val parsed = json.decodeFromString<GuardianSerialRecord>(recordFile.readText(Charsets.UTF_8))
        if (parsed.serial >= 1) parsed else null
    }.getOrNull()

    private fun saveRecord(record: GuardianSerialRecord): Boolean = runCatching {
        recordFile.parentFile?.mkdirs()
        val tmp = File(recordFile.parentFile, "${recordFile.name}.tmp")
        tmp.writeText(json.encodeToString(GuardianSerialRecord.serializer(), record), Charsets.UTF_8)
        tmp.renameTo(recordFile)
    }.getOrDefault(false)

    companion object {
        const val PLACEHOLDER_SERIAL = "NO.····"
        private const val FOUNDER_SERIAL = 1
        private const val SOURCE_FOUNDER = "founder"

        fun formatSerial(serial: Int): String =
            if (serial > 0) String.format("NO.%04d", serial) else PLACEHOLDER_SERIAL
    }
}
