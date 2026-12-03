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
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.FactCheck
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.claudeshield.mobile.aegis.AegisBrowserActivity
import com.claudeshield.mobile.ui.components.ExportSpaceQrDialog
import com.claudeshield.mobile.ui.components.ImportSpaceBenchmarkDialog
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

private val TabEaseOut = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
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
    val state by vm.uiState.collectAsStateWithLifecycle()
    var activeTab by remember { mutableStateOf(ShieldTab.RADAR) }
    var showQrScanner by remember { mutableStateOf(false) }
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

    LaunchedEffect(state.toastMessage) {
        val msg = state.toastMessage
        if (!msg.isNullOrBlank()) {
            snackbarHostState.showSnackbar(msg)
            vm.clearToast()
        }
    }

    Scaffold(
        modifier = Modifier.fillMaxSize(),
        containerColor = palette.canvasBg,
        snackbarHost = {
            SnackbarHost(hostState = snackbarHostState) { data ->
                Snackbar(
                    snackbarData = data,
                    containerColor = palette.primaryCtaBg,
                    contentColor = palette.primaryCtaFg,
                    actionColor = palette.claudeTerracotta,
                )
            }
        },
        bottomBar = {
            Column(modifier = Modifier.background(palette.cardSurface)) {
                HorizontalDivider(color = palette.dividerColor, thickness = 1.dp)
                NavigationBar(
                    containerColor = palette.cardSurface,
                    tonalElevation = 0.dp,
                ) {
                    ShieldTab.entries.forEach { tab ->
                        val selected = activeTab == tab
                        NavigationBarItem(
                            selected = selected,
                            onClick = {
                                activeTab = tab
                                when (tab) {
                                    ShieldTab.EVENTS -> vm.refreshEvents()
                                    ShieldTab.RADAR -> vm.refreshVpnAndGate()
                                    ShieldTab.RULES -> vm.refreshInstalledProxyApps()
                                    else -> Unit
                                }
                            },
                            icon = {
                                Icon(
                                    imageVector = tab.icon,
                                    contentDescription = tab.label,
                                )
                            },
                            label = {
                                Text(
                                    text = tab.label,
                                    fontSize = 11.sp,
                                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                    maxLines = 1,
                                )
                            },
                            colors = NavigationBarItemDefaults.colors(
                                selectedIconColor = palette.claudeTerracotta,
                                selectedTextColor = palette.claudeTerracotta,
                                indicatorColor = palette.accentPillBg,
                                unselectedIconColor = palette.subtleLabelColor,
                                unselectedTextColor = palette.subtleLabelColor,
                            ),
                        )
                    }
                }
            }
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .padding(innerPadding),
        ) {
            AnimatedContent(
                targetState = activeTab,
                transitionSpec = {
                    (fadeIn(tween(200, easing = TabEaseOut)) + scaleIn(
                        initialScale = 0.985f,
                        animationSpec = tween(200, easing = TabEaseOut),
                    )) togetherWith fadeOut(tween(130))
                },
                label = "tabTransition",
            ) { tab ->
                when (tab) {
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
                        onManageSpaces = { activeTab = ShieldTab.SPACES },
                        onScanCoopQr = { showQrScanner = true },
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
        }
    }

    if (showQrScanner) {
        ShieldQrScannerOverlay(
            onScanned = { code ->
                showQrScanner = false
                vm.handleScannedQr(code)
            },
            onDismiss = { showQrScanner = false },
        )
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
