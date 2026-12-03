package com.claudeshield.mobile.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.QrCode2
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.MobileSpaceConfig
import com.claudeshield.mobile.core.MobileSpaceUpsertInput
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

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SpacesScreen(
    state: ShieldUiState,
    onSwitchSpace: (String) -> Unit,
    onSaveSpace: (MobileSpaceUpsertInput, String?, String?, Boolean) -> Unit,
    onDeleteSpace: (MobileSpaceConfig) -> Unit,
    onPurifySpace: (MobileSpaceConfig, Boolean) -> Unit,
    onExportSpaceQr: (String) -> Unit,
    onImportSpaceQr: () -> Unit,
    onLaunchAegisForSpace: (String) -> Unit,
) {
    val palette = LocalShieldPalette.current
    var editorTarget by remember { mutableStateOf<MobileSpaceConfig?>(null) }
    var showCreateSheet by remember { mutableStateOf(false) }
    var purifyTarget by remember { mutableStateOf<MobileSpaceConfig?>(null) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        ShieldSectionHeader(
            title = "多身份隔离空间",
            subtitle = if (state.webViewCaps.multiProfileSupported) {
                "每个空间有独立的登录状态和出口"
            } else {
                "可设置独立出口；更新系统 WebView 后可开启多空间"
            },
            trailing = {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    SpaceCardIconAction(
                        icon = Icons.Rounded.QrCodeScanner,
                        description = "扫码导入空间基准",
                        tint = palette.inkPrimary,
                        onClick = onImportSpaceQr,
                    )
                    ShieldPillButton(
                        text = "新建空间",
                        icon = Icons.Rounded.Add,
                        filled = true,
                        onClick = { showCreateSheet = true },
                    )
                }
            },
        )

        state.spacesStore.spaces.forEach { space ->
            val isActive = space.id == state.spacesStore.activeSpaceId
            SpaceItemCard(
                space = space,
                isActive = isActive,
                onActivate = { onSwitchSpace(space.id) },
                onLaunchAegis = { onLaunchAegisForSpace(space.id) },
                onEdit = { editorTarget = space },
                onPurify = { purifyTarget = space },
                onExportQr = { onExportSpaceQr(space.id) },
                onDelete = { onDeleteSpace(space) },
            )
        }

        // Quick QR Co-op Import Card
        ShieldCard(
            containerColor = palette.recessedTray,
            borderColor = palette.cardBorder,
            padding = 14.dp,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .clip(RoundedCornerShape(11.dp))
                        .background(palette.cardSurface),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.QrCodeScanner,
                        contentDescription = null,
                        tint = palette.claudeTerracotta,
                        modifier = Modifier.size(20.dp),
                    )
                }
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "扫码导入桌面端空间基准",
                        color = palette.inkPrimary,
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "仅同步出口 IP、时区与最低纯净分，绝不含代理密码或 Cookie",
                        color = palette.subtleLabelColor,
                        fontSize = 11.5.sp,
                        lineHeight = 16.sp,
                    )
                }
                ShieldPillButton(
                    text = "扫码导入",
                    tone = ChipTone.ACCENT,
                    onClick = onImportSpaceQr,
                )
            }
        }

        Spacer(modifier = Modifier.height(112.dp))
    }

    purifyTarget?.let { target ->
        val sharedMode = !state.webViewCaps.multiProfileSupported
        AlertDialog(
            onDismissRequest = { purifyTarget = null },
            containerColor = palette.cardSurface,
            shape = RoundedCornerShape(ShieldRadius.card),
            title = {
                Text(
                    text = if (sharedMode) "确认清空共享默认 WebView 存储" else "确认净尘「${target.name}」",
                    color = palette.inkPrimary,
                    fontWeight = FontWeight.Bold,
                    fontSize = 17.sp,
                )
            },
            text = {
                Text(
                    text = if (sharedMode) {
                        "当前系统 WebView（${state.webViewCaps.webViewVersion}）不支持多容器隔离。本次净尘将清空本应用共享的默认 WebView Cookie 与本地存储，并轮换「${target.name}」容器 UUID。是否确认？"
                    } else {
                        "将冻结相关闸门、彻底删除「${target.name}」旧独立 WebView 容器并轮换至全新 UUID，不影响其他空间。"
                    },
                    color = palette.labelColor,
                    fontSize = 13.sp,
                    lineHeight = 19.sp,
                )
            },
            dismissButton = {
                ShieldSecondaryButton(
                    text = "取消",
                    onClick = { purifyTarget = null },
                    height = 40.dp,
                )
            },
            confirmButton = {
                ShieldPrimaryButton(
                    text = if (sharedMode) "确认清空" else "确认净尘",
                    onClick = {
                        purifyTarget = null
                        onPurifySpace(target, sharedMode)
                    },
                    height = 40.dp,
                )
            },
        )
    }

    if (showCreateSheet || editorTarget != null) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = {
                showCreateSheet = false
                editorTarget = null
            },
            sheetState = sheetState,
            containerColor = palette.cardSurface,
        ) {
            SpaceEditorSheetContent(
                existing = editorTarget,
                onSave = { input, user, secret, clearCred ->
                    onSaveSpace(input, user, secret, clearCred)
                    showCreateSheet = false
                    editorTarget = null
                },
                onCancel = {
                    showCreateSheet = false
                    editorTarget = null
                },
            )
        }
    }
}

