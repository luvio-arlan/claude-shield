package com.claudeshield.mobile.ui.components

import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * 九品宋韵矢量卡面场景（LV.1–LV.9）— 1:1 复刻 macOS `ClawdGuardianArtwork.swift` & `ClawdGuardianArtworkScenes.swift`。
 */
fun DrawScope.drawGuardianSceneArtwork(level: Int) {
    when (level) {
        1 -> drawDingWhitePorcelain()
        2 -> drawMiMountainsInRain()
        3 -> drawGushanPlumShadow()
        4 -> drawRuCeladonSky()
        5 -> drawJianYohenBowl()
        6 -> drawTravelersAmidStreams()
        7 -> drawRedCliffMoonNight()
        8 -> drawThousandLiBlueGreen()
        else -> drawAuspiciousCranes()
    }
}

private fun DrawScope.drawDingWhitePorcelain() {
    val w = size.width
    val h = size.height
    val glow = Offset(w * 0.78f, h * 0.54f)
    drawCircle(
        brush = Brush.radialGradient(
            colors = listOf(
                Color(0xFFFFC77A).copy(alpha = 0.34f),
                Color(0xFFFADBA8).copy(alpha = 0.12f),
                Color.Transparent,
            ),
            center = glow,
            radius = h * 0.54f,
        ),
        radius = h * 0.54f,
        center = glow,
    )
    // 刻花莲瓣
    val base = Offset(w * 0.80f, h * 1.08f)
    val incise = Color(0xFF9E8561).copy(alpha = 0.18f)
    for (i in 0 until 9) {
        val a = (-150.0 + i * 15.0) * PI / 180.0
        val len = h * (0.78f + 0.10f * (i % 2))
        val tip = Offset(base.x + cos(a).toFloat() * len, base.y + sin(a).toFloat() * len)
        val side = 0.20
        val p = Path().apply {
            moveTo(base.x, base.y)
            quadraticTo(
                base.x + cos(a - side).toFloat() * len * 0.7f,
                base.y + sin(a - side).toFloat() * len * 0.7f,
                tip.x,
                tip.y,
            )
            quadraticTo(
                base.x + cos(a + side).toFloat() * len * 0.7f,
                base.y + sin(a + side).toFloat() * len * 0.7f,
                base.x,
                base.y,
            )
        }
        drawPath(p, color = incise, style = Stroke(width = 1.dp.toPx()))
    }
    strokeSilk(-0.02f, 0.80f, 0.16f, 0.72f, 0.30f, 0.90f, 0.48f, 0.80f, incise, 1.dp.toPx())
    strokeSilk(-0.02f, 0.88f, 0.18f, 0.80f, 0.32f, 0.98f, 0.52f, 0.88f, incise.copy(alpha = 0.75f), 0.9.dp.toPx())

    // 金扣芒口双线
    val rimInset = 5.dp.toPx()
    drawRoundRect(
        color = Color(0xFFB88A4D).copy(alpha = 0.42f),
        topLeft = Offset(rimInset, rimInset),
        size = Size(w - rimInset * 2, h - rimInset * 2),
        cornerRadius = CornerRadius(14.dp.toPx()),
        style = Stroke(width = 1.2.dp.toPx()),
    )
    val innerInset = 8.dp.toPx()
    drawRoundRect(
        color = Color(0xFFB88A4D).copy(alpha = 0.15f),
        topLeft = Offset(innerInset, innerInset),
        size = Size(w - innerInset * 2, h - innerInset * 2),
        cornerRadius = CornerRadius(12.dp.toPx()),
        style = Stroke(width = 0.7.dp.toPx()),
    )
}

