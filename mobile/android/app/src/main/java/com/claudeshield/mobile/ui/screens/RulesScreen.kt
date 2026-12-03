package com.claudeshield.mobile.ui.screens

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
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
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Link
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap
import com.claudeshield.mobile.core.InstalledProxyApp
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.ShieldBrandMark
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldPrimaryButton
import com.claudeshield.mobile.ui.components.ShieldSecondaryButton
import com.claudeshield.mobile.ui.components.ShieldSectionHeader
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState
import com.claudeshield.mobile.ui.viewmodel.subscriptionHost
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
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ShieldSectionHeader(
            title = "一键配置",
            subtitle = "保留原有节点，自动加上 Claude 防护",
            trailing = {
                ShieldPillButton(text = "重新检测", icon = Icons.Rounded.Refresh, onClick = onRefreshDetectedApps)
            },
        )

        OneTapSetupCard(
            apps = managedApps,
            savedSubscription = state.airportSubscription,
            busy = state.oneTap != null,
            onStart = onStartOneTap,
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
            onToggleExpanded = { advancedOpen = !advancedOpen },
            onSelectClient = onSelectClient,
            onProxyGroupChanged = onProxyGroupChanged,
            onCopyAndOpenApp = onCopyAndOpenApp,
            onCopied = onCopied,
            onExportFile = onExportFile,
            onOpenWithApp = onOpenWithApp,
        )
        Spacer(modifier = Modifier.height(8.dp))
    }
}

/** Real launcher icon of an installed proxy client, so users recognise the target instantly. */
@Composable
private fun rememberAppIcon(packageName: String): ImageBitmap? {
    val context = LocalContext.current
    return remember(packageName) {
        runCatching {
            context.packageManager.getApplicationIcon(packageName).toBitmap(144, 144).asImageBitmap()
        }.getOrNull()
    }
}

@Composable
private fun AppIconTile(app: InstalledProxyApp?, size: Dp) {
    val palette = LocalShieldPalette.current
    val icon = app?.let { rememberAppIcon(it.packageName) }
    Box(
        modifier = Modifier
            .size(size)
            .clip(RoundedCornerShape(size * 0.26f))
            .background(palette.recessedTray)
            .border(1.dp, palette.cardBorder, RoundedCornerShape(size * 0.26f)),
        contentAlignment = Alignment.Center,
    ) {
        if (icon != null) {
            Image(bitmap = icon, contentDescription = app?.displayName, modifier = Modifier.size(size))
        } else {
            Icon(Icons.Rounded.Bolt, contentDescription = null, tint = palette.subtleLabelColor, modifier = Modifier.size(size * 0.45f))
        }
    }
}

