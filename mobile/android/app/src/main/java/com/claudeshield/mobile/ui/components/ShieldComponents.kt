package com.claudeshield.mobile.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateIntAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.R
import com.claudeshield.mobile.core.MobileGateStatus
import com.claudeshield.mobile.core.RiskScale
import com.claudeshield.mobile.core.RiskTone
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius

private val BoardUiEaseOut = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

enum class ChipTone {
    NEUTRAL,
    GOOD,
    WARN,
    DANGER,
    ACCENT,
}

/**
 * Pure JVM-testable mapper from raw Rust gate mode (`frozen_sleep`, `tripped_drift`, `paused`,
 * `open`, `stopped`) to plain commercial Chinese. Never exposes internal enum strings to users.
 */
fun formatGateStatusHeadline(status: MobileGateStatus): String = when {
    !status.running -> "按需待机 · 打开 Aegis 自动护航"
    status.isOpen -> "已放行护航 · 本地端口 ${status.port}"
    else -> when (status.mode.trim().lowercase()) {
        "frozen_sleep" -> "安全锁定 · 等待出口核验通过"
        "tripped_drift" -> "出口变化 · 已瞬间阻断防泄露"
        "paused" -> "临时暂停 · 恢复后重新护航"
        "stopped" -> "按需待机 · 打开 Aegis 自动护航"
        else -> "安全锁定 · 正在保护当前通道"
    }
}

@Composable
fun ShieldSectionHeader(
    title: String,
    subtitle: String? = null,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            Text(
                text = title,
                color = palette.inkPrimary,
                fontSize = 23.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.35).sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (!subtitle.isNullOrBlank()) {
                Text(
                    text = subtitle,
                    color = palette.subtleLabelColor,
                    fontSize = 13.sp,
                    lineHeight = 18.sp,
                )
            }
        }
        if (trailing != null) {
            Spacer(modifier = Modifier.width(12.dp))
            trailing()
        }
    }
}

@Composable
fun ShieldCard(
    modifier: Modifier = Modifier,
    containerColor: Color? = null,
    borderColor: Color? = null,
    radius: Dp = ShieldRadius.card,
    padding: Dp = 20.dp,
    animateEntrance: Boolean = true,
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalShieldPalette.current
    var visible by remember { mutableStateOf(!animateEntrance) }
    LaunchedEffect(animateEntrance) {
        if (animateEntrance) visible = true
    }

    val entranceScale by animateFloatAsState(
        targetValue = if (visible) 1f else 0.97f,
        animationSpec = tween(durationMillis = 280, easing = BoardUiEaseOut),
        label = "cardScale",
    )
    val entranceAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(durationMillis = 260, easing = BoardUiEaseOut),
        label = "cardAlpha",
    )

    val shape = RoundedCornerShape(radius)
    val baseBorder = borderColor ?: palette.cardBorder
    val borderBrush = Brush.verticalGradient(
        listOf(
            if (palette.isDark) Color.White.copy(alpha = 0.14f) else Color.White.copy(alpha = 0.92f),
            baseBorder,
            baseBorder,
        ),
    )

    Surface(
        modifier = modifier
            .fillMaxWidth()
            .then(
                if (animateEntrance) {
                    Modifier.graphicsLayer {
                        scaleX = entranceScale
                        scaleY = entranceScale
                        alpha = entranceAlpha
                    }
                } else {
                    Modifier
                },
            ),
        shape = shape,
        color = containerColor ?: palette.cardSurface,
        border = BorderStroke(1.dp, borderBrush),
        shadowElevation = if (palette.isDark) 0.dp else 2.dp,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier.padding(padding),
            content = content,
        )
    }
}

/**
 * Primary BoardUI CTA button: crisp single-line label, 1-step press darkening over 120ms (no shrink bounce),
 * tactile haptic + procedural acoustic micro-tap.
 */
