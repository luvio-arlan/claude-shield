package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.GuardianRankEdition
import com.claudeshield.mobile.core.ShieldEvent
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@Composable
fun EventsScreen(state: ShieldUiState) {
    val palette = LocalShieldPalette.current
    val summary = state.eventsSummary

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Column {
            Text(
                text = "防护记录与守护者通行证",
                color = palette.inkPrimary,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "全部事件仅保留在手机本地，仅记录事件类型与次数，绝不记录浏览域名或账号隐私",
                color = palette.subtleLabelColor,
                fontSize = 12.sp,
                lineHeight = 17.sp,
            )
        }

        // Guardian Pass Card (三境九品)
        GuardianPassCard(
            rank = state.guardianRank,
            power = state.guardianPower,
            serial = state.guardianSerial,
            guardedDays = summary.guardedDays,
        )

        // Weekly Metrics Card
        ShieldCard(padding = 16.dp) {
            Text(
                text = "本周守护统计",
                color = palette.inkPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(12.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                EventStatTile("主动守护", "${summary.protections}", Modifier.weight(1f))
                EventStatTile("闸门熔断", "${summary.gateTrips}", Modifier.weight(1f))
                EventStatTile("拦截遥测", "${summary.telemetryBlocked}", Modifier.weight(1f))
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
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                ShieldChip(text = "${state.events.size} 条", tone = ChipTone.NEUTRAL)
            }
            Spacer(modifier = Modifier.height(10.dp))
            if (state.events.isEmpty()) {
                Text(
                    text = "暂无本地防护记录。当你执行纯净度体检、切换身份空间、触发 0ms 闸门或空间净尘后，会在此沉淀时间轴。",
                    color = palette.labelColor,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                )
            } else {
                state.events.take(40).forEachIndexed { idx, event ->
                    ShieldEventRow(event = event)
                    if (idx < state.events.take(40).lastIndex) {
                        HorizontalDivider(
                            color = palette.dividerColor,
                            modifier = Modifier.padding(vertical = 9.dp),
                        )
                    }
                }
            }
        }
        Spacer(modifier = Modifier.height(8.dp))
    }
}

@Composable
private fun GuardianPassCard(
    rank: GuardianRankEdition,
    power: Int,
    serial: String,
    guardedDays: Long,
) {
    val palette = LocalShieldPalette.current
    val nextRank = GuardianRankEdition.nextRank(rank)
    val gradientColors = if (palette.isDark) {
        listOf(Color(0xFF28231D), Color(0xFF1A1714))
    } else {
        listOf(Color(0xFFFDFBF7), Color(0xFFF3ECE0))
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(ShieldRadius.card))
            .background(Brush.linearGradient(gradientColors))
            .border(1.2.dp, palette.claudeTerracotta.copy(alpha = 0.35f), RoundedCornerShape(ShieldRadius.card))
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.Top,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    text = "${rank.realm.name} · ${rank.editionName}",
                    color = palette.claudeTerracotta,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = "第${rank.sealGlyph}品 · ${rank.title}",
                    color = palette.inkPrimary,
                    fontSize = 21.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "「${rank.inscription}」 · ${rank.inscriptionSource}",
                    color = palette.labelColor,
                    fontSize = 12.sp,
                )
            }

            // Crimson seal badge
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.dangerCrimson.copy(alpha = 0.14f))
                    .border(1.2.dp, palette.dangerCrimson.copy(alpha = 0.55f), RoundedCornerShape(10.dp)),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = rank.sealGlyph,
                    color = palette.dangerCrimson,
                    fontSize = 20.sp,
                    fontWeight = FontWeight.ExtraBold,
                )
            }
        }

        Text(
            text = rank.gearDescription,
            color = palette.subtleLabelColor,
            fontSize = 11.5.sp,
        )

        if (nextRank != null) {
            val span = (nextRank.minPower - rank.minPower).coerceAtLeast(1)
            val progress = ((power - rank.minPower).toFloat() / span.toFloat()).coerceIn(0f, 1f)
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "守护值 $power · 距「${nextRank.title}」还需 ${(nextRank.minPower - power).coerceAtLeast(0)}",
                        color = palette.labelColor,
                        fontSize = 11.5.sp,
                    )
                    Text(
                        text = "${(progress * 100).toInt()}%",
                        color = palette.claudeTerracotta,
                        fontSize = 11.5.sp,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                LinearProgressIndicator(
                    progress = { progress },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(5.dp)
                        .clip(RoundedCornerShape(99.dp)),
                    color = palette.claudeTerracotta,
                    trackColor = palette.recessedTray,
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "通行证编号 $serial",
                color = palette.inkPrimary,
                fontSize = 12.sp,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = "累计守护 $guardedDays 天 · ${rank.lightName}",
                color = palette.subtleLabelColor,
                fontSize = 11.5.sp,
            )
        }
    }
}

