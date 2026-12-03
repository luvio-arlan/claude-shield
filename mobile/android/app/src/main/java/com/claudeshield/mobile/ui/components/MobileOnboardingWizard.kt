package com.claudeshield.mobile.ui.components

import android.content.Context
import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.InstalledProxyApp
import com.claudeshield.mobile.core.RiskScale
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState

private val WizardEaseOut = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)
private val WizardStepLabels = listOf("欢迎", "检测出口", "代理加固", "准备就绪")

object OnboardingPreferences {
    private const val PREFS_NAME = "claude_shield_ui_prefs"
    private const val KEY_DONE = "onboarding_done_v1"

    fun isDone(context: Context): Boolean = runCatching {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE).getBoolean(KEY_DONE, false)
    }.getOrDefault(false)

    fun markDone(context: Context) {
        runCatching {
            context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                .edit()
                .putBoolean(KEY_DONE, true)
                .apply()
        }
    }
}

/**
 * Desktop-parity 4-Step First-Run Onboarding Wizard modeled directly on macOS `OnboardingWizardView.swift`.
 * Step 0: 欢迎 · Step 1: 检测出口 · Step 2: 代理加固 · Step 3: 准备就绪.
 */
@Composable
fun MobileOnboardingWizard(
    state: ShieldUiState,
    onRunAudit: () -> Unit,
    onRefreshVpnAndApps: () -> Unit,
    onStartOneTap: (InstalledProxyApp, String) -> Unit,
    onCopyAndOpenApp: (InstalledProxyApp) -> Unit,
    onToggleRadar: (Boolean) -> Unit,
    onLaunchAegisAndFinish: () -> Unit,
    onFinishToConsole: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalShieldPalette.current
    val context = LocalContext.current
    var step by rememberSaveable { mutableIntStateOf(0) }
    val rootInteraction = remember { MutableInteractionSource() }

    BackHandler {
        if (step > 0) {
            ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
            step -= 1
        } else {
            onFinishToConsole()
        }
    }

    LaunchedEffect(step) {
        when (step) {
            1 -> {
                onRefreshVpnAndApps()
                if (state.auditReport == null && !state.auditLoading) {
                    onRunAudit()
                }
            }
            3 -> {
                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SUCCESS_CHIME)
            }
        }
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.canvasBg)
            .clickable(interactionSource = rootInteraction, indication = null, onClick = {})
            .pointerInput(Unit) { detectHorizontalDragGestures { _, _ -> } },
    ) {
        // Warm ambient radial top atmosphere glow
        Canvas(
            modifier = Modifier
                .fillMaxWidth()
                .height(260.dp),
        ) {
            val glowColor = if (step == 3) palette.safeJade else palette.claudeTerracotta
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(
                        glowColor.copy(alpha = if (palette.isDark) 0.22f else 0.13f),
                        Color.Transparent,
                    ),
                    center = Offset(size.width * 0.5f, 0f),
                    radius = size.width * 0.85f,
                ),
                radius = size.width * 0.85f,
                center = Offset(size.width * 0.5f, 0f),
            )
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp),
        ) {
            // Top bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 12.dp, bottom = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    ShieldBrandMark(size = 30.dp)
                    Text(
                        text = "Claude Shield",
                        color = palette.inkPrimary,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.25).sp,
                    )
                }
                ShieldPillButton(
                    text = "跳过引导",
                    onClick = {
                        ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SHEET_CLOSE)
                        onFinishToConsole()
                    },
                )
            }

            // 4-step capsule progress indicator
            WizardStepIndicator(
                steps = WizardStepLabels,
                currentIndex = step,
                onSelectStep = { target ->
                    if (target < step) {
                        ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                        step = target
                    }
                },
            )

            Spacer(modifier = Modifier.height(18.dp))

            // Animated step stage
            AnimatedContent(
                targetState = step,
                modifier = Modifier.weight(1f),
                transitionSpec = {
                    (fadeIn(tween(240, easing = WizardEaseOut)) + scaleIn(
                        initialScale = 0.96f,
                        animationSpec = tween(240, easing = WizardEaseOut),
                    )) togetherWith fadeOut(tween(150))
                },
                label = "onboardingStep",
            ) { currentStep ->
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    when (currentStep) {
                        0 -> WelcomeWizardStep(
                            onStart = {
                                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SUCCESS_CHIME)
                                step = 1
                            },
                            onSkip = onFinishToConsole,
                        )
                        1 -> ExitCheckWizardStep(
                            state = state,
                            onRunAudit = onRunAudit,
                            onRefreshVpn = onRefreshVpnAndApps,
                            onOpenProxyApp = { app ->
                                val launch = context.packageManager.getLaunchIntentForPackage(app.packageName)?.apply {
                                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                }
                                if (launch != null) runCatching { context.startActivity(launch) }
                            },
                            onBack = { step = 0 },
                            onNext = {
                                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SUCCESS_CHIME)
                                step = 2
                            },
                        )
                        2 -> HardeningWizardStep(
                            state = state,
                            onStartOneTap = onStartOneTap,
                            onCopyAndOpenApp = onCopyAndOpenApp,
                            onToggleRadar = onToggleRadar,
                            onBack = { step = 1 },
                            onNext = { step = 3 },
                        )
                        else -> ReadyWizardStep(
                            state = state,
                            onLaunchAegis = onLaunchAegisAndFinish,
                            onFinishToConsole = onFinishToConsole,
                        )
                    }
                    Spacer(modifier = Modifier.height(24.dp))
                }
            }
        }
    }
}

