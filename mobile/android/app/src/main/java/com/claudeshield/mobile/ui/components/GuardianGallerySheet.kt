package com.claudeshield.mobile.ui.components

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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.GuardianRankEdition
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius

private val GalleryCondenseEase = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

/**
 * 守护者卡册 ModalBottomSheet — mirrors macOS `GuardianPromotionSheet.swift`.
 * Users can inspect all 9 Song Dynasty cards with 3D touch/gravity tilt, bespoke 9-rank sheen,
 * and Song Dynasty acoustic previews, and equip any unlocked card face.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GuardianGallerySheet(
    currentRank: GuardianRankEdition,
    power: Int,
    serialText: String,
    guardedDays: Long,
    equippedLevel: Int?,
    initialLevel: Int,
    onEquipLevel: (Int?) -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var selectedLevel by remember(initialLevel) { mutableIntStateOf(initialLevel.coerceIn(1, 9)) }

    val selectedEdition = GuardianRankEdition.all.firstOrNull { it.level == selectedLevel } ?: currentRank
    val unlocked = power >= selectedEdition.minPower
    val activeWornLevel = if (equippedLevel != null && equippedLevel <= currentRank.level) {
        equippedLevel
    } else {
        currentRank.level
    }
    val isWearing = unlocked && activeWornLevel == selectedEdition.level
    val ownedCount = GuardianRankEdition.all.count { power >= it.minPower }

    LaunchedEffect(Unit) {
        ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SHEET_OPEN)
    }

    DisposableEffect(Unit) {
        onDispose {
            ShieldSoundEngine.stopCardSound()
        }
    }

    ModalBottomSheet(
        onDismissRequest = {
            ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SHEET_CLOSE)
            onDismiss()
        },
        sheetState = sheetState,
        containerColor = palette.cardSurface,
        dragHandle = null,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 18.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // Header
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "守护者卡册",
                        color = palette.inkPrimary,
                        fontSize = 20.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "LV.${currentRank.level} ${currentRank.title} · 守护值 $power · 已解锁 $ownedCount / 9",
                        color = palette.subtleLabelColor,
                        fontSize = 12.sp,
                        fontFamily = FontFamily.Monospace,
                    )
                }
                IconButton(
                    onClick = {
                        ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SHEET_CLOSE)
                        onDismiss()
                    },
                    modifier = Modifier
                        .size(34.dp)
                        .clip(CircleShape)
                        .background(palette.recessedTray),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = "关闭",
                        tint = palette.inkPrimary,
                        modifier = Modifier.size(18.dp),
                    )
                }
            }

            // Large Interactive 3D Card Preview with BoardUI condense transition
            AnimatedContent(
                targetState = selectedEdition,
                transitionSpec = {
                    (fadeIn(tween(240, easing = GalleryCondenseEase)) + scaleIn(
                        initialScale = 0.95f,
                        animationSpec = tween(240, easing = GalleryCondenseEase),
                    )) togetherWith fadeOut(tween(150))
                },
                label = "galleryCardSwitch",
            ) { edition ->
                val edUnlocked = power >= edition.minPower
                GuardianIdCard(
                    edition = edition,
                    serialText = serialText,
                    holderLabel = "累计守护 $guardedDays 天",
                    holderLevel = edition.level,
                    isLocked = !edUnlocked,
                    interactiveTilt = true,
                    showAudioCue = true,
                )
            }

            Text(
                text = "晃动手机或滑动卡面体验九品流光 · 点击卡面聆听专属宋韵声景",
                color = palette.subtleLabelColor,
                fontSize = 11.5.sp,
                modifier = Modifier.align(Alignment.CenterHorizontally),
            )

            // Editorial Detail Panel
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = selectedEdition.realm.name,
                            color = palette.claudeTerracotta,
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Row(
                            verticalAlignment = Alignment.Bottom,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = selectedEdition.title,
                                color = palette.inkPrimary,
                                fontSize = 24.sp,
                                fontWeight = FontWeight.ExtraBold,
                                fontFamily = FontFamily.Serif,
                            )
                            Text(
                                text = "LV.${selectedEdition.level}",
                                color = palette.subtleLabelColor,
                                fontSize = 12.sp,
                                fontFamily = FontFamily.Monospace,
                                modifier = Modifier.padding(bottom = 3.dp),
                            )
                        }
                    }
                    ShieldChip(
                        text = when {
                            isWearing -> "佩戴中"
                            !unlocked -> "未解锁"
                            selectedEdition.level == currentRank.level -> "当前等级"
                            else -> "已解锁"
                        },
                        tone = when {
                            isWearing -> ChipTone.GOOD
                            !unlocked -> ChipTone.NEUTRAL
                            else -> ChipTone.ACCENT
                        },
                    )
                }

                Text(
                    text = "「${selectedEdition.inscription}」 · ${selectedEdition.inscriptionSource}",
                    color = palette.labelColor,
                    fontSize = 13.5.sp,
                    fontFamily = FontFamily.Serif,
                )

                // Porcelain Spec Tray
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.subcard))
                        .background(palette.recessedTray)
                        .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    GalleryFactRow("卡面工艺", selectedEdition.editionName)
                    HorizontalDivider(color = palette.dividerColor)
                    GalleryFactRow("专属光效", selectedEdition.lightName)
                    HorizontalDivider(color = palette.dividerColor)
                    GalleryFactRow("小 C 装扮", selectedEdition.gearDescription)
                }

                // Wear or Progress Action Row
                if (unlocked) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        if (isWearing) {
                            ShieldSecondaryButton(
                                text = "正在佩戴此卡面",
                                icon = Icons.Rounded.Check,
                                onClick = {},
                                enabled = false,
                                tint = palette.safeJade,
                                borderColor = palette.jadePillBorder,
                                containerColor = palette.jadePillBg,
                                modifier = Modifier.weight(1f),
                                height = 44.dp,
                            )
                        } else {
                            ShieldPrimaryButton(
                                text = "佩戴此卡面",
                                icon = Icons.Rounded.AutoAwesome,
                                playTapSound = false,
                                onClick = {
                                    ShieldSoundEngine.play(ShieldSoundEngine.UiSound.EQUIP_CHIME)
                                    onEquipLevel(selectedEdition.level)
                                },
                                modifier = Modifier.weight(1f),
                                height = 44.dp,
                            )
                        }
                        if (equippedLevel != null) {
                            ShieldSecondaryButton(
                                text = "跟随等级",
                                playTapSound = false,
                                onClick = {
                                    ShieldSoundEngine.play(ShieldSoundEngine.UiSound.EQUIP_CHIME)
                                    onEquipLevel(null)
                                },
                                height = 44.dp,
                            )
                        }
                    }
                } else {
                    val frac = (power.toFloat() / selectedEdition.minPower.coerceAtLeast(1).toFloat()).coerceIn(0f, 1f)
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(
                                text = "守护值 ${selectedEdition.minPower} 解锁",
                                color = palette.labelColor,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                            )
                            Text(
                                text = "还差 ${(selectedEdition.minPower - power).coerceAtLeast(0)}",
                                color = palette.claudeTerracotta,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                            )
                        }
                        ShieldProgressBar(progress = frac.coerceAtLeast(0.04f), height = 6.dp)
                    }
                }
            }

            HorizontalDivider(color = palette.dividerColor)

            // 3×3 Miniature Song Dynasty Card Gallery
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "全部九品卡面（点击切换预览并试听声景）",
                    color = palette.inkPrimary,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                GuardianRankEdition.all.chunked(3).forEach { rowItems ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        rowItems.forEach { item ->
                            val itemUnlocked = power >= item.minPower
                            val itemWearing = itemUnlocked && activeWornLevel == item.level
                            GalleryThumbTile(
                                edition = item,
                                unlocked = itemUnlocked,
                                wearing = itemWearing,
                                selected = selectedLevel == item.level,
                                onClick = {
                                    selectedLevel = item.level
                                    ShieldSoundEngine.playCardSignature(item.level, unlocked = itemUnlocked)
                                },
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }

            Text(
                text = "仅替换卡面装扮，真实守护等级与守护值不变 · 守护一天 +12 · 主动守护 +15 · 拦截遥测 +1/4次",
                color = palette.subtleLabelColor,
                fontSize = 11.sp,
                lineHeight = 16.sp,
            )
            Spacer(modifier = Modifier.height(10.dp))
        }
    }
}

@Composable
private fun GalleryFactRow(label: String, value: String) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.Top,
    ) {
        Text(
            text = label,
            color = palette.subtleLabelColor,
            fontSize = 12.sp,
            modifier = Modifier.padding(end = 12.dp),
        )
        Text(
            text = value,
            color = palette.inkPrimary,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun GalleryThumbTile(
    edition: GuardianRankEdition,
    unlocked: Boolean,
    wearing: Boolean,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalShieldPalette.current
    val finish = remember(edition.level) { GuardianCardFinish.forLevel(edition.level) }
    val thumbShape = RoundedCornerShape(10.dp)

    Column(
        modifier = modifier.clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1.6f)
                .clip(thumbShape)
                .background(Brush.linearGradient(finish.bgGradient))
                .border(
                    width = if (selected) 2.dp else 0.8.dp,
                    color = if (selected) palette.inkPrimary else palette.cardBorder,
                    shape = thumbShape,
                ),
            contentAlignment = Alignment.Center,
        ) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                drawGuardianSceneArtwork(edition.level)
            }
            ClawdPixelMascot(
                level = edition.level,
                pixelSize = 1.9.dp,
                showShadow = false,
            )
            if (!unlocked) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.30f)),
                )
            }
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(4.dp),
            ) {
                if (wearing) {
                    Box(
                        modifier = Modifier
                            .size(16.dp)
                            .clip(CircleShape)
                            .background(palette.safeJade),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Check,
                            contentDescription = "佩戴中",
                            tint = Color.White,
                            modifier = Modifier.size(11.dp),
                        )
                    }
                } else if (!unlocked) {
                    Icon(
                        imageVector = Icons.Rounded.Lock,
                        contentDescription = "未解锁",
                        tint = Color.White.copy(alpha = 0.90f),
                        modifier = Modifier.size(11.dp),
                    )
                }
            }
        }
        Text(
            text = "${edition.sealGlyph}·${edition.title}",
            color = if (selected) palette.inkPrimary else (if (unlocked) palette.labelColor else palette.subtleLabelColor),
            fontSize = 11.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
