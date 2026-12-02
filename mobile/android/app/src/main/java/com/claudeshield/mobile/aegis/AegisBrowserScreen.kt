package com.claudeshield.mobile.aegis

import android.annotation.SuppressLint
import android.net.Uri
import android.view.View
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import com.claudeshield.mobile.core.MobileGateStatus
import com.claudeshield.mobile.core.MobileQuickGateCheck
import com.claudeshield.mobile.core.MobileSpaceConfig
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius

enum class AegisGatePhase {
    VERIFYING,
    ALLOWED,
    INTERCEPTED,
}

data class AegisUiState(
    val phase: AegisGatePhase = AegisGatePhase.VERIFYING,
    val space: MobileSpaceConfig? = null,
    val gateStatus: MobileGateStatus = MobileGateStatus.stopped(),
    val quickCheck: MobileQuickGateCheck? = null,
    val capabilities: AegisWebViewCapabilities = AegisWebViewCapabilities(
        proxyOverrideSupported = false,
        multiProfileSupported = false,
        webViewVersion = "未知",
    ),
    val profileMode: ProfileMode? = null,
    val interceptTitle: String = "",
    val interceptDetail: String = "",
    val statusNotice: String? = null,
    val containerEpoch: Int = 0,
    val purifyInProgress: Boolean = false,
)

@Composable
fun AegisBrowserScreen(
    state: AegisUiState,
    onRetryVerification: () -> Unit,
    onPurifySpace: (sharedStoreConsent: Boolean) -> Unit,
    onWebViewDisposed: () -> Unit = {},
    onProfileAttachmentFailed: (String) -> Unit = {},
    onClose: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    var addressInput by remember { mutableStateOf(DEFAULT_CLAUDE_URL) }
    var currentUrl by remember { mutableStateOf(DEFAULT_CLAUDE_URL) }
    var canGoBack by remember { mutableStateOf(false) }
    var canGoForward by remember { mutableStateOf(false) }
    var pageProgress by remember { mutableIntStateOf(100) }
    var activeWebView by remember { mutableStateOf<WebView?>(null) }
    var showPurifyDialog by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.canvasBg)
            .statusBarsPadding(),
    ) {
        AegisToolbar(
            state = state,
            addressInput = addressInput,
            onAddressChange = { addressInput = it },
            onNavigate = { raw ->
                val target = normalizeHttpsUrl(raw)
                addressInput = target
                currentUrl = target
                activeWebView?.loadUrl(target, AEGIS_NAV_HEADERS)
            },
            canGoBack = canGoBack,
            canGoForward = canGoForward,
            onBack = { activeWebView?.goBack() },
            onForward = { activeWebView?.goForward() },
            onReload = {
                if (state.phase == AegisGatePhase.ALLOWED) {
                    activeWebView?.reload()
                } else {
                    onRetryVerification()
                }
            },
            onPurify = { showPurifyDialog = true },
            onClose = onClose,
        )

        if (state.phase == AegisGatePhase.ALLOWED && pageProgress in 1..99) {
            LinearProgressIndicator(
                progress = { pageProgress / 100f },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(2.dp),
                color = palette.claudeTerracotta,
                trackColor = palette.recessedTray,
            )
        } else {
            HorizontalDivider(color = palette.dividerColor)
        }

        if (!state.capabilities.multiProfileSupported) {
            HonestMultiProfileWarning(webViewVersion = state.capabilities.webViewVersion)
        }

        if (!state.statusNotice.isNullOrBlank()) {
            val isPartialNotice = state.statusNotice.contains("待回收") || state.statusNotice.contains("失败")
            Surface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                shape = RoundedCornerShape(ShieldRadius.control),
                color = if (isPartialNotice) palette.amberBannerBg else palette.jadePillBg,
                border = BorderStroke(
                    1.dp,
                    if (isPartialNotice) palette.amberBannerBorder else palette.jadePillBorder,
                ),
            ) {
                Text(
                    text = state.statusNotice,
                    color = if (isPartialNotice) palette.warnAmber else palette.safeJade,
                    fontSize = 12.sp,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                )
            }
        }

        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            when (state.phase) {
                AegisGatePhase.VERIFYING -> {
                    AegisVerifyingView(spaceName = state.space?.name ?: "主力身份")
                }

                AegisGatePhase.INTERCEPTED -> {
                    LaunchGuardInterceptionView(
                        state = state,
                        onRetry = onRetryVerification,
                        onClose = onClose,
                    )
                }

                AegisGatePhase.ALLOWED -> {
                    val activeSpace = state.space
                    if (activeSpace != null) {
                        key(activeSpace.id, activeSpace.containerUuid, state.containerEpoch) {
                            AegisIsolatedWebView(
                                space = activeSpace,
                                initialUrl = currentUrl,
                                onWebViewReady = { activeWebView = it },
                                onWebViewDisposed = {
                                    activeWebView = null
                                    onWebViewDisposed()
                                },
                                onProfileAttachmentFailed = { reason ->
                                    activeWebView = null
                                    onProfileAttachmentFailed(reason)
                                },
                                onUrlChanged = { url, back, forward ->
                                    currentUrl = url
                                    addressInput = url
                                    canGoBack = back
                                    canGoForward = forward
                                },
                                onProgressChanged = { pageProgress = it },
                            )
                        }
                    }
                }
            }
        }
    }

    if (showPurifyDialog) {
        val sharedMode = !state.capabilities.multiProfileSupported
        AlertDialog(
            onDismissRequest = { showPurifyDialog = false },
            containerColor = palette.cardSurface,
            title = {
                Text(
                    text = if (sharedMode) "确认清空共享默认 WebView 存储" else "确认执行空间净尘",
                    color = palette.inkPrimary,
                    fontWeight = FontWeight.Bold,
                    fontSize = 17.sp,
                )
            },
            text = {
                Text(
                    text = if (sharedMode) {
                        "当前系统 WebView（${state.capabilities.webViewVersion}）不支持多容器物理隔离。本次净尘将清空本应用共享的默认 WebView Cookie 与本地存储（会影响所有依赖默认存储的页面），并轮换该空间 UUID。是否确认继续？"
                    } else {
                        "将先冻结 0ms 安全闸门、销毁当前 WebView 会话，再彻底删除该空间的独立隔离容器并轮换至全新 UUID；不会影响其他空间的登录态。"
                    },
                    color = palette.labelColor,
                    fontSize = 13.sp,
                    lineHeight = 19.sp,
                )
            },
            dismissButton = {
                OutlinedButton(onClick = { showPurifyDialog = false }) {
                    Text("取消")
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        showPurifyDialog = false
                        onPurifySpace(sharedMode)
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.primaryCtaBg,
                        contentColor = palette.primaryCtaFg,
                    ),
                ) {
                    Text(if (sharedMode) "确认清空共享存储" else "确认净尘")
                }
            },
        )
    }
}