@Composable
fun ShieldPrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    trailingIcon: ImageVector? = null,
    enabled: Boolean = true,
    loading: Boolean = false,
    height: Dp = 48.dp,
    containerColor: Color? = null,
    contentColor: Color? = null,
    playTapSound: Boolean = true,
) {
    val palette = LocalShieldPalette.current
    val haptic = LocalHapticFeedback.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()

    val baseBg = containerColor ?: palette.primaryCtaBg
    val fg = contentColor ?: palette.primaryCtaFg
    val pressedBg = if (palette.isDark && containerColor == null) {
        lerp(baseBg, Color.Black, 0.12f)
    } else {
        lerp(baseBg, Color.Black, 0.16f)
    }
    val animatedBg by animateColorAsState(
        targetValue = if (pressed) pressedBg else baseBg,
        animationSpec = tween(durationMillis = 120, easing = BoardUiEaseOut),
        label = "primaryBtnBg",
    )

    Button(
        onClick = {
            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            if (playTapSound) ShieldSoundEngine.play(ShieldSoundEngine.UiSound.PRIMARY_TAP)
            onClick()
        },
        enabled = enabled && !loading,
        interactionSource = interactionSource,
        modifier = modifier.height(height),
        shape = RoundedCornerShape(ShieldRadius.control),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 0.dp),
        elevation = ButtonDefaults.buttonElevation(
            defaultElevation = 0.dp,
            pressedElevation = 0.dp,
            disabledElevation = 0.dp,
        ),
        colors = ButtonDefaults.buttonColors(
            containerColor = animatedBg,
            contentColor = fg,
            disabledContainerColor = baseBg.copy(alpha = 0.45f),
            disabledContentColor = fg.copy(alpha = 0.72f),
        ),
    ) {
        if (loading) {
            CircularProgressIndicator(
                modifier = Modifier.size(16.dp),
                strokeWidth = 2.dp,
                color = fg,
            )
            Spacer(modifier = Modifier.width(8.dp))
        } else if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                modifier = Modifier.size(17.dp),
            )
            Spacer(modifier = Modifier.width(7.dp))
        }
        Text(
            text = text,
            fontSize = 14.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
        if (trailingIcon != null && !loading) {
            Spacer(modifier = Modifier.width(6.dp))
            Icon(
                imageVector = trailingIcon,
                contentDescription = null,
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

/**
 * Secondary porcelain outline button: single-line label, crisp hairline border,
 * 1-step press color darkening over 120ms + soft acoustic micro-tap.
 */
@Composable
fun ShieldSecondaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    loading: Boolean = false,
    height: Dp = 46.dp,
    tint: Color? = null,
    borderColor: Color? = null,
    containerColor: Color? = null,
    playTapSound: Boolean = true,
) {
    val palette = LocalShieldPalette.current
    val haptic = LocalHapticFeedback.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()

    val fg = tint ?: palette.inkPrimary
    val border = borderColor ?: palette.cardBorderStrong
    val baseBg = containerColor ?: palette.cardSurface
    val pressedBg = lerp(baseBg, if (palette.isDark) Color.White else Color.Black, 0.06f)
    val animatedBg by animateColorAsState(
        targetValue = if (pressed) pressedBg else baseBg,
        animationSpec = tween(durationMillis = 120, easing = BoardUiEaseOut),
        label = "secondaryBtnBg",
    )

    OutlinedButton(
        onClick = {
            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            if (playTapSound) ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
            onClick()
        },
        enabled = enabled && !loading,
        interactionSource = interactionSource,
        modifier = modifier.height(height),
        shape = RoundedCornerShape(ShieldRadius.control),
        border = BorderStroke(1.dp, border),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
        colors = ButtonDefaults.outlinedButtonColors(
            containerColor = animatedBg,
            contentColor = fg,
            disabledContentColor = fg.copy(alpha = 0.45f),
        ),
    ) {
        if (loading) {
            CircularProgressIndicator(
                modifier = Modifier.size(15.dp),
                strokeWidth = 2.dp,
                color = fg,
            )
            Spacer(modifier = Modifier.width(7.dp))
        } else if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = fg,
                modifier = Modifier.size(16.dp),
            )
            Spacer(modifier = Modifier.width(6.dp))
        }
        Text(
            text = text,
            color = fg,
            fontSize = 13.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * Compact capsule action button for card headers and section toolbars with 120ms press color-step.
 */
@Composable
fun ShieldPillButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    trailingIcon: ImageVector? = null,
    tone: ChipTone = ChipTone.NEUTRAL,
    filled: Boolean = false,
    enabled: Boolean = true,
    loading: Boolean = false,
    playTapSound: Boolean = true,
) {
    val palette = LocalShieldPalette.current
    val haptic = LocalHapticFeedback.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()

    val (bg, fg, border) = if (filled) {
        Triple(palette.primaryCtaBg, palette.primaryCtaFg, Color.Transparent)
    } else {
        when (tone) {
            ChipTone.GOOD -> Triple(palette.jadePillBg, palette.safeJade, palette.jadePillBorder)
            ChipTone.WARN -> Triple(palette.amberBannerBg, palette.warnAmber, palette.amberBannerBorder)
            ChipTone.DANGER -> Triple(palette.dangerBannerBg, palette.dangerCrimson, palette.dangerBannerBorder)
            ChipTone.ACCENT -> Triple(palette.accentPillBg, palette.claudeTerracotta, palette.accentPillBorder)
            ChipTone.NEUTRAL -> Triple(palette.recessedTray, palette.inkPrimary, palette.cardBorder)
        }
    }
    val pressedBg = lerp(bg, if (palette.isDark && !filled) Color.White else Color.Black, 0.10f)
    val animatedBg by animateColorAsState(
        targetValue = when {
            !enabled -> bg.copy(alpha = 0.55f)
            pressed -> pressedBg
            else -> bg
        },
        animationSpec = tween(durationMillis = 120, easing = BoardUiEaseOut),
        label = "pillBtnBg",
    )

    Row(
        modifier = modifier
            .height(34.dp)
            .clip(RoundedCornerShape(999.dp))
            .background(animatedBg)
            .border(1.dp, border, RoundedCornerShape(999.dp))
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                enabled = enabled && !loading,
                onClick = {
                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    if (playTapSound) {
                        ShieldSoundEngine.play(
                            if (filled) ShieldSoundEngine.UiSound.PRIMARY_TAP else ShieldSoundEngine.UiSound.SOFT_TAP,
                        )
                    }
                    onClick()
                },
            )
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (loading) {
            CircularProgressIndicator(
                modifier = Modifier.size(13.dp),
                strokeWidth = 1.8.dp,
                color = fg,
            )
            Spacer(modifier = Modifier.width(6.dp))
        } else if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = fg,
                modifier = Modifier.size(14.dp),
            )
            Spacer(modifier = Modifier.width(5.dp))
        }
        Text(
            text = text,
            color = fg,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
        if (trailingIcon != null && !loading) {
            Spacer(modifier = Modifier.width(3.dp))
            Icon(
                imageVector = trailingIcon,
                contentDescription = null,
                tint = fg.copy(alpha = 0.85f),
                modifier = Modifier.size(14.dp),
            )
        }
    }
}