@Composable
private fun EventStatTile(label: String, value: String, modifier: Modifier = Modifier) {
    val palette = LocalShieldPalette.current
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(ShieldRadius.control))
            .background(palette.recessedTray)
            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
            .padding(horizontal = 10.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Text(
            text = value,
            color = palette.inkPrimary,
            fontSize = 20.sp,
            fontWeight = FontWeight.Bold,
            fontFamily = FontFamily.Monospace,
        )
        Text(text = label, color = palette.subtleLabelColor, fontSize = 11.5.sp)
    }
}

@Composable
private fun ShieldEventRow(event: ShieldEvent) {
    val palette = LocalShieldPalette.current
    val (title, subtitle, dotColor) = describeEvent(event, palette)
    val timeText = formatEventTime(event.ts)

    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(
            modifier = Modifier
                .padding(top = 6.dp)
                .size(8.dp)
                .clip(CircleShape)
                .background(dotColor),
        )
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = title,
                color = palette.inkPrimary,
                fontSize = 13.5.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = subtitle,
                color = palette.labelColor,
                fontSize = 12.sp,
            )
        }
        Text(
            text = timeText,
            color = palette.subtleLabelColor,
            fontSize = 11.sp,
            fontFamily = FontFamily.Monospace,
        )
    }
}

private fun describeEvent(
    event: ShieldEvent,
    palette: com.claudeshield.mobile.ui.theme.ShieldPaletteTokens,
): Triple<String, String, Color> = when (event.kind) {
    "gate_trip" -> Triple(
        "0ms 闸门触发拦截",
        when (event.detail) {
            "drift" -> "检测到出口 IP 漂移或封禁地区"
            "offline" -> "检测到代理/VPN 断连"
            "wake" -> "设备休眠唤醒复核期间暂停放行"
            else -> "出口状态未明，按安全优先冻结流量"
        },
        palette.warnAmber,
    )
    "gate_restore" -> Triple("安全闸门恢复放行", "出口已重新核验通过", palette.safeJade)
    "leak_blocked" -> Triple("拦截异常直连请求", "累计拦截 ${event.count} 次", palette.dangerCrimson)
    "telemetry_blocked" -> Triple("拦截遥测上报", "已拦截 ${event.count} 次埋点请求", palette.claudeTerracotta)
    "purity_change" -> Triple("纯净度评分变化", "变动轨迹：${event.detail.ifBlank { "已完成复核" }}", palette.warnAmber)
    "profile_switch" -> Triple("切换身份空间", "已原子重置上游与容器绑定", palette.safeJade)
    "space_purify" -> Triple("完成空间净尘", "已轮换全新浏览器容器 UUID", palette.safeJade)
    else -> Triple(event.kind, event.detail.ifBlank { "次数：${event.count}" }, palette.subtleLabelColor)
}

private fun formatEventTime(epochSecs: Long): String {
    if (epochSecs <= 0L) return "--:--"
    val fmt = SimpleDateFormat("MM-dd HH:mm", Locale.getDefault())
    return fmt.format(Date(epochSecs * 1000L))
}