@Composable
private fun SpaceItemCard(
    space: MobileSpaceConfig,
    isActive: Boolean,
    onActivate: () -> Unit,
    onLaunchAegis: () -> Unit,
    onEdit: () -> Unit,
    onPurify: () -> Unit,
    onExportQr: () -> Unit,
    onDelete: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val accent = palette.spaceAccent(space.color)

    ShieldCard(
        borderColor = if (isActive) accent.copy(alpha = 0.55f) else palette.cardBorder,
        padding = 20.dp,
    ) {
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
                Box(
                    modifier = Modifier
                        .size(12.dp)
                        .clip(CircleShape)
                        .background(accent),
                )
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = space.name,
                            color = palette.inkPrimary,
                            fontSize = 16.5.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (isActive) {
                            ShieldChip(text = "当前活跃", tone = ChipTone.GOOD)
                        } else if (space.isPrimary) {
                            ShieldChip(text = "主力", tone = ChipTone.NEUTRAL)
                        }
                    }
                    Text(
                        text = "${space.countryCode.ifBlank { "US" }} · ${space.targetTz}",
                        color = palette.subtleLabelColor,
                        fontSize = 12.5.sp,
                    )
                }
            }

            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                SpaceCardIconAction(Icons.Rounded.QrCode2, "导出二维码", palette.labelColor, onExportQr)
                SpaceCardIconAction(Icons.Rounded.Edit, "编辑", palette.labelColor, onEdit)
                if (!space.isPrimary && !isActive) {
                    SpaceCardIconAction(Icons.Rounded.DeleteOutline, "删除", palette.dangerCrimson, onDelete)
                }
            }
        }

        Spacer(modifier = Modifier.height(14.dp))
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(ShieldRadius.subcard))
                .background(palette.recessedTray)
                .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                .padding(horizontal = 14.dp, vertical = 6.dp),
        ) {
            val anchor = space.expectedIp.ifBlank { "自动跟随当前合规出口" }
            val upstream = when (space.upstreamKind) {
                "remote_socks5" -> "SOCKS5 · ${space.upstreamHost}:${space.upstreamPort}"
                "remote_http_connect" -> "HTTP · ${space.upstreamHost}:${space.upstreamPort}"
                else -> "跟随系统 VPN 出口"
            }
            SpaceMetaRow("出口锚点", anchor, mono = true)
            HorizontalDivider(color = palette.dividerColor)
            SpaceMetaRow("上游通道", upstream + if (!space.credentialRef.isNullOrBlank()) " · 已加密" else "")
            HorizontalDivider(color = palette.dividerColor)
            SpaceMetaRow("容器 UUID", "${space.containerUuid.take(18)}…", mono = true)
            HorizontalDivider(color = palette.dividerColor)
            SpaceMetaRow("体检准入门槛", "≥ ${space.minPurityScore} 分")
        }

        Spacer(modifier = Modifier.height(14.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (!isActive) {
                ShieldSecondaryButton(
                    text = "切换至此空间",
                    onClick = onActivate,
                    height = 44.dp,
                    modifier = Modifier.weight(1f),
                )
            } else {
                ShieldPrimaryButton(
                    text = "用 Aegis 打开",
                    icon = Icons.Rounded.Public,
                    onClick = onLaunchAegis,
                    height = 44.dp,
                    modifier = Modifier.weight(1f),
                )
            }

            ShieldSecondaryButton(
                text = "空间净尘",
                icon = Icons.Rounded.CleaningServices,
                tint = palette.warnAmber,
                borderColor = palette.amberBannerBorder,
                containerColor = palette.amberBannerBg,
                onClick = onPurify,
                height = 44.dp,
            )
        }
    }
}