/**
 * Clean capsule progress bar with smooth BoardUI fill animation and zero Material 3 stop-indicator dots.
 */
@Composable
fun ShieldProgressBar(
    progress: Float,
    modifier: Modifier = Modifier,
    height: Dp = 6.dp,
    trackColor: Color? = null,
    fillColors: List<Color>? = null,
) {
    val palette = LocalShieldPalette.current
    val animatedProgress by animateFloatAsState(
        targetValue = progress.coerceIn(0f, 1f),
        animationSpec = tween(durationMillis = 360, easing = BoardUiEaseOut),
        label = "shieldProgress",
    )
    val track = trackColor ?: palette.progressTrack
    val colors = fillColors ?: listOf(palette.claudeTerracotta, palette.safeJade)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(height)
            .clip(RoundedCornerShape(999.dp))
            .background(track),
    ) {
        if (animatedProgress > 0.002f) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(animatedProgress.coerceAtLeast(0.03f))
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(999.dp))
                    .background(
                        if (colors.size >= 2) Brush.horizontalGradient(colors)
                        else Brush.horizontalGradient(listOf(colors.first(), colors.first())),
                    ),
            )
        }
    }
}

@Composable
fun ShieldChip(
    text: String,
    tone: ChipTone = ChipTone.NEUTRAL,
    modifier: Modifier = Modifier,
    dotColor: Color? = null,
) {
    val palette = LocalShieldPalette.current
    val (bg, fg, border) = when (tone) {
        ChipTone.GOOD -> Triple(palette.jadePillBg, palette.safeJade, palette.jadePillBorder)
        ChipTone.WARN -> Triple(palette.amberBannerBg, palette.warnAmber, palette.amberBannerBorder)
        ChipTone.DANGER -> Triple(palette.dangerBannerBg, palette.dangerCrimson, palette.dangerBannerBorder)
        ChipTone.ACCENT -> Triple(palette.accentPillBg, palette.claudeTerracotta, palette.accentPillBorder)
        ChipTone.NEUTRAL -> Triple(palette.recessedTray, palette.labelColor, palette.cardBorder)
    }
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(999.dp))
            .background(bg)
            .border(1.dp, border, RoundedCornerShape(999.dp))
            .padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (dotColor != null) {
            Box(
                modifier = Modifier
                    .size(7.dp)
                    .clip(CircleShape)
                    .background(dotColor),
            )
            Spacer(modifier = Modifier.width(6.dp))
        }
        Text(
            text = text,
            color = fg,
            fontSize = 11.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun RiskGradeBadge(
    grade: String,
    modifier: Modifier = Modifier,
    size: Dp = 46.dp,
) {
    val palette = LocalShieldPalette.current
    val tone = RiskScale.toneForGrade(grade)
    val (bg, fg, border) = when (tone) {
        RiskTone.GOOD -> Triple(palette.jadePillBg, palette.safeJade, palette.jadePillBorder)
        RiskTone.WARN -> Triple(palette.amberBannerBg, palette.warnAmber, palette.amberBannerBorder)
        RiskTone.DANGER -> Triple(palette.dangerBannerBg, palette.dangerCrimson, palette.dangerBannerBorder)
        RiskTone.UNKNOWN -> Triple(palette.recessedTray, palette.labelColor, palette.cardBorder)
    }
    Box(
        modifier = modifier
            .size(size)
            .clip(RoundedCornerShape(13.dp))
            .background(bg)
            .border(1.2.dp, border, RoundedCornerShape(13.dp)),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = grade.ifBlank { "?" },
            color = fg,
            fontSize = (size.value * 0.46f).sp,
            fontWeight = FontWeight.ExtraBold,
            fontFamily = FontFamily.Monospace,
        )
    }
}