@Composable
private fun WizardStepIndicator(
    steps: List<String>,
    currentIndex: Int,
    onSelectStep: (Int) -> Unit,
) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(999.dp))
            .background(palette.recessedTray)
            .border(1.dp, palette.cardBorder, RoundedCornerShape(999.dp))
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        steps.forEachIndexed { idx, label ->
            val isCurrent = idx == currentIndex
            val isDone = idx < currentIndex
            val bg = if (isCurrent) palette.cardSurface else Color.Transparent
            val fg = when {
                isCurrent -> palette.inkPrimary
                isDone -> palette.safeJade
                else -> palette.subtleLabelColor
            }
            Row(
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(999.dp))
                    .background(bg)
                    .then(
                        if (isCurrent) Modifier.border(1.dp, palette.cardBorder, RoundedCornerShape(999.dp))
                        else Modifier,
                    )
                    .clickable(enabled = isDone) { onSelectStep(idx) }
                    .padding(vertical = 8.dp, horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                if (isDone) {
                    Icon(
                        imageVector = Icons.Rounded.Check,
                        contentDescription = null,
                        tint = palette.safeJade,
                        modifier = Modifier.size(13.dp),
                    )
                    Spacer(modifier = Modifier.width(3.dp))
                }
                Text(
                    text = label,
                    color = fg,
                    fontSize = 11.5.sp,
                    fontWeight = if (isCurrent || isDone) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun WelcomeWizardStep(
    onStart: () -> Unit,
    onSkip: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    ShieldCard(radius = ShieldRadius.sheet, padding = 24.dp, animateEntrance = false) {
        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(92.dp)
                    .clip(CircleShape)
                    .background(palette.accentPillBg)
                    .border(1.dp, palette.accentPillBorder, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                ShieldBrandMark(size = 72.dp)
            }
            Text(
                text = "欢迎使用 Claude Shield",
                color = palette.inkPrimary,
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.3).sp,
                textAlign = TextAlign.Center,
            )
            Text(
                text = "不到一分钟完成配置，为手机上的 Claude 建立纯净出口与防泄露保护",
                color = palette.labelColor,
                fontSize = 14.sp,
                lineHeight = 21.sp,
                textAlign = TextAlign.Center,
            )
        }

        Spacer(modifier = Modifier.height(22.dp))

        // 3-pillar warm recessed porcelain card
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(ShieldRadius.subcard))
                .background(palette.recessedTray)
                .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            WelcomePillarRow(
                icon = Icons.Rounded.Bolt,
                title = "0ms 断线保护",
                subtitle = "切网或出口漂移瞬间阻断直连，避免真实网络暴露",
            )
            HorizontalDivider(color = palette.dividerColor)
            WelcomePillarRow(
                icon = Icons.Rounded.Public,
                title = "Aegis 独立浏览器",
                subtitle = "专属隔离浏览环境，不同身份互不串号",
            )
            HorizontalDivider(color = palette.dividerColor)
            WelcomePillarRow(
                icon = Icons.Rounded.VerifiedUser,
                title = "隐私泄露体检",
                subtitle = "全面核查地区合规、风控评分、DNS 与 IPv6 风险",
            )
        }

        Spacer(modifier = Modifier.height(16.dp))
        Text(
            text = RiskScale.NETWORK_ONLY_DISCLAIMER,
            color = palette.subtleLabelColor,
            fontSize = 12.sp,
            lineHeight = 17.5.sp,
        )

        Spacer(modifier = Modifier.height(22.dp))
        ShieldPrimaryButton(
            text = "开始配置",
            trailingIcon = Icons.AutoMirrored.Rounded.ArrowForward,
            playTapSound = false,
            onClick = onStart,
            height = 52.dp,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(modifier = Modifier.height(10.dp))
        ShieldSecondaryButton(
            text = "先逛逛控制台",
            onClick = onSkip,
            height = 46.dp,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun WelcomePillarRow(
    icon: ImageVector,
    title: String,
    subtitle: String,
) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .size(38.dp)
                .clip(RoundedCornerShape(11.dp))
                .background(palette.cardSurface)
                .border(1.dp, palette.cardBorder, RoundedCornerShape(11.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = palette.safeJade, modifier = Modifier.size(19.dp))
        }
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, color = palette.inkPrimary, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
            Text(subtitle, color = palette.labelColor, fontSize = 12.5.sp, lineHeight = 17.sp)
        }
    }
}
