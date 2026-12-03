package com.claudeshield.mobile.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import kotlinx.coroutines.launch
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.roundToInt
import kotlin.math.sin

data class LiquidDockTab(
    val label: String,
    val icon: ImageVector,
)

/**
 * Flagship BoardUI Liquid Glass Floating Bottom Dock with 1:1 finger-following droplet pill.
 *
 * Works cleanly across Android API 28–35 without blurring foreground icons/labels:
 * - Multi-layer translucent porcelain / obsidian glass body
 * - Top inner specular refraction line + prismatic hairline glass rim
 * - Continuous droplet position driven by `pagerState.currentPage + currentPageOffsetFraction`
 *   OR direct horizontal finger drag along the dock itself (with liquid stretch, threshold haptics,
 *   and tight BoardUI spring settle).
 */
@Composable
fun LiquidGlassBottomBar(
    tabs: List<LiquidDockTab>,
    pagerState: PagerState,
    onSelectTab: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (tabs.isEmpty()) return
    val palette = LocalShieldPalette.current
    val haptic = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current

    var isDockDragging by remember { mutableStateOf(false) }
    var dockDragPos by remember { mutableFloatStateOf(pagerState.currentPage.toFloat()) }
    var lastCrossedIndex by remember { mutableIntStateOf(pagerState.currentPage) }

    val pagerPos = (pagerState.currentPage + pagerState.currentPageOffsetFraction)
        .coerceIn(0f, (tabs.size - 1).toFloat())

    val rawPos = if (isDockDragging) dockDragPos else pagerPos
    val activePos by animateFloatAsState(
        targetValue = rawPos,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = if (isDockDragging) 900f else 420f),
        label = "liquidDropletPos",
    )

    val frac = (activePos - floor(activePos)).coerceIn(0f, 1f)
    val liquidStretch = sin(frac * PI).toFloat()

    val dockShape = RoundedCornerShape(30.dp)
    val glassBg = if (palette.isDark) {
        Brush.verticalGradient(
            listOf(
                Color(0xD2282420),
                Color(0xC71A1714),
            ),
        )
    } else {
        Brush.verticalGradient(
            listOf(
                Color(0xDEFFFFFF),
                Color(0xD1F6F1E9),
            ),
        )
    }
    val rimBrush = if (palette.isDark) {
        Brush.verticalGradient(
            listOf(
                Color.White.copy(alpha = 0.24f),
                Color.White.copy(alpha = 0.08f),
                Color.White.copy(alpha = 0.04f),
            ),
        )
    } else {
        Brush.verticalGradient(
            listOf(
                Color.White.copy(alpha = 0.96f),
                Color(0x28141210),
                Color(0x18141210),
            ),
        )
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .padding(horizontal = 16.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .height(68.dp)
                .shadow(
                    elevation = if (palette.isDark) 18.dp else 16.dp,
                    shape = dockShape,
                    ambientColor = if (palette.isDark) Color.Black else Color(0x454A3828),
                    spotColor = if (palette.isDark) Color.Black else Color(0x3D2E2118),
                )
                .clip(dockShape)
                .background(glassBg)
                .border(1.dp, rimBrush, dockShape)
                .pointerInput(tabs.size) {
                    val horizontalInsetPx = with(density) { 6.dp.toPx() }
                    val usableWidth = (size.width - horizontalInsetPx * 2f).coerceAtLeast(1f)
                    val slotW = usableWidth / tabs.size.toFloat()

                    detectHorizontalDragGestures(
                        onDragStart = { offset ->
                            isDockDragging = true
                            val idxPos = ((offset.x - horizontalInsetPx) / slotW - 0.5f)
                                .coerceIn(0f, (tabs.size - 1).toFloat())
                            dockDragPos = idxPos
                            lastCrossedIndex = idxPos.roundToInt().coerceIn(0, tabs.lastIndex)
                        },
                        onHorizontalDrag = { change, _ ->
                            val idxPos = ((change.position.x - horizontalInsetPx) / slotW - 0.5f)
                                .coerceIn(0f, (tabs.size - 1).toFloat())
                            dockDragPos = idxPos
                            val nearest = idxPos.roundToInt().coerceIn(0, tabs.lastIndex)
                            if (nearest != lastCrossedIndex) {
                                lastCrossedIndex = nearest
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                            }
                        },
                        onDragEnd = {
                            val target = dockDragPos.roundToInt().coerceIn(0, tabs.lastIndex)
                            isDockDragging = false
                            onSelectTab(target)
                            scope.launch {
                                pagerState.animateScrollToPage(
                                    page = target,
                                    animationSpec = spring(dampingRatio = 0.84f, stiffness = 420f),
                                )
                            }
                        },
                        onDragCancel = {
                            isDockDragging = false
                        },
                    )
                },
        ) {
            // Top inner specular refraction hairline
            Canvas(modifier = Modifier.fillMaxSize()) {
                val insetX = 24.dp.toPx()
                drawLine(
                    brush = Brush.horizontalGradient(
                        listOf(
                            Color.Transparent,
                            Color.White.copy(alpha = if (palette.isDark) 0.24f else 0.88f),
                            Color.Transparent,
                        ),
                        startX = insetX,
                        endX = size.width - insetX,
                    ),
                    start = Offset(insetX, 1.dp.toPx()),
                    end = Offset(size.width - insetX, 1.dp.toPx()),
                    strokeWidth = 1.dp.toPx(),
                )
            }

            val innerPad = 6.dp
            val innerWidth = (maxWidth - innerPad * 2).coerceAtLeast(1.dp)
            val slotWidth = innerWidth / tabs.size

            // 1:1 Finger-Following Liquid Droplet Pill
            val extraStretch = slotWidth * (0.14f * liquidStretch + if (isDockDragging) 0.04f else 0f)
            val pillWidth = (slotWidth - 4.dp + extraStretch).coerceAtMost(innerWidth)
            val slotCenterPx = with(density) { (innerPad + slotWidth * (activePos + 0.5f)).toPx() }
            val pillHalfPx = with(density) { (pillWidth / 2f).toPx() }
            val minOffsetPx = with(density) { innerPad.toPx() }
            val maxOffsetPx = with(density) { (maxWidth - innerPad - pillWidth).toPx() }.coerceAtLeast(minOffsetPx)
            val pillOffsetX = (slotCenterPx - pillHalfPx).coerceIn(minOffsetPx, maxOffsetPx)

            val pillShape = RoundedCornerShape(24.dp)
            val pillFill = if (palette.isDark) {
                Brush.verticalGradient(
                    listOf(
                        palette.claudeTerracotta.copy(alpha = 0.28f + 0.08f * liquidStretch),
                        palette.claudeTerracotta.copy(alpha = 0.16f + 0.05f * liquidStretch),
                    ),
                )
            } else {
                Brush.verticalGradient(
                    listOf(
                        Color.White.copy(alpha = 0.96f),
                        palette.accentPillBg.copy(alpha = 0.22f + 0.08f * liquidStretch),
                    ),
                )
            }
            val pillBorder = if (palette.isDark) {
                Brush.verticalGradient(
                    listOf(
                        Color.White.copy(alpha = 0.24f + 0.12f * liquidStretch),
                        palette.claudeTerracotta.copy(alpha = 0.36f),
                    ),
                )
            } else {
                Brush.verticalGradient(
                    listOf(
                        Color.White.copy(alpha = 0.98f),
                        palette.claudeTerracotta.copy(alpha = 0.32f + 0.10f * liquidStretch),
                    ),
                )
            }

            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .offset { IntOffset(pillOffsetX.roundToInt(), 0) }
                    .width(pillWidth)
                    .height(54.dp)
                    .shadow(
                        elevation = if (palette.isDark) 4.dp else 5.dp,
                        shape = pillShape,
                        ambientColor = palette.claudeTerracotta.copy(alpha = 0.25f),
                        spotColor = palette.claudeTerracotta.copy(alpha = 0.20f),
                    )
                    .clip(pillShape)
                    .background(pillFill)
                    .border(1.dp, pillBorder, pillShape),
            )

            // Tab Icons & Labels interpolating smoothly by distance to the active droplet
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = innerPad),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                tabs.forEachIndexed { index, tab ->
                    val proximity = (1f - abs(activePos - index)).coerceIn(0f, 1f)
                    val tint = lerp(palette.subtleLabelColor, palette.claudeTerracotta, proximity)
                    val iconScale = 1f + 0.08f * proximity
                    val interactionSource = remember { MutableInteractionSource() }

                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clip(RoundedCornerShape(22.dp))
                            .clickable(
                                interactionSource = interactionSource,
                                indication = null,
                                onClick = {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                                    onSelectTab(index)
                                    scope.launch {
                                        pagerState.animateScrollToPage(
                                            page = index,
                                            animationSpec = spring(dampingRatio = 0.84f, stiffness = 420f),
                                        )
                                    }
                                },
                            ),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Icon(
                            imageVector = tab.icon,
                            contentDescription = tab.label,
                            tint = tint,
                            modifier = Modifier
                                .size(22.dp)
                                .graphicsLayer {
                                    scaleX = iconScale
                                    scaleY = iconScale
                                },
                        )
                        Text(
                            text = tab.label,
                            color = tint,
                            fontSize = 11.sp,
                            fontWeight = if (proximity > 0.55f) FontWeight.Bold else FontWeight.Medium,
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}
