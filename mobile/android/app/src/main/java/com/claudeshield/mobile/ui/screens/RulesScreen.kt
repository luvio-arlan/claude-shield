package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState

@Composable
fun RulesScreen(
    state: ShieldUiState,
    onSelectClient: (String) -> Unit,
    onProxyGroupChanged: (String) -> Unit,
    onToggleQuic: (Boolean) -> Unit,
    onToggleIpv6: (Boolean) -> Unit,
    onToggleTelemetry: (Boolean) -> Unit,
    onCopied: (String) -> Unit,
    onExportFile: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val clipboard = LocalClipboardManager.current
    val bundle = state.currentRuleBundle

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Column {
            Text(
                text = "5 客户端防泄露规则生成",
                color = palette.inkPrimary,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "一键生成 Shadowrocket / Clash-Mihomo / Surge / Loon / Sing-box 防泄露规则片段",
                color = palette.subtleLabelColor,
                fontSize = 12.sp,
                lineHeight = 17.sp,
            )
        }

        // Client selector chips
        val clients: List<Pair<String, String>> = if (state.ruleClients.isEmpty()) {
        FALLBACK_CLIENTS
    } else {
        state.ruleClients.map { it.clientId to it.displayName }
    }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            clients.forEach { (id, label) ->
                val selected = state.selectedRuleClientId == id
                FilterChip(
                    selected = selected,
                    onClick = { onSelectClient(id) },
                    label = {
                        Text(
                            text = label,
                            fontSize = 12.5.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                        )
                    },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = palette.claudeTerracotta.copy(alpha = 0.16f),
                        selectedLabelColor = palette.claudeTerracotta,
                    ),
                    border = FilterChipDefaults.filterChipBorder(
                        enabled = true,
                        selected = selected,
                        borderColor = palette.cardBorder,
                        selectedBorderColor = palette.claudeTerracotta.copy(alpha = 0.45f),
                    ),
                )
            }
        }

        // Options card
        ShieldCard(padding = 16.dp) {
            OutlinedTextField(
                value = state.ruleProxyGroup,
                onValueChange = onProxyGroupChanged,
                label = { Text("Claude 专用策略组名称") },
                placeholder = { Text("例如：Claude 或 US-Residential") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(ShieldRadius.control),
            )
            Spacer(modifier = Modifier.height(12.dp))
            RuleToggleRow(
                title = "阻断 QUIC (UDP/443)",
                subtitle = "强制回落 HTTPS/TCP，避免 UDP 绕过导致真实出口泄露",
                checked = state.ruleBlockQuic,
                onCheckedChange = onToggleQuic,
            )
            HorizontalDivider(color = palette.dividerColor, modifier = Modifier.padding(vertical = 8.dp))
            RuleToggleRow(
                title = "阻断原生 IPv6 (::/0)",
                subtitle = "关闭 IPv6 路由与解析，防止运营商 IPv6 直连暴露地理位置",
                checked = state.ruleBlockIpv6,
                onCheckedChange = onToggleIpv6,
            )
            HorizontalDivider(color = palette.dividerColor, modifier = Modifier.padding(vertical = 8.dp))
            RuleToggleRow(
                title = "拦截遥测与埋点域名",
                subtitle = "拦截 statsig.anthropic.com / sentry.io / datadoghq 等遥测上报",
                checked = state.ruleBlockTelemetry,
                onCheckedChange = onToggleTelemetry,
            )
        }

        // Live preview card
        if (bundle != null) {
            ShieldCard(padding = 16.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = bundle.filename,
                            color = palette.inkPrimary,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold,
                            fontFamily = FontFamily.Monospace,
                        )
                        Text(
                            text = bundle.installHint,
                            color = palette.labelColor,
                            fontSize = 11.5.sp,
                            lineHeight = 16.sp,
                        )
                    }
                    Spacer(modifier = Modifier.width(8.dp))
                    ShieldChip(text = "${bundle.rulesCount} 条规则", tone = ChipTone.ACCENT)
                }

                Spacer(modifier = Modifier.height(12.dp))
                val highlighted = rememberRulePreview(bundle.content)
                Text(
                    text = highlighted,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 11.5.sp,
                    lineHeight = 17.sp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.control))
                        .background(palette.recessedTray)
                        .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
                        .horizontalScroll(rememberScrollState())
                        .padding(12.dp),
                )

                Spacer(modifier = Modifier.height(14.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    OutlinedButton(
                        onClick = {
                            clipboard.setText(AnnotatedString(bundle.content))
                            onCopied("已复制 ${bundle.filename} 规则内容到剪贴板")
                        },
                        modifier = Modifier
                            .weight(1f)
                            .height(44.dp),
                        shape = RoundedCornerShape(ShieldRadius.control),
                        border = BorderStroke(1.dp, palette.cardBorder),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.ContentCopy,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text("一键复制", fontSize = 13.5.sp)
                    }

                    Button(
                        onClick = onExportFile,
                        modifier = Modifier
                            .weight(1f)
                            .height(44.dp),
                        shape = RoundedCornerShape(ShieldRadius.control),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = palette.primaryCtaBg,
                            contentColor = palette.primaryCtaFg,
                        ),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Share,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text("导出 / 分享文件", fontSize = 13.5.sp)
                    }
                }
            }
        }
        Spacer(modifier = Modifier.height(8.dp))
    }
}

@Composable
private fun RuleToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(text = title, color = palette.inkPrimary, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            Text(text = subtitle, color = palette.labelColor, fontSize = 11.5.sp, lineHeight = 16.sp)
        }
        Spacer(modifier = Modifier.width(8.dp))
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(
                checkedThumbColor = palette.cardSurface,
                checkedTrackColor = palette.safeJade,
            ),
        )
    }
}

@Composable
private fun rememberRulePreview(raw: String): AnnotatedString {
    val palette = LocalShieldPalette.current
    return buildAnnotatedString {
        raw.lines().forEachIndexed { idx, line ->
            val trimmed = line.trimStart()
            val color = when {
                trimmed.startsWith("#") -> palette.subtleLabelColor
                trimmed.contains("REJECT") || trimmed.contains("\"reject\"") -> palette.dangerCrimson
                trimmed.contains("claude.ai") || trimmed.contains("anthropic.com") -> palette.safeJade
                trimmed.startsWith("[") -> palette.claudeTerracotta
                else -> palette.inkPrimary
            }
            withStyle(SpanStyle(color = color)) {
                append(line)
            }
            if (idx < raw.lines().lastIndex) append('\n')
        }
    }
}

private val FALLBACK_CLIENTS: List<Pair<String, String>> = listOf(
    "clash" to "Clash Meta / Mihomo",
    "singbox" to "Sing-box",
    "shadowrocket" to "Shadowrocket (小火箭)",
    "surge" to "Surge",
    "loon" to "Loon",
)
