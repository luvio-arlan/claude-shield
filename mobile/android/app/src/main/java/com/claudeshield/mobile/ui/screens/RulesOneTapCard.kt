package com.claudeshield.mobile.ui.screens

import android.content.Intent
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
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap
import com.claudeshield.mobile.core.InstalledProxyApp
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.ShieldBrandMark
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldPillButton
import com.claudeshield.mobile.ui.components.ShieldPrimaryButton
import com.claudeshield.mobile.ui.components.ShieldSecondaryButton
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.extractHttpSubscriptionUrl
import com.claudeshield.mobile.ui.viewmodel.subscriptionHost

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
internal fun OneTapSetupCard(
    managedApps: List<InstalledProxyApp>,
    allApps: List<InstalledProxyApp>,
    savedSubscription: String?,
    busy: Boolean,
    onStartManaged: (InstalledProxyApp, String) -> Unit,
    onCopyAndOpenApp: (InstalledProxyApp) -> Unit,
    onVerify: () -> Unit,
    onNotify: (String) -> Unit,
) {
    val palette = LocalShieldPalette.current
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val haptic = LocalHapticFeedback.current

    val selectableApps = if (managedApps.isNotEmpty()) managedApps else allApps
    var selectedId by rememberSaveable { mutableStateOf<String?>(null) }
    val target = selectableApps.firstOrNull { it.id == selectedId } ?: selectableApps.firstOrNull()

    val validSavedUrl = remember(savedSubscription) { extractHttpSubscriptionUrl(savedSubscription) }
    val clipboardValidUrl = remember(target?.id, savedSubscription) {
        extractHttpSubscriptionUrl(clipboard.getText()?.text)
    }
    val autoReadyUrl = validSavedUrl ?: clipboardValidUrl

    var showManagedTray by rememberSaveable { mutableStateOf(false) }
    var editingSaved by rememberSaveable { mutableStateOf(false) }
    var urlInput by rememberSaveable { mutableStateOf("") }
    var pasteHint by remember { mutableStateOf<String?>(null) }
    var copiedGuideVisible by rememberSaveable { mutableStateOf(false) }

    val trayChevron by animateFloatAsState(if (showManagedTray) 180f else 0f, label = "managedTrayChevron")

    ShieldCard(padding = 20.dp, borderColor = palette.accentPillBorder) {
        // Flow illustration: Claude Shield → target proxy app
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            ShieldBrandMark(size = 46.dp)
            Icon(Icons.AutoMirrored.Rounded.ArrowForward, contentDescription = null, tint = palette.claudeTerracotta, modifier = Modifier.size(20.dp))
            AppIconTile(app = target, size = 46.dp)
            if (target != null) {
                Spacer(modifier = Modifier.weight(1f))
                ShieldChip(
                    text = if (target.supportsManagedProfile) "支持一键写入" else "支持规则覆写",
                    tone = ChipTone.ACCENT,
                )
            }
        }
        Spacer(modifier = Modifier.height(16.dp))
        Text(
            text = if (target != null) "为 ${target.displayName} 加上防护" else "还没有检测到代理软件",
            color = palette.inkPrimary,
            fontSize = 20.sp,
            fontWeight = FontWeight.Bold,
            letterSpacing = (-0.2).sp,
        )
        Spacer(modifier = Modifier.height(6.dp))
        Text(
            text = if (target != null) {
                "节点照旧，Claude 走独立出口，IPv6、QUIC 与遥测泄露通道全部拦截"
            } else {
                "安装 FlClash、Clash Meta 或 sing-box 后回到这里，一步完成"
            },
            color = palette.labelColor,
            fontSize = 14.sp,
            lineHeight = 20.sp,
        )

        if (target == null) return@ShieldCard

        if (selectableApps.size > 1) {
            Spacer(modifier = Modifier.height(14.dp))
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                selectableApps.forEach { app ->
                    val selected = app.id == target.id
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (selected) palette.primaryCtaBg else palette.recessedTray,
                        border = BorderStroke(1.dp, if (selected) palette.primaryCtaBg else palette.cardBorder),
                        modifier = Modifier.clickable {
                            ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                            selectedId = app.id
                        },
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

        // Case A: Saved subscription OR valid https:// subscription auto-detected on clipboard
        if (target.supportsManagedProfile && autoReadyUrl != null && !editingSaved) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.control))
                    .background(palette.recessedTray)
                    .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.control))
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(Icons.Rounded.Link, contentDescription = null, tint = palette.safeJade, modifier = Modifier.size(18.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = if (validSavedUrl != null) "已保存的订阅" else "已自动识别剪贴板里的订阅",
                        color = palette.subtleLabelColor,
                        fontSize = 12.sp,
                    )
                    Text(
                        text = subscriptionHost(autoReadyUrl),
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
                            ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                            urlInput = ""
                            pasteHint = null
                            editingSaved = true
                            showManagedTray = true
                        }
                        .padding(horizontal = 6.dp, vertical = 4.dp),
                )
            }
            Spacer(modifier = Modifier.height(14.dp))
            ShieldPrimaryButton(
                text = "一键写入 ${target.displayName}",
                icon = Icons.Rounded.Bolt,
                enabled = !busy,
                onClick = {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    onStartManaged(target, autoReadyUrl)
                },
                containerColor = palette.claudeTerracotta,
                contentColor = Color.White,
                height = 52.dp,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(modifier = Modifier.height(10.dp))
            ShieldSecondaryButton(
                text = "或仅复制防护覆写并打开 ${target.displayName}",
                icon = Icons.Rounded.ContentCopy,
                onClick = {
                    copiedGuideVisible = true
                    onCopyAndOpenApp(target)
                },
                height = 44.dp,
                modifier = Modifier.fillMaxWidth(),
            )
        } else {
            // Case B: Zero-thinking 1-tap default (NO text box blocking the user!)
            ShieldPrimaryButton(
                text = "一键复制防护规则并打开 ${target.displayName}",
                icon = Icons.Rounded.ContentCopy,
                onClick = {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    copiedGuideVisible = true
                    onCopyAndOpenApp(target)
                },
                containerColor = palette.claudeTerracotta,
                contentColor = Color.White,
                height = 52.dp,
                modifier = Modifier.fillMaxWidth(),
            )

            AnimatedVisibility(
                visible = copiedGuideVisible,
                enter = expandVertically() + fadeIn(),
                exit = shrinkVertically() + fadeOut(),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 12.dp)
                        .clip(RoundedCornerShape(ShieldRadius.subcard))
                        .background(palette.jadePillBg)
                        .border(1.dp, palette.jadePillBorder, RoundedCornerShape(ShieldRadius.subcard))
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = "两步完成防护",
                        color = palette.safeJade,
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "1. 在 ${target.displayName}「配置 → 覆写」里粘贴刚刚复制的防护规则\n2. 切换回来点下方「检测是否生效」确认无泄露",
                        color = palette.inkPrimary,
                        fontSize = 12.5.sp,
                        lineHeight = 19.sp,
                    )
                    ShieldPillButton(
                        text = "检测是否生效",
                        icon = Icons.Rounded.CheckCircle,
                        tone = ChipTone.GOOD,
                        onClick = onVerify,
                    )
                }
            }

            // Clean expandable secondary tray for managed full profile (subscription link)
            if (target.supportsManagedProfile) {
                Spacer(modifier = Modifier.height(14.dp))
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.subcard))
                        .background(palette.recessedTray)
                        .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard)),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable {
                                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                                showManagedTray = !showManagedTray
                            }
                            .padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(
                                text = "有订阅链接？生成完整托管配置",
                                color = palette.inkPrimary,
                                fontSize = 13.5.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = "推荐 · 自动保留节点并过滤不支持 Claude 的地区",
                                color = palette.subtleLabelColor,
                                fontSize = 12.sp,
                            )
                        }
                        Icon(
                            imageVector = Icons.Rounded.ExpandMore,
                            contentDescription = if (showManagedTray) "收起" else "展开",
                            tint = palette.subtleLabelColor,
                            modifier = Modifier.rotate(trayChevron),
                        )
                    }

                    AnimatedVisibility(
                        visible = showManagedTray || editingSaved,
                        enter = expandVertically() + fadeIn(),
                        exit = shrinkVertically() + fadeOut(),
                    ) {
                        Column(
                            modifier = Modifier.padding(start = 14.dp, end = 14.dp, bottom = 14.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            HorizontalDivider(color = palette.dividerColor)
                            val validTyped = extractHttpSubscriptionUrl(urlInput)
                            OutlinedTextField(
                                value = urlInput,
                                onValueChange = { next ->
                                    urlInput = next
                                    pasteHint = if (next.isNotBlank() && extractHttpSubscriptionUrl(next) == null) {
                                        "请输入以 http:// 或 https:// 开头的订阅地址"
                                    } else {
                                        null
                                    }
                                },
                                label = { Text("订阅链接（http / https）") },
                                placeholder = { Text("https://…", fontSize = 14.sp) },
                                singleLine = true,
                                isError = pasteHint != null,
                                modifier = Modifier.fillMaxWidth(),
                                shape = RoundedCornerShape(ShieldRadius.control),
                                trailingIcon = {
                                    Row(
                                        modifier = Modifier
                                            .padding(end = 6.dp)
                                            .clip(RoundedCornerShape(8.dp))
                                            .clickable {
                                                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                                                val rawClip = clipboard.getText()?.text
                                                val extracted = extractHttpSubscriptionUrl(rawClip)
                                                if (extracted != null) {
                                                    urlInput = extracted
                                                    pasteHint = null
                                                } else {
                                                    pasteHint = "剪贴板里不是 http(s) 订阅链接；可在 ${target.displayName}「配置 → 编辑」复制订阅地址"
                                                }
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
                            if (pasteHint != null) {
                                Text(
                                    text = pasteHint!!,
                                    color = palette.warnAmber,
                                    fontSize = 12.sp,
                                    lineHeight = 17.sp,
                                )
                            } else {
                                Text(
                                    text = "订阅链接仅保存在本机，用于把你的节点与防泄露规则合成一份完整配置",
                                    color = palette.subtleLabelColor,
                                    fontSize = 12.sp,
                                    lineHeight = 17.sp,
                                )
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ShieldSecondaryButton(
                                    text = "去 ${target.displayName} 复制链接",
                                    icon = Icons.Rounded.OpenInNew,
                                    onClick = {
                                        val launch = context.packageManager.getLaunchIntentForPackage(target.packageName)?.apply {
                                            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                        }
                                        if (launch != null) {
                                            runCatching { context.startActivity(launch) }
                                            onNotify("在 ${target.displayName}「配置 → 编辑」里复制订阅链接后回到这里")
                                        } else {
                                            onNotify("没能打开 ${target.displayName}")
                                        }
                                    },
                                    height = 42.dp,
                                    modifier = Modifier.weight(1f),
                                )
                                ShieldPrimaryButton(
                                    text = "一键写入",
                                    icon = Icons.Rounded.Bolt,
                                    enabled = !busy && validTyped != null,
                                    onClick = {
                                        val clean = validTyped ?: return@ShieldPrimaryButton
                                        editingSaved = false
                                        onStartManaged(target, clean)
                                    },
                                    height = 42.dp,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
