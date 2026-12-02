package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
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
import com.claudeshield.mobile.ui.components.RiskGradeBadge
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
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
        // Header row
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                AegisEmblemCanvas(size = 34.dp)
                Column {
                    Text(
                        text = "Claude Shield",
                        color = palette.inkPrimary,
                        fontSize = 20.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "Android 防护雷达 · v${state.coreVersion}",
                        color = palette.subtleLabelColor,
                        fontSize = 11.5.sp,
                    )
                }
            }
            ShieldChip(
                text = if (state.vpnActive) "系统 VPN 已连接" else "未检测到 VPN",
                tone = if (state.vpnActive) ChipTone.GOOD else ChipTone.WARN,
                dotColor = if (state.vpnActive) palette.safeJade else palette.warnAmber,
            )
        }

        // Hero Exit Card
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
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.Top,
            ) {
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        text = "当前出口与 0ms 闸门",
                        color = palette.subtleLabelColor,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                    )
                    Text(
                        text = report?.exitIp?.takeIf { it.isNotBlank() } ?: "待核验出口",
                        color = palette.inkPrimary,
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val geoLine = if (report != null && report.countryCode != "??") {
                        "${report.country} · ${report.city} (${report.countryCode})"
                    } else {
                        "点击下方按钮执行 4 源纯净度体检"
                    }
                    Text(
                        text = geoLine,
                        color = palette.labelColor,
                        fontSize = 13.sp,
                    )
                }
                Spacer(modifier = Modifier.width(12.dp))
                RiskGradeBadge(grade = grade, size = 48.dp)
            }

            Spacer(modifier = Modifier.height(14.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                val gateLabel = when {
                    !state.gateStatus.running -> "闸门待机（按需启动）"
                    state.gateStatus.isOpen -> "0ms 闸门放行 · :${state.gateStatus.port}"
                    else -> "闸门冻结 · ${state.gateStatus.mode}"
                }
                ShieldChip(
                    text = gateLabel,
                    tone = when {
                        state.gateStatus.isOpen -> ChipTone.GOOD
                        state.gateStatus.running -> ChipTone.WARN
                        else -> ChipTone.NEUTRAL
                    },
                )
                val latency = report?.apiLatencyMs?.let { "${it} ms" } ?: "-- ms"
                ShieldChip(
                    text = "API $latency",
                    tone = ChipTone.NEUTRAL,
                )
            }

            if (report != null) {
                Spacer(modifier = Modifier.height(12.dp))
                Text(
                    text = report.riskHeadline,
                    color = palette.labelColor,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                )
            }

            Spacer(modifier = Modifier.height(16.dp))
            // Primary Launch Aegis CTA
            Button(
                onClick = onLaunchAegis,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp),
                shape = RoundedCornerShape(ShieldRadius.control),
                colors = ButtonDefaults.buttonColors(
                    containerColor = palette.primaryCtaBg,
                    contentColor = palette.primaryCtaFg,
                ),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Public,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text(
                    text = "启动 Aegis 安全浏览器",
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }

            Spacer(modifier = Modifier.height(10.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                OutlinedButton(
                    onClick = onRunAudit,
                    enabled = !state.auditLoading,
                    modifier = Modifier
                        .weight(1f)
                        .height(42.dp),
                    shape = RoundedCornerShape(ShieldRadius.control),
                    contentPadding = PaddingValues(horizontal = 10.dp),
                ) {
                    if (state.auditLoading) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(16.dp),
                            strokeWidth = 2.dp,
                            color = palette.claudeTerracotta,
                        )
                    } else {
                        Icon(
                            imageVector = Icons.Rounded.Refresh,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(
                        text = if (state.auditLoading) "检测中…" else "一键纯净体检",
                        fontSize = 13.sp,
                    )
                }

                OutlinedButton(
                    onClick = onScanCoopQr,
                    modifier = Modifier
                        .weight(1f)
                        .height(42.dp),
                    shape = RoundedCornerShape(ShieldRadius.control),
                    contentPadding = PaddingValues(horizontal = 10.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.QrCodeScanner,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(text = "扫码协同 / 体检", fontSize = 13.sp)
                }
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
                            text = "检测到当前系统 WebView（${state.webViewCaps.webViewVersion}）不支持 ProfileStore 多容器隔离（需 Chromium ≥ 119）。0ms 闸门仍可正常工作，升级系统 WebView 后自动解锁物理分身隔离。",
                            color = palette.labelColor,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                    }
                }
            }
        }

        // Foreground low-power network-change radar toggle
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
                            .size(38.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(
                                if (state.radarSnapshot.running) palette.jadePillBg else palette.recessedTray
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
                                "低功耗监听 Wi-Fi / 5G 与 VPN 断连，异常立即预警"
                            } else {
                                "不抢占 VPN 槽位，切网或 VPN 掉线时 0ms 熔断并弹窗提醒"
                            },
                            color = palette.labelColor,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                    }
                }
                Spacer(modifier = Modifier.width(8.dp))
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

        // Quick Space Switcher Strip
        if (state.spacesStore.spaces.isNotEmpty()) {
            ShieldCard(padding = 16.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "当前身份空间",
                        color = palette.inkPrimary,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "共 ${state.spacesStore.spaces.size} 个",
                        color = palette.subtleLabelColor,
                        fontSize = 12.sp,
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
                            color = if (selected) accent.copy(alpha = 0.14f) else palette.recessedTray,
                            border = BorderStroke(
                                width = if (selected) 1.4.dp else 1.dp,
                                color = if (selected) accent else palette.cardBorder,
                            ),
                            modifier = Modifier.clickable {
                                if (!selected) onSwitchSpace(space.id)
                            },
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 9.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(7.dp),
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
                                    )
                                    Text(
                                        text = space.expectedIp.ifBlank { "自动跟随当前出口" },
                                        color = palette.subtleLabelColor,
                                        fontSize = 10.5.sp,
                                        fontFamily = FontFamily.Monospace,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }

        // Honest capability notice
        NetworkOnlyBanner()
        Spacer(modifier = Modifier.height(8.dp))
    }
}
