package com.claudeshield.mobile.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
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
fun ShieldCard(
    modifier: Modifier = Modifier,
    containerColor: Color? = null,
    borderColor: Color? = null,
    padding: Dp = 16.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalShieldPalette.current
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(ShieldRadius.card),
        color = containerColor ?: palette.cardSurface,
        border = BorderStroke(1.dp, borderColor ?: palette.cardBorder),
        shadowElevation = if (palette.isDark) 0.dp else 1.dp,
    ) {
        Column(
            modifier = Modifier.padding(padding),
            content = content,
        )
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
        ChipTone.ACCENT -> Triple(
            palette.claudeTerracotta.copy(alpha = 0.14f),
            palette.claudeTerracotta,
            palette.claudeTerracotta.copy(alpha = 0.30f),
        )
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
        )
    }
}

@Composable
fun RiskGradeBadge(
    grade: String,
    modifier: Modifier = Modifier,
    size: Dp = 44.dp,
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
            .clip(RoundedCornerShape(12.dp))
            .background(bg)
            .border(1.2.dp, border, RoundedCornerShape(12.dp)),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = grade.ifBlank { "?" },
            color = fg,
            fontSize = (size.value * 0.48f).sp,
            fontWeight = FontWeight.ExtraBold,
            fontFamily = FontFamily.Monospace,
        )
    }
}

@Composable
fun PurityScoreRing(
    score: Int,
    grade: String,
    modifier: Modifier = Modifier,
    diameter: Dp = 86.dp,
) {
    val palette = LocalShieldPalette.current
    val tone = RiskScale.toneForGrade(grade)
    val ringColor = when (tone) {
        RiskTone.GOOD -> palette.safeJade
        RiskTone.WARN -> palette.warnAmber
        RiskTone.DANGER -> palette.dangerCrimson
        RiskTone.UNKNOWN -> palette.subtleLabelColor
    }
    val trackColor = palette.recessedTray
    val sweep = if (grade == "?") 0f else (score.coerceIn(0, 100) / 100f) * 360f

    Box(
        modifier = modifier.size(diameter),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.size(diameter)) {
            val strokePx = 7.dp.toPx()
            val inset = strokePx / 2f
            val arcSize = Size(size.width - strokePx, size.height - strokePx)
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
                text = if (grade == "?") "--" else score.toString(),
                color = palette.inkPrimary,
                fontSize = 22.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
            )
            Text(
                text = "${grade.ifBlank { "?" }} 级",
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
    size: Dp = 32.dp,
    accentColor: Color? = null,
) {
    val palette = LocalShieldPalette.current
    val outer = accentColor ?: palette.claudeTerracotta
    val checkColor = palette.safeJade
    val innerBg = if (palette.isDark) Color(0xFF181715) else Color(0xFF202226)

    Canvas(modifier = modifier.size(size)) {
        val w = this.size.width
        val h = this.size.height
        val outerPath = Path().apply {
            moveTo(w * 0.50f, h * 0.08f)
            lineTo(w * 0.86f, h * 0.22f)
            lineTo(w * 0.86f, h * 0.52f)
            cubicTo(w * 0.86f, h * 0.74f, w * 0.69f, h * 0.88f, w * 0.50f, h * 0.94f)
            cubicTo(w * 0.31f, h * 0.88f, w * 0.14f, h * 0.74f, w * 0.14f, h * 0.52f)
            lineTo(w * 0.14f, h * 0.22f)
            close()
        }
        drawPath(path = outerPath, color = outer)

        val innerPath = Path().apply {
            moveTo(w * 0.50f, h * 0.17f)
            lineTo(w * 0.78f, h * 0.28f)
            lineTo(w * 0.78f, h * 0.51f)
            cubicTo(w * 0.78f, h * 0.69f, w * 0.65f, h * 0.80f, w * 0.50f, h * 0.85f)
            cubicTo(w * 0.35f, h * 0.80f, w * 0.22f, h * 0.69f, w * 0.22f, h * 0.51f)
            lineTo(w * 0.22f, h * 0.28f)
            close()
        }
        drawPath(path = innerPath, color = innerBg)

        val checkPath = Path().apply {
            moveTo(w * 0.36f, h * 0.53f)
            lineTo(w * 0.46f, h * 0.63f)
            lineTo(w * 0.65f, h * 0.42f)
        }
        drawPath(
            path = checkPath,
            color = checkColor,
            style = Stroke(
                width = w * 0.085f,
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
            .padding(horizontal = 12.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Icon(
            imageVector = Icons.Rounded.Info,
            contentDescription = null,
            tint = palette.subtleLabelColor,
            modifier = Modifier
                .padding(top = 1.dp)
                .size(16.dp),
        )
        Text(
            text = text,
            color = palette.labelColor,
            fontSize = 12.sp,
            lineHeight = 17.sp,
        )
    }
}
