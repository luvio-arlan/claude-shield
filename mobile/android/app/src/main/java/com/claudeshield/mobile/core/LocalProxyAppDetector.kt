package com.claudeshield.mobile.core

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.content.FileProvider
import java.io.File
import java.net.URLEncoder

data class InstalledProxyApp(
    val id: String,
    val displayName: String,
    val packageName: String,
    val ruleClientId: String,
    val supportsAutoDeepLink: Boolean,
    val importModeLabel: String,
) {
    /** Mihomo-core clients that accept a complete profile with `proxy-providers` via deep link. */
    val supportsManagedProfile: Boolean
        get() = supportsAutoDeepLink && id in MANAGED_PROFILE_APP_IDS
}

/** FlClash / Clash Meta / CFA / Karing all run mihomo and resolve `proxy-providers`. */
val MANAGED_PROFILE_APP_IDS: Set<String> = setOf("flclash", "cmfa", "cfa", "karing")

/** Outcome of handing a complete profile to a proxy client; [handoffUrl] lets the UI poll delivery. */
data class ManagedImportLaunch(
    val launched: Boolean,
    val handoffUrl: String?,
)

data class ProxyAutoImportResult(
    val launched: Boolean,
    val method: String,
    val message: String,
)

/**
 * Detects locally installed Android proxy clients (via `<queries>` in AndroidManifest.xml) and
 * performs one-tap auto-import via loopback HTTP handoff + deep link / FileProvider fallback.
 */
object LocalProxyAppDetector {

    private data class ProxyCandidate(
        val id: String,
        val displayName: String,
        val packageNames: List<String>,
        val ruleClientId: String,
        val supportsAutoDeepLink: Boolean,
        val importModeLabel: String,
    )

    private val CANDIDATES: List<ProxyCandidate> = listOf(
        ProxyCandidate(
            id = "flclash",
            displayName = "FlClash",
            packageNames = listOf("com.follow.clash"),
            ruleClientId = "clash",
            supportsAutoDeepLink = true,
            importModeLabel = "一键直连导入",
        ),
        ProxyCandidate(
            id = "cmfa",
            displayName = "Clash Meta",
            packageNames = listOf("com.github.metacubex.clash.meta"),
            ruleClientId = "clash",
            supportsAutoDeepLink = true,
            importModeLabel = "一键直连导入",
        ),
        ProxyCandidate(
            id = "cfa",
            displayName = "Clash for Android",
            packageNames = listOf("com.github.kr328.clash", "com.github.kr328.clash.foss"),
            ruleClientId = "clash",
            supportsAutoDeepLink = true,
            importModeLabel = "一键直连导入",
        ),
        ProxyCandidate(
            id = "sfa",
            displayName = "sing-box",
            packageNames = listOf("io.nekohasekai.sfa"),
            ruleClientId = "singbox",
            supportsAutoDeepLink = true,
            importModeLabel = "一键直连导入",
        ),
        ProxyCandidate(
            id = "karing",
            displayName = "Karing",
            packageNames = listOf("com.nebula.karing"),
            ruleClientId = "clash",
            supportsAutoDeepLink = true,
            importModeLabel = "一键直连导入",
        ),
        ProxyCandidate(
            id = "surfboard",
            displayName = "Surfboard",
            packageNames = listOf("com.getsurfboard"),
            ruleClientId = "clash",
            supportsAutoDeepLink = true,
            importModeLabel = "一键直连导入",
        ),
        ProxyCandidate(
            id = "hiddify",
            displayName = "Hiddify",
            packageNames = listOf("app.hiddify.com"),
            ruleClientId = "singbox",
            supportsAutoDeepLink = true,
            importModeLabel = "一键直连导入",
        ),
        ProxyCandidate(
            id = "nekobox",
            displayName = "NekoBox",
            packageNames = listOf("moe.nb4a"),
            ruleClientId = "singbox",
            supportsAutoDeepLink = false,
            importModeLabel = "复制并跳转配置",
        ),
        ProxyCandidate(
            id = "v2rayng",
            displayName = "v2rayNG",
            packageNames = listOf("com.v2ray.ang"),
            ruleClientId = "clash",
            supportsAutoDeepLink = false,
            importModeLabel = "复制并跳转配置",
        ),
    )

    fun detectInstalled(context: Context): List<InstalledProxyApp> {
        val pm = context.packageManager
        val found = mutableListOf<InstalledProxyApp>()
        for (cand in CANDIDATES) {
            val installedPkg = cand.packageNames.firstOrNull { isPackageInstalled(pm, it) }
            if (installedPkg != null) {
                found += InstalledProxyApp(
                    id = cand.id,
                    displayName = cand.displayName,
                    packageName = installedPkg,
                    ruleClientId = cand.ruleClientId,
                    supportsAutoDeepLink = cand.supportsAutoDeepLink,
                    importModeLabel = cand.importModeLabel,
                )
            }
        }
        return found
    }

