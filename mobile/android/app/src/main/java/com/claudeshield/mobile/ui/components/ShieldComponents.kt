package com.claudeshield.mobile.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.RiskScale
import com.claudeshield.mobile.core.RiskTone
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius

enum class ChipTone {
    NEUTRAL,
    GOOD,
    WARN,
    DANGER,
    ACCENT,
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
                fontSize = 22.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.3).sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (!subtitle.isNullOrBlank()) {
                Text(
                    text = subtitle,
                    color = palette.subtleLabelColor,
                    fontSize = 12.5.sp,
                    lineHeight = 17.sp,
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
    padding: Dp = 18.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalShieldPalette.current
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(radius),
        color = containerColor ?: palette.cardSurface,
        border = BorderStroke(1.dp, borderColor ?: palette.cardBorder),
        shadowElevation = 0.dp,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier.padding(padding),
            content = content,
        )
    }
}

/**
 * Primary BoardUI CTA button: crisp single-line label, generous touch height, zero clipping.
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
    height: Dp = 46.dp,
    containerColor: Color? = null,
    contentColor: Color? = null,
) {
    val palette = LocalShieldPalette.current
    val bg = containerColor ?: palette.primaryCtaBg
    val fg = contentColor ?: palette.primaryCtaFg
    Button(
        onClick = onClick,
        enabled = enabled && !loading,
        modifier = modifier.height(height),
        shape = RoundedCornerShape(ShieldRadius.control),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
        elevation = ButtonDefaults.buttonElevation(
            defaultElevation = 0.dp,
            pressedElevation = 0.dp,
            disabledElevation = 0.dp,
        ),
        colors = ButtonDefaults.buttonColors(
            containerColor = bg,
            contentColor = fg,
            disabledContainerColor = bg.copy(alpha = 0.48f),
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
            fontSize = 14.sp,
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
 * Secondary porcelain outline button: single-line label, crisp hairline border, zero wrap clipping.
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
) {
    val palette = LocalShieldPalette.current
    val fg = tint ?: palette.inkPrimary
    val border = borderColor ?: palette.cardBorderStrong
    OutlinedButton(
        onClick = onClick,
        enabled = enabled && !loading,
        modifier = modifier.height(height),
        shape = RoundedCornerShape(ShieldRadius.control),
        border = BorderStroke(1.dp, border),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
        colors = ButtonDefaults.outlinedButtonColors(
            containerColor = containerColor ?: palette.cardSurface,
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
 * Compact capsule action button for card headers and section toolbars.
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
) {
    val palette = LocalShieldPalette.current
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

    Row(
        modifier = modifier
            .height(34.dp)
            .clip(RoundedCornerShape(999.dp))
            .background(if (enabled) bg else bg.copy(alpha = 0.55f))
            .border(1.dp, border, RoundedCornerShape(999.dp))
            .clickable(enabled = enabled && !loading, onClick = onClick)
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
 * Clean capsule progress bar with visible warm track and zero Material 3 stop-indicator dots.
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
    val clamped = progress.coerceIn(0f, 1f)
    val track = trackColor ?: palette.progressTrack
    val colors = fillColors ?: listOf(palette.claudeTerracotta, palette.safeJade)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(height)
            .clip(RoundedCornerShape(999.dp))
            .background(track),
    ) {
        if (clamped > 0f) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(clamped.coerceAtLeast(0.03f))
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
    val sweep = if (score == null || grade == "?") 0f else (score.coerceIn(0, 100) / 100f) * 360f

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
            if (sweep > 0f) {
                drawArc(
                    color = ringColor,
                    startAngle = -90f,
                    sweepAngle = sweep,
                    useCenter = false,
                    topLeft = Offset(inset, inset),
                    size = arcSize,
                    style = Stroke(width = strokePx, cap = StrokeCap.Round),
                )
            }
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
                text = if (score == null || grade == "?") "--" else score.toString(),
                color = palette.inkPrimary,
                fontSize = 23.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
            )
            Text(
                text = if (grade == "?") "待检测" else "$grade 级",
                color = ringColor,
                fontSize = 11.sp,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}

@Composable
fun AegisEmblemCanvas(
    modifier: Modifier = Modifier,
    size: Dp = 36.dp,
) {
    Canvas(modifier = modifier.size(size)) {
        val w = this.size.width
        val h = this.size.height
        val outerPath = Path().apply {
            moveTo(w * 0.50f, h * 0.05f)
            cubicTo(w * 0.72f, h * 0.07f, w * 0.90f, h * 0.11f, w * 0.94f, h * 0.18f)
            cubicTo(w * 0.96f, h * 0.60f, w * 0.76f, h * 0.85f, w * 0.50f, h * 0.96f)
            cubicTo(w * 0.24f, h * 0.85f, w * 0.04f, h * 0.60f, w * 0.06f, h * 0.18f)
            cubicTo(w * 0.10f, h * 0.11f, w * 0.28f, h * 0.07f, w * 0.50f, h * 0.05f)
            close()
        }
        drawPath(
            path = outerPath,
            brush = Brush.linearGradient(
                colors = listOf(
                    Color(0xFF25BE86),
                    Color(0xFF0E815D),
                    Color(0xFF075A43),
                ),
                start = Offset(0f, 0f),
                end = Offset(w, h),
            ),
        )
        drawPath(
            path = outerPath,
            color = Color.White.copy(alpha = 0.24f),
            style = Stroke(width = (w * 0.032f).coerceAtLeast(1f)),
        )

        val checkPath = Path().apply {
            moveTo(w * 0.34f, h * 0.51f)
            lineTo(w * 0.455f, h * 0.625f)
            lineTo(w * 0.68f, h * 0.38f)
        }
        drawPath(
            path = checkPath,
            color = Color(0xFFFDFBF6),
            style = Stroke(
                width = w * 0.095f,
                cap = StrokeCap.Round,
                join = StrokeJoin.Round,
            ),
        )
    }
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
            .padding(horizontal = 13.dp, vertical = 11.dp),
        horizontalArrangement = Arrangement.spacedBy(9.dp),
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
            fontSize = 11.5.sp,
            lineHeight = 16.5.sp,
        )
    }
}