private fun DrawScope.drawMiMountainsInRain() {
    val w = size.width
    val h = size.height
    fillBumps(
        baseY = 0.70f,
        bumps = listOf(Triple(0.08f, 0.30f, 0.30f), Triple(0.34f, 0.34f, 0.40f), Triple(0.62f, 0.30f, 0.46f), Triple(0.88f, 0.34f, 0.36f)),
        color = Color(0xFF8C9EA8).copy(alpha = 0.18f),
    )
    drawRect(
        brush = Brush.verticalGradient(
            listOf(Color.Transparent, Color.White.copy(alpha = 0.08f), Color.Transparent),
            startY = h * 0.50f,
            endY = h * 0.72f,
        ),
        topLeft = Offset(0f, h * 0.50f),
        size = Size(w, h * 0.22f),
    )
    val near = listOf(Triple(0.20f, 0.40f, 0.24f), Triple(0.52f, 0.32f, 0.32f), Triple(0.80f, 0.40f, 0.40f), Triple(1.04f, 0.30f, 0.28f))
    fillBumps(baseY = 1.02f, bumps = near, color = Color(0xFF0D0F14).copy(alpha = 0.56f))

    val rng = GuardianSeededRng(2)
    near.forEach { (cx, bw, bh) ->
        repeat(24) {
            val t = rng.next() * 2f - 1f
            val x = w * (cx + t * bw * 0.42f)
            val ridge = h * (1.02f - bh * sqrt(max(0f, 1f - t * t)))
            val y = ridge + h * rng.next() * 0.14f
            drawOval(
                color = Color.Black.copy(alpha = 0.22f + 0.25f * rng.next()),
                topLeft = Offset(x - 2.4.dp.toPx(), y - 1.dp.toPx()),
                size = Size(4.8.dp.toPx(), 2.dp.toPx()),
            )
        }
    }
    repeat(42) {
        val x = w * (rng.next() * 1.2f - 0.1f)
        val y = h * rng.next()
        drawLine(
            color = Color.White.copy(alpha = 0.06f + 0.08f * rng.next()),
            start = Offset(x, y),
            end = Offset(x - 3.5.dp.toPx(), y + 11.dp.toPx()),
            strokeWidth = 0.7.dp.toPx(),
        )
    }
}

private fun DrawScope.drawGushanPlumShadow() {
    val w = size.width
    val h = size.height
    var y = 2.dp.toPx()
    val step = 3.5.dp.toPx()
    while (y < h) {
        drawRect(Color(0xFF80613D).copy(alpha = 0.035f), Offset(0f, y), Size(w, 0.6.dp.toPx()))
        y += step
    }
    drawCircle(Color.White.copy(alpha = 0.56f), radius = h * 0.12f, center = Offset(w * 0.66f, h * 0.20f))
    val ink = Color(0xFF332924)
    strokeSilk(1.03f, 0.30f, 0.88f, 0.22f, 0.74f, 0.40f, 0.56f, 0.34f, ink.copy(alpha = 0.72f), 3.2.dp.toPx())
    strokeSilk(0.76f, 0.32f, 0.73f, 0.24f, 0.70f, 0.20f, 0.68f, 0.14f, ink.copy(alpha = 0.62f), 1.6.dp.toPx())
    strokeSilk(0.92f, 0.25f, 0.94f, 0.36f, 0.97f, 0.44f, 1.00f, 0.50f, ink.copy(alpha = 0.58f), 1.4.dp.toPx())
    strokeSilk(0.60f, 0.35f, 0.56f, 0.40f, 0.53f, 0.42f, 0.50f, 0.46f, ink.copy(alpha = 0.50f), 1.0.dp.toPx())
    val reds = listOf(0.66f to 0.33f, 0.68f to 0.15f, 0.84f to 0.27f, 0.95f to 0.38f, 0.51f to 0.45f, 0.98f to 0.48f)
    reds.forEachIndexed { idx, (px, py) ->
        drawPlumBlossom(Offset(w * px, h * py), (if (idx % 2 == 0) 3.2f else 2.5f).dp.toPx(), Color(0xFFCC2E3D).copy(alpha = 0.88f), null)
    }
    listOf(0.73f to 0.36f, 0.71f to 0.22f, 0.92f to 0.29f).forEach { (px, py) ->
        drawPlumBlossom(Offset(w * px, h * py), 2.7.dp.toPx(), Color.White.copy(alpha = 0.92f), ink.copy(alpha = 0.42f))
    }
    strokeSilk(0.40f, 0.78f, 0.58f, 0.76f, 0.78f, 0.80f, 1.02f, 0.77f, ink.copy(alpha = 0.10f), 0.9.dp.toPx())
    strokeSilk(0.52f, 0.83f, 0.66f, 0.82f, 0.84f, 0.85f, 1.02f, 0.83f, ink.copy(alpha = 0.07f), 0.8.dp.toPx())
}

