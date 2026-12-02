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
     * Publishes [bundle] on `127.0.0.1`, copies a backup to clipboard, and launches [app] directly
     * with automatic deep-link import -> FileProvider `ACTION_VIEW` -> direct app launch fallback.
     */
    fun launchDirectImport(
        context: Context,
        app: InstalledProxyApp,
        bundle: MobileRuleBundle,
    ): ProxyAutoImportResult {
        copyToClipboard(context, bundle.filename, bundle.content)

        if (app.supportsAutoDeepLink) {
            val handoffUrl = runCatching {
                LocalRuleHandoffServer.publish(
                    filename = bundle.filename,
                    mimeType = bundle.mimeType,
                    content = bundle.content,
                )
            }.getOrNull()

            if (handoffUrl != null) {
                for (deepLink in buildDeepLinkUris(app.id, handoffUrl)) {
                    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(deepLink)).apply {
                        setPackage(app.packageName)
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    if (tryStartActivity(context, intent)) {
                        return ProxyAutoImportResult(
                            launched = true,
                            method = "deep_link",
                            message = "已跳转至 ${app.displayName} 并自动推送配置（规则片段也已同步复制至剪贴板）",
                        )
                    }
                }
            }
        }

        // Fallback 1: Direct FileProvider ACTION_VIEW targeted to this proxy app
        val fileUri = writeRuleTempFileUri(context, bundle)
        if (fileUri != null) {
            val viewIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(fileUri, bundle.mimeType.substringBefore(';').ifBlank { "text/plain" })
                setPackage(app.packageName)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (tryStartActivity(context, viewIntent)) {
                return ProxyAutoImportResult(
                    launched = true,
                    method = "file_view",
                    message = "已通过本地文件直接打开 ${app.displayName} 导入规则（剪贴板已同步备份）",
                )
            }
        }

        // Fallback 2: Launch the installed proxy app directly with rule already copied to clipboard
        val launchIntent = context.packageManager.getLaunchIntentForPackage(app.packageName)?.apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        if (launchIntent != null && tryStartActivity(context, launchIntent)) {
            return ProxyAutoImportResult(
                launched = true,
                method = "app_launch_clipboard",
                message = "已复制规则片段并跳转至 ${app.displayName}，在覆写 / 配置页直接粘贴即可生效",
            )
        }

        return ProxyAutoImportResult(
            launched = false,
            method = "failed",
            message = "未能拉起 ${app.displayName}，已将规则复制到剪贴板，请手动打开客户端粘贴",
        )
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
