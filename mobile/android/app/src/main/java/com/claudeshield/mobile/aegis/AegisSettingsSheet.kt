package com.claudeshield.mobile.aegis

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.ui.components.ChipTone
import com.claudeshield.mobile.ui.components.ShieldCard
import com.claudeshield.mobile.ui.components.ShieldChip
import com.claudeshield.mobile.ui.components.ShieldSecondaryButton
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AegisSettingsSheet(
    state: AegisUiState,
    strings: AegisStrings,
    onUpdatePrefs: (AegisBrowserPrefs) -> Unit,
    onRequestPurify: () -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val prefs = state.prefs

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = palette.cardSurface,
        shape = RoundedCornerShape(topStart = ShieldRadius.sheet, topEnd = ShieldRadius.sheet),
        dragHandle = null,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 18.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // Header
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Text(
                        text = strings.settingsTitle,
                        color = palette.inkPrimary,
                        fontSize = 19.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = strings.settingsSubtitle,
                        color = palette.subtleLabelColor,
                        fontSize = 12.sp,
                        lineHeight = 16.sp,
                    )
                }
                IconButton(
                    onClick = onDismiss,
                    modifier = Modifier
                        .size(34.dp)
                        .clip(CircleShape)
                        .background(palette.recessedTray),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = strings.closeSettingsDesc,
                        tint = palette.inkPrimary,
                        modifier = Modifier.size(18.dp),
                    )
                }
            }

            // (a) UI Language + honest engine-lock notice directly below
            ShieldCard(
                radius = ShieldRadius.subcard,
                padding = 14.dp,
            ) {
                SectionLabel(text = strings.languageSectionTitle)
                Spacer(modifier = Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    AegisUiLanguage.entries.forEach { lang ->
                        SelectableOptionPill(
                            label = lang.displayLabel,
                            selected = prefs.uiLanguage == lang,
                            onClick = {
                                if (prefs.uiLanguage != lang) {
                                    onUpdatePrefs(prefs.copy(uiLanguage = lang))
                                }
                            },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                Spacer(modifier = Modifier.height(10.dp))
                Surface(
                    shape = RoundedCornerShape(ShieldRadius.small),
                    color = palette.recessedTray,
                    border = BorderStroke(1.dp, palette.cardBorder),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Lock,
                            contentDescription = null,
                            tint = palette.safeJade,
                            modifier = Modifier
                                .padding(top = 1.dp)
                                .size(14.dp),
                        )
                        Text(
                            text = strings.engineLanguageLockNotice,
                            color = palette.labelColor,
                            fontSize = 11.5.sp,
                            lineHeight = 16.sp,
                        )
                    }
                }
            }

            // (b) Default Search Engine
            ShieldCard(
                radius = ShieldRadius.subcard,
                padding = 14.dp,
            ) {
                SectionLabel(text = strings.searchEngineSectionTitle)
                Spacer(modifier = Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    AegisSearchEngine.entries.forEach { engine ->
                        SelectableOptionPill(
                            label = engine.title,
                            selected = prefs.searchEngine == engine,
                            onClick = {
                                if (prefs.searchEngine != engine) {
                                    onUpdatePrefs(prefs.copy(searchEngine = engine))
                                }
                            },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }

            // (c) Default Home Page
            ShieldCard(
                radius = ShieldRadius.subcard,
                padding = 14.dp,
            ) {
                SectionLabel(text = strings.homePageSectionTitle)
                Spacer(modifier = Modifier.height(10.dp))
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    AegisHomePreset.entries.forEach { preset ->
                        val selected = prefs.homePreset == preset
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(ShieldRadius.control))
                                .background(if (selected) palette.accentPillBg else palette.recessedTray)
                                .border(
                                    1.dp,
                                    if (selected) palette.accentPillBorder else palette.cardBorder,
                                    RoundedCornerShape(ShieldRadius.control),
                                )
                                .clickable {
                                    if (!selected) {
                                        onUpdatePrefs(prefs.copy(homePreset = preset))
                                    }
                                }
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = preset.label(prefs.uiLanguage),
                                    color = if (selected) palette.claudeTerracotta else palette.inkPrimary,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Text(
                                    text = preset.url,
                                    color = palette.subtleLabelColor,
                                    fontSize = 11.sp,
                                    fontFamily = FontFamily.Monospace,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            if (selected) {
                                Icon(
                                    imageVector = Icons.Rounded.Check,
                                    contentDescription = null,
                                    tint = palette.claudeTerracotta,
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                        }
                    }
                }
            }

            // (d) Locked Engine Protection read-only summary card
            val isolated = state.capabilities.multiProfileSupported
            val isolationStatus = if (isolated) {
                strings.containerIsolationIsolated
            } else {
                strings.formatContainerIsolationShared(state.capabilities.webViewVersion)
            }
            ShieldCard(
                containerColor = palette.recessedTray,
                borderColor = palette.cardBorderStrong,
                radius = ShieldRadius.subcard,
                padding = 14.dp,
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Shield,
                            contentDescription = null,
                            tint = palette.safeJade,
                            modifier = Modifier.size(16.dp),
                        )
                        SectionLabel(text = strings.lockedProtectionSectionTitle)
                    }
                    ShieldChip(
                        text = strings.lockedBadge,
                        tone = ChipTone.GOOD,
                    )
                }
                Spacer(modifier = Modifier.height(10.dp))
                LockedStatusRow(
                    label = strings.webEngineLanguageLabel,
                    value = strings.webEngineLanguageValue,
                    isWarning = false,
                )
                HorizontalDivider(
                    color = palette.dividerColor,
                    modifier = Modifier.padding(vertical = 8.dp),
                )
                LockedStatusRow(
                    label = strings.proxyGateLabel,
                    value = strings.proxyGateValue,
                    isWarning = false,
                )
                HorizontalDivider(
                    color = palette.dividerColor,
                    modifier = Modifier.padding(vertical = 8.dp),
                )
                LockedStatusRow(
                    label = strings.containerIsolationLabel,
                    value = isolationStatus,
                    isWarning = !isolated,
                )
            }

            // (e) Privacy action: Space Purify (closes sheet & triggers existing confirm dialog)
            ShieldCard(
                containerColor = palette.amberBannerBg,
                borderColor = palette.amberBannerBorder,
                radius = ShieldRadius.subcard,
                padding = 14.dp,
            ) {
                SectionLabel(text = strings.privacySectionTitle)
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = strings.privacyPurifyHint,
                    color = palette.labelColor,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                )
                Spacer(modifier = Modifier.height(10.dp))
                ShieldSecondaryButton(
                    text = if (state.purifyInProgress) strings.purifyingButton else strings.privacyPurifyButton,
                    onClick = {
                        onDismiss()
                        onRequestPurify()
                    },
                    icon = Icons.Rounded.CleaningServices,
                    enabled = !state.purifyInProgress && state.space != null,
                    tint = palette.warnAmber,
                    borderColor = palette.amberBannerBorder,
                    containerColor = palette.cardSurface,
                    height = 42.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Info,
                    contentDescription = null,
                    tint = palette.subtleLabelColor,
                    modifier = Modifier.size(14.dp),
                )
                Text(
                    text = strings.networkOnlyNote,
                    color = palette.subtleLabelColor,
                    fontSize = 11.sp,
                    lineHeight = 15.sp,
                )
            }
            Spacer(modifier = Modifier.height(8.dp))
        }
    }
}

