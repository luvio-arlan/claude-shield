package com.claudeshield.mobile.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * BoardUI Warm Mineral Palette mirrored from `app/Sources/ShieldPalette.swift`.
 * Light porcelain `#FBF9F5` / Dark obsidian `#141210`, warm terracotta `#D97655`,
 * jade `#1E8E5A`, mineral amber `#C47B1B`, coral crimson `#C93B3B`.
 */
@Immutable
data class ShieldPaletteTokens(
    val isDark: Boolean,
    val canvasBg: Color,
    val cardSurface: Color,
    val recessedTray: Color,
    val codeSurface: Color,
    val codeHeaderSurface: Color,
    val progressTrack: Color,
    val cardBorder: Color,
    val cardBorderStrong: Color,
    val dividerColor: Color,
    val inkPrimary: Color,
    val labelColor: Color,
    val subtleLabelColor: Color,
    val claudeTerracotta: Color,
    val safeJade: Color,
    val warnAmber: Color,
    val dangerCrimson: Color,
    val amberBannerBg: Color,
    val amberBannerBorder: Color,
    val dangerBannerBg: Color,
    val dangerBannerBorder: Color,
    val jadePillBg: Color,
    val jadePillBorder: Color,
    val accentPillBg: Color,
    val accentPillBorder: Color,
    val primaryCtaBg: Color,
    val primaryCtaFg: Color,
) {
    fun spaceAccent(token: String): Color = when (token.lowercase()) {
        "amber" -> warnAmber
        "indigo" -> if (isDark) Color(0xFF7D99FA) else Color(0xFF4F63D1)
        "violet" -> if (isDark) Color(0xFFB38FFA) else Color(0xFF7D54D1)
        "coral" -> if (isDark) Color(0xFFF28A70) else Color(0xFFD97655)
        "teal" -> if (isDark) Color(0xFF40CCD1) else Color(0xFF128A94)
        "slate" -> if (isDark) Color(0xFFA8B8CC) else Color(0xFF5C6B80)
        else -> safeJade
    }
}

val LightShieldPalette = ShieldPaletteTokens(
    isDark = false,
    canvasBg = Color(0xFFFBF9F5),
    cardSurface = Color(0xFFFFFFFF),
    recessedTray = Color(0xFFF4EFE7),
    codeSurface = Color(0xFFF6F2EA),
    codeHeaderSurface = Color(0xFFEDE7DC),
    progressTrack = Color(0xFFE5DDD0),
    cardBorder = Color(0x16141210),
    cardBorderStrong = Color(0x26141210),
    dividerColor = Color(0x12141210),
    inkPrimary = Color(0xFF161513),
    labelColor = Color(0xFF59544D),
    subtleLabelColor = Color(0xFF7D776E),
    claudeTerracotta = Color(0xFFD97655),
    safeJade = Color(0xFF1E8E5A),
    warnAmber = Color(0xFFC47B1B),
    dangerCrimson = Color(0xFFC93B3B),
    amberBannerBg = Color(0xFFFDF6E8),
    amberBannerBorder = Color(0x47C47B1B),
    dangerBannerBg = Color(0xFFFDF0F0),
    dangerBannerBorder = Color(0x47C93B3B),
    jadePillBg = Color(0x1A1E8E5A),
    jadePillBorder = Color(0x381E8E5A),
    accentPillBg = Color(0x1AD97655),
    accentPillBorder = Color(0x3DD97655),
    primaryCtaBg = Color(0xFF1B1A18),
    primaryCtaFg = Color(0xFFFDFBF7),
)

val DarkShieldPalette = ShieldPaletteTokens(
    isDark = true,
    canvasBg = Color(0xFF141210),
    cardSurface = Color(0xFF1D1B18),
    recessedTray = Color(0xFF26231F),
    codeSurface = Color(0xFF181614),
    codeHeaderSurface = Color(0xFF23201C),
    progressTrack = Color(0xFF332F2A),
    cardBorder = Color(0x1AFBF9F5),
    cardBorderStrong = Color(0x2EFBF9F5),
    dividerColor = Color(0x14FBF9F5),
    inkPrimary = Color(0xFFF5F3EE),
    labelColor = Color(0xFFB3ADA3),
    subtleLabelColor = Color(0xFF8C867C),
    claudeTerracotta = Color(0xFFE58C6D),
    safeJade = Color(0xFF38D59A),
    warnAmber = Color(0xFFF1B94E),
    dangerCrimson = Color(0xFFF17071),
    amberBannerBg = Color(0xAD382C18),
    amberBannerBorder = Color(0x61F1B94E),
    dangerBannerBg = Color(0xAD3D1C1E),
    dangerBannerBorder = Color(0x66F17071),
    jadePillBg = Color(0x2938D59A),
    jadePillBorder = Color(0x4D38D59A),
    accentPillBg = Color(0x2AE58C6D),
    accentPillBorder = Color(0x52E58C6D),
    primaryCtaBg = Color(0xFFF2EFE9),
    primaryCtaFg = Color(0xFF161513),
)

object ShieldRadius {
    val sheet = 28.dp
    val card = 24.dp
    val subcard = 16.dp
    val control = 14.dp
    val small = 10.dp
}

val LocalShieldPalette = staticCompositionLocalOf { LightShieldPalette }

private val ShieldTypography = Typography(
    headlineMedium = TextStyle(
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        lineHeight = 30.sp,
        letterSpacing = (-0.3).sp,
        fontFeatureSettings = "tnum",
    ),
    titleLarge = TextStyle(
        fontWeight = FontWeight.Bold,
        fontSize = 21.sp,
        lineHeight = 27.sp,
        letterSpacing = (-0.25).sp,
        fontFeatureSettings = "tnum",
    ),
    titleMedium = TextStyle(
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
        fontFeatureSettings = "tnum",
    ),
    bodyMedium = TextStyle(
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
    ),
    bodySmall = TextStyle(
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 17.sp,
    ),
    labelMedium = TextStyle(
        fontWeight = FontWeight.SemiBold,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        fontFeatureSettings = "tnum",
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 15.sp,
        fontFeatureSettings = "tnum",
    ),
)

@Composable
fun ClaudeShieldTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val palette = if (darkTheme) DarkShieldPalette else LightShieldPalette
    val colorScheme = if (darkTheme) {
        darkColorScheme(
            primary = palette.claudeTerracotta,
            onPrimary = Color(0xFF161513),
            secondary = palette.safeJade,
            onSecondary = Color(0xFF0E1411),
            tertiary = palette.warnAmber,
            background = palette.canvasBg,
            onBackground = palette.inkPrimary,
            surface = palette.cardSurface,
            onSurface = palette.inkPrimary,
            surfaceVariant = palette.recessedTray,
            onSurfaceVariant = palette.labelColor,
            outline = palette.cardBorder,
            error = palette.dangerCrimson,
        )
    } else {
        lightColorScheme(
            primary = palette.claudeTerracotta,
            onPrimary = Color.White,
            secondary = palette.safeJade,
            onSecondary = Color.White,
            tertiary = palette.warnAmber,
            background = palette.canvasBg,
            onBackground = palette.inkPrimary,
            surface = palette.cardSurface,
            onSurface = palette.inkPrimary,
            surfaceVariant = palette.recessedTray,
            onSurfaceVariant = palette.labelColor,
            outline = palette.cardBorder,
            error = palette.dangerCrimson,
        )
    }

    CompositionLocalProvider(LocalShieldPalette provides palette) {
        MaterialTheme(
            colorScheme = colorScheme,
            typography = ShieldTypography,
            content = content,
        )
    }
}