@Composable
private fun SpaceCardIconAction(
    icon: ImageVector,
    description: String,
    tint: Color,
    onClick: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val haptic = LocalHapticFeedback.current
    Box(
        modifier = Modifier
            .size(36.dp)
            .clip(CircleShape)
            .background(palette.recessedTray)
            .border(1.dp, palette.cardBorder, CircleShape)
            .clickable {
                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SOFT_TAP)
                onClick()
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(17.dp))
    }
}

@Composable
private fun SpaceMetaRow(label: String, value: String, mono: Boolean = false) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 10.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text = label, color = palette.subtleLabelColor, fontSize = 13.sp)
        Text(
            text = value,
            color = palette.inkPrimary,
            fontSize = 13.sp,
            fontWeight = FontWeight.Medium,
            fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 12.dp),
        )
    }
}

@Composable
private fun SpaceEditorSheetContent(
    existing: MobileSpaceConfig?,
    onSave: (MobileSpaceUpsertInput, String?, String?, Boolean) -> Unit,
    onCancel: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    var name by remember { mutableStateOf(existing?.name ?: "") }
    var color by remember { mutableStateOf(existing?.color ?: "jade") }
    var expectedIp by remember { mutableStateOf(existing?.expectedIp ?: "") }
    var targetTz by remember { mutableStateOf(existing?.targetTz ?: "America/Los_Angeles") }
    var countryCode by remember { mutableStateOf(existing?.countryCode ?: "US") }
    var upstreamKind by remember { mutableStateOf(existing?.upstreamKind ?: "system_tun_direct") }
    var upstreamHost by remember { mutableStateOf(existing?.upstreamHost ?: "") }
    var upstreamPortText by remember { mutableStateOf(existing?.upstreamPort?.toString() ?: "") }
    var authUser by remember { mutableStateOf("") }
    var authSecret by remember { mutableStateOf("") }
    var clearCreds by remember { mutableStateOf(false) }
    var minPurityText by remember { mutableStateOf((existing?.minPurityScore ?: 78).toString()) }

    val colorTokens = listOf("jade", "amber", "indigo", "violet", "coral", "teal", "slate")

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            text = if (existing == null) "新建身份空间" else "编辑身份空间",
            color = palette.inkPrimary,
            fontSize = 19.sp,
            fontWeight = FontWeight.Bold,
        )

        OutlinedTextField(
            value = name,
            onValueChange = { name = it },
            label = { Text("空间名称") },
            placeholder = { Text("例如：工作主力 · 美西") },
            singleLine = true,
            shape = RoundedCornerShape(ShieldRadius.control),
            modifier = Modifier.fillMaxWidth(),
        )

        Row(
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            colorTokens.forEach { tok ->
                val c = palette.spaceAccent(tok)
                val selected = color == tok
                Box(
                    modifier = Modifier
                        .size(30.dp)
                        .clip(CircleShape)
                        .background(c)
                        .border(
                            width = if (selected) 2.5.dp else 0.dp,
                            color = if (selected) palette.inkPrimary else c,
                            shape = CircleShape,
                        )
                        .clickable { color = tok },
                    contentAlignment = Alignment.Center,
                ) {
                    if (selected) {
                        Icon(
                            imageVector = Icons.Rounded.Check,
                            contentDescription = null,
                            tint = Color.White,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }
        }

        OutlinedTextField(
            value = expectedIp,
            onValueChange = { expectedIp = it },
            label = { Text("锁定出口 IP（选填）") },
            placeholder = { Text("留空则跟随当前合规出口，如 45.77.12.34") },
            singleLine = true,
            shape = RoundedCornerShape(ShieldRadius.control),
            modifier = Modifier.fillMaxWidth(),
        )

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlinedTextField(
                value = countryCode,
                onValueChange = { countryCode = it.uppercase().take(2) },
                label = { Text("地区码") },
                singleLine = true,
                shape = RoundedCornerShape(ShieldRadius.control),
                modifier = Modifier.weight(0.35f),
            )
            OutlinedTextField(
                value = targetTz,
                onValueChange = { targetTz = it },
                label = { Text("目标 IANA 时区") },
                singleLine = true,
                shape = RoundedCornerShape(ShieldRadius.control),
                modifier = Modifier.weight(0.65f),
            )
        }

        OutlinedTextField(
            value = minPurityText,
            onValueChange = { minPurityText = it.filter(Char::isDigit).take(3) },
            label = { Text("完整体检准入最低纯净分 (0-100)") },
            placeholder = { Text("默认 78（A 级门槛）") },
            singleLine = true,
            shape = RoundedCornerShape(ShieldRadius.control),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            modifier = Modifier.fillMaxWidth(),
        )

        Text(
            text = "上游代理模式",
            color = palette.inkPrimary,
            fontSize = 13.5.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(
                "system_tun_direct" to "跟随 VPN",
                "remote_socks5" to "独立 SOCKS5",
                "remote_http_connect" to "独立 HTTP",
            ).forEach { (kind, label) ->
                val sel = upstreamKind == kind
                FilterChip(
                    selected = sel,
                    onClick = { upstreamKind = kind },
                    label = { Text(label, fontSize = 12.sp, maxLines = 1) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = palette.accentPillBg,
                        selectedLabelColor = palette.claudeTerracotta,
                    ),
                )
            }
        }

        if (upstreamKind != "system_tun_direct") {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = upstreamHost,
                    onValueChange = { upstreamHost = it },
                    label = { Text("代理主机") },
                    singleLine = true,
                    shape = RoundedCornerShape(ShieldRadius.control),
                    modifier = Modifier.weight(0.68f),
                )
                OutlinedTextField(
                    value = upstreamPortText,
                    onValueChange = { upstreamPortText = it.filter(Char::isDigit).take(5) },
                    label = { Text("端口") },
                    singleLine = true,
                    shape = RoundedCornerShape(ShieldRadius.control),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    modifier = Modifier.weight(0.32f),
                )
            }
            OutlinedTextField(
                value = authUser,
                onValueChange = { authUser = it },
                label = { Text("代理用户名（Keystore 硬件加密存储）") },
                placeholder = { Text(if (!existing?.credentialRef.isNullOrBlank()) "留空保持已保存凭据" else "选填") },
                singleLine = true,
                shape = RoundedCornerShape(ShieldRadius.control),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = authSecret,
                onValueChange = { authSecret = it },
                label = { Text("代理认证密钥（绝不落明文）") },
                placeholder = { Text(if (!existing?.credentialRef.isNullOrBlank()) "留空保持已保存凭据" else "选填") },
                singleLine = true,
                shape = RoundedCornerShape(ShieldRadius.control),
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth(),
            )
            if (!existing?.credentialRef.isNullOrBlank()) {
                ShieldSecondaryButton(
                    text = if (clearCreds) "已标记保存时清除旧凭据" else "清除当前空间已存加密凭据",
                    onClick = { clearCreds = !clearCreds },
                    height = 40.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            Text(
                text = "安全提示：带账密认证的远端 HTTP/SOCKS5 代理仅允许在已开启系统加密 VPN 隧道时连接，防止明文凭据在公共 Wi-Fi 上暴露。",
                color = palette.subtleLabelColor,
                fontSize = 11.5.sp,
                lineHeight = 16.sp,
            )
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 8.dp, bottom = 18.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ShieldSecondaryButton(
                text = "取消",
                onClick = onCancel,
                height = 46.dp,
                modifier = Modifier.weight(1f),
            )
            ShieldPrimaryButton(
                text = "保存空间",
                onClick = {
                    val port = upstreamPortText.toIntOrNull()
                    val parsedMinPurity = (minPurityText.toIntOrNull() ?: existing?.minPurityScore ?: 78).coerceIn(0, 100)
                    onSave(
                        MobileSpaceUpsertInput(
                            id = existing?.id,
                            name = name.ifBlank { "新身份空间" },
                            color = color,
                            expectedIp = expectedIp.trim(),
                            targetTz = targetTz.trim().ifBlank { "America/Los_Angeles" },
                            countryCode = countryCode.trim().ifBlank { "US" },
                            upstreamKind = upstreamKind,
                            upstreamHost = upstreamHost.trim().takeIf { upstreamKind != "system_tun_direct" && it.isNotEmpty() },
                            upstreamPort = port?.takeIf { upstreamKind != "system_tun_direct" && it in 1..65535 },
                            credentialRef = existing?.credentialRef,
                            minPurityScore = parsedMinPurity,
                        ),
                        authUser.takeIf { it.isNotBlank() },
                        authSecret.takeIf { it.isNotBlank() },
                        clearCreds,
                    )
                },
                height = 46.dp,
                modifier = Modifier.weight(1f),
            )
        }
    }
}
