package com.claudeshield.mobile.ui.screens

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.WarningAmber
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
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
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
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
    onStartOneTap: (InstalledProxyApp, String) -> Unit,
    onCopyAndOpenApp: (InstalledProxyApp) -> Unit,
    onRunVerifyAudit: () -> Unit,
    onCopied: (String) -> Unit,
    onExportFile: () -> Unit,
    onOpenWithApp: () -> Unit,
) {
    val managedApps = remember(state.installedProxyApps) {
        state.installedProxyApps.filter { it.supportsManagedProfile }
    }
    var advancedOpen by rememberSaveable { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        ShieldSectionHeader(
            title = "一键配置",
            subtitle = "保留原有节点，自动加上 Claude 防泄露保护",
            trailing = {
                ShieldPillButton(text = "重新检测", icon = Icons.Rounded.Refresh, onClick = onRefreshDetectedApps)
            },
        )

        ProtectionStatusBanner(
            state = state,
            onVerify = onRunVerifyAudit,
        )

        OneTapSetupCard(
            managedApps = managedApps,
            allApps = state.installedProxyApps,
            savedSubscription = state.airportSubscription,
            busy = state.oneTap != null,
            onStartManaged = onStartOneTap,
            onCopyAndOpenApp = onCopyAndOpenApp,
            onVerify = onRunVerifyAudit,
            onNotify = onCopied,
        )

        ProtectionSwitchesCard(
            blockQuic = state.ruleBlockQuic,
            blockIpv6 = state.ruleBlockIpv6,
            blockTelemetry = state.ruleBlockTelemetry,
            onToggleQuic = onToggleQuic,
            onToggleIpv6 = onToggleIpv6,
            onToggleTelemetry = onToggleTelemetry,
        )

        AdvancedRulesCard(
            state = state,
            expanded = advancedOpen,
            onToggleExpanded = {
                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                advancedOpen = !advancedOpen
            },
            onSelectClient = onSelectClient,
            onProxyGroupChanged = onProxyGroupChanged,
            onCopyAndOpenApp = onCopyAndOpenApp,
            onCopied = onCopied,
            onExportFile = onExportFile,
            onOpenWithApp = onOpenWithApp,
        )
        Spacer(modifier = Modifier.height(112.dp))
    }
}

@Composable
private fun ProtectionStatusBanner(
    state: ShieldUiState,
    onVerify: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val report = state.auditReport
    val passedAll = report != null &&
        report.grade != "?" &&
        report.regionSupported &&
        report.dnsVerified &&
        !report.dnsLeak &&
        !report.dnsEcsLeak &&
        !report.ipv6Leak &&
        report.ipv6Status == "unreachable"

    val hasLeak = report != null && (report.dnsLeak || report.dnsEcsLeak || report.ipv6Leak || report.ipv6Status == "exposed")
    val bg = when {
        passedAll -> palette.jadePillBg
        hasLeak -> palette.dangerBannerBg
        else -> palette.amberBannerBg
    }
    val border = when {
        passedAll -> palette.jadePillBorder
        hasLeak -> palette.dangerBannerBorder
        else -> palette.amberBannerBorder
    }
    val tint = when {
        passedAll -> palette.safeJade
        hasLeak -> palette.dangerCrimson
        else -> palette.warnAmber
    }
    val title = when {
        passedAll -> "当前代理已开启防护 · 无泄露"
        hasLeak -> "检测到 IPv6 或 DNS 风险，点下方一键加固"
        report == null -> "尚未检测当前出口防护状态"
        !report.regionSupported -> "当前出口不在 Claude 支持地区，请切换节点"
        else -> "部分泄露项未测完，可一键加固后再检测"
    }
    val detail = when {
        passedAll -> "${report?.country.orEmpty()} · 纯净度 ${report?.grade} 级，可直接使用 Aegis"
        hasLeak -> "开启防泄露规则可屏蔽直连 DNS 与 IPv6 旁路"
        else -> "点击右侧按钮立即核查是否已生效"
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(ShieldRadius.subcard))
            .background(bg)
            .border(1.dp, border, RoundedCornerShape(ShieldRadius.subcard))
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(
            imageVector = if (passedAll) Icons.Rounded.CheckCircle else Icons.Rounded.WarningAmber,
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(20.dp),
        )
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = title,
                color = palette.inkPrimary,
                fontSize = 13.5.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = detail,
                color = palette.labelColor,
                fontSize = 12.sp,
                lineHeight = 16.5.sp,
            )
        }
        ShieldPillButton(
            text = if (state.auditLoading) "检测中" else "检测",
            loading = state.auditLoading,
            tone = if (passedAll) ChipTone.GOOD else ChipTone.ACCENT,
            onClick = onVerify,
        )
    }
}

