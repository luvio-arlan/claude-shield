package com.claudeshield.mobile.aegis

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.net.Uri
import android.view.View
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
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
import androidx.compose.foundation.layout.navigationBarsPadding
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
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.WarningAmber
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
import com.claudeshield.mobile.ui.components.ShieldPrimaryButton
import com.claudeshield.mobile.ui.components.ShieldSecondaryButton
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
    val prefs: AegisBrowserPrefs = AegisBrowserPrefs(),
)

@Composable
fun AegisBrowserScreen(
    state: AegisUiState,
    onUpdatePrefs: (AegisBrowserPrefs) -> Unit = {},
    onRetryVerification: () -> Unit,
    onPurifySpace: (sharedStoreConsent: Boolean) -> Unit,
    onWebViewDisposed: () -> Unit = {},
    onProfileAttachmentFailed: (String) -> Unit = {},
    onClose: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val strings = AegisStrings.forLanguage(state.prefs.uiLanguage)
    val initialHomeUrl = state.prefs.homePreset.url
    var addressInput by remember { mutableStateOf(initialHomeUrl) }
    var currentUrl by remember { mutableStateOf(initialHomeUrl) }
    var canGoBack by remember { mutableStateOf(false) }
    var canGoForward by remember { mutableStateOf(false) }
    var pageProgress by remember { mutableIntStateOf(100) }
    var activeWebView by remember { mutableStateOf<WebView?>(null) }
    var pageError by remember(state.phase, state.space?.id, state.containerEpoch) { mutableStateOf<AegisPageError?>(null) }
    val reload = {
        pageError = null
        activeWebView?.reload()
        Unit
    }
    var showPurifyDialog by remember { mutableStateOf(false) }
    var showSettingsSheet by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.canvasBg)
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        AegisToolbar(
            state = state,
            strings = strings,
            addressInput = addressInput,
            onAddressChange = { addressInput = it },
            onNavigate = { raw ->
                val target = resolveAddressOrSearch(
                    raw = raw,
                    engine = state.prefs.searchEngine,
                    homeUrl = state.prefs.homePreset.url,
                )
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
                    reload()
                } else {
                    onRetryVerification()
                }
            },
            onOpenSettings = { showSettingsSheet = true },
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
            HonestMultiProfileWarning(
                webViewVersion = state.capabilities.webViewVersion,
                strings = strings,
            )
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
                    AegisVerifyingView(
                        spaceName = state.space?.name ?: strings.defaultSpaceName,
                        strings = strings,
                    )
                }

                AegisGatePhase.INTERCEPTED -> {
                    LaunchGuardInterceptionView(
                        state = state,
                        strings = strings,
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
                                onPageError = { pageError = it },
                            )
                            pageError?.let { error ->
                                ConnectionErrorView(error, reload, onRetryVerification)
                            }
                        }
                    }
                }
            }
        }
    }

    if (showSettingsSheet) {
        AegisSettingsSheet(
            state = state,
            strings = strings,
            onUpdatePrefs = onUpdatePrefs,
            onRequestPurify = { showPurifyDialog = true },
            onDismiss = { showSettingsSheet = false },
        )
    }

    if (showPurifyDialog) {
        AegisPurifyConfirmDialog(
            capabilities = state.capabilities,
            strings = strings,
            onDismiss = { showPurifyDialog = false },
            onConfirm = { sharedMode ->
                showPurifyDialog = false
                onPurifySpace(sharedMode)
            },
        )
    }
}

@Composable
private fun AegisToolbar(
    state: AegisUiState,
    strings: AegisStrings,
    addressInput: String,
    onAddressChange: (String) -> Unit,
    onNavigate: (String) -> Unit,
    canGoBack: Boolean,
    canGoForward: Boolean,
    onBack: () -> Unit,
    onForward: () -> Unit,
    onReload: () -> Unit,
    onOpenSettings: () -> Unit,
    onPurify: () -> Unit,
    onClose: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val space = state.space
    val allowed = state.phase == AegisGatePhase.ALLOWED
    val exitText = state.quickCheck?.exitIp?.takeIf { allowed && it.isNotBlank() && it != "无法连通" }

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
                        contentDescription = strings.closeAegisDesc,
                        tint = palette.inkPrimary,
                        modifier = Modifier.size(20.dp),
                    )
                }
                ShieldChip(
                    text = "${space?.name ?: strings.defaultSpaceName} · ${exitText ?: "待核验"}",
                    tone = if (allowed) ChipTone.GOOD else ChipTone.WARN,
                    dotColor = if (allowed) palette.safeJade else palette.warnAmber,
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
                    contentDescription = strings.purifyButton,
                    tint = palette.warnAmber,
                    modifier = Modifier.size(14.dp),
                )
                Spacer(modifier = Modifier.width(4.dp))
                Text(
                    text = if (state.purifyInProgress) strings.purifyingButton else strings.purifyButton,
                    color = palette.warnAmber,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    softWrap = false,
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
                    contentDescription = strings.backDesc,
                    tint = if (canGoBack) palette.inkPrimary else palette.subtleLabelColor.copy(alpha = 0.4f),
                    modifier = Modifier.size(18.dp),
                )
            }
            IconButton(onClick = onForward, enabled = canGoForward, modifier = Modifier.size(32.dp)) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.ArrowForward,
                    contentDescription = strings.forwardDesc,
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
                    contentDescription = strings.reloadDesc,
                    tint = palette.inkPrimary,
                    modifier = Modifier.size(18.dp),
                )
            }
            IconButton(onClick = onOpenSettings, modifier = Modifier.size(32.dp)) {
                Icon(
                    imageVector = Icons.Rounded.Settings,
                    contentDescription = strings.settingsDesc,
                    tint = palette.inkPrimary,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}

@Composable
private fun HonestMultiProfileWarning(
    webViewVersion: String,
    strings: AegisStrings,
) {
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
            text = strings.formatMultiProfileWarning(webViewVersion),
            color = palette.warnAmber,
            fontSize = 11.5.sp,
            lineHeight = 16.sp,
        )
    }
}

