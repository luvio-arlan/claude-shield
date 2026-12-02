package com.claudeshield.mobile.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.GuardianRankEdition
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius

/**
 * Interactive 3D Floating Collector Guardian Pass Card (1.6:1 proportion, Song Dynasty art,
 * Pixel 小 C mascot with depth parallax, 朱砂品级印, touch-drag tilt + bespoke sheen reflection).
 */
@Composable
fun GuardianIdCard(
    edition: GuardianRankEdition,
    serialText: String,
    holderLabel: String,
    modifier: Modifier = Modifier,
    holderLevel: Int? = null,
    isLocked: Boolean = false,
    interactiveTilt: Boolean = true,
    onClick: (() -> Unit)? = null,
) {
    val finish = remember(edition.level) { GuardianCardFinish.forLevel(edition.level) }
    var targetNx by remember { mutableFloatStateOf(-0.24f) }
    var targetNy by remember { mutableFloatStateOf(-0.24f) }
    var isTouching by remember { mutableStateOf(false) }

    val nx by animateFloatAsState(
        targetValue = if (isTouching) targetNx else -0.24f,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 320f),
        label = "cardNx",
    )
    val ny by animateFloatAsState(
        targetValue = if (isTouching) targetNy else -0.24f,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 320f),
        label = "cardNy",
    )
    val activeTilt = if (interactiveTilt && isTouching) 1f else 0f
    val tiltWeight by animateFloatAsState(
        targetValue = activeTilt,
        animationSpec = spring(dampingRatio = 0.75f, stiffness = 280f),
        label = "tiltWeight",
    )

    val primaryInk = if (finish.isLightFace) Color(0xFF1F1C1A) else Color.White
    val mutedInk = if (finish.isLightFace) Color(0xFF70665C) else Color.White.copy(alpha = 0.70f)
    val cardShape = RoundedCornerShape(20.dp)
    val density = LocalDensity.current.density

    BoxWithConstraints(
        modifier = modifier
            .fillMaxWidth()
            .aspectRatio(1.6f)
            .graphicsLayer {
                rotationX = -ny * 7.5f * tiltWeight
                rotationY = nx * 9.5f * tiltWeight
                scaleX = 1f + 0.015f * tiltWeight
                scaleY = 1f + 0.015f * tiltWeight
                cameraDistance = 12f * density
            }
            .shadow(
                elevation = if (isTouching) 14.dp else 8.dp,
                shape = cardShape,
                ambientColor = finish.foilPrimary.copy(alpha = 0.25f),
                spotColor = Color.Black.copy(alpha = 0.22f),
            )
            .clip(cardShape)
            .background(Brush.linearGradient(finish.bgGradient))
            .then(
                if (interactiveTilt) {
                    Modifier.pointerInput(edition.level) {
                        detectDragGestures(
                            onDragStart = { offset ->
                                isTouching = true
                                targetNx = ((offset.x / size.width.coerceAtLeast(1)) * 2f - 1f).coerceIn(-1f, 1f)
                                targetNy = ((offset.y / size.height.coerceAtLeast(1)) * 2f - 1f).coerceIn(-1f, 1f)
                            },
                            onDragEnd = { isTouching = false },
                            onDragCancel = { isTouching = false },
                            onDrag = { change, _ ->
                                val pos = change.position
                                targetNx = ((pos.x / size.width.coerceAtLeast(1)) * 2f - 1f).coerceIn(-1f, 1f)
                                targetNy = ((pos.y / size.height.coerceAtLeast(1)) * 2f - 1f).coerceIn(-1f, 1f)
                            },
                        )
                    }
                } else {
                    Modifier
                },
            )
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier),
    ) {
        val compact = maxWidth < 310.dp
        val pixelSize = if (compact) 3.4.dp else 4.2.dp

        // 1. Song Dynasty vector scenery layer
        Canvas(modifier = Modifier.fillMaxSize()) {
            drawGuardianSceneArtwork(edition.level)
        }

        // 2. Dynamic sheen light layer responding to touch / gentle resting light
        Canvas(modifier = Modifier.fillMaxSize()) {
            val sheenCenter = Offset(size.width * (0.5f + nx * 0.48f), size.height * (0.5f + ny * 0.45f))
            val radius = size.height * 0.92f
            val sheenAlpha = if (isTouching) 0.30f else 0.16f
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(
                        finish.foilPrimary.copy(alpha = sheenAlpha),
                        finish.foilSecondary.copy(alpha = sheenAlpha * 0.35f),
                        Color.Transparent,
                    ),
                    center = sheenCenter,
                    radius = radius,
                ),
                radius = radius,
                center = sheenCenter,
            )
            // Specular porcelain rim highlight
            val specCenter = Offset(size.width * (0.5f - nx * 0.34f), size.height * 0.16f)
            drawOval(
                brush = Brush.radialGradient(
                    colors = listOf(
                        Color.White.copy(alpha = if (finish.isLightFace) 0.40f else 0.18f),
                        Color.Transparent,
                    ),
                    center = specCenter,
                    radius = size.width * 0.42f,
                ),
                topLeft = Offset(specCenter.x - size.width * 0.42f, specCenter.y - size.height * 0.15f),
                size = Size(size.width * 0.84f, size.height * 0.30f),
            )
        }

        // 3. Editorial Collector Pass Layout
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = if (compact) 18.dp else 22.dp, vertical = if (compact) 15.dp else 18.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            // Top bar: Brand + Level Capsule
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "CLAUDE SHIELD",
                    color = mutedInk,
                    fontSize = 10.5.sp,
                    fontWeight = FontWeight.Bold,
                    fontFamily = FontFamily.Monospace,
                    letterSpacing = 1.6.sp,
                )
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(if (finish.isLightFace) Color.Black.copy(alpha = 0.06f) else Color.Black.copy(alpha = 0.30f))
                        .border(0.8.dp, finish.rimAccent.copy(alpha = 0.50f), RoundedCornerShape(999.dp))
                        .padding(horizontal = 9.dp, vertical = 2.5.dp),
                ) {
                    Text(
                        text = "LV.${holderLevel ?: edition.level}",
                        color = if (finish.isLightFace) primaryInk else finish.foilPrimary,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.ExtraBold,
                        fontFamily = FontFamily.Monospace,
                    )
                }
            }

            // Center Art Composition: Editorial Serif Title + 朱砂印 (Left) & Parallax Pixel 小 C (Right)
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .width(24.dp)
                            .height(2.5.dp)
                            .clip(RoundedCornerShape(99.dp))
                            .background(Brush.horizontalGradient(listOf(finish.foilPrimary, finish.foilSecondary))),
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(7.dp),
                    ) {
                        Text(
                            text = edition.title,
                            color = primaryInk,
                            fontSize = if (compact) 21.sp else 24.sp,
                            fontWeight = FontWeight.ExtraBold,
                            fontFamily = FontFamily.Serif,
                            maxLines = 1,
                            softWrap = false,
                        )
                        // 朱砂品级印
                        Box(
                            modifier = Modifier
                                .rotate(-4f)
                                .size(if (compact) 19.dp else 21.dp)
                                .clip(RoundedCornerShape(3.5.dp))
                                .background(GuardianCardFinish.SealVermilion.copy(alpha = 0.92f))
                                .border(0.7.dp, Color.White.copy(alpha = 0.45f), RoundedCornerShape(3.5.dp)),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = edition.sealGlyph,
                                color = Color(0xFFFDF2E6),
                                fontSize = if (compact) 11.sp else 12.sp,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Serif,
                            )
                        }
                    }
                    Text(
                        text = "${edition.editionName} · ${edition.realm.name.substringBefore(" · ")}",
                        color = mutedInk,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                // Pixel 小 C floating with radial halo and 3D depth parallax
                Box(
                    modifier = Modifier
                        .size(width = pixelSize * 20, height = pixelSize * 14),
                    contentAlignment = Alignment.Center,
                ) {
                    Canvas(modifier = Modifier.size(86.dp)) {
                        drawCircle(
                            brush = Brush.radialGradient(
                                colors = listOf(
                                    finish.foilPrimary.copy(alpha = if (finish.isLightFace) 0.22f else 0.28f),
                                    Color.Transparent,
                                ),
                            ),
                        )
                    }
                    ClawdPixelMascot(
                        level = edition.level,
                        pixelSize = pixelSize,
                        showShadow = true,
                        modifier = Modifier.offset(
                            x = (nx * 4.5f * tiltWeight).dp,
                            y = (ny * 3.0f * tiltWeight).dp,
                        ),
                    )
                }
            }

            // Bottom Collector Serial & Identity Line
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = serialText,
                    color = mutedInk,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    fontFamily = FontFamily.Monospace,
                    letterSpacing = 1.2.sp,
                )
                if (isLocked) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Lock,
                            contentDescription = null,
                            tint = mutedInk,
                            modifier = Modifier.size(11.dp),
                        )
                        Text(
                            text = "守护值 ${edition.minPower} 解锁",
                            color = mutedInk,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                } else {
                    Text(
                        text = holderLabel,
                        color = mutedInk,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        // 4. Crisp luminous rim border
        Box(
            modifier = Modifier
                .fillMaxSize()
                .border(
                    width = if (isTouching) 1.3.dp else 1.dp,
                    brush = Brush.verticalGradient(
                        listOf(
                            Color.White.copy(alpha = if (finish.isLightFace) 0.85f else 0.30f),
                            finish.rimAccent.copy(alpha = if (isTouching) 0.65f else 0.36f),
                            Color.White.copy(alpha = if (finish.isLightFace) 0.30f else 0.10f),
                        ),
                    ),
                    shape = cardShape,
                ),
        )
    }
}