private fun DrawScope.drawRuCeladonSky() {
    val w = size.width
    val h = size.height
    val light = Offset(w * 0.84f, h * 0.06f)
    drawCircle(
        brush = Brush.radialGradient(
            listOf(Color.White.copy(alpha = 0.62f), Color.White.copy(alpha = 0.18f), Color.Transparent),
            center = light,
            radius = h * 0.74f,
        ),
        radius = h * 0.74f,
        center = light,
    )
    val rng = GuardianSeededRng(4)
    for (i in 0 until 28) {
        val p = Path()
        var px = w * rng.next()
        var py = h * rng.next()
        p.moveTo(px, py)
        var ang = rng.next() * 2.0 * PI
        repeat(3 + i % 3) {
            ang += (rng.next() - 0.5f) * 1.6
            val len = (9f + rng.next() * 20f).dp.toPx()
            px += cos(ang).toFloat() * len
            py += sin(ang).toFloat() * len
            p.lineTo(px, py)
        }
        val gold = i % 4 == 0
        drawPath(
            path = p,
            color = if (gold) Color(0xFF9E8A5C).copy(alpha = 0.24f) else Color(0xFF3D666B).copy(alpha = 0.14f),
            style = Stroke(width = (if (gold) 0.9f else 0.6f).dp.toPx()),
        )
    }
    drawRect(
        brush = Brush.verticalGradient(listOf(Color.Transparent, Color(0xFF336166).copy(alpha = 0.11f)), startY = h * 0.62f, endY = h),
        topLeft = Offset(0f, h * 0.62f),
        size = Size(w, h * 0.38f),
    )
}

private fun DrawScope.drawJianYohenBowl() {
    val w = size.width
    val h = size.height
    val c = Offset(w * 0.76f, h * 0.54f)
    val r = h * 0.62f
    drawCircle(
        brush = Brush.radialGradient(listOf(Color(0xFF0F1424), Color(0xFF08080D)), center = c, radius = r),
        radius = r,
        center = c,
    )
    drawCircle(color = Color(0xFF85572E).copy(alpha = 0.45f), radius = r, center = c, style = Stroke(width = 2.2.dp.toPx()))

    val rng = GuardianSeededRng(5)
    repeat(64) {
        val a = rng.next() * 2.0 * PI
        val r0 = r * (0.55f + rng.next() * 0.25f)
        drawLine(
            color = Color(0xFFA87542).copy(alpha = 0.11f),
            start = Offset(c.x + cos(a).toFloat() * r0, c.y + sin(a).toFloat() * r0),
            end = Offset(c.x + cos(a).toFloat() * (r - 2f), c.y + sin(a).toFloat() * (r - 2f)),
            strokeWidth = 0.7.dp.toPx(),
        )
    }
    val halos = listOf(Color(0xFF4DB3FF), Color(0xFF9E75FA), Color(0xFF42E0DB), Color(0xFF7094FF))
    val spotRng = GuardianSeededRng(55)
    for (i in 0 until 24) {
        val a = spotRng.next() * 2.0 * PI
        val d = r * 0.78f * sqrt(spotRng.next())
        val sc = Offset(c.x + cos(a).toFloat() * d, c.y + sin(a).toFloat() * d)
        val sr = (3.0f + spotRng.next() * 5.5f).dp.toPx()
        drawCircle(
            brush = Brush.radialGradient(
                listOf(halos[i % halos.size].copy(alpha = 0.58f), halos[(i + 1) % halos.size].copy(alpha = 0.18f), Color.Transparent),
                center = sc,
                radius = sr,
            ),
            radius = sr,
            center = sc,
        )
        drawOval(
            color = Color.Black.copy(alpha = 0.75f),
            topLeft = Offset(sc.x - sr * 0.38f, sc.y - sr * 0.30f),
            size = Size(sr * 0.76f, sr * 0.60f),
        )
    }
    listOf(0.10f to 0.20f, 0.22f to 0.12f, 0.34f to 0.24f, 0.46f to 0.10f).forEachIndexed { i, (sx, sy) ->
        drawCircle(Color(0xFF99CCFF).copy(alpha = 0.52f), radius = (if (i % 2 == 0) 1.5f else 1.0f).dp.toPx(), center = Offset(w * sx, h * sy))
    }
}

