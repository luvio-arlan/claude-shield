package com.claudeshield.mobile.ui.components

import android.graphics.Bitmap
import android.graphics.Color as AndroidColor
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.claudeshield.mobile.core.CoopExportQrResult
import com.claudeshield.mobile.core.CoopQrParseResult
import com.claudeshield.mobile.ui.theme.LocalShieldPalette
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter

fun generateQrBitmap(content: String, sizePx: Int = 560): Bitmap? = runCatching {
    val hints = mapOf(
        EncodeHintType.CHARACTER_SET to "UTF-8",
        EncodeHintType.MARGIN to 1,
    )
    val matrix = QRCodeWriter().encode(content, BarcodeFormat.QR_CODE, sizePx, sizePx, hints)
    val bmp = Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888)
    for (x in 0 until sizePx) {
        for (y in 0 until sizePx) {
            bmp.setPixel(x, y, if (matrix.get(x, y)) AndroidColor.BLACK else AndroidColor.WHITE)
        }
    }
    bmp
}.getOrNull()

@Composable
fun ExportSpaceQrDialog(
    exported: CoopExportQrResult,
    onDismiss: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val bitmap = remember(exported.uri) { generateQrBitmap(exported.uri) }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.cardSurface,
        title = {
            Text(
                text = "空间二维码",
                color = palette.inkPrimary,
                fontWeight = FontWeight.Bold,
                fontSize = 18.sp,
            )
        },
        text = {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "用另一台设备扫码即可导入。不含密码和登录信息。",
                    color = palette.labelColor,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                )
                if (bitmap != null) {
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(ShieldRadius.subcard))
                            .background(Color.White)
                            .border(1.dp, palette.cardBorder, RoundedCornerShape(ShieldRadius.subcard))
                            .padding(12.dp),
                    ) {
                        Image(
                            bitmap = bitmap.asImageBitmap(),
                            contentDescription = "空间基准二维码",
                            modifier = Modifier.size(210.dp),
                        )
                    }
                }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.control))
                        .background(palette.recessedTray)
                        .padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(
                        text = exported.payload.spaceName,
                        color = palette.inkPrimary,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 13.sp,
                    )
                    Text(
                        text = "${exported.payload.expectedIp} · ${exported.payload.countryCode} · ${exported.payload.targetTz}",
                        color = palette.labelColor,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.5.sp,
                    )
                }
            }
        },
        confirmButton = {
            ShieldPrimaryButton(
                text = "完成",
                onClick = onDismiss,
                height = 44.dp,
            )
        },
    )
}

@Composable
fun ImportSpaceBenchmarkDialog(
    benchmark: CoopQrParseResult.SpaceBenchmark,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.cardSurface,
        title = {
            Text(
                text = "导入这个空间？",
                color = palette.inkPrimary,
                fontWeight = FontWeight.Bold,
                fontSize = 18.sp,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "会新建一个空间，不含任何密码：",
                    color = palette.labelColor,
                    fontSize = 13.sp,
                )
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.control))
                        .background(palette.recessedTray)
                        .padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    BenchmarkRow("名称", benchmark.spaceName)
                    BenchmarkRow("出口 IP", benchmark.expectedIp)
                    BenchmarkRow("地区", benchmark.countryCode)
                    BenchmarkRow("时区", benchmark.targetTz)
                    BenchmarkRow("最低纯净度", "${benchmark.minPurityScore} 分")
                }
                Spacer(modifier = Modifier.height(2.dp))
            }
        },
        dismissButton = {
            ShieldSecondaryButton(
                text = "取消",
                onClick = onDismiss,
                height = 40.dp,
            )
        },
        confirmButton = {
            ShieldPrimaryButton(
                text = "导入",
                onClick = onConfirm,
                height = 40.dp,
            )
        },
    )
}

@Composable
fun UntrustedPhoneCheckConfirmDialog(
    target: CoopQrParseResult.DesktopPhoneCheck,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalShieldPalette.current
    val recipient = target.recipientHost.ifBlank { target.host }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.cardSurface,
        title = {
            Text(
                text = "这个地址不是官方的",
                color = palette.warnAmber,
                fontWeight = FontWeight.Bold,
                fontSize = 18.sp,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "体检结果会发到下面这个地址，确认是你自己的电脑再继续：",
                    color = palette.labelColor,
                    fontSize = 13.sp,
                    lineHeight = 19.sp,
                )
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(ShieldRadius.control))
                        .background(palette.amberBannerBg)
                        .border(1.dp, palette.amberBannerBorder, RoundedCornerShape(ShieldRadius.control))
                        .padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(
                        text = "接收地址",
                        color = palette.subtleLabelColor,
                        fontSize = 11.5.sp,
                    )
                    Text(
                        text = recipient,
                        color = palette.inkPrimary,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                    )
                }
                Text(
                    text = "只发送网络检测结果，不含浏览记录和密码。",
                    color = palette.subtleLabelColor,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                )
            }
        },
        dismissButton = {
            ShieldSecondaryButton(
                text = "取消",
                onClick = onDismiss,
                height = 40.dp,
            )
        },
        confirmButton = {
            ShieldPrimaryButton(
                text = "发送",
                onClick = onConfirm,
                containerColor = palette.warnAmber,
                contentColor = Color.White,
                height = 40.dp,
            )
        },
    )
}

@Composable
private fun BenchmarkRow(label: String, value: String) {
    val palette = LocalShieldPalette.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(text = label, color = palette.subtleLabelColor, fontSize = 14.sp)
        Text(
            text = value,
            color = palette.inkPrimary,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
        )
    }
}
