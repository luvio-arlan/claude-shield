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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material.icons.rounded.VisibilityOff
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.GuardianRankEdition
import com.claudeshield.mobile.core.GuardianSerialStore
import com.claudeshield.mobile.core.ShieldEvent
import com.claudeshield.mobile.ui.components.GuardianCardFinish
import com.claudeshield.mobile.ui.components.GuardianGallerySheet
import com.claudeshield.mobile.ui.components.GuardianIdCard
import com.claudeshield.mobile.ui.components.ShieldBrandMark
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldProgressBar
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldPaletteTokens
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

/** What the pass shows instead of a fake number when the registry cannot be reached. */
internal fun guardianSerialLabel(serial: String, syncing: Boolean): String = when {
    serial != GuardianSerialStore.PLACEHOLDER_SERIAL -> serial
    syncing -> "编号领取中"
    else -> "编号待领取"
}

@Composable
fun EventsScreen(
    state: ShieldUiState,
    onEquipGuardianLevel: (Int?) -> Unit,
    onRetrySerial: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val summary = state.eventsSummary
    val worn = state.displayedGuardianEdition
    var showGallery by remember { mutableStateOf(false) }
    var galleryLevel by remember { mutableIntStateOf(worn.level) }
    val openGallery: (Int) -> Unit = { lv ->
        galleryLevel = lv
        showGallery = true
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("守护记录", color = palette.inkPrimary, fontSize = 26.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.4).sp)
            Text("所有记录只保存在这台手机上", color = palette.subtleLabelColor, fontSize = 13.5.sp)
        }

        GuardianIdCard(
            edition = worn,
            serialText = guardianSerialLabel(state.guardianSerial, state.guardianSerialSyncing),
            holderLabel = "已守护 ${summary.guardedDays} 天",
            holderLevel = state.guardianRank.level,
            interactiveTilt = true,
            onClick = { openGallery(worn.level) },
        )

        if (state.guardianSerial == GuardianSerialStore.PLACEHOLDER_SERIAL && !state.guardianSerialSyncing) {
            SerialUnavailableRow(onRetry = onRetrySerial)
        }

        RankProgressCard(
            rank = state.guardianRank,
            power = state.guardianPower,
            onOpenGallery = { openGallery(state.guardianRank.level) },
        )

        StatsGrid(
            protections = summary.protections,
            gateTrips = summary.gateTrips,
            telemetry = summary.telemetryBlocked,
            leaks = summary.leaksBlocked,
        )

        TimelineCard(events = state.events)
        Spacer(modifier = Modifier.height(8.dp))
    }

    if (showGallery) {
        GuardianGallerySheet(
            currentRank = state.guardianRank,
            power = state.guardianPower,
            serialText = guardianSerialLabel(state.guardianSerial, state.guardianSerialSyncing),
            guardedDays = summary.guardedDays,
            equippedLevel = state.equippedGuardianLevel,
            initialLevel = galleryLevel,
            onEquipLevel = onEquipGuardianLevel,
            onDismiss = { showGallery = false },
        )
    }
}

@Composable
private fun SerialUnavailableRow(onRetry: () -> Unit) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(ShieldRadius.control))
            .background(palette.amberBannerBg)
            .border(1.dp, palette.amberBannerBorder, RoundedCornerShape(ShieldRadius.control))
            .padding(start = 14.dp, end = 8.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("编号服务暂时连不上", color = palette.inkPrimary, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Text("防护不受影响，联网后会自动领取", color = palette.labelColor, fontSize = 12.5.sp)
        }
        ShieldPillButton(text = "重试", icon = Icons.Rounded.Refresh, onClick = onRetry)
    }
}

@Composable
private fun RankProgressCard(rank: GuardianRankEdition, power: Int, onOpenGallery: () -> Unit) {
    val palette = LocalShieldPalette.current
    val next = GuardianRankEdition.nextRank(rank)
    val span = if (next != null) (next.minPower - rank.minPower).coerceAtLeast(1) else 1
    val progress = if (next != null) ((power - rank.minPower).toFloat() / span).coerceIn(0f, 1f) else 1f
    val finish = remember(rank.level) { GuardianCardFinish.forLevel(rank.level) }

    ShieldCard(padding = 18.dp) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(ShieldRadius.control))
                .clickable(onClick = onOpenGallery),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(GuardianCardFinish.SealVermilion),
                contentAlignment = Alignment.Center,
            ) {
                Text(rank.sealGlyph, color = Color(0xFFFDF2E6), fontSize = 20.sp, fontWeight = FontWeight.Bold)
            }
            Spacer(modifier = Modifier.width(14.dp))
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(rank.title, color = palette.inkPrimary, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                Text(rank.realm.name, color = palette.subtleLabelColor, fontSize = 13.sp)
            }
            Text("卡册", color = palette.claudeTerracotta, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Icon(
                Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                contentDescription = null,
                tint = palette.claudeTerracotta,
                modifier = Modifier.size(20.dp),
            )
        }
        Spacer(modifier = Modifier.height(16.dp))
        ShieldProgressBar(
            progress = progress,
            height = 8.dp,
            fillColors = listOf(finish.foilPrimary, palette.claudeTerracotta),
        )
        Spacer(modifier = Modifier.height(10.dp))
        Row(modifier = Modifier.fillMaxWidth()) {
            Text("守护值 $power", color = palette.labelColor, fontSize = 13.sp, modifier = Modifier.weight(1f))
            Text(
                text = if (next != null) "再 ${(next.minPower - power).coerceAtLeast(0)} 升「${next.title}」" else "已到最高品",
                color = palette.subtleLabelColor,
                fontSize = 13.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun StatsGrid(protections: Long, gateTrips: Long, telemetry: Long, leaks: Long) {
    val palette = LocalShieldPalette.current
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text("本周", color = palette.inkPrimary, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            StatTile("主动守护", protections, Icons.Rounded.VerifiedUser, palette.safeJade, Modifier.weight(1f))
            StatTile("闸门拦截", gateTrips, Icons.Rounded.Bolt, palette.warnAmber, Modifier.weight(1f))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            StatTile("遥测拦截", telemetry, Icons.Rounded.VisibilityOff, palette.claudeTerracotta, Modifier.weight(1f))
            StatTile("泄露拦截", leaks, Icons.Rounded.Shield, palette.dangerCrimson, Modifier.weight(1f))
        }
    }
}

@Composable
private fun StatTile(label: String, value: Long, icon: ImageVector, accent: Color, modifier: Modifier) {
    val palette = LocalShieldPalette.current
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(ShieldRadius.subcard))
            .background(palette.cardSurface)
            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .size(32.dp)
                .clip(CircleShape)
                .background(accent.copy(alpha = 0.12f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = accent, modifier = Modifier.size(17.dp))
        }
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = value.toString(),
                color = palette.inkPrimary,
                fontSize = 26.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(label, color = palette.labelColor, fontSize = 13.sp)
        }
    }
}

