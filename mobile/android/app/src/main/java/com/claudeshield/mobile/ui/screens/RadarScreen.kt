package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.ArrowOutward
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.claudeshield.mobile.core.RiskScale
import com.claudeshield.mobile.core.RiskTone
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.NetworkOnlyBanner
import com.claudeshield.mobile.ui.components.PurityScoreRing
import com.claudeshield.mobile.ui.components.ShieldBrandMark
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldPrimaryButton
import com.claudeshield.mobile.ui.components.ShieldSecondaryButton
import com.claudeshield.mobile.ui.components.formatGateStatusHeadline
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun RadarScreen(
    state: ShieldUiState,
    onLaunchAegis: () -> Unit,
    onRunAudit: () -> Unit,
    onToggleRadar: (Boolean) -> Unit,
    onSwitchSpace: (String) -> Unit,
    onManageSpaces: () -> Unit,
    onScanCoopQr: () -> Unit,
    onOpenOnboarding: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val haptic = LocalHapticFeedback.current
    val soundEnabled by ShieldSoundEngine.enabled.collectAsStateWithLifecycle()
    val report = state.auditReport
    val grade = report?.grade ?: "?"
    val tone = RiskScale.toneForGrade(grade)
    val heroTint = when (tone) {
        RiskTone.GOOD -> palette.safeJade
        RiskTone.WARN -> palette.warnAmber
        RiskTone.DANGER -> palette.dangerCrimson
        RiskTone.UNKNOWN -> palette.claudeTerracotta
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        // Editorial Top Bar: Brand + Onboarding Pill + Sound Toggle + VPN Chip
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.weight(1f),
            ) {
                ShieldBrandMark(size = 36.dp)
                Column {
                    Text(
                        text = "Claude Shield",
                        color = palette.inkPrimary,
                        fontSize = 19.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.3).sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = "Android 雷达 · v${state.coreVersion}",
                        color = palette.subtleLabelColor,
                        fontSize = 11.5.sp,
                        fontFamily = FontFamily.Monospace,
                    )
                }
            }
            Spacer(modifier = Modifier.width(6.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                // Subtle onboarding re-entry pill
                Row(
                    modifier = Modifier
                        .height(30.dp)
                        .clip(RoundedCornerShape(999.dp))
                        .background(palette.recessedTray)
                        .border(1.dp, palette.cardBorder, RoundedCornerShape(999.dp))
                        .clickable {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                            onOpenOnboarding()
                        }
                        .padding(horizontal = 9.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.AutoAwesome,
                        contentDescription = "配置引导",
                        tint = palette.claudeTerracotta,
                        modifier = Modifier.size(13.dp),
                    )
                    Text(
                        text = "引导",
                        color = palette.inkPrimary,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }

                // Sound mute/unmute icon button
                Box(
                    modifier = Modifier
                        .size(30.dp)
                        .clip(CircleShape)
                        .background(palette.recessedTray)
                        .border(1.dp, palette.cardBorder, CircleShape)
                        .clickable {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            ShieldSoundEngine.toggleEnabled()
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = if (soundEnabled) Icons.AutoMirrored.Rounded.VolumeUp else Icons.AutoMirrored.Rounded.VolumeOff,
                        contentDescription = if (soundEnabled) "关闭音效" else "开启音效",
                        tint = if (soundEnabled) palette.inkPrimary else palette.subtleLabelColor,
                        modifier = Modifier.size(15.dp),
                    )
                }

                ShieldChip(
                    text = if (state.vpnActive) "VPN" else "未连 VPN",
                    tone = if (state.vpnActive) ChipTone.GOOD else ChipTone.WARN,
                    dotColor = if (state.vpnActive) palette.safeJade else palette.warnAmber,
                )
            }
        }

        // Hero Exit & 0ms Gate Stage with subtle top radial wash tinted by risk tone
        ShieldCard(
            borderColor = when (tone) {
                RiskTone.GOOD -> palette.jadePillBorder
                RiskTone.WARN -> palette.amberBannerBorder
                RiskTone.DANGER -> palette.dangerBannerBorder
                RiskTone.UNKNOWN -> palette.cardBorder
            },
            padding = 0.dp,
        ) {
            Box(modifier = Modifier.fillMaxWidth()) {
                Canvas(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(140.dp),
                ) {
                    drawCircle(
                        brush = Brush.radialGradient(
                            colors = listOf(
                                heroTint.copy(alpha = if (palette.isDark) 0.16f else 0.09f),
                                Color.Transparent,
                            ),
                            center = Offset(size.width * 0.25f, 0f),
                            radius = size.width * 0.72f,
                        ),
                        radius = size.width * 0.72f,
                        center = Offset(size.width * 0.25f, 0f),
                    )
                }

                Column(modifier = Modifier.padding(20.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        PurityScoreRing(
                            score = report?.purityScore,
                            grade = grade,
                            diameter = 92.dp,
                            loading = state.auditLoading,
                        )
                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(
                                text = report?.exitIp?.takeIf { it.isNotBlank() } ?: "待核验出口 IP",
                                color = palette.inkPrimary,
                                fontSize = 20.sp,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = if (report != null && report.countryCode != "??") {
                                    listOf(report.country, report.city)
                                        .filter { it.isNotBlank() }
                                        .joinToString(" · ")
                                        .ifBlank { report.countryCode }
                                } else {
                                    "点击下方按钮执行出口纯净度体检"
                                },
                                color = palette.labelColor,
                                fontSize = 13.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            FlowRow(
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                val latency = report?.apiLatencyMs?.let { "$it ms" } ?: "-- ms"
                                ShieldChip(
                                    text = if (report != null && report.countryCode != "??") {
                                        "${report.countryCode} · $latency"
                                    } else {
                                        "延迟 $latency"
                                    },
                                    tone = if (report?.apiLatencyMs != null && report.apiLatencyMs < 600) ChipTone.GOOD else ChipTone.NEUTRAL,
                                )
                                if (report != null && report.ipType.isNotBlank()) {
                                    ShieldChip(
                                        text = report.ipType,
                                        tone = if (report.isResidential) ChipTone.GOOD else ChipTone.WARN,
                                    )
                                }
                            }
                        }
                    }

                    Spacer(modifier = Modifier.height(16.dp))
                    // Recessed 0ms Gate Status Strip (plain commercial Chinese via formatGateStatusHeadline)
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(ShieldRadius.control))
                            .background(palette.recessedTray)
                            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
                            .padding(horizontal = 14.dp, vertical = 11.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        val dotColor = when {
                            state.gateStatus.isOpen -> palette.safeJade
                            state.gateStatus.running -> palette.warnAmber
                            else -> palette.subtleLabelColor
                        }
                        Box(
                            modifier = Modifier
                                .size(8.dp)
                                .clip(CircleShape)
                                .background(dotColor),
                        )
                        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(
                                text = "0ms 本地安全闸门",
                                color = palette.subtleLabelColor,
                                fontSize = 11.5.sp,
                            )
                            Text(
                                text = formatGateStatusHeadline(state.gateStatus),
                                color = palette.inkPrimary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    if (report != null) {
                        Spacer(modifier = Modifier.height(12.dp))
                        Text(
                            text = report.riskHeadline,
                            color = palette.labelColor,
                            fontSize = 13.sp,
                            lineHeight = 19.sp,
                        )
                    }

                    Spacer(modifier = Modifier.height(18.dp))
                    ShieldPrimaryButton(
                        text = "启动 Aegis 安全浏览器",
                        icon = Icons.Rounded.Public,
                        trailingIcon = Icons.Rounded.ArrowOutward,
                        onClick = onLaunchAegis,
                        height = 52.dp,
                        modifier = Modifier.fillMaxWidth(),
                    )

                    Spacer(modifier = Modifier.height(10.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        ShieldSecondaryButton(
                            text = if (state.auditLoading) "正在体检" else "一键体检",
                            icon = Icons.Rounded.Refresh,
                            loading = state.auditLoading,
                            onClick = onRunAudit,
                            height = 46.dp,
                            modifier = Modifier.weight(1f),
                        )
                        ShieldSecondaryButton(
                            text = "扫码体检",
                            icon = Icons.Rounded.QrCodeScanner,
                            onClick = onScanCoopQr,
                            height = 46.dp,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }

        // Honest multi-profile capability warning if system WebView < 119
        if (!state.webViewCaps.multiProfileSupported) {
            ShieldCard(
                containerColor = palette.amberBannerBg,
                borderColor = palette.amberBannerBorder,
                padding = 16.dp,
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.WarningAmber,
                        contentDescription = null,
                        tint = palette.warnAmber,
                        modifier = Modifier.size(18.dp),
                    )
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(
                            text = "多空间需要更新系统 WebView",
                            color = palette.warnAmber,
                            fontSize = 13.5.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = "当前 WebView 版本 ${state.webViewCaps.webViewVersion} 太旧，暂时只能用一个空间。防护不受影响，在应用商店更新「Android System WebView」后自动开启。",
                            color = palette.labelColor,
                            fontSize = 12.5.sp,
                            lineHeight = 18.sp,
                        )
                    }
                }
            }
        }

        // Background Network Change Radar Card
        ShieldCard(padding = 18.dp) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        modifier = Modifier
                            .size(42.dp)
                            .clip(RoundedCornerShape(13.dp))
                            .background(
                                if (state.radarSnapshot.running) palette.jadePillBg else palette.recessedTray,
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Radar,
                            contentDescription = null,
                            tint = if (state.radarSnapshot.running) palette.safeJade else palette.labelColor,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(
                            text = "后台网络异动雷达",
                            color = palette.inkPrimary,
                            fontSize = 15.5.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = if (state.radarSnapshot.running) {
                                "低功耗监听 Wi-Fi / 5G 与 VPN 掉线，异常即刻熔断预警"
                            } else {
                                "不抢占 VPN 槽位，切网或代理断连瞬间 0ms 熔断提醒"
                            },
                            color = palette.labelColor,
                            fontSize = 12.5.sp,
                            lineHeight = 17.5.sp,
                        )
                    }
                }
                Spacer(modifier = Modifier.width(10.dp))
                Switch(
                    checked = state.radarSnapshot.running,
                    onCheckedChange = { enable ->
                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        ShieldSoundEngine.play(
                            if (enable) ShieldSoundEngine.UiSound.TOGGLE_ON else ShieldSoundEngine.UiSound.TOGGLE_OFF,
                        )
                        onToggleRadar(enable)
                    },
                    colors = SwitchDefaults.colors(
                        checkedThumbColor = palette.cardSurface,
                        checkedTrackColor = palette.safeJade,
                    ),
                )
            }
        }

        // Quick Space Switcher Card
        if (state.spacesStore.spaces.isNotEmpty()) {
            ShieldCard(padding = 18.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "身份空间快切",
                        color = palette.inkPrimary,
                        fontSize = 15.5.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    ShieldPillButton(
                        text = "管理 ${state.spacesStore.spaces.size} 个",
                        trailingIcon = Icons.Rounded.ChevronRight,
                        onClick = onManageSpaces,
                    )
                }
                Spacer(modifier = Modifier.height(12.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    state.spacesStore.spaces.forEach { space ->
                        val selected = space.id == state.spacesStore.activeSpaceId
                        val accent = palette.spaceAccent(space.color)
                        Surface(
                            shape = RoundedCornerShape(ShieldRadius.control),
                            color = if (selected) accent.copy(alpha = 0.13f) else palette.recessedTray,
                            border = BorderStroke(
                                width = if (selected) 1.3.dp else 1.dp,
                                color = if (selected) accent else palette.cardBorder,
                            ),
                            modifier = Modifier.clickable {
                                if (!selected) {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                                    onSwitchSpace(space.id)
                                }
                            },
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 13.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(8.dp)
                                        .clip(CircleShape)
                                        .background(accent),
                                )
                                Column {
                                    Text(
                                        text = space.name,
                                        color = palette.inkPrimary,
                                        fontSize = 13.5.sp,
                                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                        maxLines = 1,
                                    )
                                    Text(
                                        text = space.expectedIp.ifBlank { "自动跟随当前出口" },
                                        color = palette.subtleLabelColor,
                                        fontSize = 11.sp,
                                        fontFamily = FontFamily.Monospace,
                                        maxLines = 1,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }

        NetworkOnlyBanner()
        Spacer(modifier = Modifier.height(112.dp))
    }
}