private fun DrawScope.drawTravelersAmidStreams() {
    val w = size.width
    val h = size.height
    val peak = Path().apply {
        moveTo(w * 0.36f, h + 4f)
        cubicTo(w * 0.46f, h * 0.72f, w * 0.50f, h * 0.28f, w * 0.60f, h * 0.26f)
        cubicTo(w * 0.70f, h * 0.19f, w * 0.83f, h * 0.20f, w * 0.92f, h * 0.30f)
        cubicTo(w * 0.98f, h * 0.26f, w * 0.98f, h * 0.44f, w + 4f, h * 0.60f)
        lineTo(w + 4f, h + 4f)
        close()
    }
    drawPath(
        peak,
        brush = Brush.verticalGradient(
            listOf(Color(0xFF211A12).copy(alpha = 0.92f), Color(0xFF33261A).copy(alpha = 0.72f)),
            startY = h * 0.1f,
            endY = h,
        ),
    )
    val rng = GuardianSeededRng(6)
    repeat(120) {
        val px = w * (0.45f + rng.next() * 0.52f)
        val py = h * (0.28f + rng.next() * 0.68f)
        val r = (0.6f + rng.next() * 0.6f).dp.toPx()
        drawOval(
            color = Color(0xFF9E8057).copy(alpha = 0.16f + 0.16f * rng.next()),
            topLeft = Offset(px - r, py - r * 1.3f),
            size = Size(r * 2f, r * 2.6f),
        )
    }
    for (i in 0 until 20) {
        val t = i / 19f
        val x = w * (0.56f + t * 0.36f)
        val y = h * (0.27f - 0.05f * sin(t * PI).toFloat()) + rng.next() * 3.dp.toPx()
        drawOval(Color.Black.copy(alpha = 0.55f), Offset(x - 1.6.dp.toPx(), y - 2.4.dp.toPx()), Size(3.2.dp.toPx(), 3.6.dp.toPx()))
    }
    strokeSilk(0.86f, 0.38f, 0.865f, 0.44f, 0.858f, 0.54f, 0.862f, 0.64f, Color.White.copy(alpha = 0.44f), 1.4.dp.toPx())
    drawRect(
        brush = Brush.verticalGradient(listOf(Color.Transparent, Color(0xFFF2E0B8).copy(alpha = 0.14f), Color.Transparent), startY = h * 0.62f, endY = h * 0.78f),
        topLeft = Offset(0f, h * 0.62f),
        size = Size(w, h * 0.16f),
    )
}

private fun DrawScope.drawRedCliffMoonNight() {
    val w = size.width
    val h = size.height
    val moon = Offset(w * 0.74f, h * 0.21f)
    val mr = h * 0.095f
    drawCircle(
        brush = Brush.radialGradient(listOf(Color(0xFFFFEBBD).copy(alpha = 0.26f), Color.Transparent), center = moon, radius = h * 0.36f),
        radius = h * 0.36f,
        center = moon,
    )
    drawCircle(Color(0xFFFCF2D4).copy(alpha = 0.94f), radius = mr, center = moon)

    val cliff = Path().apply {
        moveTo(w * 0.86f, h + 4f)
        listOf(0.87f to 0.62f, 0.90f to 0.50f, 0.93f to 0.54f, 0.95f to 0.36f, 0.98f to 0.40f, 1.02f to 0.26f).forEach { (cx, cy) ->
            lineTo(w * cx, h * cy)
        }
        lineTo(w + 4f, h + 4f)
        close()
    }
    drawPath(cliff, brush = Brush.verticalGradient(listOf(Color(0xFF9E2E21), Color(0xFF471212)), startY = h * 0.3f, endY = h))
    drawPath(cliff, color = Color(0xFFF2734D).copy(alpha = 0.35f), style = Stroke(width = 0.8.dp.toPx()))

    val rng = GuardianSeededRng(7)
    for (i in 0 until 9) {
        val y = h * (0.64f + i * 0.035f)
        val half = (8f - i * 0.5f).dp.toPx() * (0.6f + rng.next() * 0.6f)
        drawRect(Color(0xFFFFE099).copy(alpha = 0.34f), Offset(moon.x - half, y), Size(half * 2f, 1.dp.toPx()))
    }
    for (row in 0 until 5) {
        val y0 = h * (0.66f + row * 0.075f)
        val p = Path().apply {
            moveTo(-4f, y0)
            var x = -4f
            while (x < w * 0.88f) {
                val seg = (16f + row * 2f).dp.toPx()
                quadraticTo(x + seg * 0.5f, y0 - 4.dp.toPx(), x + seg, y0)
                x += seg
            }
        }
        drawPath(p, color = Color(0xFFCCDBF5).copy(alpha = 0.10f + row * 0.03f), style = Stroke(width = 0.7.dp.toPx()))
    }
    val b = Offset(w * 0.56f, h * 0.70f)
    val hull = Path().apply {
        moveTo(b.x - 11.dp.toPx(), b.y)
        quadraticTo(b.x, b.y + 5.dp.toPx(), b.x + 11.dp.toPx(), b.y - 1.dp.toPx())
        close()
    }
    drawPath(hull, Color.Black.copy(alpha = 0.72f))
    drawRect(Color.Black.copy(alpha = 0.66f), Offset(b.x - 4.dp.toPx(), b.y - 5.dp.toPx()), Size(7.dp.toPx(), 4.dp.toPx()))
    drawCircle(Color(0xFFFFC766).copy(alpha = 0.92f), radius = 1.2.dp.toPx(), center = Offset(b.x + 5.dp.toPx(), b.y - 4.dp.toPx()))
}

