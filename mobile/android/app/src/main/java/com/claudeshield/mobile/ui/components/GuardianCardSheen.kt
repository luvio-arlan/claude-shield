package com.claudeshield.mobile.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * 九品卡面 · 独有光效 (Bespoke Per-Card Light & Particle Sheen).
 * 1:1 port of macOS `GuardianCardSheen.swift`:
 *   壹 烛影摇红  贰 雨丝流光  叁 暗香浮动
 *   肆 云破天光  伍 曜变虹彩  陆 山岚出岫
 *   柒 月涌大江  捌 泥金闪烁  玖 瑞鹤流金
 */
@Composable
fun GuardianCardSheen(
    level: Int,
    nx: Float,
    ny: Float,
    active: Boolean,
    animate: Boolean,
    modifier: Modifier = Modifier,
) {
    var timeSec by remember { mutableDoubleStateOf(0.0) }

    LaunchedEffect(animate, level) {
        if (!animate) return@LaunchedEffect
        var startNanos = 0L
        var lastTickNanos = 0L
        while (true) {
            withFrameNanos { frameNanos ->
                if (startNanos == 0L) {
                    startNanos = frameNanos
                    lastTickNanos = frameNanos
                }
                // Cap sheen refresh around ~30fps to match macOS TimelineView energy profile
                if (frameNanos - lastTickNanos >= 33_000_000L) {
                    lastTickNanos = frameNanos
                    timeSec = ((frameNanos - startNanos) / 1_000_000_000.0) % 3600.0
                }
            }
        }
    }

    Canvas(modifier = modifier.fillMaxSize()) {
        drawGuardianCardSheen(
            level = level,
            nx = nx,
            ny = ny,
            active = active,
            animate = animate,
            t = timeSec,
        )
    }
}

internal fun DrawScope.drawGuardianCardSheen(
    level: Int,
    nx: Float,
    ny: Float,
    active: Boolean,
    animate: Boolean,
    t: Double,
) {
    val k = if (active) 1.0f else 0.44f
    when (level) {
        1 -> drawCandleFlicker(nx, ny, k, animate, t)
        2 -> drawRainSilk(nx, ny, k, active, animate, t)
        3 -> drawDriftingFragrance(nx, ny, k, active, animate, t)
        4 -> drawLightThroughClouds(nx, ny, k)
        5 -> drawYohenIridescence(nx, ny, k, animate, t)
        6 -> drawMountainMist(nx, ny, k, active, animate, t)
        7 -> drawMoonOnRiver(nx, ny, k, animate, t)
        8 -> drawGoldLeafGlint(nx, ny, k, animate, t)
        else -> drawCraneGoldRim(nx, ny, k, animate, t)
    }
}

private fun DrawScope.cursorPoint(nx: Float, ny: Float): Offset =
    Offset(size.width * (0.5f + nx * 0.5f), size.height * (0.5f + ny * 0.5f))

// 壹 烛影摇红 — 暖烛光随手而动、微微摇曳；瓷釉一抹高光反向游走
private fun DrawScope.drawCandleFlicker(nx: Float, ny: Float, k: Float, animate: Boolean, t: Double) {
    val h = size.height
    val c = cursorPoint(nx, ny)
    val flick = if (animate) (0.86 + 0.14 * sin(t * 7.3) * sin(t * 3.1 + 1.2)).toFloat() else 1f
    val r = h * 0.95f * (0.96f + 0.04f * flick)
    drawGlow(c, r, Color(0xFFFFB25C), 0.34f * k * flick)
    drawGlow(c, h * 0.24f, Color(0xFFFFEBB3), 0.30f * k * flick)
    drawEllipseGlow(
        center = Offset(size.width * (0.5f - nx * 0.32f), h * (0.20f - ny * 0.08f)),
        rx = size.width * 0.42f,
        ry = h * 0.12f,
        color = Color.White,
        opacity = 0.55f * k,
    )
}