@Composable
private fun SectionLabel(text: String) {
    val palette = LocalShieldPalette.current
    Text(
        text = text,
        color = palette.inkPrimary,
        fontSize = 13.5.sp,
        fontWeight = FontWeight.SemiBold,
    )
}

@Composable
private fun SelectableOptionPill(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = modifier
            .height(38.dp)
            .clip(RoundedCornerShape(ShieldRadius.control))
            .background(if (selected) palette.accentPillBg else palette.recessedTray)
            .border(
                1.dp,
                if (selected) palette.accentPillBorder else palette.cardBorder,
                RoundedCornerShape(ShieldRadius.control),
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            color = if (selected) palette.claudeTerracotta else palette.inkPrimary,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun LockedStatusRow(
    label: String,
    value: String,
    isWarning: Boolean,
) {
    val palette = LocalShieldPalette.current
    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            text = label,
            color = palette.subtleLabelColor,
            fontSize = 11.5.sp,
        )
        Text(
            text = value,
            color = if (isWarning) palette.warnAmber else palette.inkPrimary,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.Medium,
            lineHeight = 17.sp,
        )
    }
}

@Composable
internal fun AegisPurifyConfirmDialog(
    capabilities: AegisWebViewCapabilities,
    strings: AegisStrings,
    onDismiss: () -> Unit,
    onConfirm: (sharedStoreConsent: Boolean) -> Unit,
) {
    val palette = LocalShieldPalette.current
    val sharedMode = !capabilities.multiProfileSupported
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.cardSurface,
        title = {
            Text(
                text = if (sharedMode) strings.purifySharedTitle else strings.purifyIsolatedTitle,
                color = palette.inkPrimary,
                fontWeight = FontWeight.Bold,
                fontSize = 17.sp,
            )
        },
        text = {
            Text(
                text = if (sharedMode) {
                    strings.formatPurifySharedBody(capabilities.webViewVersion)
                } else {
                    strings.purifyIsolatedBody
                },
                color = palette.labelColor,
                fontSize = 13.sp,
                lineHeight = 19.sp,
            )
        },
        dismissButton = {
            OutlinedButton(onClick = onDismiss) {
                Text(strings.cancelButton)
            }
        },
        confirmButton = {
            Button(
                onClick = { onConfirm(sharedMode) },
                colors = ButtonDefaults.buttonColors(
                    containerColor = palette.primaryCtaBg,
                    contentColor = palette.primaryCtaFg,
                ),
            ) {
                Text(
                    if (sharedMode) strings.confirmPurifySharedButton else strings.confirmPurifyIsolatedButton,
                )
            }
        },
    )
}
