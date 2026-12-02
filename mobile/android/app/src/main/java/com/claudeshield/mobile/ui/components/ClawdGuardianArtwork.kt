package com.claudeshield.mobile.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * 九品宋韵卡面配色与矢量场景 — 1:1 复刻 macOS `ClawdGuardianCard.swift` & `ClawdGuardianArtwork.swift`。
 * 初境 守一隅：定窑月白 · 米家烟雨 · 孤山疏影
 * 中境 御八方：汝窑天青 · 建窑曜变 · 溪山行旅
 * 上境 镇山河：赤壁夜游 · 千里青绿 · 瑞鹤祥云
 */
data class GuardianCardFinish(
    val bgGradient: List<Color>,
    val isLightFace: Boolean,
    val foilPrimary: Color,
    val foilSecondary: Color,
    val rimAccent: Color,
) {
    companion object {
        val SealVermilion = Color(0xFFBE3025)

        fun forLevel(level: Int): GuardianCardFinish = when (level) {
            1 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFFFBF8F0), Color(0xFFF3ECDD), Color(0xFFE8DDC6)),
                isLightFace = true,
                foilPrimary = Color(0xFFC7733D),
                foilSecondary = Color(0xFF5C8F80),
                rimAccent = Color(0xFFC7A87A),
            )
            2 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFF1A1F25), Color(0xFF2A3239), Color(0xFF3C454C)),
                isLightFace = false,
                foilPrimary = Color(0xFFE0E8E8),
                foilSecondary = Color(0xFFDBBD8C),
                rimAccent = Color(0xFFA3B3B8),
            )
            3 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFFF5ECDD), Color(0xFFEBDDD0), Color(0xFFDDC9AB)),
                isLightFace = true,
                foilPrimary = Color(0xFFC2333D),
                foilSecondary = Color(0xFF52453D),
                rimAccent = Color(0xFFBD9970),
            )
            4 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFFDCE8E4), Color(0xFFC2D8D4), Color(0xFFA7C4C1)),
                isLightFace = true,
                foilPrimary = Color(0xFF2B6B70),
                foilSecondary = Color(0xFF8F8570),
                rimAccent = Color(0xFF85ADAD),
            )
            5 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFF07080C), Color(0xFF11141D), Color(0xFF050608)),
                isLightFace = false,
                foilPrimary = Color(0xFF66BDFF),
                foilSecondary = Color(0xFFB88CFA),
                rimAccent = Color(0xFF709EEB),
            )
            6 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFF2B2319), Color(0xFF3C3125), Color(0xFF1E1912)),
                isLightFace = false,
                foilPrimary = Color(0xFFEBD19E),
                foilSecondary = Color(0xFFCC9461),
                rimAccent = Color(0xFFC2A87A),
            )
            7 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFF0B1224), Color(0xFF181A31), Color(0xFF2B1418)),
                isLightFace = false,
                foilPrimary = Color(0xFFFAEBC2),
                foilSecondary = Color(0xFFE66145),
                rimAccent = Color(0xFFE69970),
            )
            8 -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFF0B2A3E), Color(0xFF12485B), Color(0xFF1D6A5E)),
                isLightFace = false,
                foilPrimary = Color(0xFF7AE0BD),
                foilSecondary = Color(0xFFF7CF78),
                rimAccent = Color(0xFF85D1BF),
            )
            else -> GuardianCardFinish(
                bgGradient = listOf(Color(0xFF0D3A5B), Color(0xFF1F6388), Color(0xFF4F94AF)),
                isLightFace = false,
                foilPrimary = Color(0xFFFCD97D),
                foilSecondary = Color(0xFFF7FAFC),
                rimAccent = Color(0xFFF7D485),
            )
        }
    }
}

/**
 * Deterministic LCG matching macOS `GuardianSeededRNG` so every card paints identically.
 */
internal class GuardianSeededRng(seed: Long) {
    private var state: ULong = seed.toULong() * 0x9E37_79B9_7F4A_7C15uL + 1uL

    fun next(): Float {
        state = state * 6_364_136_223_846_793_005uL + 1_442_695_040_888_963_407uL
        return ((state shr 33) % 10_000uL).toFloat() / 10_000f
    }
}

/**
 * Pixel 小 C (Clawd) Mascot — 19×13 silhouette with all 9 rank personalities, headwear & props.
 */