@Composable
fun PurityScoreRing(
    score: Int?,
    grade: String,
    modifier: Modifier = Modifier,
    diameter: Dp = 88.dp,
    loading: Boolean = false,
) {
    val palette = LocalShieldPalette.current
    val tone = RiskScale.toneForGrade(grade)
    val ringColor = when (tone) {
        RiskTone.GOOD -> palette.safeJade
        RiskTone.WARN -> palette.warnAmber
        RiskTone.DANGER -> palette.dangerCrimson
        RiskTone.UNKNOWN -> palette.subtleLabelColor
    }
    val trackColor = palette.progressTrack
    val targetSweep = if (score == null || grade == "?") 0f else (score.coerceIn(0, 100) / 100f) * 360f

    val animatedSweep by animateFloatAsState(
        targetValue = targetSweep,
        animationSpec = tween(durationMillis = 420, easing = BoardUiEaseOut),
        label = "ringSweep",
    )
    val animatedScore by animateIntAsState(
        targetValue = score?.coerceIn(0, 100) ?: 0,
        animationSpec = tween(durationMillis = 420, easing = BoardUiEaseOut),
        label = "ringScore",
    )
    val spinTransition = rememberInfiniteTransition(label = "ringSpin")
    val spinAngle by spinTransition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1200, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "ringSpinAngle",
    )

    Box(
        modifier = modifier.size(diameter),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.size(diameter)) {
            val strokePx = 7.5.dp.toPx()
            val inset = strokePx / 2f
            val arcSize = Size(size.width - strokePx, size.height - strokePx)
            drawCircle(
                color = ringColor.copy(alpha = if (palette.isDark) 0.08f else 0.055f),
                radius = (size.minDimension - strokePx * 1.8f) / 2f,
            )
            drawArc(
                color = trackColor,
                startAngle = -90f,
                sweepAngle = 360f,
                useCenter = false,
                topLeft = Offset(inset, inset),
                size = arcSize,
                style = Stroke(width = strokePx, cap = StrokeCap.Round),
            )
            if (loading) {
                drawArc(
                    color = palette.claudeTerracotta,
                    startAngle = spinAngle - 90f,
                    sweepAngle = 92f,
                    useCenter = false,
                    topLeft = Offset(inset, inset),
                    size = arcSize,
                    style = Stroke(width = strokePx, cap = StrokeCap.Round),
                )
            } else if (animatedSweep > 0f) {
                drawArc(
                    color = ringColor,
                    startAngle = -90f,
                    sweepAngle = animatedSweep,
                    useCenter = false,
                    topLeft = Offset(inset, inset),
                    size = arcSize,
                    style = Stroke(width = strokePx, cap = StrokeCap.Round),
                )
            }
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
                text = when {
                    loading -> "…"
                    score == null || grade == "?" -> "--"
                    else -> animatedScore.toString()
                },
                color = palette.inkPrimary,
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
            )
            Text(
                text = when {
                    loading -> "检测中"
                    grade == "?" -> "待检测"
                    else -> "$grade 级"
                },
                color = if (loading) palette.claudeTerracotta else ringColor,
                fontSize = 11.sp,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}

/**
 * The real Claude Shield brand icon (shield + Claude spark), rendered from the same artwork as the
 * launcher icon so the in-app logo never drifts from what users tap on the home screen.
 */
@Composable
fun ShieldBrandMark(
    modifier: Modifier = Modifier,
    size: Dp = 36.dp,
) {
    Image(
        painter = painterResource(id = R.drawable.brand_mark),
        contentDescription = "Claude Shield",
        modifier = modifier.size(size),
    )
}

@Composable
fun NetworkOnlyBanner(
    text: String = RiskScale.NETWORK_ONLY_DISCLAIMER,
    modifier: Modifier = Modifier,
) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(ShieldRadius.subcard))
            .background(palette.recessedTray)
            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
            .padding(horizontal = 14.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Icon(
            imageVector = Icons.Rounded.Info,
            contentDescription = null,
            tint = palette.claudeTerracotta,
            modifier = Modifier
                .padding(top = 1.dp)
                .size(15.dp),
        )
        Text(
            text = text,
            color = palette.labelColor,
            fontSize = 12.sp,
            lineHeight = 17.5.sp,
        )
    }
}
