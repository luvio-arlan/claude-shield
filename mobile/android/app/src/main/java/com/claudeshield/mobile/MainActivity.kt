package com.claudeshield.mobile

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.FactCheck
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.claudeshield.mobile.aegis.AegisBrowserActivity
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.components.ExportSpaceQrDialog
import com.claudeshield.mobile.ui.components.ImportSpaceBenchmarkDialog
import com.claudeshield.mobile.ui.components.LiquidDockTab
import com.claudeshield.mobile.ui.components.LiquidGlassBottomBar
import com.claudeshield.mobile.ui.components.MobileOnboardingWizard
import com.claudeshield.mobile.ui.components.OnboardingPreferences
import com.claudeshield.mobile.ui.components.OneTapSetupSheet
import com.claudeshield.mobile.ui.components.PhoneCheckLiveSheet
import com.claudeshield.mobile.ui.components.ShieldQrScannerOverlay
import com.claudeshield.mobile.ui.components.UntrustedPhoneCheckConfirmDialog
import com.claudeshield.mobile.ui.screens.EventsScreen
import com.claudeshield.mobile.ui.screens.PurityScreen
import com.claudeshield.mobile.ui.screens.RadarScreen
import com.claudeshield.mobile.ui.screens.RulesScreen
import com.claudeshield.mobile.ui.screens.SpacesScreen
import com.claudeshield.mobile.ui.theme.ClaudeShieldTheme
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.viewmodel.ShieldViewModel
import kotlinx.coroutines.launch

private enum class ShieldTab(
    val label: String,
    val icon: ImageVector,
) {
    RADAR("雷达", Icons.Rounded.Radar),
    PURITY("纯净度", Icons.Rounded.FactCheck),
    RULES("规则", Icons.Rounded.Tune),
    SPACES("空间", Icons.Rounded.Layers),
    EVENTS("记录", Icons.Rounded.Shield),
}

private val OverlayEaseOut = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ShieldSoundEngine.init(applicationContext)
        enableEdgeToEdge()
        setContent {
            ClaudeShieldTheme {
                ClaudeShieldConsoleRoot()
            }
        }
    }
}