@Composable
fun ClawdPixelMascot(
    level: Int,
    modifier: Modifier = Modifier,
    pixelSize: Dp = 4.dp,
    showShadow: Boolean = true,
) {
    Canvas(
        modifier = modifier.size(width = pixelSize * 19, height = pixelSize * 13),
    ) {
        val s = pixelSize.toPx()
        fun px(x: Int, y: Int, color: Color) {
            drawRect(color = color, topLeft = Offset(x * s, y * s), size = Size(s + 0.4f, s + 0.4f))
        }
        fun rect(x: Int, y: Int, w: Int, h: Int, color: Color) {
            drawRect(color = color, topLeft = Offset(x * s, y * s), size = Size(w * s + 0.35f, h * s + 0.35f))
        }

        val bodyMain = Color(0xFFD97757)
        val bodyTop = Color(0xFFEC9A79)
        val bodyShade = Color(0xFFBA5E3F)
        val eyeDark = Color(0xFF141414)
        val jadeCore = Color(0xFF38D59A)
        val jadeDeep = Color(0xFF0E7A52)
        val goldMain = Color(0xFFFAC94F)
        val goldLight = Color(0xFFFFF1B8)
        val goldDark = Color(0xFFC88720)
        val lanternRed = Color(0xFFD54133)
        val candle = Color(0xFFFFD173)
        val wood = Color(0xFF5C3D26)
        val straw = Color(0xFFD5B070)
        val strawDark = Color(0xFF9E7842)
        val plumRed = Color(0xFFDE374D)
        val plumPink = Color(0xFFFBB3BB)
        val celadon = Color(0xFFA3D1CB)
        val celadonDeep = Color(0xFF548B8F)
        val starBlue = Color(0xFF6BC2FF)
        val tenmoku = Color(0xFF17120F)
        val futouInk = Color(0xFF1A1A1F)
        val ivory = Color(0xFFF5ECD5)
        val vermilion = Color(0xFFDB4530)
        val rainDrop = Color(0xFFB3D1E0)

        val ox = 1
        val oy = 4

        if (showShadow) {
            rect(ox + 2, oy + 8, 10, 1, Color.Black.copy(alpha = 0.22f))
        }

        // Main 10×6 torso
        rect(ox + 2, oy, 10, 1, bodyTop)
        rect(ox + 2, oy + 1, 9, 4, bodyMain)
        rect(ox + 11, oy + 1, 1, 4, bodyShade)
        rect(ox + 2, oy + 5, 10, 1, bodyShade)

        // Arms by rank
        when {
            level >= 7 -> {
                rect(ox, oy + 1, 2, 1, bodyMain)
                px(ox, oy, bodyTop)
                px(ox + 1, oy + 2, bodyShade)
                rect(ox + 12, oy + 1, 2, 1, bodyMain)
                px(ox + 13, oy, bodyTop)
                px(ox + 12, oy + 2, bodyShade)
            }
            level == 2 -> {
                rect(ox, oy + 3, 2, 2, bodyMain)
                rect(ox + 12, oy + 1, 2, 1, bodyMain)
                px(ox + 13, oy, bodyTop)
                px(ox + 12, oy + 2, bodyShade)
            }
            level == 1 || level == 5 -> {
                rect(ox, oy + 3, 2, 2, bodyMain)
                rect(ox + 12, oy + 3, 2, 1, bodyMain)
            }
            else -> {
                rect(ox, oy + 3, 2, 2, bodyMain)
                rect(ox + 12, oy + 3, 2, 2, bodyShade)
            }
        }

        // Legs
        listOf(2, 4, 9, 11).forEach { lx ->
            rect(ox + lx, oy + 6, 1, 2, if (lx >= 9) bodyShade else bodyMain)
        }

        // Eyes
        when (level) {
            3, 9 -> {
                px(ox + 4, oy + 2, eyeDark)
                px(ox + 3, oy + 3, eyeDark)
                px(ox + 5, oy + 3, eyeDark)
                px(ox + 9, oy + 2, eyeDark)
                px(ox + 8, oy + 3, eyeDark)
                px(ox + 10, oy + 3, eyeDark)
            }
            5 -> {
                rect(ox + 4, oy + 2, 1, 2, starBlue)
                rect(ox + 9, oy + 2, 1, 2, starBlue)
                px(ox + 4, oy + 2, Color.White)
                px(ox + 9, oy + 2, Color.White)
            }
            7 -> {
                rect(ox + 3, oy + 1, 2, 1, bodyShade)
                rect(ox + 9, oy + 1, 2, 1, bodyShade)
                rect(ox + 4, oy + 2, 1, 2, eyeDark)
                rect(ox + 9, oy + 2, 1, 2, eyeDark)
            }
            8 -> {
                rect(ox + 4, oy + 2, 1, 2, jadeCore)
                rect(ox + 9, oy + 2, 1, 2, jadeCore)
                px(ox + 3, oy + 2, Color.White)
                px(ox + 10, oy + 2, Color.White)
            }
            else -> {
                rect(ox + 4, oy + 2, 1, 2, eyeDark)
                rect(ox + 9, oy + 2, 1, 2, eyeDark)
                if (level == 4) {
                    px(ox + 4, oy + 2, Color.White)
                    px(ox + 9, oy + 2, Color.White)
                }
            }
        }

        // Headwear
        when (level) {
            2 -> {
                rect(ox + 6, oy - 4, 2, 1, straw)
                rect(ox + 4, oy - 3, 6, 1, straw)
                rect(ox + 2, oy - 2, 10, 1, straw)
                rect(ox, oy - 1, 14, 1, strawDark)
            }
            3 -> {
                px(ox + 3, oy - 1, goldLight)
                px(ox + 2, oy - 1, plumRed)
                px(ox + 4, oy - 1, plumRed)
                px(ox + 3, oy - 2, plumRed)
                px(ox + 3, oy, plumRed)
                px(ox + 5, oy - 2, plumPink)
            }
            in 6..9 -> {
                val cap = if (level == 9) goldMain else futouInk
                val wing = if (level == 9) goldDark else futouInk
                rect(ox + 4, oy - 3, 6, 3, cap)
                rect(ox + 5, oy - 4, 4, 1, cap)
                rect(ox - 1, oy - 2, 5, 1, wing)
                rect(ox + 10, oy - 2, 5, 1, wing)
                if (level >= 8) {
                    rect(ox + 4, oy - 1, 6, 1, goldMain)
                    px(ox - 1, oy - 2, goldLight)
                    px(ox + 14, oy - 2, goldLight)
                }
                if (level == 9) {
                    px(ox + 7, oy - 2, jadeCore)
                    px(ox + 6, oy - 4, goldLight)
                } else {
                    px(ox + 5, oy - 4, Color.White.copy(alpha = 0.35f))
                }
            }
        }

        // Signature prop
        fun drawShield(sx: Int, sy: Int, rim: Color, core: Color, glint: Color) {
            val rows = listOf(".RRR.", "RGGGR", "RGWGR", "RGGGR", ".RGR.", "..R..")
            rows.forEachIndexed { ry, row ->
                row.forEachIndexed { rx, ch ->
                    when (ch) {
                        'R' -> px(sx + rx, sy + ry, rim)
                        'G' -> px(sx + rx, sy + ry, core)
                        'W' -> px(sx + rx, sy + ry, glint)
                    }
                }
            }
        }

        when (level) {
            1 -> {
                rect(ox + 14, oy + 3, 2, 1, wood)
                px(ox + 15, oy + 4, wood)
                rect(ox + 14, oy + 5, 3, 1, goldDark)
                rect(ox + 14, oy + 6, 3, 2, lanternRed)
                px(ox + 15, oy + 6, candle)
                px(ox + 15, oy + 8, goldDark)
            }
            2 -> {
                px(ox + 16, oy, rainDrop)
                px(ox + 15, oy + 2, rainDrop)
                px(ox + 17, oy + 3, rainDrop)
                px(ox + 16, oy + 5, rainDrop)
            }
            3 -> {
                px(ox + 14, oy + 5, wood)
                px(ox + 15, oy + 4, wood)
                px(ox + 16, oy + 3, wood)
                px(ox + 17, oy + 2, wood)
                px(ox + 15, oy + 3, plumRed)
                px(ox + 17, oy + 1, plumRed)
                px(ox + 16, oy + 4, plumPink)
            }
            4 -> drawShield(ox + 13, oy + 1, celadonDeep, celadon, Color.White)
            5 -> {
                rect(ox + 14, oy + 2, 4, 1, Color(0xFF80522E))
                rect(ox + 14, oy + 3, 4, 1, tenmoku)
                px(ox + 15, oy + 3, starBlue)
                rect(ox + 15, oy + 4, 2, 1, tenmoku)
                px(ox + 16, oy, starBlue)
                px(ox + 15, oy - 1, Color.White)
            }
            6 -> {
                rect(ox + 14, oy, 1, 5, ivory)
                px(ox + 14, oy + 4, ivory.copy(alpha = 0.7f))
            }
            7 -> drawShield(ox + 13, oy + 1, goldMain, vermilion, goldLight)
            8 -> {
                drawShield(ox + 13, oy + 1, goldMain, jadeCore, Color.White)
                px(ox + 16, oy - 3, goldLight)
            }
            else -> {
                drawShield(ox + 13, oy + 1, goldMain, jadeCore, Color.White)
                px(ox + 17, oy - 4, goldLight)
                px(ox, oy - 4, jadeDeep)
            }
        }
    }
}
