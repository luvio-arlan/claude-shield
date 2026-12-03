package com.claudeshield.mobile.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.ArrowOutward
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap
import com.claudeshield.mobile.core.InstalledProxyApp
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.ShieldUiState
import com.claudeshield.mobile.ui.viewmodel.extractHttpSubscriptionUrl
import com.claudeshield.mobile.ui.viewmodel.subscriptionHost

@Composable
internal fun ExitCheckWizardStep(
    state: ShieldUiState,
    onRunAudit: () -> Unit,
    onRefreshVpn: () -> Unit,
    onOpenProxyApp: (InstalledProxyApp) -> Unit,
    onBack: () -> Unit,
    onNext: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val report = state.auditReport
    val primaryProxyApp = state.installedProxyApps.firstOrNull()

    ShieldCard(radius = ShieldRadius.sheet, padding = 22.dp, animateEntrance = false) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text("检测当前出口与代理", color = palette.inkPrimary, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                Text("核查手机是否已连接合规代理出口", color = palette.labelColor, fontSize = 13.sp)
            }
            ShieldChip(
                text = if (state.vpnActive) "VPN 已连接" else "未开启 VPN",
                tone = if (state.vpnActive) ChipTone.GOOD else ChipTone.WARN,
                dotColor = if (state.vpnActive) palette.safeJade else palette.warnAmber,
            )
        }

        Spacer(modifier = Modifier.height(16.dp))

        // Detected proxy app tile + 1-tap open if VPN isn't active
        if (primaryProxyApp != null) {
            val appIcon = rememberWizardAppIcon(primaryProxyApp.packageName)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.subcard))
                    .background(palette.recessedTray)
                    .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                    .padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(42.dp)
                        .clip(RoundedCornerShape(11.dp))
                        .background(palette.cardSurface)
                        .border(1.dp, palette.cardBorder, RoundedCornerShape(11.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    if (appIcon != null) {
                        Image(bitmap = appIcon, contentDescription = primaryProxyApp.displayName, modifier = Modifier.size(42.dp))
                    } else {
                        Icon(Icons.Rounded.Bolt, contentDescription = null, tint = palette.claudeTerracotta)
                    }
                }
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "已检测到 ${primaryProxyApp.displayName}",
                        color = palette.inkPrimary,
                        fontSize = 14.5.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = if (state.vpnActive) "系统代理通道运行中" else "请先开启代理节点再复测出口",
                        color = palette.labelColor,
                        fontSize = 12.sp,
                    )
                }
            }
            if (!state.vpnActive) {
                Spacer(modifier = Modifier.height(10.dp))
                ShieldPrimaryButton(
                    text = "打开 ${primaryProxyApp.displayName} 开启代理",
                    icon = Icons.Rounded.OpenInNew,
                    containerColor = palette.claudeTerracotta,
                    contentColor = Color.White,
                    onClick = { onOpenProxyApp(primaryProxyApp) },
                    height = 46.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            Spacer(modifier = Modifier.height(14.dp))
        }

        // Live PurityScoreRing + real exit details
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(ShieldRadius.subcard))
                .background(palette.recessedTray)
                .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                .padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            PurityScoreRing(
                score = report?.purityScore,
                grade = report?.grade ?: "?",
                diameter = 86.dp,
                loading = state.auditLoading,
            )
            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = report?.exitIp?.takeIf { it.isNotBlank() } ?: "等待实测出口 IP",
                    color = palette.inkPrimary,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.Bold,
                    fontFamily = FontFamily.Monospace,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val locationLine = if (report != null && report.countryCode != "??") {
                    listOf(report.country, report.city).filter { it.isNotBlank() }.joinToString(" · ")
                } else {
                    "点击下方按钮开始实测"
                }
                Text(
                    text = locationLine,
                    color = palette.labelColor,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (report != null && report.ipType.isNotBlank()) {
                        ShieldChip(
                            text = report.ipType,
                            tone = if (report.isResidential) ChipTone.GOOD else ChipTone.NEUTRAL,
                        )
                    }
                    val dnsOk = report != null && report.dnsVerified && !report.dnsLeak && !report.dnsEcsLeak
                    val dnsBad = report != null && (report.dnsLeak || report.dnsEcsLeak)
                    ShieldChip(
                        text = when {
                            dnsBad -> "DNS 泄露"
                            dnsOk -> "DNS 安全"
                            else -> "DNS 待测"
                        },
                        tone = when {
                            dnsBad -> ChipTone.DANGER
                            dnsOk -> ChipTone.GOOD
                            else -> ChipTone.WARN
                        },
                    )
                }
                if (report != null) {
                    val v6Tone = when {
                        report.ipv6Leak || report.ipv6Status == "exposed" -> ChipTone.DANGER
                        report.ipv6Status == "unreachable" -> ChipTone.GOOD
                        else -> ChipTone.WARN
                    }
                    val v6Label = when (v6Tone) {
                        ChipTone.DANGER -> "IPv6 有泄露"
                        ChipTone.GOOD -> "IPv6 安全"
                        else -> "IPv6 未完成"
                    }
                    ShieldChip(text = v6Label, tone = v6Tone)
                }
            }
        }

        Spacer(modifier = Modifier.height(12.dp))
        ShieldSecondaryButton(
            text = if (state.auditLoading) "正在检测出口…" else "重新检测",
            icon = Icons.Rounded.Refresh,
            loading = state.auditLoading,
            onClick = {
                onRefreshVpn()
                onRunAudit()
            },
            height = 44.dp,
            modifier = Modifier.fillMaxWidth(),
        )

        if (!state.vpnActive) {
            Spacer(modifier = Modifier.height(10.dp))
            Text(
                text = "当前未检测到系统 VPN 连接。你也可以先继续配置防护规则，稍后再开启代理。",
                color = palette.warnAmber,
                fontSize = 12.sp,
                lineHeight = 17.5.sp,
            )
        }

        Spacer(modifier = Modifier.height(18.dp))
        HorizontalDivider(color = palette.dividerColor)
        Spacer(modifier = Modifier.height(14.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ShieldSecondaryButton(
                text = "上一步",
                onClick = onBack,
                modifier = Modifier.weight(0.42f),
            )
            ShieldPrimaryButton(
                text = "下一步",
                trailingIcon = Icons.AutoMirrored.Rounded.ArrowForward,
                playTapSound = false,
                onClick = onNext,
                modifier = Modifier.weight(0.58f),
            )
        }
    }
}

