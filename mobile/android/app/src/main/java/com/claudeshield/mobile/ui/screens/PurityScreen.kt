package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import com.claudeshield.mobile.core.MobileAuditReport
import com.claudeshield.mobile.core.RiskFactor
import com.claudeshield.mobile.core.RiskScale
import com.claudeshield.mobile.core.RiskTone
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.NetworkOnlyBanner
import com.claudeshield.mobile.ui.components.PurityScoreRing
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldPrimaryButton
import com.claudeshield.mobile.ui.components.ShieldProgressBar
import com.claudeshield.mobile.ui.components.ShieldSectionHeader
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PurityScreen(
    state: ShieldUiState,
    onRunAudit: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val report = state.auditReport

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ShieldSectionHeader(
            title = "四源纯净度体检",
            subtitle = report?.let { "检测时间：${it.checkedAt}" } ?: "与桌面端共享统一 S/A/B/C/F 评分标尺",
            trailing = {
                ShieldPillButton(
                    text = if (state.auditLoading) "检测中" else "重新检测",
                    icon = Icons.Rounded.Refresh,
                    filled = true,
                    loading = state.auditLoading,
                    onClick = onRunAudit,
                )
            },
        )

        if (report == null) {
            ShieldCard(padding = 22.dp) {
                Text(
                    text = "尚未执行移动网络纯净度检测",
                    color = palette.inkPrimary,
                    fontSize = 16.5.sp,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = "将并行探测出口归属、4 家第三方风控库、EDNS/ECS 域名解析位置、原生 IPv6 泄露及手机系统时区对齐。",
                    color = palette.labelColor,
                    fontSize = 13.sp,
                    lineHeight = 19.sp,
                )
                Spacer(modifier = Modifier.height(16.dp))
                ShieldPrimaryButton(
                    text = if (state.auditLoading) "正在执行四源体检…" else "立即开始体检",
                    icon = Icons.Rounded.Refresh,
                    loading = state.auditLoading,
                    onClick = onRunAudit,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            NetworkOnlyBanner()
            return
        }

        // Hero Score Summary Card
        ShieldCard(padding = 18.dp) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                PurityScoreRing(score = report.purityScore, grade = report.grade, diameter = 88.dp)
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = report.verdict,
                        color = palette.inkPrimary,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = report.exitIp,
                        color = palette.labelColor,
                        fontSize = 13.sp,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
                    )
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        ShieldChip(
                            text = report.ipType,
                            tone = if (report.isResidential) ChipTone.GOOD else ChipTone.WARN,
                        )
                        if (report.asn.isNotBlank()) {
                            ShieldChip(text = report.asn, tone = ChipTone.NEUTRAL)
                        }
                    }
                }
            }
            Spacer(modifier = Modifier.height(12.dp))
            Text(
                text = report.riskHeadline,
                color = palette.inkPrimary,
                fontSize = 12.5.sp,
                lineHeight = 18.5.sp,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.control))
                    .background(palette.recessedTray)
                    .padding(horizontal = 12.dp, vertical = 10.dp),
            )
        }

        FraudIntelCard(report = report)
        LeakCheckCard(report = report)
        TimezoneAlignmentCard(report = report)

        if (report.factors.isNotEmpty()) {
            ShieldCard(padding = 16.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "评分明细",
                        color = palette.inkPrimary,
                        fontSize = 15.5.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    ShieldChip(text = "${report.factors.size} 项", tone = ChipTone.NEUTRAL)
                }
                Spacer(modifier = Modifier.height(12.dp))
                report.factors.forEachIndexed { idx, factor ->
                    RiskFactorRow(factor = factor)
                    if (idx < report.factors.lastIndex) {
                        HorizontalDivider(
                            color = palette.dividerColor,
                            modifier = Modifier.padding(vertical = 10.dp),
                        )
                    }
                }
            }
        }

        NetworkOnlyBanner(
            text = report.networkOnlyNotice.ifBlank { RiskScale.NETWORK_ONLY_DISCLAIMER },
        )
        Spacer(modifier = Modifier.height(8.dp))
    }
}