private fun DrawScope.drawThousandLiBlueGreen() {
    val w = size.width
    val h = size.height
    val far = listOf(Triple(0.10f, 0.62f, 0.12f), Triple(0.30f, 0.56f, 0.10f), Triple(0.48f, 0.60f, 0.12f))
    val near = listOf(Triple(0.56f, 0.40f, 0.14f), Triple(0.72f, 0.18f, 0.16f), Triple(0.86f, 0.30f, 0.12f), Triple(1.00f, 0.22f, 0.12f))
    listOf(far to 0.45f, near to 0.92f).forEach { (layer, alpha) ->
        layer.forEach { (cx, top, bw) ->
            val p = Path().apply {
                moveTo(w * (cx - bw * 1.6f), h * 0.86f)
                cubicTo(w * (cx - bw * 0.9f), h * 0.70f, w * (cx - bw * 0.4f), h * top, w * cx, h * top)
                cubicTo(w * (cx + bw * 0.4f), h * top, w * (cx + bw * 0.9f), h * 0.70f, w * (cx + bw * 1.6f), h * 0.86f)
                close()
            }
            drawPath(
                p,
                brush = Brush.verticalGradient(
                    listOf(Color(0xFF57C79E), Color(0xFF24709E), Color(0xFF946133)),
                    startY = h * top,
                    endY = h * 0.86f,
                ),
            )
            drawPath(p, color = Color(0xFF0A293D).copy(alpha = 1f - alpha))
            drawPath(p, color = Color(0xFFB3F5D6).copy(alpha = 0.18f * alpha), style = Stroke(width = 0.7.dp.toPx()))
        }
    }
    drawRect(Color(0xFF1A5266).copy(alpha = 0.85f), Offset(0f, h * 0.84f), Size(w, h * 0.16f))
    for (i in 0 until 5) {
        val yy = 0.87f + i * 0.028f
        strokeSilk(-0.02f, yy, 0.30f, yy - 0.01f, 0.66f, yy + 0.01f, 1.02f, yy, Color(0xFF9EE6DB).copy(alpha = 0.14f), 0.7.dp.toPx())
    }
    val rng = GuardianSeededRng(8)
    repeat(16) {
        drawCircle(
            color = Color(0xFFFAE07A).copy(alpha = 0.56f),
            radius = 1.dp.toPx(),
            center = Offset(w * (0.40f + rng.next() * 0.60f), h * (0.16f + rng.next() * 0.66f)),
        )
    }
}