@Composable
private fun ClaudeShieldConsoleRoot(
    vm: ShieldViewModel = viewModel(),
) {
    val palette = LocalShieldPalette.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val state by vm.uiState.collectAsStateWithLifecycle()

    val tabs = remember { ShieldTab.entries }
    val dockTabs = remember(tabs) { tabs.map { LiquidDockTab(label = it.label, icon = it.icon) } }
    val pagerState = rememberPagerState(initialPage = 0, pageCount = { tabs.size })
    var lastSettledPage by remember { mutableIntStateOf(0) }

    var showQrScanner by remember { mutableStateOf(false) }
    var showOnboarding by rememberSaveable {
        mutableStateOf(!OnboardingPreferences.isDone(context))
    }
    val snackbarHostState = remember { SnackbarHostState() }

    val notificationPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { _ ->
        vm.toggleForegroundRadar(true)
    }

    val requestToggleRadar: (Boolean) -> Unit = { enable ->
        if (!enable) {
            vm.toggleForegroundRadar(false)
        } else if (
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            vm.toggleForegroundRadar(true)
        }
    }

    LaunchedEffect(pagerState.settledPage) {
        val settled = pagerState.settledPage
        if (settled != lastSettledPage) {
            lastSettledPage = settled
            ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
        }
        when (tabs.getOrNull(settled)) {
            ShieldTab.EVENTS -> vm.refreshEvents()
            ShieldTab.RADAR -> vm.refreshVpnAndGate()
            ShieldTab.RULES -> vm.refreshInstalledProxyApps()
            else -> Unit
        }
    }

    LaunchedEffect(state.toastMessage) {
        val msg = state.toastMessage
        if (!msg.isNullOrBlank()) {
            snackbarHostState.showSnackbar(msg)
            vm.clearToast()
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.canvasBg),
    ) {
        // Main 5-tab HorizontalPager with smooth finger-following swipe
        HorizontalPager(
            state = pagerState,
            beyondViewportPageCount = 1,
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding(),
        ) { page ->
            when (tabs[page]) {
                ShieldTab.RADAR -> RadarScreen(
                    state = state,
                    onLaunchAegis = {
                        context.startActivity(
                            AegisBrowserActivity.createIntent(context, state.activeSpace?.id),
                        )
                    },
                    onRunAudit = { vm.runFullAudit() },
                    onToggleRadar = requestToggleRadar,
                    onSwitchSpace = { vm.switchSpace(it) },
                    onManageSpaces = {
                        scope.launch {
                            pagerState.animateScrollToPage(
                                page = ShieldTab.SPACES.ordinal,
                                animationSpec = spring(dampingRatio = 0.84f, stiffness = 420f),
                            )
                        }
                    },
                    onScanCoopQr = { showQrScanner = true },
                    onOpenOnboarding = { showOnboarding = true },
                )

                ShieldTab.PURITY -> PurityScreen(
                    state = state,
                    onRunAudit = { vm.runFullAudit() },
                )

                ShieldTab.RULES -> RulesScreen(
                    state = state,
                    onSelectClient = { vm.updateRuleOptions(clientId = it) },
                    onProxyGroupChanged = { vm.updateRuleOptions(proxyGroup = it) },
                    onToggleQuic = { vm.updateRuleOptions(blockQuic = it) },
                    onToggleIpv6 = { vm.updateRuleOptions(blockIpv6 = it) },
                    onToggleTelemetry = { vm.updateRuleOptions(blockTelemetry = it) },
                    onRefreshDetectedApps = { vm.refreshInstalledProxyApps() },
                    onStartOneTap = { target, url -> vm.startOneTapSetup(context, target, url) },
                    onCopyAndOpenApp = { target -> vm.copyRulesAndOpenApp(context, target) },
                    onRunVerifyAudit = { vm.runFullAudit() },
                    onCopied = { vm.showToast(it) },
                    onExportFile = {
                        val shareIntent = vm.buildRuleShareIntent(context)
                        if (shareIntent != null) {
                            context.startActivity(Intent.createChooser(shareIntent, "导出 Claude Shield 防泄露规则"))
                        } else {
                            vm.showToast("规则尚未就绪，请稍后再试")
                        }
                    },
                    onOpenWithApp = {
                        val viewIntent = vm.buildRuleOpenWithIntent(context)
                        if (viewIntent != null) {
                            runCatching {
                                context.startActivity(Intent.createChooser(viewIntent, "选择本地代理客户端打开规则"))
                            }.onFailure {
                                vm.showToast("未找到可直接打开该规则文件的应用，可先复制或分享导出")
                            }
                        } else {
                            vm.showToast("规则尚未就绪，请稍后再试")
                        }
                    },
                )

                ShieldTab.SPACES -> SpacesScreen(
                    state = state,
                    onSwitchSpace = { vm.switchSpace(it) },
                    onSaveSpace = { input, user, secret, clear ->
                        vm.saveSpace(input, user, secret, clear)
                    },
                    onDeleteSpace = { vm.deleteSpace(it) },
                    onPurifySpace = { space, sharedConsent ->
                        vm.purifySpace(space, sharedConsent)
                    },
                    onExportSpaceQr = { vm.exportSpaceQr(it) },
                    onImportSpaceQr = { showQrScanner = true },
                    onLaunchAegisForSpace = { id ->
                        context.startActivity(AegisBrowserActivity.createIntent(context, id))
                    },
                )

                ShieldTab.EVENTS -> EventsScreen(
                    state = state,
                    onEquipGuardianLevel = { vm.equipGuardianCard(it) },
                    onRetrySerial = { vm.refreshGuardianSerial() },
                )
            }
        }

        // Snackbar floating cleanly above the Liquid Glass Dock
        SnackbarHost(
            hostState = snackbarHostState,
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .navigationBarsPadding()
                .padding(start = 16.dp, end = 16.dp, bottom = 92.dp),
        ) { data ->
            Snackbar(
                snackbarData = data,
                containerColor = palette.primaryCtaBg,
                contentColor = palette.primaryCtaFg,
                actionColor = palette.claudeTerracotta,
            )
        }

        // Flagship Liquid Glass Floating Bottom Dock
        LiquidGlassBottomBar(
            tabs = dockTabs,
            pagerState = pagerState,
            onSelectTab = { idx ->
                // Dock already played tap/drag sound; mark settled target so pager settle won't double-play.
                lastSettledPage = idx
            },
            modifier = Modifier.align(Alignment.BottomCenter),
        )

        // Full-Screen Onboarding Wizard Overlay (first-run or re-opened from Radar top bar)
        AnimatedVisibility(
            visible = showOnboarding,
            enter = fadeIn(tween(240, easing = OverlayEaseOut)) + scaleIn(
                initialScale = 0.97f,
                animationSpec = tween(240, easing = OverlayEaseOut),
            ),
            exit = fadeOut(tween(180)),
            modifier = Modifier.fillMaxSize(),
        ) {
            MobileOnboardingWizard(
                state = state,
                onRunAudit = { vm.runFullAudit() },
                onRefreshVpnAndApps = {
                    vm.refreshVpnAndGate()
                    vm.refreshInstalledProxyApps()
                },
                onStartOneTap = { target, url -> vm.startOneTapSetup(context, target, url) },
                onCopyAndOpenApp = { target -> vm.copyRulesAndOpenApp(context, target) },
                onToggleRadar = requestToggleRadar,
                onLaunchAegisAndFinish = {
                    OnboardingPreferences.markDone(context)
                    showOnboarding = false
                    context.startActivity(
                        AegisBrowserActivity.createIntent(context, state.activeSpace?.id),
                    )
                },
                onFinishToConsole = {
                    OnboardingPreferences.markDone(context)
                    showOnboarding = false
                },
            )
        }

        // Full-Screen QR Scanner Overlay mounted directly in root Box (guarantees edge-to-edge insets!)
        AnimatedVisibility(
            visible = showQrScanner,
            enter = fadeIn(tween(220, easing = OverlayEaseOut)) + scaleIn(
                initialScale = 0.96f,
                animationSpec = tween(220, easing = OverlayEaseOut),
            ),
            exit = fadeOut(tween(160)),
            modifier = Modifier.fillMaxSize(),
        ) {
            ShieldQrScannerOverlay(
                onScanned = { code ->
                    showQrScanner = false
                    vm.handleScannedQr(code)
                },
                onDismiss = { showQrScanner = false },
            )
        }
    }

    state.oneTap?.let { setup ->
        OneTapSetupSheet(
            state = setup,
            onVerify = { vm.verifyOneTapSetup() },
            onRetry = { vm.retryOneTapSetup(context) },
            onDismiss = { vm.dismissOneTapSetup() },
        )
    }

    state.phoneCheckLive?.let { live ->
        PhoneCheckLiveSheet(
            liveState = live,
            onDismiss = { vm.dismissPhoneCheckLive() },
        )
    }

    state.exportedSpaceQr?.let { exported ->
        ExportSpaceQrDialog(
            exported = exported,
            onDismiss = { vm.dismissExportQr() },
        )
    }

    state.pendingImportedBenchmark?.let { bench ->
        ImportSpaceBenchmarkDialog(
            benchmark = bench,
            onConfirm = { vm.confirmImportSpaceBenchmark() },
            onDismiss = { vm.dismissImportedBenchmark() },
        )
    }

    state.pendingUntrustedPhoneCheck?.let { target ->
        UntrustedPhoneCheckConfirmDialog(
            target = target,
            onConfirm = { vm.confirmUntrustedPhoneCheck() },
            onDismiss = { vm.dismissUntrustedPhoneCheck() },
        )
    }
}