@Composable
private fun FraudIntelCard(report: MobileAuditReport) {
    val palette = LocalShieldPalette.current
    ShieldCard(padding = 16.dp) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "四源欺诈风险融合",
                color = palette.inkPrimary,
                fontSize = 15.5.sp,
                fontWeight = FontWeight.SemiBold,
            )
            val fused = report.combinedFraudScore
            ShieldChip(
                text = if (fused != null) "融合 $fused / 100" else "情报源暂不可达",
                tone = when {
                    fused == null -> ChipTone.WARN
                    fused <= 15 -> ChipTone.GOOD
                    fused <= 60 -> ChipTone.WARN
                    else -> ChipTone.DANGER
                },
            )
        }
        Spacer(modifier = Modifier.height(12.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            IntelMetricTile("Scamalytics", "35%", report.scamalyticsScore, Modifier.weight(1f))
            IntelMetricTile("ProxyCheck", "25%", report.proxycheckRisk, Modifier.weight(1f))
        }
        Spacer(modifier = Modifier.height(8.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            IntelMetricTile("IPQuery", "20%", report.ipqueryRisk, Modifier.weight(1f))
            IntelMetricTile("IPPure", "20%", report.ippureFraudScore, Modifier.weight(1f))
        }
    }
}

@Composable
private fun IntelMetricTile(
    label: String,
    weight: String,
    score: Long?,
    modifier: Modifier = Modifier,
) {
    val palette = LocalShieldPalette.current
    val valueColor = when {
        score == null -> palette.subtleLabelColor
        score <= 15 -> palette.safeJade
        score <= 60 -> palette.warnAmber
        else -> palette.dangerCrimson
    }
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(ShieldRadius.control))
            .background(palette.recessedTray)
            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(text = label, color = palette.labelColor, fontSize = 11.5.sp, fontWeight = FontWeight.Medium)
            Text(text = weight, color = palette.subtleLabelColor, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
        }
        Text(
            text = score?.let { "$it / 100" } ?: "未响应",
            color = valueColor,
            fontSize = 16.sp,
            fontWeight = FontWeight.Bold,
            fontFamily = FontFamily.Monospace,
        )
        ShieldProgressBar(
            progress = score?.let { (it.coerceIn(0L, 100L) / 100f) } ?: 0f,
            height = 4.dp,
            fillColors = listOf(valueColor, valueColor),
        )
    }
}

