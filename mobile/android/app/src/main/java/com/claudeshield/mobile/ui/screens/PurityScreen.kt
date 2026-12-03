package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.background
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
            .padding(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        ShieldSectionHeader(
            title = "纯净度",
            subtitle = report?.let { "检测于 ${it.checkedAt}" } ?: "检查出口是否干净、有没有泄露",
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
            ShieldCard(padding = 24.dp) {
                Text(
                    text = "还没有检测过",
                    color = palette.inkPrimary,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = "约 10 秒，检查出口地区、风控评分、DNS 与 IPv6 泄露、时区一致性。",
                    color = palette.labelColor,
                    fontSize = 13.5.sp,
                    lineHeight = 20.sp,
                )
                Spacer(modifier = Modifier.height(18.dp))
                ShieldPrimaryButton(
                    text = if (state.auditLoading) "正在检测…" else "开始检测",
                    icon = Icons.Rounded.Refresh,
                    loading = state.auditLoading,
                    onClick = onRunAudit,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            NetworkOnlyBanner()
            Spacer(modifier = Modifier.height(112.dp))
            return
        }

        // Hero Score Summary Card
        ShieldCard(padding = 20.dp) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                PurityScoreRing(
                    score = report.purityScore,
                    grade = report.grade,
                    diameter = 92.dp,
                    loading = state.auditLoading,
                )
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = report.verdict,
                        color = palette.inkPrimary,
                        fontSize = 16.5.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = report.exitIp,
                        color = palette.labelColor,
                        fontSize = 13.5.sp,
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
            Spacer(modifier = Modifier.height(14.dp))
            Text(
                text = report.riskHeadline,
                color = palette.inkPrimary,
                fontSize = 13.sp,
                lineHeight = 19.sp,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.control))
                    .background(palette.recessedTray)
                    .padding(horizontal = 14.dp, vertical = 11.dp),
            )
        }

        FraudIntelCard(report = report)
        LeakCheckCard(report = report, loading = state.auditLoading, onRetest = onRunAudit)
        TimezoneAlignmentCard(report = report)

        if (report.factors.isNotEmpty()) {
            ShieldCard(padding = 20.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "评分明细",
                        color = palette.inkPrimary,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    ShieldChip(text = "${report.factors.size} 项", tone = ChipTone.NEUTRAL)
                }
                Spacer(modifier = Modifier.height(14.dp))
                report.factors.forEachIndexed { idx, factor ->
                    RiskFactorRow(factor = factor)
                    if (idx < report.factors.lastIndex) {
                        HorizontalDivider(
                            color = palette.dividerColor,
                            modifier = Modifier.padding(vertical = 11.dp),
                        )
                    }
                }
            }
        }

        NetworkOnlyBanner(
            text = report.networkOnlyNotice.ifBlank { RiskScale.NETWORK_ONLY_DISCLAIMER },
        )
        Spacer(modifier = Modifier.height(112.dp))
    }
}

@Composable
private fun FraudIntelCard(report: MobileAuditReport) {
    val palette = LocalShieldPalette.current
    ShieldCard(padding = 20.dp) {
        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("风控评分", color = palette.inkPrimary, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                Text("分数越低代表出口越干净", color = palette.subtleLabelColor, fontSize = 12.5.sp)
            }
            val fused = report.combinedFraudScore
            ShieldChip(
                text = if (fused != null) "综合 $fused" else "暂不可用",
                tone = when {
                    fused == null -> ChipTone.WARN
                    fused <= 15 -> ChipTone.GOOD
                    fused <= 60 -> ChipTone.WARN
                    else -> ChipTone.DANGER
                },
            )
        }
        Spacer(modifier = Modifier.height(16.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            IntelMetricTile("Scamalytics", report.scamalyticsScore, Modifier.weight(1f))
            IntelMetricTile("ProxyCheck", report.proxycheckRisk, Modifier.weight(1f))
        }
        Spacer(modifier = Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            IntelMetricTile("IPQuery", report.ipqueryRisk, Modifier.weight(1f))
            IntelMetricTile("IPPure", report.ippureFraudScore, Modifier.weight(1f))
        }
    }
}

@Composable
private fun IntelMetricTile(label: String, score: Long?, modifier: Modifier = Modifier) {
    val palette = LocalShieldPalette.current
    val valueColor = when {
        score == null -> palette.subtleLabelColor
        score <= 15 -> palette.safeJade
        score <= 60 -> palette.warnAmber
        else -> palette.dangerCrimson
    }
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(ShieldRadius.subcard))
            .background(palette.recessedTray)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(text = label, color = palette.labelColor, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        Row(verticalAlignment = Alignment.Bottom) {
            Text(
                text = score?.toString() ?: "—",
                color = valueColor,
                fontSize = 27.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
            )
            if (score != null) {
                Text(
                    text = "/100",
                    color = palette.subtleLabelColor,
                    fontSize = 12.sp,
                    fontFamily = FontFamily.Monospace,
                    modifier = Modifier.padding(start = 3.dp, bottom = 4.dp),
                )
            }
        }
        ShieldProgressBar(
            progress = score?.let { (it.coerceIn(0L, 100L) / 100f) } ?: 0f,
            height = 5.dp,
            fillColors = listOf(valueColor, valueColor),
        )
    }
}