/**
 * Interactive 9-Rank Promotion Road Strip (晋升之路) mirrored from macOS `DashboardEventsHero.swift`.
 */
@Composable
fun GuardianPromotionRoad(
    currentRank: GuardianRankEdition,
    power: Int,
    onSelectRank: (Int) -> Unit,
    onOpenGallery: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalShieldPalette.current
    val nextRank = GuardianRankEdition.nextRank(currentRank)
    val span = if (nextRank != null) (nextRank.minPower - currentRank.minPower).coerceAtLeast(1) else 1
    val progress = if (nextRank != null) {
        ((power - currentRank.minPower).toFloat() / span.toFloat()).coerceIn(0f, 1f)
    } else {
        1f
    }

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "晋升之路 · 三境九品",
                    color = palette.inkPrimary,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = if (nextRank != null) {
                        "守护值 $power · 距 LV.${nextRank.level}「${nextRank.title}」还需 ${(nextRank.minPower - power).coerceAtLeast(0)}"
                    } else {
                        "守护值 $power · 已臻九品圆满"
                    },
                    color = palette.subtleLabelColor,
                    fontSize = 11.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(modifier = Modifier.width(8.dp))
            ShieldPillButton(
                text = "全部卡面",
                trailingIcon = Icons.Rounded.ChevronRight,
                onClick = onOpenGallery,
            )
        }

        // Clean custom progress bar (no M3 stop dot!)
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ShieldProgressBar(
                progress = progress,
                modifier = Modifier.weight(1f),
                height = 6.dp,
                fillColors = listOf(palette.claudeTerracotta, palette.safeJade),
            )
            Text(
                text = "${(progress * 100).toInt()}%",
                color = palette.claudeTerracotta,
                fontSize = 11.5.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
            )
        }

        // 9-node interactive horizontal rail
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            GuardianRankEdition.all.forEach { ed ->
                val reached = power >= ed.minPower
                val isCurrent = currentRank.level == ed.level
                val bg = when {
                    isCurrent -> palette.accentPillBg
                    reached -> palette.jadePillBg
                    else -> palette.recessedTray
                }
                val borderCol = when {
                    isCurrent -> palette.claudeTerracotta.copy(alpha = 0.55f)
                    reached -> palette.jadePillBorder
                    else -> palette.cardBorder
                }
                Column(
                    modifier = Modifier
                        .width(68.dp)
                        .clip(RoundedCornerShape(ShieldRadius.control))
                        .background(bg)
                        .border(1.dp, borderCol, RoundedCornerShape(ShieldRadius.control))
                        .clickable { onSelectRank(ed.level) }
                        .padding(vertical = 8.dp, horizontal = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(22.dp)
                            .clip(CircleShape)
                            .background(
                                when {
                                    isCurrent -> palette.claudeTerracotta
                                    reached -> palette.safeJade.copy(alpha = 0.20f)
                                    else -> palette.cardSurface
                                },
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        when {
                            isCurrent -> Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(Color.White),
                            )
                            reached -> Icon(
                                imageVector = Icons.Rounded.Check,
                                contentDescription = null,
                                tint = palette.safeJade,
                                modifier = Modifier.size(13.dp),
                            )
                            else -> Text(
                                text = "${ed.level}",
                                color = palette.subtleLabelColor,
                                fontSize = 10.sp,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                            )
                        }
                    }
                    Text(
                        text = "LV.${ed.level}",
                        color = if (isCurrent) palette.claudeTerracotta else palette.subtleLabelColor,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                    )
                    Text(
                        text = ed.title,
                        color = if (isCurrent || reached) palette.inkPrimary else palette.subtleLabelColor,
                        fontSize = 11.sp,
                        fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
