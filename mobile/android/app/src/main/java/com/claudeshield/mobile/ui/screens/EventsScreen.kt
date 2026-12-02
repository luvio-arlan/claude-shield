package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.GuardianSerialStore
import com.claudeshield.mobile.core.ShieldEvent
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.GuardianCardFinish
import com.claudeshield.mobile.ui.components.GuardianGallerySheet
import com.claudeshield.mobile.ui.components.GuardianIdCard
import com.claudeshield.mobile.ui.components.GuardianPromotionRoad
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldSectionHeader
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@Composable
fun EventsScreen(
    state: ShieldUiState,
    onEquipGuardianLevel: (Int?) -> Unit,
    onRetrySerial: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val summary = state.eventsSummary
    val wornEdition = state.displayedGuardianEdition
    val finish = remember(wornEdition.level) { GuardianCardFinish.forLevel(wornEdition.level) }
    var showGallery by remember { mutableStateOf(false) }
    var galleryInitialLevel by remember { mutableIntStateOf(wornEdition.level) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ShieldSectionHeader(
            title = "防护记录与通行证",
            subtitle = "仅本地统计事件类型与次数，绝不采集浏览域名或账号隐私",
            trailing = if (state.guardianSerial == GuardianSerialStore.PLACEHOLDER_SERIAL) {
                {
                    ShieldPillButton(
                        text = if (state.guardianSerialSyncing) "编号同步中" else "获取编号",
                        icon = Icons.Rounded.Refresh,
                        loading = state.guardianSerialSyncing,
                        tone = ChipTone.ACCENT,
                        onClick = onRetrySerial,
                    )
                }
            } else {
                null
            },
        )

        // Hero Guardian Collector Pass Card + Gallery Trigger + 9-Node Promotion Road
        ShieldCard(padding = 16.dp) {
            // Subtle glaze ambient glow at top
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(
                        Brush.verticalGradient(
                            listOf(
                                finish.foilPrimary.copy(alpha = if (palette.isDark) 0.10f else 0.055f),
                                Color.Transparent,
                            ),
                        ),
                    ),
            ) {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GuardianIdCard(
                        edition = wornEdition,
                        serialText = state.guardianSerial,
                        holderLabel = "累计守护 ${summary.guardedDays} 天",
                        holderLevel = state.guardianRank.level,
                        interactiveTilt = true,
                        onClick = {
                            galleryInitialLevel = wornEdition.level
                            showGallery = true
                        },
                    )

                    // Dedicated clickable gallery plaque directly below the 3D card
                    Row(
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.recessedTray)
                            .border(1.dp, palette.cardBorder, RoundedCornerShape(999.dp))
                            .clickable {
                                galleryInitialLevel = wornEdition.level
                                showGallery = true
                            }
                            .padding(horizontal = 13.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.AutoAwesome,
                            contentDescription = null,
                            tint = palette.claudeTerracotta,
                            modifier = Modifier.size(13.dp),
                        )
                        Text(
                            text = "${wornEdition.lightName} · 点击打开九品卡册",
                            color = palette.inkPrimary,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                        Icon(
                            imageVector = Icons.Rounded.ChevronRight,
                            contentDescription = null,
                            tint = palette.subtleLabelColor,
                            modifier = Modifier.size(14.dp),
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.height(14.dp))
            HorizontalDivider(color = palette.dividerColor)
            Spacer(modifier = Modifier.height(14.dp))

            GuardianPromotionRoad(
                currentRank = state.guardianRank,
                power = state.guardianPower,
                onSelectRank = { lv ->
                    galleryInitialLevel = lv
                    showGallery = true
                },
                onOpenGallery = {
                    galleryInitialLevel = wornEdition.level
                    showGallery = true
                },
            )
        }

        // Weekly Metrics Strip (4 clean BoardUI tiles, zero muddy shadows)
        ShieldCard(padding = 16.dp) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "本周本地守护统计",
                    color = palette.inkPrimary,
                    fontSize = 15.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                ShieldChip(
                    text = "已护航 ${summary.guardedDays} 天",
                    tone = if (summary.guardedDays > 0) ChipTone.GOOD else ChipTone.NEUTRAL,
                )
            }
            Spacer(modifier = Modifier.height(12.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                EventStatTile("主动守护", "${summary.protections}", palette.safeJade, Modifier.weight(1f))
                EventStatTile("闸门熔断", "${summary.gateTrips}", palette.warnAmber, Modifier.weight(1f))
                EventStatTile("拦截遥测", "${summary.telemetryBlocked}", palette.claudeTerracotta, Modifier.weight(1f))
                EventStatTile("泄露拦截", "${summary.leaksBlocked}", palette.dangerCrimson, Modifier.weight(1f))
            }
        }

        // Local Events Timeline
        ShieldCard(padding = 16.dp) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "近期本地事件",
                    color = palette.inkPrimary,
                    fontSize = 15.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                ShieldChip(text = "${state.events.size} 条", tone = ChipTone.NEUTRAL)
            }
            Spacer(modifier = Modifier.height(12.dp))
            if (state.events.isEmpty()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.subcard))
                        .background(palette.recessedTray)
                        .padding(horizontal = 16.dp, vertical = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.VerifiedUser,
                        contentDescription = null,
                        tint = palette.safeJade,
                        modifier = Modifier.size(26.dp),
                    )
                    Text(
                        text = "静默就位 · 暂无风险拦截记录",
                        color = palette.inkPrimary,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "当你执行纯净度体检、切换身份空间、触发 0ms 闸门或空间净尘后，会在此自动沉淀本地时间轴。",
                        color = palette.labelColor,
                        fontSize = 12.sp,
                        lineHeight = 17.5.sp,
                    )
                }
            } else {
                val visible = state.events.take(40)
                visible.forEachIndexed { idx, event ->
                    ShieldEventRow(event = event)
                    if (idx < visible.lastIndex) {
                        HorizontalDivider(
                            color = palette.dividerColor,
                            modifier = Modifier.padding(vertical = 10.dp),
                        )
                    }
                }
            }
        }
        Spacer(modifier = Modifier.height(8.dp))
    }

    if (showGallery) {
        GuardianGallerySheet(
            currentRank = state.guardianRank,
            power = state.guardianPower,
            serialText = state.guardianSerial,
            guardedDays = summary.guardedDays,
            equippedLevel = state.equippedGuardianLevel,
            initialLevel = galleryInitialLevel,
            onEquipLevel = onEquipGuardianLevel,
            onDismiss = { showGallery = false },
        )
    }
}

