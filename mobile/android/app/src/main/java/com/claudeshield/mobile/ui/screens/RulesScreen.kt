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
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.InstalledProxyApp
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldPrimaryButton
import com.claudeshield.mobile.ui.components.ShieldSecondaryButton
import com.claudeshield.mobile.ui.components.ShieldSectionHeader
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState
import kotlinx.coroutines.delay

@Composable
fun RulesScreen(
    state: ShieldUiState,
    onSelectClient: (String) -> Unit,
    onProxyGroupChanged: (String) -> Unit,
    onToggleQuic: (Boolean) -> Unit,
    onToggleIpv6: (Boolean) -> Unit,
    onToggleTelemetry: (Boolean) -> Unit,
    onRefreshDetectedApps: () -> Unit,
    onImportToLocalProxy: (InstalledProxyApp) -> Unit,
    onCopied: (String) -> Unit,
    onExportFile: () -> Unit,
    onOpenWithApp: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val clipboard = LocalClipboardManager.current
    val haptic = LocalHapticFeedback.current
    val bundle = state.currentRuleBundle
    var copiedFeedback by remember { mutableStateOf(false) }

    LaunchedEffect(copiedFeedback) {
        if (copiedFeedback) {
            delay(1800L)
            copiedFeedback = false
        }
    }

    val matchingInstalledApp = remember(state.installedProxyApps, state.selectedRuleClientId) {
        state.installedProxyApps.firstOrNull { it.ruleClientId == state.selectedRuleClientId }
            ?: state.installedProxyApps.firstOrNull()
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ShieldSectionHeader(
            title = "防泄露规则一键配置",
            subtitle = "自动识别本机已装代理软件，一键跳转导入并同步阻断 QUIC / IPv6 / 遥测",
            trailing = {
                ShieldPillButton(
                    text = "重新扫描",
                    icon = Icons.Rounded.Refresh,
                    onClick = onRefreshDetectedApps,
                )
            },
        )

        // Local Installed Proxy Auto-Detect & Direct Jump Card
        InstalledProxyQuickLaunchCard(
            installedApps = state.installedProxyApps,
            selectedClientId = state.selectedRuleClientId,
            onSelectAndImport = { target ->
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                onImportToLocalProxy(target)
            },
            onSelectFormat = onSelectClient,
        )

        // Format Selector Strip (5 Native Formats)
        val clients: List<Pair<String, String>> = if (state.ruleClients.isEmpty()) {
            FALLBACK_CLIENTS
        } else {
            state.ruleClients.map { it.clientId to shortClientLabel(it.clientId, it.displayName) }
        }
        val installedFormatIds = remember(state.installedProxyApps) {
            state.installedProxyApps.map { it.ruleClientId }.toSet()
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            clients.forEach { (id, label) ->
                val selected = state.selectedRuleClientId == id
                val isInstalled = id in installedFormatIds
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = if (selected) palette.primaryCtaBg else palette.cardSurface,
                    border = BorderStroke(
                        width = 1.dp,
                        color = if (selected) palette.primaryCtaBg else palette.cardBorderStrong,
                    ),
                    modifier = Modifier.clickable { onSelectClient(id) },
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        if (isInstalled) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(palette.safeJade),
                            )
                        }
                        Text(
                            text = label,
                            color = if (selected) palette.primaryCtaFg else palette.inkPrimary,
                            fontSize = 12.5.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }

        // Options Card
        ShieldCard(padding = 16.dp) {
            Text(
                text = "策略组与防泄露开关",
                color = palette.inkPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(10.dp))
            OutlinedTextField(
                value = state.ruleProxyGroup,
                onValueChange = onProxyGroupChanged,
                label = { Text("Claude 专用策略组名称", fontSize = 12.5.sp) },
                placeholder = { Text("例如：Claude 或 US-Residential", fontSize = 13.sp) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(ShieldRadius.control),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = palette.claudeTerracotta,
                    unfocusedBorderColor = palette.cardBorderStrong,
                    focusedLabelColor = palette.claudeTerracotta,
                ),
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

        // Crisp Editorial Rule Code Preview & Zero-Clipping Action Bar
        if (bundle != null) {
            ShieldCard(padding = 16.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        Text(
                            text = bundle.filename,
                            color = palette.inkPrimary,
                            fontSize = 14.5.sp,
                            fontWeight = FontWeight.Bold,
                            fontFamily = FontFamily.Monospace,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = bundle.installHint,
                            color = palette.labelColor,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                    }
                    Spacer(modifier = Modifier.width(10.dp))
                    ShieldChip(text = "${bundle.rulesCount} 条规则", tone = ChipTone.ACCENT)
                }

                Spacer(modifier = Modifier.height(12.dp))

                // Fixed left-aligned horizontally scrollable code box with header strip
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.subcard))
                        .background(palette.codeSurface)
                        .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard)),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(palette.codeHeaderSurface)
                            .padding(horizontal = 12.dp, vertical = 7.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = bundle.displayName,
                            color = palette.labelColor,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                        )
                        Text(
                            text = "左右滑动查看完整规则",
                            color = palette.subtleLabelColor,
                            fontSize = 10.5.sp,
                            maxLines = 1,
                        )
                    }

                    val highlighted = rememberRulePreview(bundle.content)
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 12.dp, vertical = 11.dp),
                        contentAlignment = Alignment.TopStart,
                    ) {
                        SelectionContainer {
                            Text(
                                text = highlighted,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 11.5.sp,
                                lineHeight = 18.sp,
                                softWrap = false,
                            )
                        }
                    }
                }

                Spacer(modifier = Modifier.height(14.dp))

                // Primary Direct-Jump Auto-Import CTA when matching local proxy is installed
                if (matchingInstalledApp != null) {
                    ShieldPrimaryButton(
                        text = "一键跳转并导入到 ${matchingInstalledApp.displayName}",
                        icon = Icons.Rounded.Bolt,
                        trailingIcon = Icons.Rounded.OpenInNew,
                        onClick = {
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            onImportToLocalProxy(matchingInstalledApp)
                        },
                        containerColor = palette.claudeTerracotta,
                        contentColor = Color.White,
                        height = 48.dp,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Spacer(modifier = Modifier.height(10.dp))
                }

                // Crisp Single-Line Equal-Width Copy & Export Row (ZERO clipping!)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    ShieldSecondaryButton(
                        text = if (copiedFeedback) "已复制规则" else "复制规则",
                        icon = if (copiedFeedback) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                        tint = if (copiedFeedback) palette.safeJade else palette.inkPrimary,
                        borderColor = if (copiedFeedback) palette.jadePillBorder else palette.cardBorderStrong,
                        containerColor = if (copiedFeedback) palette.jadePillBg else palette.cardSurface,
                        onClick = {
                            clipboard.setText(AnnotatedString(bundle.content))
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            copiedFeedback = true
                            onCopied("已复制 ${bundle.filename} 规则内容到剪贴板")
                        },
                        height = 46.dp,
                        modifier = Modifier.weight(1f),
                    )

                    ShieldPrimaryButton(
                        text = "导出文件",
                        icon = Icons.Rounded.Share,
                        onClick = onExportFile,
                        height = 46.dp,
                        modifier = Modifier.weight(1f),
                    )
                }

                Spacer(modifier = Modifier.height(8.dp))
                ShieldSecondaryButton(
                    text = "用其他代理客户端直接打开配置文件",
                    icon = Icons.Rounded.OpenInNew,
                    onClick = onOpenWithApp,
                    height = 42.dp,
                    containerColor = palette.recessedTray,
                    borderColor = palette.cardBorder,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        Spacer(modifier = Modifier.height(8.dp))
    }
}