// 贰 雨丝流光 — 44 根斜雨被光晕照亮；远处一层冷月光
private fun DrawScope.drawRainSilk(nx: Float, ny: Float, k: Float, active: Boolean, animate: Boolean, t: Double) {
    val w = size.width
    val h = size.height
    val c = cursorPoint(nx, ny)
    drawGlow(c, h * 0.85f, Color(0xFFB8D6F5), 0.18f * k, blendMode = BlendMode.Plus)
    if (!active && !animate) return
    val rng = GuardianSeededRng(22)
    val sigma = h * 0.42f
    val rainWeight = if (active) 1f else 0.55f
    val dxDrop = 4.dp.toPx()
    val dyDrop = 13.dp.toPx()
    val strokeW = 0.85.dp.toPx()
    repeat(44) {
        val x0 = w * (rng.next() * 1.2f - 0.05f)
        val speed = 0.55f + rng.next() * 0.5f
        val y0 = rng.next()
        val phase = ((y0 + t * speed * 0.9) % 1.0).toFloat()
        val y = phase * (h + 24f) - 12f
        val x = x0 - (y / max(1f, h)) * 18.dp.toPx()
        val dx = x - c.x
        val dy = y - c.y
        val d2 = dx * dx + dy * dy
        val lit = (0.06f + 0.55f * exp((-d2 / (2.0 * sigma * sigma))).toFloat()) * rainWeight
        drawLine(
            color = Color(0xFFDBEDFF).copy(alpha = lit.coerceIn(0f, 1f)),
            start = Offset(x, y),
            end = Offset(x - dxDrop, y + dyDrop),
            strokeWidth = strokeW,
            blendMode = BlendMode.Plus,
        )
    }
}

// 叁 暗香浮动 — 月华随手，8 片梅瓣悠悠飘落
private fun DrawScope.drawDriftingFragrance(nx: Float, ny: Float, k: Float, active: Boolean, animate: Boolean, t: Double) {
    val w = size.width
    val h = size.height
    val c = cursorPoint(nx, ny)
    drawGlow(c, h * 0.75f, Color(0xFFFFF7E6), 0.50f * k)
    drawGlow(c, h * 0.40f, Color(0xFFFAB8BD), 0.14f * k)
    if (!active && !animate) return
    val rng = GuardianSeededRng(33)
    val petalWeight = if (active) 1f else 0.55f
    val petalW = 5.2.dp.toPx()
    val petalH = 3.0.dp.toPx()
    for (i in 0 until 8) {
        val x0 = 0.40f + rng.next() * 0.60f
        val speed = 0.05f + rng.next() * 0.05f
        val phase = ((rng.next() + t * speed) % 1.0).toFloat()
        val y = phase * (h * 1.1f) - h * 0.05f
        val x = w * x0 - phase * w * 0.18f + sin(t * 1.3 + i).toFloat() * 6.dp.toPx()
        val fade = sin(phase * PI).toFloat().coerceIn(0f, 1f) * petalWeight
        val color = (if (i % 3 == 0) Color.White else Color(0xFFDB4252)).copy(alpha = 0.85f * fade)
        translate(left = x, top = y) {
            rotate(degrees = ((t * 1.6 + i) * 180.0 / PI).toFloat(), pivot = Offset.Zero) {
                drawOval(
                    color = color,
                    topLeft = Offset(-petalW / 2f, -petalH / 2f),
                    size = Size(petalW, petalH),
                )
            }
        }
    }
}

// 肆 云破天光 — 一束天光斜照，冰裂开片在光下逐条亮起
private fun DrawScope.drawLightThroughClouds(nx: Float, ny: Float, k: Float) {
    val w = size.width
    val h = size.height
    val c = cursorPoint(nx, ny)
    translate(left = w * (0.5f + nx * 0.42f), top = h * 0.5f) {
        rotate(degrees = -24f, pivot = Offset.Zero) {
            drawRect(
                brush = Brush.horizontalGradient(
                    colors = listOf(Color.Transparent, Color.White.copy(alpha = 0.42f * k), Color.Transparent),
                    startX = -w * 0.16f,
                    endX = w * 0.16f,
                ),
                topLeft = Offset(-w * 0.16f, -h * 1.2f),
                size = Size(w * 0.32f, h * 2.4f),
            )
        }
    }
    val shineBrush = Brush.radialGradient(
        colors = listOf(
            Color.White.copy(alpha = 0.95f * k),
            Color.White.copy(alpha = 0.25f * k),
            Color.Transparent,
        ),
        center = c,
        radius = h * 0.55f,
    )
    for (crack in GuardianSheenGeometry.ruCracks(w, h, density)) {
        drawPath(
            path = crack.path,
            brush = shineBrush,
            style = Stroke(width = (if (crack.gold) 1.0f else 0.8f).dp.toPx()),
        )
    }
}