@Composable
private fun ProtectionSwitchesCard(
    blockQuic: Boolean,
    blockIpv6: Boolean,
    blockTelemetry: Boolean,
    onToggleQuic: (Boolean) -> Unit,
    onToggleIpv6: (Boolean) -> Unit,
    onToggleTelemetry: (Boolean) -> Unit,
) {
    val palette = LocalShieldPalette.current
    ShieldCard(padding = 20.dp) {
        Text("防护项目", color = palette.inkPrimary, fontSize = 16.5.sp, fontWeight = FontWeight.SemiBold)
        Spacer(modifier = Modifier.height(6.dp))
        RuleToggleRow("拦截 QUIC", "防止 UDP 绕过代理直连", blockQuic, onToggleQuic)
        HorizontalDivider(color = palette.dividerColor)
        RuleToggleRow("拦截 IPv6", "防止运营商 IPv6 暴露真实位置", blockIpv6, onToggleIpv6)
        HorizontalDivider(color = palette.dividerColor)
        RuleToggleRow("拦截遥测", "屏蔽客户端埋点与错误上报", blockTelemetry, onToggleTelemetry)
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
    val haptic = LocalHapticFeedback.current
    val toggle: (Boolean) -> Unit = { next ->
        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        ShieldSoundEngine.play(
            if (next) ShieldSoundEngine.UiSound.TOGGLE_ON else ShieldSoundEngine.UiSound.TOGGLE_OFF,
        )
        onCheckedChange(next)
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable { toggle(!checked) }
            .padding(vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(text = title, color = palette.inkPrimary, fontSize = 15.sp, fontWeight = FontWeight.Medium)
            Text(text = subtitle, color = palette.subtleLabelColor, fontSize = 12.5.sp)
        }
        Spacer(modifier = Modifier.width(12.dp))
        Switch(
            checked = checked,
            onCheckedChange = toggle,
            colors = SwitchDefaults.colors(
                checkedThumbColor = palette.cardSurface,
                checkedTrackColor = palette.safeJade,
            ),
        )
    }
}

@Composable
private fun AdvancedRulesCard(
    state: ShieldUiState,
    expanded: Boolean,
    onToggleExpanded: () -> Unit,
    onSelectClient: (String) -> Unit,
    onProxyGroupChanged: (String) -> Unit,
    onCopyAndOpenApp: (InstalledProxyApp) -> Unit,
    onCopied: (String) -> Unit,
    onExportFile: () -> Unit,
    onOpenWithApp: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val clipboard = LocalClipboardManager.current
    val haptic = LocalHapticFeedback.current
    val bundle = state.currentRuleBundle
    var copiedFeedback by remember { mutableStateOf(false) }
    val chevron by animateFloatAsState(if (expanded) 180f else 0f, label = "advChevron")

    LaunchedEffect(copiedFeedback) {
        if (copiedFeedback) {
            delay(1800L)
            copiedFeedback = false
        }
    }

    ShieldCard(padding = 0.dp) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onToggleExpanded)
                .padding(horizontal = 20.dp, vertical = 18.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("手动配置与规则源码", color = palette.inkPrimary, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text("Shadowrocket、sing-box、Surge、Loon 规则预览与导出", color = palette.subtleLabelColor, fontSize = 12.5.sp)
            }
            Icon(
                Icons.Rounded.ExpandMore,
                contentDescription = if (expanded) "收起" else "展开",
                tint = palette.subtleLabelColor,
                modifier = Modifier.rotate(chevron),
            )
        }

        AnimatedVisibility(
            visible = expanded,
            enter = expandVertically() + fadeIn(),
            exit = shrinkVertically() + fadeOut(),
        ) {
            Column(
                modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                HorizontalDivider(color = palette.dividerColor)
                val clients: List<Pair<String, String>> = if (state.ruleClients.isEmpty()) {
                    FALLBACK_CLIENTS
                } else {
                    state.ruleClients.map { it.clientId to shortClientLabel(it.clientId, it.displayName) }
                }
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    clients.forEach { (id, label) ->
                        val selected = state.selectedRuleClientId == id
                        Surface(
                            shape = RoundedCornerShape(999.dp),
                            color = if (selected) palette.primaryCtaBg else palette.recessedTray,
                            border = BorderStroke(1.dp, if (selected) palette.primaryCtaBg else palette.cardBorder),
                            modifier = Modifier.clickable {
                                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                                onSelectClient(id)
                            },
                        ) {
                            Text(
                                text = label,
                                color = if (selected) palette.primaryCtaFg else palette.inkPrimary,
                                fontSize = 13.sp,
                                fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                maxLines = 1,
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                            )
                        }
                    }
                }

                OutlinedTextField(
                    value = state.ruleProxyGroup,
                    onValueChange = onProxyGroupChanged,
                    label = { Text("Claude 走的策略组名") },
                    supportingText = { Text("填你配置里已有的组名，例如「美国」") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(ShieldRadius.control),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = palette.claudeTerracotta,
                        unfocusedBorderColor = palette.cardBorderStrong,
                        focusedLabelColor = palette.claudeTerracotta,
                    ),
                )

                if (bundle != null) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = bundle.filename,
                            color = palette.inkPrimary,
                            fontSize = 13.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            fontFamily = FontFamily.Monospace,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        ShieldChip(text = "${bundle.rulesCount} 条", tone = ChipTone.ACCENT)
                    }
                    val highlighted = rememberRulePreview(bundle.content)
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 240.dp)
                            .clip(RoundedCornerShape(ShieldRadius.subcard))
                            .background(palette.codeSurface)
                            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                            .verticalScroll(rememberScrollState())
                            .horizontalScroll(rememberScrollState())
                            .padding(14.dp),
                    ) {
                        SelectionContainer {
                            Text(
                                text = highlighted,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 12.sp,
                                lineHeight = 19.sp,
                                softWrap = false,
                            )
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        ShieldSecondaryButton(
                            text = if (copiedFeedback) "已复制" else "复制规则",
                            icon = if (copiedFeedback) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                            tint = if (copiedFeedback) palette.safeJade else palette.inkPrimary,
                            onClick = {
                                clipboard.setText(AnnotatedString(bundle.content))
                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                copiedFeedback = true
                                onCopied("规则已复制，到代理软件的「覆写 / 规则」里粘贴")
                            },
                            modifier = Modifier.weight(1f),
                        )
                        ShieldPrimaryButton(
                            text = "分享文件",
                            icon = Icons.Rounded.Share,
                            onClick = onExportFile,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    val formatApps = state.installedProxyApps.filter { it.ruleClientId == state.selectedRuleClientId }
                    formatApps.forEach { app ->
                        ShieldSecondaryButton(
                            text = "复制并打开 ${app.displayName}",
                            icon = Icons.Rounded.OpenInNew,
                            onClick = { onCopyAndOpenApp(app) },
                            containerColor = palette.recessedTray,
                            borderColor = palette.cardBorder,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    if (formatApps.isEmpty()) {
                        ShieldSecondaryButton(
                            text = "用其他应用打开",
                            icon = Icons.Rounded.OpenInNew,
                            onClick = onOpenWithApp,
                            containerColor = palette.recessedTray,
                            borderColor = palette.cardBorder,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
        }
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
                RULE_DOMAINS.any { trimmed.contains(it) } -> palette.safeJade
                trimmed.startsWith("[") -> palette.claudeTerracotta
                trimmed.endsWith(":") -> keyColor
                else -> palette.inkPrimary
            }
            withStyle(SpanStyle(color = color)) { append(line) }
            if (idx < lines.lastIndex) append('\n')
        }
    }
}

private val RULE_DOMAINS = listOf("claude.ai", "claude.com", "claudeusercontent.com", "anthropic.com", "Claude")

private fun shortClientLabel(id: String, fallback: String): String = when (id) {
    "clash" -> "Clash"
    "singbox" -> "sing-box"
    "shadowrocket" -> "Shadowrocket"
    "surge" -> "Surge"
    "loon" -> "Loon"
    else -> fallback
}

private val FALLBACK_CLIENTS: List<Pair<String, String>> = listOf(
    "clash" to "Clash",
    "singbox" to "sing-box",
    "shadowrocket" to "Shadowrocket",
    "surge" to "Surge",
    "loon" to "Loon",
)