@Composable
private fun TimelineCard(events: List<ShieldEvent>) {
    val palette = LocalShieldPalette.current
    ShieldCard(padding = 18.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("最近事件", color = palette.inkPrimary, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
            if (events.isNotEmpty()) {
                Text("${events.size} 条", color = palette.subtleLabelColor, fontSize = 13.sp)
            }
        }
        if (events.isEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 28.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                ShieldBrandMark(size = 56.dp, modifier = Modifier.alpha(0.85f))
                Text("还没有记录", color = palette.inkPrimary, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text(
                    "体检、切换空间或拦截后会出现在这里",
                    color = palette.subtleLabelColor,
                    fontSize = 13.sp,
                    textAlign = TextAlign.Center,
                )
            }
            return@ShieldCard
        }
        val grouped = remember(events) { events.take(60).groupBy { dayLabel(it.ts) } }
        grouped.forEach { (day, items) ->
            Spacer(modifier = Modifier.height(14.dp))
            Text(day, color = palette.subtleLabelColor, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
            items.forEach { EventRow(it) }
        }
    }
}

@Composable
private fun EventRow(event: ShieldEvent) {
    val palette = LocalShieldPalette.current
    val info = describeEvent(event, palette)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(36.dp)
                .clip(CircleShape)
                .background(info.tint.copy(alpha = 0.12f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(info.icon, contentDescription = null, tint = info.tint, modifier = Modifier.size(18.dp))
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(info.title, color = palette.inkPrimary, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (info.subtitle.isNotBlank()) {
                Text(info.subtitle, color = palette.subtleLabelColor, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Spacer(modifier = Modifier.width(8.dp))
        Text(timeLabel(event.ts), color = palette.subtleLabelColor, fontSize = 12.5.sp)
    }
}

private data class EventDisplayInfo(val title: String, val subtitle: String, val icon: ImageVector, val tint: Color)

private fun describeEvent(event: ShieldEvent, palette: ShieldPaletteTokens): EventDisplayInfo = when (event.kind) {
    "gate_trip" -> EventDisplayInfo(
        "闸门拦截流量",
        when (event.detail) {
            "drift" -> "出口 IP 变了"
            "offline" -> "代理断开"
            "wake" -> "唤醒后复核"
            else -> "出口未确认"
        },
        Icons.Rounded.Bolt,
        palette.warnAmber,
    )
    "gate_restore" -> EventDisplayInfo("恢复放行", "出口已重新确认", Icons.Rounded.VerifiedUser, palette.safeJade)
    "leak_blocked" -> EventDisplayInfo("拦截直连请求", "${event.count} 次", Icons.Rounded.Shield, palette.dangerCrimson)
    "telemetry_blocked" -> EventDisplayInfo("拦截遥测", "${event.count} 次", Icons.Rounded.VisibilityOff, palette.claudeTerracotta)
    "purity_change" -> EventDisplayInfo("纯净度变化", event.detail, Icons.Rounded.AutoAwesome, palette.warnAmber)
    "profile_switch" -> EventDisplayInfo("切换空间", "", Icons.Rounded.Layers, palette.safeJade)
    "space_purify" -> EventDisplayInfo("空间净尘", "已换新容器", Icons.Rounded.CleaningServices, palette.safeJade)
    else -> EventDisplayInfo("防护事件", event.detail, Icons.Rounded.Shield, palette.subtleLabelColor)
}

private fun dayLabel(epochSecs: Long): String {
    if (epochSecs <= 0L) return "更早"
    val cal = Calendar.getInstance().apply { timeInMillis = epochSecs * 1000L }
    val today = Calendar.getInstance()
    val dayDiff = ((startOfDay(today) - startOfDay(cal)) / 86_400_000L).toInt()
    return when (dayDiff) {
        0 -> "今天"
        1 -> "昨天"
        else -> SimpleDateFormat("M月d日", Locale.CHINA).format(Date(epochSecs * 1000L))
    }
}

private fun startOfDay(cal: Calendar): Long = (cal.clone() as Calendar).apply {
    set(Calendar.HOUR_OF_DAY, 0)
    set(Calendar.MINUTE, 0)
    set(Calendar.SECOND, 0)
    set(Calendar.MILLISECOND, 0)
}.timeInMillis

private fun timeLabel(epochSecs: Long): String =
    if (epochSecs <= 0L) "--:--" else SimpleDateFormat("HH:mm", Locale.CHINA).format(Date(epochSecs * 1000L))