@Composable
private fun EventStatTile(
    label: String,
    value: String,
    accent: Color,
    modifier: Modifier = Modifier,
) {
    val palette = LocalShieldPalette.current
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(ShieldRadius.control))
            .background(palette.recessedTray)
            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
            .padding(horizontal = 6.dp, vertical = 11.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(
            text = value,
            color = if (value != "0") accent else palette.inkPrimary,
            fontSize = 19.sp,
            fontWeight = FontWeight.Bold,
            fontFamily = FontFamily.Monospace,
        )
        Text(
            text = label,
            color = palette.subtleLabelColor,
            fontSize = 10.5.sp,
            maxLines = 1,
        )
    }
}

@Composable
private fun ShieldEventRow(event: ShieldEvent) {
    val palette = LocalShieldPalette.current
    val info = describeEvent(event, palette)
    val timeText = formatEventTime(event.ts)

    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(11.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(
            modifier = Modifier
                .size(30.dp)
                .clip(CircleShape)
                .background(info.tint.copy(alpha = 0.14f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = info.icon,
                contentDescription = null,
                tint = info.tint,
                modifier = Modifier.size(15.dp),
            )
        }
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = info.title,
                    color = palette.inkPrimary,
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = timeText,
                    color = palette.subtleLabelColor,
                    fontSize = 11.sp,
                    fontFamily = FontFamily.Monospace,
                )
            }
            Text(
                text = info.subtitle,
                color = palette.labelColor,
                fontSize = 12.sp,
                lineHeight = 17.sp,
            )
        }
    }
}

private data class EventDisplayInfo(
    val title: String,
    val subtitle: String,
    val icon: ImageVector,
    val tint: Color,
)

private fun describeEvent(
    event: ShieldEvent,
    palette: com.claudeshield.mobile.ui.theme.ShieldPaletteTokens,
): EventDisplayInfo = when (event.kind) {
    "gate_trip" -> EventDisplayInfo(
        title = "0ms 闸门触发拦截",
        subtitle = when (event.detail) {
            "drift" -> "检测到出口 IP 漂移或封禁地区"
            "offline" -> "检测到代理/VPN 断连"
            "wake" -> "设备休眠唤醒复核期间暂停放行"
            else -> "出口状态未明，按安全优先冻结流量"
        },
        icon = Icons.Rounded.Bolt,
        tint = palette.warnAmber,
    )
    "gate_restore" -> EventDisplayInfo("安全闸门恢复放行", "出口已重新核验通过", Icons.Rounded.VerifiedUser, palette.safeJade)
    "leak_blocked" -> EventDisplayInfo("拦截异常直连请求", "累计拦截 ${event.count} 次", Icons.Rounded.Shield, palette.dangerCrimson)
    "telemetry_blocked" -> EventDisplayInfo("拦截遥测上报", "已拦截 ${event.count} 次埋点请求", Icons.Rounded.VisibilityOff, palette.claudeTerracotta)
    "purity_change" -> EventDisplayInfo("纯净度评分变化", "变动轨迹：${event.detail.ifBlank { "已完成复核" }}", Icons.Rounded.AutoAwesome, palette.warnAmber)
    "profile_switch" -> EventDisplayInfo("切换身份空间", "已原子重置上游与容器绑定", Icons.Rounded.Layers, palette.safeJade)
    "space_purify" -> EventDisplayInfo("完成空间净尘", "已轮换全新浏览器容器 UUID", Icons.Rounded.CleaningServices, palette.safeJade)
    else -> EventDisplayInfo(event.kind, event.detail.ifBlank { "次数：${event.count}" }, Icons.Rounded.Shield, palette.subtleLabelColor)
}

private fun formatEventTime(epochSecs: Long): String {
    if (epochSecs <= 0L) return "--:--"
    val fmt = SimpleDateFormat("MM-dd HH:mm", Locale.getDefault())
    return fmt.format(Date(epochSecs * 1000L))
}
