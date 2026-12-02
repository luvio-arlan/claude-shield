package com.claudeshield.mobile.ui.components

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.MobileAuditReport
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius

enum class PhoneCheckStage {
    PROBING,
    SUBMITTING,
    DONE,
    FAILED,
}

data class PhoneCheckLiveState(
    val recipientHost: String,
    val stage: PhoneCheckStage,
    val report: MobileAuditReport? = null,
    val message: String = "",
)

/**
 * Silky Live Phone-Check Progress & Result Sheet triggered right after scanning a desktop QR code.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PhoneCheckLiveSheet(
    liveState: PhoneCheckLiveState,
    onDismiss: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val infinite = rememberInfiniteTransition(label = "radarSweep")
    val angle by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(1800, easing = LinearEasing)),
        label = "sweepAngle",
    )

    ModalBottomSheet(
        onDismissRequest = {
            if (liveState.stage == PhoneCheckStage.DONE || liveState.stage == PhoneCheckStage.FAILED) {
                onDismiss()
            }
        },
        sheetState = sheetState,
        containerColor = palette.cardSurface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 22.dp, vertical = 14.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (liveState.stage == PhoneCheckStage.DONE && liveState.report != null) {
                PurityScoreRing(
                    score = liveState.report.purityScore,
                    grade = liveState.report.grade,
                    diameter = 96.dp,
                )
            } else if (liveState.stage == PhoneCheckStage.FAILED) {
                Box(
                    modifier = Modifier
                        .size(72.dp)
                        .clip(CircleShape)
                        .background(palette.dangerBannerBg)
                        .border(1.2.dp, palette.dangerBannerBorder, CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.ErrorOutline,
                        contentDescription = null,
                        tint = palette.dangerCrimson,
                        modifier = Modifier.size(34.dp),
                    )
                }
            } else {
                Box(
                    modifier = Modifier.size(92.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        val r = size.minDimension / 2f
                        drawCircle(palette.claudeTerracotta.copy(alpha = 0.09f), radius = r)
                        drawCircle(
                            palette.claudeTerracotta.copy(alpha = 0.22f),
                            radius = r * 0.72f,
                            style = Stroke(1.2.dp.toPx()),
                        )
                        rotate(angle) {
                            drawArc(
                                brush = Brush.sweepGradient(
                                    listOf(Color.Transparent, palette.claudeTerracotta.copy(alpha = 0.45f), palette.safeJade),
                                ),
                                startAngle = 0f,
                                sweepAngle = 110f,
                                useCenter = false,
                                style = Stroke(width = 3.dp.toPx(), cap = StrokeCap.Round),
                            )
                        }
                    }
                    AegisEmblemCanvas(size = 38.dp)
                }
            }

            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    text = when (liveState.stage) {
                        PhoneCheckStage.PROBING -> "正在执行手机端四源实测…"
                        PhoneCheckStage.SUBMITTING -> "实测完成，正在回传桌面端…"
                        PhoneCheckStage.DONE -> "手机纯净度体检已同步回传"
                        PhoneCheckStage.FAILED -> "协同体检未能完成"
                    },
                    color = palette.inkPrimary,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "桌面接收端：${liveState.recipientHost}",
                    color = palette.subtleLabelColor,
                    fontSize = 12.sp,
                    fontFamily = FontFamily.Monospace,
                )
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(ShieldRadius.subcard))
                    .background(palette.recessedTray)
                    .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                LiveStepRow(
                    title = "四源 IP 纯净度与 EDNS / IPv6 泄露探测",
                    done = liveState.stage == PhoneCheckStage.SUBMITTING || liveState.stage == PhoneCheckStage.DONE,
                    active = liveState.stage == PhoneCheckStage.PROBING,
                    failed = liveState.stage == PhoneCheckStage.FAILED && liveState.report == null,
                )
                LiveStepRow(
                    title = "核对手机系统时区与出口地域一致性",
                    done = liveState.stage == PhoneCheckStage.SUBMITTING || liveState.stage == PhoneCheckStage.DONE,
                    active = liveState.stage == PhoneCheckStage.PROBING,
                    failed = false,
                )
                LiveStepRow(
                    title = "局域网 / 中继加密回传报告（零隐私字段）",
                    done = liveState.stage == PhoneCheckStage.DONE,
                    active = liveState.stage == PhoneCheckStage.SUBMITTING,
                    failed = liveState.stage == PhoneCheckStage.FAILED && liveState.report != null,
                )
            }

            if (liveState.message.isNotBlank()) {
                Text(
                    text = liveState.message,
                    color = if (liveState.stage == PhoneCheckStage.FAILED) palette.dangerCrimson else palette.labelColor,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                    textAlign = TextAlign.Center,
                )
            }

            if (liveState.stage == PhoneCheckStage.DONE || liveState.stage == PhoneCheckStage.FAILED) {
                ShieldPrimaryButton(
                    text = "完成",
                    onClick = onDismiss,
                    modifier = Modifier.fillMaxWidth(),
                    height = 46.dp,
                )
            }
            Spacer(modifier = Modifier.height(8.dp))
        }
    }
}

@Composable
private fun LiveStepRow(
    title: String,
    done: Boolean,
    active: Boolean,
    failed: Boolean,
) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .size(20.dp)
                .clip(CircleShape)
                .background(
                    when {
                        done -> palette.safeJade
                        failed -> palette.dangerCrimson
                        active -> palette.accentPillBg
                        else -> palette.cardSurface
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            when {
                done -> Icon(Icons.Rounded.Check, null, tint = Color.White, modifier = Modifier.size(13.dp))
                failed -> Icon(Icons.Rounded.Close, null, tint = Color.White, modifier = Modifier.size(13.dp))
                active -> CircularProgressIndicator(
                    modifier = Modifier.size(12.dp),
                    strokeWidth = 1.8.dp,
                    color = palette.claudeTerracotta,
                )
            }
        }
        Text(
            text = title,
            color = if (done || active) palette.inkPrimary else palette.subtleLabelColor,
            fontSize = 12.5.sp,
            fontWeight = if (active || done) FontWeight.Medium else FontWeight.Normal,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