@Composable
private fun InstalledProxyQuickLaunchCard(
    installedApps: List<InstalledProxyApp>,
    selectedClientId: String,
    onSelectAndImport: (InstalledProxyApp) -> Unit,
    onSelectFormat: (String) -> Unit,
) {
    val palette = LocalShieldPalette.current
    if (installedApps.isEmpty()) {
        ShieldCard(
            containerColor = palette.recessedTray,
            borderColor = palette.cardBorder,
            padding = 14.dp,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.cardSurface),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Bolt,
                        contentDescription = null,
                        tint = palette.subtleLabelColor,
                        modifier = Modifier.size(18.dp),
                    )
                }
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "未检测到本机常用代理客户端",
                        color = palette.inkPrimary,
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "安装 FlClash / Clash Meta / sing-box / Karing 后可在此一键直连导入",
                        color = palette.subtleLabelColor,
                        fontSize = 11.5.sp,
                        lineHeight = 16.sp,
                    )
                }
            }
        }
        return
    }

    ShieldCard(
        borderColor = palette.jadePillBorder,
        padding = 16.dp,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "已检测到本机代理客户端",
                    color = palette.inkPrimary,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "点击客户端即可通过本地回环通道一键跳转并自动推送配置",
                    color = palette.labelColor,
                    fontSize = 12.sp,
                )
            }
            ShieldChip(
                text = "已安装 ${installedApps.size} 个",
                tone = ChipTone.GOOD,
                dotColor = palette.safeJade,
            )
        }

        Spacer(modifier = Modifier.height(12.dp))

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            installedApps.forEach { target ->
                val formatMatches = target.ruleClientId == selectedClientId
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.control))
                        .background(if (formatMatches) palette.jadePillBg else palette.recessedTray)
                        .border(
                            1.dp,
                            if (formatMatches) palette.jadePillBorder else palette.cardBorder,
                            RoundedCornerShape(ShieldRadius.control),
                        )
                        .clickable { onSelectFormat(target.ruleClientId) }
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(palette.safeJade),
                            )
                            Text(
                                text = target.displayName,
                                color = palette.inkPrimary,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Text(
                            text = "${target.importModeLabel} · 匹配 ${target.ruleClientId.uppercase()} 格式",
                            color = palette.subtleLabelColor,
                            fontSize = 11.5.sp,
                            maxLines = 1,
                        )
                    }
                    Spacer(modifier = Modifier.width(8.dp))
                    ShieldPillButton(
                        text = "一键配置",
                        icon = Icons.Rounded.OpenInNew,
                        filled = true,
                        onClick = { onSelectAndImport(target) },
                    )
                }
            }
        }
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
        Spacer(modifier = Modifier.width(10.dp))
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
    val lines = remember(raw) { raw.lines() }
    val keyColor = if (palette.isDark) Color(0xFF9FB8E6) else Color(0xFF3E5C8A)
    return buildAnnotatedString {
        lines.forEachIndexed { idx, line ->
            val trimmed = line.trimStart()
            val color = when {
                trimmed.startsWith("#") -> palette.subtleLabelColor
                trimmed.contains("REJECT") || trimmed.contains("\"reject\"") -> palette.dangerCrimson
                trimmed.contains("claude.ai") ||
                    trimmed.contains("claude.com") ||
                    trimmed.contains("claudeusercontent.com") ||
                    trimmed.contains("anthropic.com") -> palette.safeJade
                trimmed.startsWith("[") -> palette.claudeTerracotta
                trimmed.endsWith(":") || trimmed.startsWith("ipv6:") || trimmed.startsWith("enable:") || trimmed.startsWith("respect-rules:") -> keyColor
                else -> palette.inkPrimary
            }
            withStyle(SpanStyle(color = color)) {
                append(line)
            }
            if (idx < lines.lastIndex) append('\n')
        }
    }
}

private fun shortClientLabel(id: String, fallback: String): String = when (id) {
    "clash" -> "Clash / FlClash"
    "singbox" -> "Sing-box"
    "shadowrocket" -> "Shadowrocket"
    "surge" -> "Surge"
    "loon" -> "Loon"
    else -> fallback
}

private val FALLBACK_CLIENTS: List<Pair<String, String>> = listOf(
    "clash" to "Clash / FlClash",
    "singbox" to "Sing-box",
    "shadowrocket" to "Shadowrocket",
    "surge" to "Surge",
    "loon" to "Loon",
)