@Composable
private fun LeakCheckCard(report: MobileAuditReport) {
    val palette = LocalShieldPalette.current
    ShieldCard(padding = 16.dp) {
        Text(
            text = "DNS (EDNS/ECS) 与 IPv6 泄露检测",
            color = palette.inkPrimary,
            fontSize = 15.5.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(modifier = Modifier.height(12.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("EDNS / ECS 域名解析", color = palette.inkPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.Medium)
                Text(
                    text = report.dnsGeo ?: report.dnsIp ?: "暂未获取到解析器归属",
                    color = palette.labelColor,
                    fontSize = 12.sp,
                )
            }
            val (dnsLabel, dnsTone) = when {
                report.dnsEcsLeak -> "ECS 泄露" to ChipTone.DANGER
                report.dnsLeak -> "DNS 泄露" to ChipTone.DANGER
                !report.dnsVerified -> "未完成" to ChipTone.WARN
                else -> "无泄露" to ChipTone.GOOD
            }
            ShieldChip(text = dnsLabel, tone = dnsTone)
        }

        HorizontalDivider(color = palette.dividerColor, modifier = Modifier.padding(vertical = 10.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val effectiveIpv6Status = when {
                report.ipv6Leak || report.ipv6Status == "exposed" -> "exposed"
                report.ipv6Status == "unreachable" -> "unreachable"
                else -> "inconclusive"
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("原生 IPv6 直连绕过", color = palette.inkPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.Medium)
                Text(
                    text = when (effectiveIpv6Status) {
                        "exposed" -> "IPv6 暴露：${report.ipv6ExposedIp ?: "已检出公网 IPv6 直连"}"
                        "unreachable" -> "未检测到 IPv6 公网连通"
                        else -> "检测超时/未定论，请确认代理后重试"
                    },
                    color = palette.labelColor,
                    fontSize = 12.sp,
                    fontFamily = if (effectiveIpv6Status == "exposed") FontFamily.Monospace else FontFamily.Default,
                )
            }
            val (ipv6Label, ipv6Tone) = when (effectiveIpv6Status) {
                "exposed" -> "IPv6 暴露" to ChipTone.DANGER
                "unreachable" -> "未连通" to ChipTone.GOOD
                else -> "未定论" to ChipTone.WARN
            }
            ShieldChip(text = ipv6Label, tone = ipv6Tone)
        }
    }
}

@Composable
private fun TimezoneAlignmentCard(report: MobileAuditReport) {
    val palette = LocalShieldPalette.current
    val aligned = report.timezoneAligned
    ShieldCard(
        containerColor = if (!aligned) palette.amberBannerBg else palette.cardSurface,
        borderColor = if (!aligned) palette.amberBannerBorder else palette.cardBorder,
        padding = 16.dp,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Schedule,
                    contentDescription = null,
                    tint = if (aligned) palette.safeJade else palette.warnAmber,
                    modifier = Modifier.size(18.dp),
                )
                Text(
                    text = "设备时区与出口对齐",
                    color = palette.inkPrimary,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
            ShieldChip(
                text = if (aligned) "已对齐" else "未对齐",
                tone = if (aligned) ChipTone.GOOD else ChipTone.WARN,
            )
        }
        Spacer(modifier = Modifier.height(10.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            TimezoneTile("手机系统时区", report.deviceTimezone ?: "未知", Modifier.weight(1f))
            TimezoneTile("出口所在时区", report.ipTimezone ?: "未知", Modifier.weight(1f))
        }
        if (!aligned) {
            Spacer(modifier = Modifier.height(9.dp))
            Text(
                text = "诚实提示：为避免触发反爬与浏览器篡改检测，Claude Shield 绝不向 WebView 注入假时区脚本；如需完全一致，请在系统设置中手动调整时区。",
                color = palette.labelColor,
                fontSize = 12.sp,
                lineHeight = 17.sp,
            )
        }
    }
}

@Composable
private fun TimezoneTile(label: String, value: String, modifier: Modifier = Modifier) {
    val palette = LocalShieldPalette.current
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(ShieldRadius.control))
            .background(palette.cardSurface.copy(alpha = 0.78f))
            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Text(text = label, color = palette.subtleLabelColor, fontSize = 10.5.sp)
        Text(
            text = value,
            color = palette.inkPrimary,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            fontFamily = FontFamily.Monospace,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun RiskFactorRow(factor: RiskFactor) {
    val palette = LocalShieldPalette.current
    val tone = RiskScale.toneForSeverity(factor.severity)
    val dotColor = when (tone) {
        RiskTone.GOOD -> palette.safeJade
        RiskTone.WARN -> palette.warnAmber
        RiskTone.DANGER -> palette.dangerCrimson
        RiskTone.UNKNOWN -> palette.subtleLabelColor
    }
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
                text = factor.title,
                color = palette.inkPrimary,
                fontSize = 13.5.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = factor.detail,
                color = palette.labelColor,
                fontSize = 12.sp,
                lineHeight = 17.sp,
            )
        }
        if (factor.penalty != 0) {
            Text(
                text = "${factor.penalty}",
                color = dotColor,
                fontSize = 12.5.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}