// 伍 曜变虹彩 — 盏心蓝紫虹光随角度流转，星斑逐一亮起
private fun DrawScope.drawYohenIridescence(nx: Float, ny: Float, k: Float, animate: Boolean, t: Double) {
    val w = size.width
    val h = size.height
    val (bowlCenter, bowlRadius) = GuardianSheenGeometry.yohenBowl(w, h)
    val c = cursorPoint(nx, ny)

    val bowlClip = Path().apply {
        addOval(
            Rect(
                left = bowlCenter.x - bowlRadius,
                top = bowlCenter.y - bowlRadius,
                right = bowlCenter.x + bowlRadius,
                bottom = bowlCenter.y + bowlRadius,
            ),
        )
    }
    val spinDeg = ((nx * 2.4 + (if (animate) t * 0.35 else 0.0)) * 180.0 / PI).toFloat()
    clipPath(bowlClip) {
        rotate(degrees = spinDeg, pivot = bowlCenter) {
            drawRect(
                brush = Brush.sweepGradient(
                    colors = listOf(
                        Color(0xFF338CFF).copy(alpha = 0.22f * k),
                        Color(0xFF945CFF).copy(alpha = 0.22f * k),
                        Color(0xFF29DBD6).copy(alpha = 0.22f * k),
                        Color(0xFFF5CC66).copy(alpha = 0.22f * k),
                        Color(0xFF338CFF).copy(alpha = 0.22f * k),
                    ),
                    center = bowlCenter,
                ),
                blendMode = BlendMode.Plus,
            )
        }
    }

    drawGlow(c, bowlRadius * 0.9f, Color(0xFF66B3FF), 0.14f * k, blendMode = BlendMode.Plus)
    val sigma = h * 0.30f
    GuardianSheenGeometry.yohenSpots(w, h, density).forEachIndexed { i, spot ->
        val dx = spot.center.x - c.x
        val dy = spot.center.y - c.y
        val d2 = dx * dx + dy * dy
        val twinkle = if (animate) (0.7 + 0.3 * sin(t * 2.6 + i * 1.9)).toFloat() else 1f
        val a = k * twinkle * exp((-d2 / (2.0 * sigma * sigma))).toFloat()
        drawGlow(spot.center, spot.radius * 1.5f, Color(0xFF8CD9FF), 0.75f * a, blendMode = BlendMode.Plus)
    }
}

// 陆 山岚出岫 — 两层云气横移，飞瀑一点水光自上而下
private fun DrawScope.drawMountainMist(nx: Float, ny: Float, k: Float, active: Boolean, animate: Boolean, t: Double) {
    val w = size.width
    val h = size.height
    val c = cursorPoint(nx, ny)
    drawGlow(c, h * 0.8f, Color(0xFFFFE0A8), 0.16f * k)
    val drift = if (animate) ((t % 40.0) / 40.0).toFloat() else 0f
    val bands = listOf(Triple(0.50f, 0.10f, 0.13f), Triple(0.70f, 0.18f, 0.18f))
    for ((yFrac, rate, alpha) in bands) {
        val x = w * (0.5f + nx * rate) + (drift - 0.5f) * w * rate * 2f
        drawEllipseGlow(
            center = Offset(x, h * yFrac),
            rx = w * 0.55f,
            ry = h * 0.07f,
            color = Color(0xFFFAF0D6),
            opacity = 0.04f + alpha * k,
        )
    }
    if (!active && !animate) return
    val fall = ((t * 0.45) % 1.0).toFloat()
    val glint = Offset(w * 0.861f, h * (0.38f + 0.26f * fall))
    val glintAlpha = (if (active) 0.9f else 0.5f) * sin(fall * PI).toFloat().coerceIn(0f, 1f)
    drawGlow(glint, 5.5.dp.toPx(), Color.White, glintAlpha, blendMode = BlendMode.Plus)
}