@Composable
private fun LeakCheckCard(
    report: MobileAuditReport,
    loading: Boolean,
    onRetest: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val (dnsLabel, dnsTone) = when {
        report.dnsEcsLeak -> "有泄露" to ChipTone.DANGER
        report.dnsLeak -> "有泄露" to ChipTone.DANGER
        !report.dnsVerified -> "未完成" to ChipTone.WARN
        else -> "安全" to ChipTone.GOOD
    }
    val ipv6Status = when {
        report.ipv6Leak || report.ipv6Status == "exposed" -> "exposed"
        report.ipv6Status == "unreachable" -> "unreachable"
        else -> "inconclusive"
    }
    ShieldCard(padding = 20.dp) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text("泄露检测", color = palette.inkPrimary, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            if (!report.dnsVerified || ipv6Status == "inconclusive") {
                ShieldPillButton(
                    text = if (loading) "重测中" else "重测",
                    icon = Icons.Rounded.Refresh,
                    loading = loading,
                    tone = ChipTone.WARN,
                    onClick = onRetest,
                )
            }
        }
        Spacer(modifier = Modifier.height(6.dp))
        LeakRow(
            title = "DNS 解析",
            detail = when {
                report.dnsEcsLeak -> "解析请求带出了真实位置"
                report.dnsLeak -> "解析走了本地网络"
                !report.dnsVerified -> "未能完成检测，请开启代理后点击重测"
                else -> report.dnsGeo ?: report.dnsIp ?: "解析在出口所在地完成"
            },
            label = dnsLabel,
            tone = dnsTone,
        )
        HorizontalDivider(color = palette.dividerColor)
        LeakRow(
            title = "IPv6 直连",
            detail = when (ipv6Status) {
                "exposed" -> report.ipv6ExposedIp ?: "检测到 IPv6 直连暴露真实网络"
                "unreachable" -> "未检测到 IPv6 直连通道"
                else -> "当前网络下未能确认，请开启代理后点上方重测"
            },
            label = when (ipv6Status) {
                "exposed" -> "有泄露"
                "unreachable" -> "安全"
                else -> "未完成"
            },
            tone = when (ipv6Status) {
                "exposed" -> ChipTone.DANGER
                "unreachable" -> ChipTone.GOOD
                else -> ChipTone.WARN
            },
        )
    }
}

@Composable
private fun LeakRow(title: String, detail: String, label: String, tone: ChipTone) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(title, color = palette.inkPrimary, fontSize = 15.sp, fontWeight = FontWeight.Medium)
            Text(detail, color = palette.subtleLabelColor, fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        Spacer(modifier = Modifier.width(12.dp))
        ShieldChip(text = label, tone = tone)
    }
}

/** "America/Los_Angeles" → "洛杉矶"; unknown zones fall back to the readable city segment. */
internal fun timezoneCity(tz: String?): String {
    val raw = tz?.trim().orEmpty()
    if (raw.isEmpty()) return "未知"
    val city = raw.substringAfterLast('/')
    return TZ_CITY_CN[city] ?: city.replace('_', ' ')
}

private val TZ_CITY_CN = mapOf(
    "Shanghai" to "上海", "Chongqing" to "重庆", "Hong_Kong" to "香港", "Taipei" to "台北", "Macau" to "澳门",
    "Tokyo" to "东京", "Seoul" to "首尔", "Singapore" to "新加坡", "Kuala_Lumpur" to "吉隆坡", "Bangkok" to "曼谷",
    "Los_Angeles" to "洛杉矶", "New_York" to "纽约", "Chicago" to "芝加哥", "Denver" to "丹佛", "Phoenix" to "菲尼克斯",
    "Anchorage" to "安克雷奇", "Honolulu" to "檀香山", "Toronto" to "多伦多", "Vancouver" to "温哥华",
    "London" to "伦敦", "Paris" to "巴黎", "Berlin" to "柏林", "Amsterdam" to "阿姆斯特丹", "Frankfurt" to "法兰克福",
    "Sydney" to "悉尼", "Melbourne" to "墨尔本", "Auckland" to "奥克兰",
)

@Composable
private fun TimezoneAlignmentCard(report: MobileAuditReport) {
    val palette = LocalShieldPalette.current
    val aligned = report.timezoneAligned
    ShieldCard(padding = 20.dp) {
        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Icon(
                imageVector = Icons.Rounded.Schedule,
                contentDescription = null,
                tint = if (aligned) palette.safeJade else palette.warnAmber,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text("时区对照", color = palette.inkPrimary, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
            ShieldChip(text = if (aligned) "一致" else "不一致", tone = if (aligned) ChipTone.GOOD else ChipTone.WARN)
        }
        Spacer(modifier = Modifier.height(16.dp))
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(ShieldRadius.subcard))
                .background(palette.recessedTray)
                .padding(vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TimezoneTile("手机当前", timezoneCity(report.deviceTimezone), Modifier.weight(1f))
            Box(modifier = Modifier.width(1.dp).height(36.dp).background(palette.dividerColor))
            TimezoneTile("出口地区", timezoneCity(report.ipTimezone), Modifier.weight(1f))
        }
        if (!aligned) {
            Spacer(modifier = Modifier.height(12.dp))
            Text(
                text = "想完全一致，可在系统设置里把时区改成出口所在地。我们不会伪造时区。",
                color = palette.labelColor,
                fontSize = 13.sp,
                lineHeight = 19.sp,
            )
        }
    }
}

@Composable
private fun TimezoneTile(label: String, value: String, modifier: Modifier = Modifier) {
    val palette = LocalShieldPalette.current
    Column(modifier = modifier, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(text = label, color = palette.subtleLabelColor, fontSize = 12.5.sp)
        Text(
            text = value,
            color = palette.inkPrimary,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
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
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = factor.detail,
                color = palette.labelColor,
                fontSize = 12.5.sp,
                lineHeight = 18.sp,
            )
        }
        if (factor.penalty != 0) {
            Text(
                text = "${factor.penalty}",
                color = dotColor,
                fontSize = 13.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}
