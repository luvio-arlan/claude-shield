package com.claudeshield.mobile.core

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey

/**
 * Redacted in-memory credentials for an optional per-space upstream proxy.
 */
data class ProxyCredential(
    val username: String,
    val secret: String,
) {
    override fun toString(): String = "ProxyCredential(username=***, secret=***)"
}

interface CredentialStore {
    fun save(alias: String, username: String, secret: String): Boolean
    fun load(alias: String): ProxyCredential?
    fun delete(alias: String)
    fun has(alias: String): Boolean
}

/**
 * Hardware-backed Android Keystore vault using AES256_GCM EncryptedSharedPreferences.
 * Credentials are strictly keyed by non-secret `credentialRef` aliases and never written
 * to plaintext JSON or standard SharedPreferences.
 */
class AndroidCredentialVault(context: Context) : CredentialStore {
    private val prefs: SharedPreferences? = runCatching {
        val masterKey = MasterKey.Builder(context.applicationContext)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()
        EncryptedSharedPreferences.create(
            context.applicationContext,
            VAULT_FILE_NAME,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    }.getOrNull()

    val isAvailable: Boolean
        get() = prefs != null

    override fun save(alias: String, username: String, secret: String): Boolean {
        val cleanAlias = sanitizeAlias(alias) ?: return false
        val store = prefs ?: return false
        val user = username.trim()
        val sec = secret.trim()
        if (user.isEmpty() && sec.isEmpty()) {
            delete(cleanAlias)
            return true
        }
        return store.edit()
            .putString(userKey(cleanAlias), user)
            .putString(secretKey(cleanAlias), sec)
            .commit()
    }

    override fun load(alias: String): ProxyCredential? {
        val cleanAlias = sanitizeAlias(alias) ?: return null
        val store = prefs ?: return null
        val user = store.getString(userKey(cleanAlias), null)
        val sec = store.getString(secretKey(cleanAlias), null)
        if (user.isNullOrEmpty() && sec.isNullOrEmpty()) return null
        return ProxyCredential(username = user.orEmpty(), secret = sec.orEmpty())
    }

    override fun delete(alias: String) {
        val cleanAlias = sanitizeAlias(alias) ?: return
        prefs?.edit()
            ?.remove(userKey(cleanAlias))
            ?.remove(secretKey(cleanAlias))
            ?.apply()
    }

    override fun has(alias: String): Boolean = load(alias) != null

    companion object {
        private const val VAULT_FILE_NAME = "claude_shield_keystore_vault"

        fun makeAlias(spaceId: String): String {
            val safe = spaceId.trim().replace(Regex("[^a-zA-Z0-9_-]"), "")
            return "ks_space_${safe.ifEmpty { "default" }}"
        }

        internal fun sanitizeAlias(raw: String): String? {
            val cleaned = raw.trim()
            if (cleaned.isEmpty() || cleaned.length > 128) return null
            if (!cleaned.all { it.isLetterOrDigit() || it == '_' || it == '-' || it == ':' }) return null
            return cleaned
        }

        private fun userKey(alias: String): String = "u:$alias"
        private fun secretKey(alias: String): String = "s:$alias"
    }
}