@Composable
internal fun HardeningWizardStep(
    state: ShieldUiState,
    onStartOneTap: (InstalledProxyApp, String) -> Unit,
    onCopyAndOpenApp: (InstalledProxyApp) -> Unit,
    onToggleRadar: (Boolean) -> Unit,
    onBack: () -> Unit,
    onNext: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val clipboard = LocalClipboardManager.current
    val haptic = LocalHapticFeedback.current
    val report = state.auditReport
    val verifiedClean = report != null &&
        report.grade != "?" &&
        report.regionSupported &&
        report.dnsVerified &&
        !report.dnsLeak &&
        !report.dnsEcsLeak &&
        !report.ipv6Leak &&
        report.ipv6Status == "unreachable"

    val managedApp = state.installedProxyApps.firstOrNull { it.supportsManagedProfile }
    val anyProxyApp = state.installedProxyApps.firstOrNull()
    val savedOrClipboardUrl = remember(state.airportSubscription) {
        extractHttpSubscriptionUrl(state.airportSubscription)
            ?: extractHttpSubscriptionUrl(clipboard.getText()?.text)
    }

    ShieldCard(radius = ShieldRadius.sheet, padding = 22.dp, animateEntrance = false) {
        Text("一键加固与雷达", color = palette.inkPrimary, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        Spacer(modifier = Modifier.height(4.dp))
        Text("为代理软件加上防泄露规则，并开启后台网络异动雷达", color = palette.labelColor, fontSize = 13.sp)

        Spacer(modifier = Modifier.height(16.dp))

        if (verifiedClean) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.subcard))
                    .background(palette.jadePillBg)
                    .border(1.dp, palette.jadePillBorder, RoundedCornerShape(ShieldRadius.subcard))
                    .padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(Icons.Rounded.CheckCircle, contentDescription = null, tint = palette.safeJade, modifier = Modifier.size(22.dp))
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "当前出口已洁净，无需重复配置",
                        color = palette.safeJade,
                        fontSize = 14.5.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "地区合规且未检测到 DNS 与 IPv6 泄露，仍可按需补充代理规则",
                        color = palette.labelColor,
                        fontSize = 12.sp,
                    )
                }
            }
            Spacer(modifier = Modifier.height(14.dp))
        }

        // One-tap proxy hardening block
        if (anyProxyApp != null) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.subcard))
                    .background(palette.recessedTray)
                    .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "代理软件防泄露加固 · ${anyProxyApp.displayName}",
                    color = palette.inkPrimary,
                    fontSize = 14.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                if (managedApp != null && savedOrClipboardUrl != null) {
                    Text(
                        text = "已识别订阅来源 ${subscriptionHost(savedOrClipboardUrl)}，可直接生成完整防护配置写入",
                        color = palette.labelColor,
                        fontSize = 12.5.sp,
                        lineHeight = 18.sp,
                    )
                    ShieldPrimaryButton(
                        text = "一键写入 ${managedApp.displayName}",
                        icon = Icons.Rounded.Bolt,
                        containerColor = palette.claudeTerracotta,
                        contentColor = Color.White,
                        onClick = { onStartOneTap(managedApp, savedOrClipboardUrl) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    Text(
                        text = "一键复制防泄露覆写规则并打开 ${anyProxyApp.displayName}，无需手动输入订阅链接",
                        color = palette.labelColor,
                        fontSize = 12.5.sp,
                        lineHeight = 18.sp,
                    )
                    ShieldPrimaryButton(
                        text = "复制防护覆写并打开 ${anyProxyApp.displayName}",
                        icon = Icons.Rounded.ContentCopy,
                        containerColor = if (verifiedClean) palette.primaryCtaBg else palette.claudeTerracotta,
                        contentColor = if (verifiedClean) palette.primaryCtaFg else Color.White,
                        onClick = { onCopyAndOpenApp(anyProxyApp) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            Spacer(modifier = Modifier.height(14.dp))
        }

        // Background Radar toggle row
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(ShieldRadius.subcard))
                .background(palette.recessedTray)
                .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                .padding(horizontal = 16.dp, vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(38.dp)
                    .clip(RoundedCornerShape(11.dp))
                    .background(if (state.radarSnapshot.running) palette.jadePillBg else palette.cardSurface),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Radar,
                    contentDescription = null,
                    tint = if (state.radarSnapshot.running) palette.safeJade else palette.subtleLabelColor,
                    modifier = Modifier.size(20.dp),
                )
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("后台网络异动雷达", color = palette.inkPrimary, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
                Text("切网或 VPN 断连瞬间 0ms 提醒保护", color = palette.labelColor, fontSize = 12.sp)
            }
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

        Spacer(modifier = Modifier.height(18.dp))
        HorizontalDivider(color = palette.dividerColor)
        Spacer(modifier = Modifier.height(14.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ShieldSecondaryButton(
                text = "上一步",
                onClick = onBack,
                modifier = Modifier.weight(0.42f),
            )
            ShieldPrimaryButton(
                text = "完成配置",
                trailingIcon = Icons.AutoMirrored.Rounded.ArrowForward,
                onClick = onNext,
                modifier = Modifier.weight(0.58f),
            )
        }
    }
}

@Composable
internal fun ReadyWizardStep(
    state: ShieldUiState,
    onLaunchAegis: () -> Unit,
    onFinishToConsole: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val report = state.auditReport
    val spaceName = state.activeSpace?.name ?: "主力空间"

    ShieldCard(radius = ShieldRadius.sheet, padding = 24.dp, borderColor = palette.jadePillBorder, animateEntrance = false) {
        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(72.dp)
                    .clip(CircleShape)
                    .background(palette.jadePillBg)
                    .border(1.2.dp, palette.jadePillBorder, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Shield, contentDescription = null, tint = palette.safeJade, modifier = Modifier.size(36.dp))
            }
            Text(
                text = "准备就绪",
                color = palette.inkPrimary,
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "你的手机 Claude 安全工作台已配置完毕，随时开始使用",
                color = palette.labelColor,
                fontSize = 14.sp,
                textAlign = TextAlign.Center,
                lineHeight = 20.sp,
            )
        }

        Spacer(modifier = Modifier.height(20.dp))

        // Summary porcelain card
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(ShieldRadius.subcard))
                .background(palette.recessedTray)
                .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ReadySummaryRow("当前身份空间", spaceName)
            HorizontalDivider(color = palette.dividerColor)
            ReadySummaryRow(
                label = "出口与评级",
                value = if (report != null && report.exitIp.isNotBlank()) {
                    "${report.exitIp} · ${report.grade} 级"
                } else {
                    "进入控制台后可随时一键体检"
                },
                mono = report != null && report.exitIp.isNotBlank(),
            )
            HorizontalDivider(color = palette.dividerColor)
            ReadySummaryRow(
                label = "后台异动雷达",
                value = if (state.radarSnapshot.running) "已开启" else "未开启（可随时打开）",
            )
        }

        Spacer(modifier = Modifier.height(22.dp))
        ShieldPrimaryButton(
            text = "立即启动 Aegis 安全浏览器",
            icon = Icons.Rounded.Public,
            trailingIcon = Icons.Rounded.ArrowOutward,
            containerColor = palette.claudeTerracotta,
            contentColor = Color.White,
            onClick = onLaunchAegis,
            height = 52.dp,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(modifier = Modifier.height(10.dp))
        ShieldSecondaryButton(
            text = "进入控制台",
            onClick = onFinishToConsole,
            height = 46.dp,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun ReadySummaryRow(label: String, value: String, mono: Boolean = false) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, color = palette.subtleLabelColor, fontSize = 13.sp)
        Text(
            text = value,
            color = palette.inkPrimary,
            fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold,
            fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 12.dp),
        )
    }
}

@Composable
private fun rememberWizardAppIcon(packageName: String): ImageBitmap? {
    val context = LocalContext.current
    return remember(packageName) {
        runCatching {
            context.packageManager.getApplicationIcon(packageName).toBitmap(128, 128).asImageBitmap()
        }.getOrNull()
    }
}
