package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.material.icons.rounded.ArrowOutward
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.RiskScale
import com.claudeshield.mobile.core.RiskTone
import com.claudeshield.mobile.ui.components.AegisEmblemCanvas
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.NetworkOnlyBanner
import com.claudeshield.mobile.ui.components.PurityScoreRing
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldPrimaryButton
import com.claudeshield.mobile.ui.components.ShieldSecondaryButton
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState

@Composable
fun RadarScreen(
    state: ShieldUiState,
    onLaunchAegis: () -> Unit,
    onRunAudit: () -> Unit,
    onToggleRadar: (Boolean) -> Unit,
    onSwitchSpace: (String) -> Unit,
    onManageSpaces: () -> Unit,
    onScanCoopQr: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val report = state.auditReport
    val grade = report?.grade ?: "?"
    val tone = RiskScale.toneForGrade(grade)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        // Editorial Top Bar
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
                AegisEmblemCanvas(size = 36.dp)
                Column {
                    Text(
                        text = "Claude Shield",
                        color = palette.inkPrimary,
                        fontSize = 20.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.3).sp,
                        maxLines = 1,
                    )
                    Text(
                        text = "Android 雷达 · v${state.coreVersion}",
                        color = palette.subtleLabelColor,
                        fontSize = 11.5.sp,
                        fontFamily = FontFamily.Monospace,
                    )
                }
            }
            Spacer(modifier = Modifier.width(8.dp))
            ShieldChip(
                text = if (state.vpnActive) "VPN 已连接" else "未开启 VPN",
                tone = if (state.vpnActive) ChipTone.GOOD else ChipTone.WARN,
                dotColor = if (state.vpnActive) palette.safeJade else palette.warnAmber,
            )
        }

        // Hero Exit & 0ms Gate Stage
        ShieldCard(
            borderColor = when (tone) {
                RiskTone.GOOD -> palette.jadePillBorder
                RiskTone.WARN -> palette.amberBannerBorder
                RiskTone.DANGER -> palette.dangerBannerBorder
                RiskTone.UNKNOWN -> palette.cardBorder
            },
            padding = 18.dp,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                PurityScoreRing(
                    score = report?.purityScore,
                    grade = grade,
                    diameter = 84.dp,
                )
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val latency = report?.apiLatencyMs?.let { "$it ms" } ?: "-- ms"
                        ShieldChip(
                            text = if (report != null && report.countryCode != "??") {
                                "${report.countryCode} · $latency"
                            } else {
                                "API $latency"
                            },
                            tone = if (report?.apiLatencyMs != null && report.apiLatencyMs < 600) ChipTone.GOOD else ChipTone.NEUTRAL,
                        )
                    }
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
                            "${report.country} · ${report.city} · ${report.ipType}"
                        } else {
                            "点击下方按钮执行 4 源纯净度体检"
                        },
                        color = palette.labelColor,
                        fontSize = 12.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Spacer(modifier = Modifier.height(14.dp))
            // Recessed 0ms Gate Status Strip
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.control))
                    .background(palette.recessedTray)
                    .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.weight(1f),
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
                    Column {
                        Text(
                            text = "0ms 本地安全闸门",
                            color = palette.subtleLabelColor,
                            fontSize = 11.sp,
                        )
                        Text(
                            text = when {
                                !state.gateStatus.running -> "按需待机（打开 Aegis 自动启动）"
                                state.gateStatus.isOpen -> "已放行护航 · 127.0.0.1:${state.gateStatus.port}"
                                else -> "安全冻结 · ${state.gateStatus.mode}"
                            },
                            color = palette.inkPrimary,
                            fontSize = 12.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            if (report != null) {
                Spacer(modifier = Modifier.height(11.dp))
                Text(
                    text = report.riskHeadline,
                    color = palette.labelColor,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                )
            }

            Spacer(modifier = Modifier.height(16.dp))
            ShieldPrimaryButton(
                text = "启动 Aegis 安全浏览器",
                icon = Icons.Rounded.Public,
                trailingIcon = Icons.Rounded.ArrowOutward,
                onClick = onLaunchAegis,
                height = 50.dp,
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
                    height = 44.dp,
                    modifier = Modifier.weight(1f),
                )
                ShieldSecondaryButton(
                    text = "扫码体检",
                    icon = Icons.Rounded.QrCodeScanner,
                    onClick = onScanCoopQr,
                    height = 44.dp,
                    modifier = Modifier.weight(1f),
                )
            }
        }

        // Honest multi-profile capability warning if system WebView < 119
        if (!state.webViewCaps.multiProfileSupported) {
            ShieldCard(
                containerColor = palette.amberBannerBg,
                borderColor = palette.amberBannerBorder,
                padding = 14.dp,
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
                            text = "多空间物理容器受限于系统 WebView",
                            color = palette.warnAmber,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = "检测到系统 WebView（${state.webViewCaps.webViewVersion}）暂不支持 ProfileStore 物理分身（需 Chromium ≥ 119）。0ms 闸门仍正常保护，升级 WebView 后自动解锁。",
                            color = palette.labelColor,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                    }
                }
            }
        }

        // Background Network Change Radar Card
        ShieldCard(padding = 16.dp) {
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
                            .size(40.dp)
                            .clip(RoundedCornerShape(12.dp))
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
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = "后台网络异动雷达",
                            color = palette.inkPrimary,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = if (state.radarSnapshot.running) {
                                "低功耗监听 Wi-Fi / 5G 与 VPN 掉线，异常即刻熔断预警"
                            } else {
                                "不抢占 VPN 槽位，切网或代理断连瞬间 0ms 熔断提醒"
                            },
                            color = palette.labelColor,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                    }
                }
                Spacer(modifier = Modifier.width(10.dp))
                Switch(
                    checked = state.radarSnapshot.running,
                    onCheckedChange = onToggleRadar,
                    colors = SwitchDefaults.colors(
                        checkedThumbColor = palette.cardSurface,
                        checkedTrackColor = palette.safeJade,
                    ),
                )
            }
        }

        // Quick Space Switcher Card
        if (state.spacesStore.spaces.isNotEmpty()) {
            ShieldCard(padding = 16.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "身份空间快切",
                        color = palette.inkPrimary,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    ShieldPillButton(
                        text = "管理 ${state.spacesStore.spaces.size} 个",
                        trailingIcon = Icons.Rounded.ChevronRight,
                        onClick = onManageSpaces,
                    )
                }
                Spacer(modifier = Modifier.height(10.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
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
                                if (!selected) onSwitchSpace(space.id)
                            },
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 9.dp),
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
                                        fontSize = 13.sp,
                                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                        maxLines = 1,
                                    )
                                    Text(
                                        text = space.expectedIp.ifBlank { "自动跟随当前出口" },
                                        color = palette.subtleLabelColor,
                                        fontSize = 10.5.sp,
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
        Spacer(modifier = Modifier.height(8.dp))
    }
}