// 柒 月涌大江 — 明月生辉，26 道江心碎金粼粼闪动
private fun DrawScope.drawMoonOnRiver(nx: Float, ny: Float, k: Float, animate: Boolean, t: Double) {
    val w = size.width
    val h = size.height
    drawGlow(Offset(w * 0.74f, h * 0.21f), h * 0.40f, Color(0xFFFFE6B3), 0.22f * k, blendMode = BlendMode.Plus)
    val col = w * (0.74f + nx * 0.09f)
    val rng = GuardianSeededRng(77)
    val lineH = 1.dp.toPx()
    for (i in 0 until 26) {
        val y = h * (0.62f + rng.next() * 0.36f)
        val spread = (y / max(1f, h) - 0.6f) * w * 0.10f
        val x = col + (rng.next() - 0.5f) * spread * 2f
        val shimmer = if (animate) abs(sin(t * 3.2 + i * 1.7)).toFloat() else 0.6f
        val len = (3f + rng.next() * 6f).dp.toPx()
        drawRect(
            color = Color(0xFFFFE69E).copy(alpha = (0.75f * k * shimmer).coerceIn(0f, 1f)),
            topLeft = Offset(x - len / 2f, y),
            size = Size(len, lineH),
            blendMode = BlendMode.Plus,
        )
    }
    drawGlow(cursorPoint(nx, ny), h * 0.5f, Color(0xFFB3C7FF), 0.08f * k, blendMode = BlendMode.Plus)
}

// 捌 泥金闪烁 — 一道金色斜光扫过青绿，34 点四角星泥金逐点闪耀
private fun DrawScope.drawGoldLeafGlint(nx: Float, ny: Float, k: Float, animate: Boolean, t: Double) {
    val w = size.width
    val h = size.height
    val c = cursorPoint(nx, ny)
    translate(left = w * (0.5f + nx * 0.45f), top = h * 0.5f) {
        rotate(degrees = 28f, pivot = Offset.Zero) {
            drawRect(
                brush = Brush.horizontalGradient(
                    colors = listOf(Color.Transparent, Color(0xFFFFD67A).copy(alpha = 0.18f * k), Color.Transparent),
                    startX = -w * 0.10f,
                    endX = w * 0.10f,
                ),
                topLeft = Offset(-w * 0.10f, -h * 1.2f),
                size = Size(w * 0.20f, h * 2.4f),
                blendMode = BlendMode.Plus,
            )
        }
    }
    val sigma = h * 0.30f
    GuardianSheenGeometry.goldFlecks(w, h).forEachIndexed { i, p ->
        val dx = p.x - c.x
        val dy = p.y - c.y
        val d2 = dx * dx + dy * dy
        val twinkle = if (animate) (0.55 + 0.45 * sin(t * 4.0 + i * 2.3)).toFloat() else 0.8f
        val a = k * twinkle * exp((-d2 / (2.0 * sigma * sigma))).toFloat()
        if (a > 0.04f) {
            drawSparkle(p, (1.6f + 2.2f * a).dp.toPx(), Color(0xFFFFE08F), a.coerceIn(0f, 1f))
        }
    }
}

// 玖 瑞鹤流金 — 泥金边框一道金光随角度绕行，天光自云端洒落
private fun DrawScope.drawCraneGoldRim(nx: Float, ny: Float, k: Float, animate: Boolean, t: Double) {
    val w = size.width
    val h = size.height
    val c = cursorPoint(nx, ny)
    drawGlow(c, h * 0.9f, Color(0xFFFFDB8F), 0.18f * k, blendMode = BlendMode.Plus)
    val baseAngle = atan2(ny.toDouble(), (if (nx == 0f && ny == 0f) 1f else nx).toDouble())
    val angleDeg = ((baseAngle + (if (animate) t * 0.25 else 0.0)) * 180.0 / PI).toFloat()
    val inset = 5.dp.toPx()
    val corner = 14.dp.toPx()
    val gold = Color(0xFFFFE08F)
    val phase = (((angleDeg % 360f) + 360f) % 360f) / 360f
    fun glintAlpha(u: Float, peak: Float, peakAlpha: Float): Float {
        var d = u - peak
        if (d > 0.5f) d -= 1f
        if (d < -0.5f) d += 1f
        val span = if (d >= 0f) 0.13f else 0.09f
        val norm = abs(d) / span
        return if (norm >= 1f) 0f else peakAlpha * (1f - norm) * (1f - norm)
    }
    val steps = 32
    val p1 = (phase + 0.09f) % 1f
    val p2 = (phase + 0.59f) % 1f
    val colorStops = Array(steps + 1) { idx ->
        val u = idx.toFloat() / steps.toFloat()
        val a = (glintAlpha(u, p1, 1.0f * k) + glintAlpha(u, p2, 0.65f * k)).coerceIn(0f, 1f)
        u to gold.copy(alpha = a)
    }
    val rimBrush = Brush.sweepGradient(
        *colorStops,
        center = Offset(w / 2f, h / 2f),
    )
    drawRoundRect(
        brush = rimBrush,
        topLeft = Offset(inset, inset),
        size = Size(w - inset * 2f, h - inset * 2f),
        cornerRadius = CornerRadius(corner, corner),
        style = Stroke(width = 2.6.dp.toPx()),
        blendMode = BlendMode.Plus,
    )
}