    private fun isPackageInstalled(pm: PackageManager, pkg: String): Boolean = runCatching {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            pm.getPackageInfo(pkg, PackageManager.PackageInfoFlags.of(0))
        } else {
            @Suppress("DEPRECATION")
            pm.getPackageInfo(pkg, 0)
        }
        true
    }.getOrDefault(false)

    /**
     * Pure deterministic deep-link URI builder (unit-tested).
     */
    fun buildDeepLinkUris(
        appId: String,
        localHttpUrl: String,
        profileName: String = "Claude Shield",
    ): List<String> {
        val encUrl = URLEncoder.encode(localHttpUrl, "UTF-8")
        val encName = URLEncoder.encode(profileName, "UTF-8").replace("+", "%20")
        return when (appId) {
            "flclash" -> listOf(
                "flclash://install-config?url=$encUrl&name=$encName",
                "clash://install-config?url=$encUrl&name=$encName",
            )
            "cmfa" -> listOf(
                "clashmeta://install-config?url=$encUrl&name=$encName",
                "clash://install-config?url=$encUrl&name=$encName",
            )
            "cfa" -> listOf(
                "clash://install-config?url=$encUrl&name=$encName",
            )
            "sfa" -> listOf(
                "sing-box://import-remote-profile?url=$encUrl#$encName",
            )
            "karing" -> listOf(
                "karing://install-config?url=$encUrl&name=$encName",
                "clash://install-config?url=$encUrl&name=$encName",
            )
            "surfboard" -> listOf(
                "surfboard:///install-config?url=$encUrl",
            )
            "hiddify" -> listOf(
                "hiddify://import/$encUrl#$encName",
            )
            else -> emptyList()
        }
    }

    /**
     * Manual path for rule fragments: copy to clipboard and open [app]. Fragments reference a policy
     * group the user's own config must already define, so they are never installed as a standalone
     * profile (that produced FlClash's "proxy [Claude] not found" in v5.0.2).
     */
    fun copyAndOpenApp(
        context: Context,
        app: InstalledProxyApp,
        bundle: MobileRuleBundle,
    ): ProxyAutoImportResult {
        copyToClipboard(context, bundle.filename, bundle.content)
        val launchIntent = context.packageManager.getLaunchIntentForPackage(app.packageName)?.apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return if (launchIntent != null && tryStartActivity(context, launchIntent)) {
            ProxyAutoImportResult(
                launched = true,
                method = "app_launch_clipboard",
                message = "规则已复制，在 ${app.displayName} 的「覆写 / 规则」里粘贴即可",
            )
        } else {
            ProxyAutoImportResult(
                launched = false,
                method = "failed",
                message = "没能打开 ${app.displayName}，规则已复制，请手动打开后粘贴",
            )
        }
    }

    /**
     * One-tap setup: serves the complete profile on `127.0.0.1` (180s, single token) and deep-links
     * the client to install it. Delivery is confirmed later via [LocalRuleHandoffServer.isDelivered],
     * so the UI never claims success the client did not actually fetch.
     */
    fun launchManagedImport(
        context: Context,
        app: InstalledProxyApp,
        bundle: MobileRuleBundle,
    ): ManagedImportLaunch {
        val handoffUrl = runCatching {
            LocalRuleHandoffServer.publish(
                filename = bundle.filename,
                mimeType = bundle.mimeType,
                content = bundle.content,
                ttlSeconds = 180L,
            )
        }.getOrNull() ?: return ManagedImportLaunch(launched = false, handoffUrl = null)
        for (deepLink in buildDeepLinkUris(app.id, handoffUrl, bundle.displayName)) {
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(deepLink)).apply {
                setPackage(app.packageName)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (tryStartActivity(context, intent)) {
                return ManagedImportLaunch(launched = true, handoffUrl = handoffUrl)
            }
        }
        LocalRuleHandoffServer.stopActive()
        return ManagedImportLaunch(launched = false, handoffUrl = null)
    }

    fun buildOpenWithAppIntent(context: Context, bundle: MobileRuleBundle): Intent? {
        val uri = writeRuleTempFileUri(context, bundle) ?: return null
        return Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, bundle.mimeType.substringBefore(';').ifBlank { "text/plain" })
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
    }

    private fun writeRuleTempFileUri(context: Context, bundle: MobileRuleBundle): Uri? = runCatching {
        val dir = File(context.cacheDir, "rules").apply { mkdirs() }
        val safeName = LocalRuleHandoffServer.sanitizeFilename(bundle.filename)
        val outFile = File(dir, safeName)
        outFile.writeText(bundle.content, Charsets.UTF_8)
        FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", outFile)
    }.getOrNull()

    private fun copyToClipboard(context: Context, label: String, text: String) {
        runCatching {
            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.setPrimaryClip(ClipData.newPlainText(label, text))
        }
    }

    private fun tryStartActivity(context: Context, intent: Intent): Boolean = runCatching {
        if (intent.resolveActivity(context.packageManager) != null) {
            context.startActivity(intent)
            true
        } else {
            false
        }
    }.getOrDefault(false)
}