@Composable
private fun OneTapSetupCard(
    apps: List<InstalledProxyApp>,
    savedSubscription: String?,
    busy: Boolean,
    onStart: (InstalledProxyApp, String) -> Unit,
) {
    val palette = LocalShieldPalette.current
    val clipboard = LocalClipboardManager.current
    val haptic = LocalHapticFeedback.current
    var selectedId by rememberSaveable { mutableStateOf<String?>(null) }
    val target = apps.firstOrNull { it.id == selectedId } ?: apps.firstOrNull()
    var input by rememberSaveable { mutableStateOf("") }
    var editing by rememberSaveable(savedSubscription) { mutableStateOf(savedSubscription.isNullOrBlank()) }

    ShieldCard(padding = 20.dp, borderColor = palette.accentPillBorder) {
        // Flow illustration: Claude Shield → target proxy app
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            ShieldBrandMark(size = 46.dp)
            Icon(Icons.AutoMirrored.Rounded.ArrowForward, contentDescription = null, tint = palette.claudeTerracotta, modifier = Modifier.size(20.dp))
            AppIconTile(app = target, size = 46.dp)
        }
        Spacer(modifier = Modifier.height(16.dp))
        Text(
            text = if (target != null) "写入 ${target.displayName}" else "还没有可写入的代理软件",
            color = palette.inkPrimary,
            fontSize = 20.sp,
            fontWeight = FontWeight.Bold,
            letterSpacing = (-0.2).sp,
        )
        Spacer(modifier = Modifier.height(6.dp))
        Text(
            text = if (target != null) {
                "节点照旧，Claude 走独立出口，泄露通道全部拦截"
            } else {
                "安装 FlClash 或 Clash Meta 后回到这里，一步完成"
            },
            color = palette.labelColor,
            fontSize = 14.sp,
            lineHeight = 20.sp,
        )

        if (target == null) return@ShieldCard

        if (apps.size > 1) {
            Spacer(modifier = Modifier.height(14.dp))
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                apps.forEach { app ->
                    val selected = app.id == target.id
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (selected) palette.primaryCtaBg else palette.recessedTray,
                        border = BorderStroke(1.dp, if (selected) palette.primaryCtaBg else palette.cardBorder),
                        modifier = Modifier.clickable { selectedId = app.id },
                    ) {
                        Text(
                            text = app.displayName,
                            color = if (selected) palette.primaryCtaFg else palette.inkPrimary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                        )
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(18.dp))
        if (!editing && !savedSubscription.isNullOrBlank()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.control))
                    .background(palette.recessedTray)
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(Icons.Rounded.Link, contentDescription = null, tint = palette.safeJade, modifier = Modifier.size(18.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("已保存的订阅", color = palette.subtleLabelColor, fontSize = 12.sp)
                    Text(
                        text = subscriptionHost(savedSubscription),
                        color = palette.inkPrimary,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Text(
                    text = "更换",
                    color = palette.claudeTerracotta,
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier
                        .clip(RoundedCornerShape(8.dp))
                        .clickable {
                            input = ""
                            editing = true
                        }
                        .padding(horizontal = 6.dp, vertical = 4.dp),
                )
            }
        } else {
            OutlinedTextField(
                value = input,
                onValueChange = { input = it.trim() },
                label = { Text("机场订阅链接") },
                placeholder = { Text("https://…", fontSize = 14.sp) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(ShieldRadius.control),
                trailingIcon = {
                    Row(
                        modifier = Modifier
                            .padding(end = 6.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .clickable {
                                clipboard.getText()?.text?.trim()?.let { input = it }
                            }
                            .padding(horizontal = 8.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Icon(Icons.Rounded.ContentPaste, contentDescription = null, tint = palette.claudeTerracotta, modifier = Modifier.size(16.dp))
                        Text("粘贴", color = palette.claudeTerracotta, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                    }
                },
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = palette.claudeTerracotta,
                    unfocusedBorderColor = palette.cardBorderStrong,
                    focusedLabelColor = palette.claudeTerracotta,
                ),
            )
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = "在机场官网或原代理软件里复制，只保存在本机",
                color = palette.subtleLabelColor,
                fontSize = 12.sp,
            )
        }

        Spacer(modifier = Modifier.height(18.dp))
        val ready = !busy && (input.isNotBlank() || (!editing && !savedSubscription.isNullOrBlank()))
        ShieldPrimaryButton(
            text = "一键写入 ${target.displayName}",
            icon = Icons.Rounded.Bolt,
            enabled = ready,
            onClick = {
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                onStart(target, if (editing) input else "")
            },
            containerColor = palette.claudeTerracotta,
            contentColor = Color.White,
            height = 52.dp,
            modifier = Modifier.fillMaxWidth(),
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
    ShieldCard(padding = 18.dp) {
        Text("防护项目", color = palette.inkPrimary, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
        Spacer(modifier = Modifier.height(6.dp))
        RuleToggleRow("拦截 QUIC", "防止 UDP 绕过代理", blockQuic, onToggleQuic)
        HorizontalDivider(color = palette.dividerColor)
        RuleToggleRow("拦截 IPv6", "防止运营商 IPv6 暴露位置", blockIpv6, onToggleIpv6)
        HorizontalDivider(color = palette.dividerColor)
        RuleToggleRow("拦截遥测", "屏蔽埋点与错误上报", blockTelemetry, onToggleTelemetry)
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
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onCheckedChange(!checked) }
            .padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(text = title, color = palette.inkPrimary, fontSize = 15.sp, fontWeight = FontWeight.Medium)
            Text(text = subtitle, color = palette.subtleLabelColor, fontSize = 12.5.sp)
        }
        Spacer(modifier = Modifier.width(12.dp))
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
                .padding(horizontal = 18.dp, vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("手动配置", color = palette.inkPrimary, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text("Shadowrocket、sing-box 等，复制规则自行粘贴", color = palette.subtleLabelColor, fontSize = 12.5.sp)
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
                modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 18.dp),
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
                            modifier = Modifier.clickable { onSelectClient(id) },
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
