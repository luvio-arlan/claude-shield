package com.claudeshield.mobile.ui.components

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.PriorityHigh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.ui.audio.ShieldSoundEngine
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.claudeshield.mobile.ui.viewmodel.OneTapSetupState
import com.claudeshield.mobile.ui.viewmodel.OneTapStage
import com.claudeshield.mobile.ui.viewmodel.OneTapVerify

private enum class StepStatus { PENDING, RUNNING, DONE, FAILED }

/**
 * Result sheet for the one-tap setup: every row reflects something actually confirmed
 * (profile generated → client fetched it → exit verified), never an optimistic guess.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OneTapSetupSheet(
    state: OneTapSetupState,
    onVerify: () -> Unit,
    onRetry: () -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val generated = state.stage != OneTapStage.PREPARING && state.stage != OneTapStage.FAILED ||
        (state.stage == OneTapStage.FAILED && state.rulesCount > 0)
    val received = state.stage == OneTapStage.RECEIVED
    val verified = state.verify == OneTapVerify.PASSED

    LaunchedEffect(Unit) {
        ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SHEET_OPEN)
    }
    LaunchedEffect(verified, received) {
        if (verified || received) {
            ShieldSoundEngine.play(ShieldSoundEngine.UiSound.SUCCESS_CHIME)
        }
    }

    val (headline, sub) = when {
        verified -> "全部完成" to "Claude 已在防护下运行"
        state.stage == OneTapStage.PREPARING -> "正在生成配置" to "马上就好"
        state.stage == OneTapStage.WAITING_CLIENT -> "请在 ${state.appName} 里点「确定」" to "导入后回到这里"
        received -> "${state.appName} 已收到配置" to "在 ${state.appName} 里启动代理，再回来检测"
        state.stage == OneTapStage.NOT_CONFIRMED -> "没有完成导入" to state.message
        else -> "配置没有完成" to state.message
    }
    val heroStatus = when {
        verified -> StepStatus.DONE
        state.verify == OneTapVerify.FAILED -> StepStatus.FAILED
        state.stage == OneTapStage.FAILED || state.stage == OneTapStage.NOT_CONFIRMED -> StepStatus.FAILED
        received && state.verify == OneTapVerify.IDLE -> StepStatus.DONE
        else -> StepStatus.RUNNING
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = palette.cardSurface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(start = 24.dp, end = 24.dp, bottom = 20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            AnimatedContent(
                targetState = heroStatus,
                transitionSpec = { (fadeIn() + scaleIn(initialScale = 0.85f)) togetherWith fadeOut() },
                label = "oneTapHero",
            ) { status -> HeroBadge(status) }
            Spacer(modifier = Modifier.height(16.dp))
            Text(
                text = headline,
                color = palette.inkPrimary,
                fontSize = 22.sp,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
            )
            if (sub.isNotBlank()) {
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = sub,
                    color = palette.labelColor,
                    fontSize = 14.sp,
                    lineHeight = 20.sp,
                    textAlign = TextAlign.Center,
                )
            }
            Spacer(modifier = Modifier.height(22.dp))

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.subcard))
                    .background(palette.recessedTray)
                    .padding(horizontal = 16.dp, vertical = 6.dp),
            ) {
                StepRow(
                    title = "生成防护配置",
                    detail = if (state.rulesCount > 0) "${state.rulesCount} 条防泄露规则 · Claude 独立出口" else "",
                    status = when {
                        generated -> StepStatus.DONE
                        state.stage == OneTapStage.FAILED -> StepStatus.FAILED
                        else -> StepStatus.RUNNING
                    },
                )
                StepRow(
                    title = "保留你的节点",
                    detail = if (state.airportHost.isNotBlank()) "来自 ${state.airportHost} · 自动更新" else "",
                    status = if (generated) StepStatus.DONE else StepStatus.PENDING,
                )
                StepRow(
                    title = "写入 ${state.appName}",
                    detail = when (state.stage) {
                        OneTapStage.WAITING_CLIENT -> "等待导入…"
                        OneTapStage.RECEIVED -> "已导入「Claude Shield 防护版」"
                        OneTapStage.NOT_CONFIRMED -> "未收到导入请求"
                        else -> ""
                    },
                    status = when (state.stage) {
                        OneTapStage.RECEIVED -> StepStatus.DONE
                        OneTapStage.WAITING_CLIENT -> StepStatus.RUNNING
                        OneTapStage.NOT_CONFIRMED -> StepStatus.FAILED
                        OneTapStage.FAILED -> if (generated) StepStatus.FAILED else StepStatus.PENDING
                        OneTapStage.PREPARING -> StepStatus.PENDING
                    },
                )
                StepRow(
                    title = "验证出口",
                    detail = when (state.verify) {
                        OneTapVerify.IDLE -> if (received) "启动代理后点下方按钮" else ""
                        OneTapVerify.RUNNING -> "正在检测出口与泄露…"
                        else -> state.verifyDetail
                    },
                    status = when (state.verify) {
                        OneTapVerify.IDLE -> StepStatus.PENDING
                        OneTapVerify.RUNNING -> StepStatus.RUNNING
                        OneTapVerify.PASSED -> StepStatus.DONE
                        OneTapVerify.FAILED -> StepStatus.FAILED
                    },
                    last = true,
                )
            }
            Spacer(modifier = Modifier.height(22.dp))

            when {
                verified -> ShieldPrimaryButton(
                    text = "完成",
                    onClick = onDismiss,
                    height = 52.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
                received -> {
                    ShieldPrimaryButton(
                        text = if (state.verify == OneTapVerify.FAILED) "重新检测" else "检测是否生效",
                        onClick = onVerify,
                        loading = state.verify == OneTapVerify.RUNNING,
                        containerColor = palette.claudeTerracotta,
                        contentColor = Color.White,
                        height = 52.dp,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Spacer(modifier = Modifier.height(10.dp))
                    ShieldSecondaryButton(text = "稍后再说", onClick = onDismiss, modifier = Modifier.fillMaxWidth())
                }
                state.stage == OneTapStage.FAILED || state.stage == OneTapStage.NOT_CONFIRMED -> {
                    ShieldPrimaryButton(
                        text = "再试一次",
                        onClick = onRetry,
                        height = 52.dp,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Spacer(modifier = Modifier.height(10.dp))
                    ShieldSecondaryButton(text = "关闭", onClick = onDismiss, modifier = Modifier.fillMaxWidth())
                }
                else -> ShieldSecondaryButton(text = "关闭", onClick = onDismiss, modifier = Modifier.fillMaxWidth())
            }
        }
    }
}

@Composable
private fun HeroBadge(status: StepStatus) {
    val palette = LocalShieldPalette.current
    val (bg, border) = when (status) {
        StepStatus.DONE -> palette.jadePillBg to palette.jadePillBorder
        StepStatus.FAILED -> palette.amberBannerBg to palette.amberBannerBorder
        else -> palette.accentPillBg to palette.accentPillBorder
    }
    Box(
        modifier = Modifier
            .size(76.dp)
            .clip(CircleShape)
            .background(bg)
            .border(1.2.dp, border, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        when (status) {
            StepStatus.DONE -> Icon(Icons.Rounded.Check, null, tint = palette.safeJade, modifier = Modifier.size(38.dp))
            StepStatus.FAILED -> Icon(Icons.Rounded.PriorityHigh, null, tint = palette.warnAmber, modifier = Modifier.size(34.dp))
            else -> ShieldBrandMark(size = 46.dp)
        }
    }
}

@Composable
private fun StepRow(title: String, detail: String, status: StepStatus, last: Boolean = false) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(modifier = Modifier.size(26.dp), contentAlignment = Alignment.Center) {
            when (status) {
                StepStatus.RUNNING -> CircularProgressIndicator(
                    modifier = Modifier.size(20.dp),
                    strokeWidth = 2.dp,
                    color = palette.claudeTerracotta,
                )
                StepStatus.DONE -> Box(
                    modifier = Modifier.size(24.dp).clip(CircleShape).background(palette.safeJade),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Check, null, tint = Color.White, modifier = Modifier.size(15.dp)) }
                StepStatus.FAILED -> Box(
                    modifier = Modifier.size(24.dp).clip(CircleShape).background(palette.warnAmber),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Close, null, tint = Color.White, modifier = Modifier.size(15.dp)) }
                StepStatus.PENDING -> Box(
                    modifier = Modifier
                        .size(22.dp)
                        .clip(CircleShape)
                        .border(1.5.dp, palette.cardBorderStrong, CircleShape),
                )
            }
        }
        Spacer(modifier = Modifier.width(14.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = title,
                color = if (status == StepStatus.PENDING) palette.subtleLabelColor else palette.inkPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            if (detail.isNotBlank()) {
                Text(text = detail, color = palette.labelColor, fontSize = 13.sp, lineHeight = 18.sp)
            }
        }
    }
    if (!last) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(palette.dividerColor),
        )
    }
}