private fun DrawScope.drawGlow(
    center: Offset,
    radius: Float,
    color: Color,
    opacity: Float,
    blendMode: BlendMode = BlendMode.SrcOver,
) {
    val safeOpacity = opacity.coerceIn(0f, 1f)
    if (safeOpacity <= 0.001f || radius <= 0.5f) return
    drawCircle(
        brush = Brush.radialGradient(
            colors = listOf(
                color.copy(alpha = safeOpacity),
                color.copy(alpha = safeOpacity * 0.35f),
                Color.Transparent,
            ),
            center = center,
            radius = radius,
        ),
        radius = radius,
        center = center,
        blendMode = blendMode,
    )
}

private fun DrawScope.drawEllipseGlow(
    center: Offset,
    rx: Float,
    ry: Float,
    color: Color,
    opacity: Float,
) {
    val safeRx = max(1f, rx)
    translate(left = center.x, top = center.y) {
        scale(scaleX = 1f, scaleY = ry / safeRx, pivot = Offset.Zero) {
            drawGlow(Offset.Zero, safeRx, color, opacity)
        }
    }
}

private fun DrawScope.drawSparkle(p: Offset, r: Float, color: Color, opacity: Float) {
    val star = Path().apply {
        moveTo(p.x, p.y - r * 2f)
        quadraticTo(p.x, p.y, p.x + r * 2f, p.y)
        quadraticTo(p.x, p.y, p.x, p.y + r * 2f)
        quadraticTo(p.x, p.y, p.x - r * 2f, p.y)
        quadraticTo(p.x, p.y, p.x, p.y - r * 2f)
        close()
    }
    drawPath(star, color = color.copy(alpha = opacity), blendMode = BlendMode.Plus)
}

internal object GuardianSheenGeometry {
    data class Crack(val path: Path, val gold: Boolean)
    data class Spot(val center: Offset, val radius: Float, val hue: Int)

    fun ruCracks(w: Float, h: Float, density: Float): List<Crack> {
        val rng = GuardianSeededRng(4)
        val out = ArrayList<Crack>(28)
        for (i in 0 until 28) {
            val p = Path()
            var px = w * rng.next()
            var py = h * rng.next()
            p.moveTo(px, py)
            var ang = rng.next() * 2.0 * PI
            repeat(3 + i % 3) {
                ang += (rng.next() - 0.5f) * 1.6
                val len = (9f + rng.next() * 20f) * density
                px += cos(ang).toFloat() * len
                py += sin(ang).toFloat() * len
                p.lineTo(px, py)
            }
            out.add(Crack(p, gold = i % 4 == 0))
        }
        return out
    }

    fun yohenBowl(w: Float, h: Float): Pair<Offset, Float> =
        Offset(w * 0.76f, h * 0.54f) to (h * 0.62f)

    fun yohenSpots(w: Float, h: Float, density: Float): List<Spot> {
        val (center, radius) = yohenBowl(w, h)
        val rng = GuardianSeededRng(55)
        return List(24) { i ->
            val a = rng.next() * 2.0 * PI
            val d = radius * 0.78f * sqrt(rng.next())
            val sc = Offset(center.x + cos(a).toFloat() * d, center.y + sin(a).toFloat() * d)
            Spot(sc, (3.0f + rng.next() * 5.5f) * density, i % 4)
        }
    }

    fun goldFlecks(w: Float, h: Float): List<Offset> {
        val rng = GuardianSeededRng(8)
        return List(34) {
            Offset(w * (0.40f + rng.next() * 0.60f), h * (0.16f + rng.next() * 0.66f))
        }
    }
}