@Composable
private fun AegisToolbar(
    state: AegisUiState,
    addressInput: String,
    onAddressChange: (String) -> Unit,
    onNavigate: (String) -> Unit,
    canGoBack: Boolean,
    canGoForward: Boolean,
    onBack: () -> Unit,
    onForward: () -> Unit,
    onReload: () -> Unit,
    onPurify: () -> Unit,
    onClose: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val space = state.space
    val spaceDot = palette.spaceAccent(space?.color ?: "jade")
    val exitText = state.quickCheck?.exitIp?.takeIf { it.isNotBlank() && it != "无法连通" }
    val gateText = when {
        state.phase == AegisGatePhase.ALLOWED && exitText != null -> "$exitText · 闸门放行"
        state.phase == AegisGatePhase.INTERCEPTED -> "已拦截"
        else -> "核验中"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(palette.cardSurface)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.weight(1f),
            ) {
                IconButton(onClick = onClose, modifier = Modifier.size(32.dp)) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = "关闭 Aegis",
                        tint = palette.inkPrimary,
                        modifier = Modifier.size(20.dp),
                    )
                }
                ShieldChip(
                    text = "${space?.name ?: "主力身份"} · $gateText",
                    tone = when (state.phase) {
                        AegisGatePhase.ALLOWED -> ChipTone.GOOD
                        AegisGatePhase.INTERCEPTED -> ChipTone.WARN
                        AegisGatePhase.VERIFYING -> ChipTone.NEUTRAL
                    },
                    dotColor = spaceDot,
                )
            }

            OutlinedButton(
                onClick = onPurify,
                enabled = !state.purifyInProgress && space != null,
                shape = RoundedCornerShape(ShieldRadius.control),
                border = BorderStroke(1.dp, palette.amberBannerBorder),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                modifier = Modifier.height(32.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.CleaningServices,
                    contentDescription = "空间净尘",
                    tint = palette.warnAmber,
                    modifier = Modifier.size(14.dp),
                )
                Spacer(modifier = Modifier.width(4.dp))
                Text(
                    text = if (state.purifyInProgress) "净尘中" else "空间净尘",
                    color = palette.warnAmber,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            IconButton(onClick = onBack, enabled = canGoBack, modifier = Modifier.size(32.dp)) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                    contentDescription = "后退",
                    tint = if (canGoBack) palette.inkPrimary else palette.subtleLabelColor.copy(alpha = 0.4f),
                    modifier = Modifier.size(18.dp),
                )
            }
            IconButton(onClick = onForward, enabled = canGoForward, modifier = Modifier.size(32.dp)) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.ArrowForward,
                    contentDescription = "前进",
                    tint = if (canGoForward) palette.inkPrimary else palette.subtleLabelColor.copy(alpha = 0.4f),
                    modifier = Modifier.size(18.dp),
                )
            }

            Row(
                modifier = Modifier
                    .weight(1f)
                    .height(36.dp)
                    .clip(RoundedCornerShape(ShieldRadius.control))
                    .background(palette.recessedTray)
                    .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
                    .padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Lock,
                    contentDescription = "HTTPS",
                    tint = palette.safeJade,
                    modifier = Modifier.size(14.dp),
                )
                Spacer(modifier = Modifier.width(6.dp))
                BasicTextField(
                    value = addressInput,
                    onValueChange = onAddressChange,
                    singleLine = true,
                    textStyle = TextStyle(
                        color = palette.inkPrimary,
                        fontSize = 13.sp,
                        fontFamily = FontFamily.Monospace,
                    ),
                    cursorBrush = SolidColor(palette.claudeTerracotta),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                    keyboardActions = KeyboardActions(onGo = { onNavigate(addressInput) }),
                    modifier = Modifier.weight(1f),
                )
            }

            IconButton(onClick = onReload, modifier = Modifier.size(32.dp)) {
                Icon(
                    imageVector = Icons.Rounded.Refresh,
                    contentDescription = "刷新",
                    tint = palette.inkPrimary,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}

@Composable
private fun HonestMultiProfileWarning(webViewVersion: String) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(palette.amberBannerBg)
            .border(1.dp, palette.amberBannerBorder)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(
            imageVector = Icons.Rounded.WarningAmber,
            contentDescription = null,
            tint = palette.warnAmber,
            modifier = Modifier
                .padding(top = 1.dp)
                .size(16.dp),
        )
        Text(
            text = "系统 WebView（$webViewVersion）低于 Chromium 119，不支持多容器物理隔离（ProfileStore）。当前仍受 0ms 安全闸门保护，但多空间共享同一浏览器存储；升级 Android System WebView 后即可启用独立容器。",
            color = palette.warnAmber,
            fontSize = 11.5.sp,
            lineHeight = 16.sp,
        )
    }
}