@Composable
private fun AegisVerifyingView(
    spaceName: String,
    strings: AegisStrings,
) {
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
                text = strings.formatVerifyingTitle(spaceName),
                color = palette.inkPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = strings.verifyingSubtitle,
                color = palette.labelColor,
                fontSize = 12.5.sp,
            )
        }
    }
}

@Composable
private fun LaunchGuardInterceptionView(
    state: AegisUiState,
    strings: AegisStrings,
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
                        text = strings.interceptionBadge,
                        color = palette.warnAmber,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = state.interceptTitle.ifBlank { strings.interceptionDefaultTitle },
                        color = palette.inkPrimary,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
            }

            Spacer(modifier = Modifier.height(14.dp))
            Text(
                text = state.interceptDetail.ifBlank { strings.interceptionDefaultDetail },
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
                            text = "${strings.measuredExitLabel}：${check.exitIp} (${check.countryCode ?: strings.unknownLabel})",
                            color = palette.inkPrimary,
                            fontSize = 12.5.sp,
                            fontFamily = FontFamily.Monospace,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (!check.expectedIp.isNullOrBlank()) {
                            Text(
                                text = "${strings.spaceAnchorLabel}：${check.expectedIp}",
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
                ShieldSecondaryButton(
                    text = strings.backToConsoleButton,
                    onClick = onClose,
                    height = 44.dp,
                    modifier = Modifier.weight(1f),
                )
                ShieldPrimaryButton(
                    text = strings.retryVerificationButton,
                    onClick = onRetry,
                    height = 44.dp,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

private data class AegisPageError(val code: Int, val reason: String)

@Composable
private fun ConnectionErrorView(error: AegisPageError, onReload: () -> Unit, onVerify: () -> Unit) {
    val palette = LocalShieldPalette.current
    Box(Modifier.fillMaxSize().background(palette.canvasBg).padding(20.dp), contentAlignment = Alignment.Center) {
        ShieldCard(padding = 20.dp) {
            Text("暂时无法打开网页", color = palette.inkPrimary, fontWeight = FontWeight.Bold, fontSize = 18.sp)
            Spacer(Modifier.height(8.dp))
            Text(error.reason, color = palette.labelColor)
            Text("错误代码：${error.code}", color = palette.subtleLabelColor, fontSize = 12.sp)
            Spacer(Modifier.height(16.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ShieldPrimaryButton(text = "重新加载", onClick = onReload, modifier = Modifier.weight(1f))
                ShieldSecondaryButton(text = "重新核验通道", onClick = onVerify, modifier = Modifier.weight(1f))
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
    onPageError: (AegisPageError?) -> Unit,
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
                CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)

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
                        return scheme != "https"
                    }

                    private var failed = false

                    override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                        failed = false
                        view?.visibility = View.VISIBLE
                        onPageError(null)
                    }

                    override fun onReceivedError(view: WebView?, request: WebResourceRequest?, error: WebResourceError?) {
                        if (request?.isForMainFrame != true || error == null) return
                        failed = true
                        view?.visibility = View.INVISIBLE
                        val reason = when (error.errorCode) {
                            ERROR_TIMEOUT -> "网站响应超时，请稍后重试。"
                            ERROR_HOST_LOOKUP -> "找不到网站，请检查网址和网络连接。"
                            ERROR_FAILED_SSL_HANDSHAKE -> "无法与网站建立安全连接，请检查网址后重试。"
                            else -> "安全通道暂时无法连通目标站点，请确认代理节点可用后重试。"
                        }
                        onUrlChanged(request.url.toString(), view?.canGoBack() == true, view?.canGoForward() == true)
                        onPageError(AegisPageError(error.errorCode, reason))
                    }

                    override fun onPageFinished(view: WebView?, url: String?) {
                        // Chromium also finishes its built-in error document after onReceivedError.
                        if (failed) return
                        onPageError(null)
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