private fun DrawScope.drawAuspiciousCranes() {
    val w = size.width
    val h = size.height
    listOf(Triple(0.10f, 0.92f, 1.0f), Triple(0.32f, 0.98f, 0.8f), Triple(0.94f, 0.70f, 0.9f)).forEach { (cx, cy, sc) ->
        val c = Offset(w * cx, h * cy)
        listOf(Triple(-14f, 2f, 9f), Triple(0f, -4f, 12f), Triple(15f, 1f, 9f)).forEach { (dx, dy, rr) ->
            drawCircle(
                Color.White.copy(alpha = 0.16f),
                radius = (rr * sc).dp.toPx(),
                center = Offset(c.x + (dx * sc).dp.toPx(), c.y + (dy * sc).dp.toPx()),
            )
        }
    }
    val roof = Path().apply {
        moveTo(w * 0.50f, h + 4f)
        lineTo(w * 0.50f, h * 0.98f)
        quadraticTo(w * 0.57f, h * 0.97f, w * 0.60f, h * 0.95f)
        lineTo(w * 0.92f, h * 0.95f)
        quadraticTo(w * 0.95f, h * 0.97f, w * 1.02f, h * 0.98f)
        lineTo(w + 4f, h + 4f)
        close()
    }
    drawPath(roof, Color(0xFF0A1F2B).copy(alpha = 0.86f))
    drawRect(Color(0xFFFAD67A).copy(alpha = 0.78f), Offset(w * 0.60f, h * 0.945f), Size(w * 0.32f, 1.6.dp.toPx()))

    val cranes = listOf(
        Triple(0.56f, 0.26f, 1.0f), Triple(0.66f, 0.20f, 0.8f), Triple(0.76f, 0.27f, 1.1f),
        Triple(0.88f, 0.22f, 0.8f), Triple(0.60f, 0.40f, 0.7f), Triple(0.70f, 0.50f, 0.65f),
    )
    cranes.forEachIndexed { idx, (cx, cy, s) ->
        drawCrane(Offset(w * cx, h * cy), s, flip = idx % 3 == 1)
    }
    val rimInset = 5.dp.toPx()
    drawRoundRect(
        color = Color(0xFFFAD67A).copy(alpha = 0.52f),
        topLeft = Offset(rimInset, rimInset),
        size = Size(w - rimInset * 2, h - rimInset * 2),
        cornerRadius = CornerRadius(14.dp.toPx()),
        style = Stroke(width = 1.dp.toPx()),
    )
}

private fun DrawScope.drawCrane(c: Offset, s: Float, flip: Boolean) {
    val d = if (flip) -1f else 1f
    val dpS = s.dp.toPx()
    val wings = Path().apply {
        moveTo(c.x - 9f * dpS, c.y - 4f * dpS)
        quadraticTo(c.x - 4f * dpS, c.y - 5f * dpS, c.x, c.y)
        quadraticTo(c.x + 4f * dpS, c.y - 6f * dpS, c.x + 9f * dpS, c.y - 5f * dpS)
    }
    drawPath(wings, color = Color.White.copy(alpha = 0.92f), style = Stroke(width = 1.6f * dpS, cap = StrokeCap.Round))
    drawLine(Color.White.copy(alpha = 0.86f), c, Offset(c.x + 6f * dpS * d, c.y + 1f * dpS), strokeWidth = 0.9f * dpS)
    drawCircle(Color(0xFFDB2E29), radius = 1.2f * dpS, center = Offset(c.x + 6f * dpS * d, c.y + 1f * dpS))
}

private fun DrawScope.strokeSilk(
    x0: Float, y0: Float, cx1: Float, cy1: Float, cx2: Float, cy2: Float, x1: Float, y1: Float,
    color: Color, width: Float,
) {
    val w = size.width
    val h = size.height
    val p = Path().apply {
        moveTo(w * x0, h * y0)
        cubicTo(w * cx1, h * cy1, w * cx2, h * cy2, w * x1, h * y1)
    }
    drawPath(p, color = color, style = Stroke(width = width, cap = StrokeCap.Round))
}

private fun DrawScope.fillBumps(baseY: Float, bumps: List<Triple<Float, Float, Float>>, color: Color) {
    val w = size.width
    val h = size.height
    bumps.forEach { (cx, bw, bh) ->
        val p = Path().apply {
            moveTo(w * (cx - bw), h * baseY)
            cubicTo(w * (cx - bw * 0.7f), h * (baseY - bh * 1.33f), w * (cx + bw * 0.7f), h * (baseY - bh * 1.33f), w * (cx + bw), h * baseY)
            lineTo(w * (cx + bw), h + 4f)
            lineTo(w * (cx - bw), h + 4f)
            close()
        }
        drawPath(p, color)
    }
}

private fun DrawScope.drawPlumBlossom(center: Offset, r: Float, fill: Color, outline: Color?) {
    for (k in 0 until 5) {
        val a = k * 2.0 * PI / 5.0 - PI / 2.0
        val pc = Offset(center.x + cos(a).toFloat() * r * 0.62f, center.y + sin(a).toFloat() * r * 0.62f)
        drawCircle(fill, radius = r * 0.52f, center = pc)
        if (outline != null) {
            drawCircle(outline, radius = r * 0.52f, center = pc, style = Stroke(width = 0.5.dp.toPx()))
        }
    }
    drawCircle(Color(0xFFF5C74D), radius = r * 0.24f, center = center)
}