@Composable
private fun AegisVerifyingView(spaceName: String) {
    val palette = LocalShieldPalette.current
    Box(
        modifier = Modifier.fillMaxSize(),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.padding(24.dp),
        ) {
            CircularProgressIndicator(
                color = palette.claudeTerracotta,
                strokeWidth = 3.dp,
                modifier = Modifier.size(34.dp),
            )
            Text(
                text = "正在核验「$spaceName」出口与 0ms 闸门…",
                color = palette.inkPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = "未确认合规且匹配锚点前，本地闸门默认保持冻结拦截",
                color = palette.labelColor,
                fontSize = 12.5.sp,
            )
        }
    }
}

@Composable
private fun LaunchGuardInterceptionView(
    state: AegisUiState,
    onRetry: () -> Unit,
    onClose: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    Box(
        modifier = Modifier
            .fillMaxSize()
            .padding(20.dp),
        contentAlignment = Alignment.Center,
    ) {
        ShieldCard(
            containerColor = palette.amberBannerBg,
            borderColor = palette.amberBannerBorder,
            padding = 20.dp,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(palette.warnAmber.copy(alpha = 0.16f)),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Shield,
                        contentDescription = null,
                        tint = palette.warnAmber,
                        modifier = Modifier.size(22.dp),
                    )
                }
                Column {
                    Text(
                        text = "启动拦截 · 已阻止直连放行",
                        color = palette.warnAmber,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = state.interceptTitle.ifBlank { "当前出口未通过安全闸门核验" },
                        color = palette.inkPrimary,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
            }

            Spacer(modifier = Modifier.height(14.dp))
            Text(
                text = state.interceptDetail.ifBlank {
                    "请确认代理软件（Clash / Sing-box / Shadowrocket）已切换到合规节点，再重新核验放行。"
                },
                color = palette.labelColor,
                fontSize = 13.5.sp,
                lineHeight = 20.sp,
            )

            state.quickCheck?.let { check ->
                Spacer(modifier = Modifier.height(12.dp))
                Surface(
                    shape = RoundedCornerShape(ShieldRadius.control),
                    color = palette.cardSurface,
                    border = BorderStroke(1.dp, palette.cardBorder),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(
                            text = "实测出口：${check.exitIp} (${check.countryCode ?: "未知"})",
                            color = palette.inkPrimary,
                            fontSize = 12.5.sp,
                            fontFamily = FontFamily.Monospace,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (!check.expectedIp.isNullOrBlank()) {
                            Text(
                                text = "空间锚点：${check.expectedIp}",
                                color = palette.labelColor,
                                fontSize = 12.sp,
                                fontFamily = FontFamily.Monospace,
                            )
                        }
                    }
                }
            }

            Spacer(modifier = Modifier.height(18.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                OutlinedButton(
                    onClick = onClose,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(ShieldRadius.control),
                ) {
                    Text("返回控制台")
                }
                Button(
                    onClick = onRetry,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(ShieldRadius.control),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.primaryCtaBg,
                        contentColor = palette.primaryCtaFg,
                    ),
                ) {
                    Text("重新核验放行")
                }
            }
        }
    }
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun AegisIsolatedWebView(
    space: MobileSpaceConfig,
    initialUrl: String,
    onWebViewReady: (WebView?) -> Unit,
    onWebViewDisposed: () -> Unit,
    onProfileAttachmentFailed: (String) -> Unit,
    onUrlChanged: (url: String, canBack: Boolean, canForward: Boolean) -> Unit,
    onProgressChanged: (Int) -> Unit,
) {
    var createdWebView by remember { mutableStateOf<WebView?>(null) }

    DisposableEffect(space.id, space.containerUuid) {
        onDispose {
            createdWebView?.let { wv ->
                wv.stopLoading()
                wv.loadUrl("about:blank")
                wv.destroy()
            }
            createdWebView = null
            onWebViewReady(null)
            onWebViewDisposed()
        }
    }

    AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            val webView = WebView(ctx)
            // #004: Strictly enforce per-space WebView Profile attachment on MULTI_PROFILE devices.
            // Never silently fall back to the default profile when setProfile fails!
            when (val mode = AegisProxyController.attachProfileToWebView(webView, space)) {
                is ProfileMode.AttachmentFailed -> {
                    webView.stopLoading()
                    webView.destroy()
                    onWebViewReady(null)
                    onProfileAttachmentFailed(mode.reason)
                    return@AndroidView View(ctx)
                }

                is ProfileMode.IsolatedAttached,
                ProfileMode.UnsupportedSharedProvider -> Unit
            }

            webView.apply {
                settings.apply {
                    javaScriptEnabled = true
                    domStorageEnabled = true
                    databaseEnabled = true
                    allowFileAccess = false
                    allowContentAccess = false
                    setGeolocationEnabled(false)
                    mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                    useWideViewPort = true
                    loadWithOverviewMode = true
                    builtInZoomControls = false
                    displayZoomControls = false
                }

                CookieManager.getInstance().setAcceptCookie(true)
                CookieManager.getInstance().setAcceptThirdPartyCookies(this, false)

                webChromeClient = object : WebChromeClient() {
                    override fun onProgressChanged(view: WebView?, newProgress: Int) {
                        onProgressChanged(newProgress)
                    }

                    override fun onGeolocationPermissionsShowPrompt(
                        origin: String?,
                        callback: GeolocationPermissions.Callback?,
                    ) {
                        callback?.invoke(origin, false, false)
                    }
                }

                webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(
                        view: WebView?,
                        request: WebResourceRequest?,
                    ): Boolean {
                        val uri = request?.url ?: return false
                        val scheme = uri.scheme?.lowercase()
                        if (scheme == "http") {
                            val upgraded = uri.buildUpon().scheme("https").build().toString()
                            view?.loadUrl(upgraded, AEGIS_NAV_HEADERS)
                            return true
                        }
                        if (scheme != "https") {
                            return true
                        }
                        if (request.isForMainFrame) {
                            view?.loadUrl(uri.toString(), AEGIS_NAV_HEADERS)
                            return true
                        }
                        return false
                    }

                    override fun onPageFinished(view: WebView?, url: String?) {
                        if (url != null && view != null) {
                            onUrlChanged(url, view.canGoBack(), view.canGoForward())
                        }
                    }
                }

                createdWebView = this
                onWebViewReady(this)
                loadUrl(normalizeHttpsUrl(initialUrl), AEGIS_NAV_HEADERS)
            }
        },
    )
}

internal const val DEFAULT_CLAUDE_URL = "https://claude.ai/"

internal val AEGIS_NAV_HEADERS: Map<String, String> = mapOf(
    "Accept-Language" to "en-US,en;q=0.9",
)

internal fun normalizeHttpsUrl(raw: String): String {
    val trimmed = raw.trim()
    if (trimmed.isEmpty()) return DEFAULT_CLAUDE_URL
    val withScheme = when {
        trimmed.startsWith("https://", ignoreCase = true) -> trimmed
        trimmed.startsWith("http://", ignoreCase = true) -> "https://" + trimmed.substring(7)
        else -> "https://$trimmed"
    }
    val parsed = runCatching { Uri.parse(withScheme) }.getOrNull()
    return if (parsed?.host.isNullOrBlank()) DEFAULT_CLAUDE_URL else withScheme
}
