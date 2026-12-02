package com.claudeshield.mobile

import com.claudeshield.mobile.core.AndroidCredentialVault
import com.claudeshield.mobile.core.CredentialStore
import com.claudeshield.mobile.core.ProxyCredential
import java.util.concurrent.ConcurrentHashMap

/** Pure JVM in-memory credential store reserved strictly for hermetic unit tests. */
class InMemoryCredentialStore : CredentialStore {
    private val map = ConcurrentHashMap<String, ProxyCredential>()

    override fun save(alias: String, username: String, secret: String): Boolean {
        val cleanAlias = AndroidCredentialVault.sanitizeAlias(alias) ?: return false
        val user = username.trim()
        val sec = secret.trim()
        if (user.isEmpty() && sec.isEmpty()) {
            map.remove(cleanAlias)
            return true
        }
        map[cleanAlias] = ProxyCredential(user, sec)
        return true
    }

    override fun load(alias: String): ProxyCredential? {
        val cleanAlias = AndroidCredentialVault.sanitizeAlias(alias) ?: return null
        return map[cleanAlias]
    }

    override fun delete(alias: String) {
        val cleanAlias = AndroidCredentialVault.sanitizeAlias(alias) ?: return
        map.remove(cleanAlias)
    }

    override fun has(alias: String): Boolean = load(alias) != null
}
