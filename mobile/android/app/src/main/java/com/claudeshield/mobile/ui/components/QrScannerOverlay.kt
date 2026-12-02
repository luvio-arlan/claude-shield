package com.claudeshield.mobile.ui.components

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.scaleIn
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.FlashlightOff
import androidx.compose.material.icons.rounded.FlashlightOn
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.claudeshield.mobile.ui.theme.ShieldRadius
import com.google.zxing.BarcodeFormat
import com.google.zxing.ResultPoint
import com.journeyapps.barcodescanner.BarcodeCallback
import com.journeyapps.barcodescanner.BarcodeResult
import com.journeyapps.barcodescanner.BarcodeView
import com.journeyapps.barcodescanner.DefaultDecoderFactory
import kotlinx.coroutines.delay

private val BoardEaseOut = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

/**
 * Flagship BoardUI Full-Screen Precision QR Scanner with custom optical cutout,
 * breathing terracotta/jade corner brackets, 60fps volumetric scan curtain, torch toggle,
 * lock-on haptic celebration, and 1-tap clipboard/manual link fallback.
 */
@Composable
fun ShieldQrScannerOverlay(
    onScanned: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val haptic = LocalHapticFeedback.current
    val clipboard = LocalClipboardManager.current
    val lifecycleOwner = LocalLifecycleOwner.current

    var hasPermission by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED,
        )
    }
    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        hasPermission = granted
    }

    LaunchedEffect(Unit) {
        if (!hasPermission) {
            permissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    var torchEnabled by remember { mutableStateOf(false) }
    var lockedValue by remember { mutableStateOf<String?>(null) }
    var showManualInput by remember { mutableStateOf(false) }
    var manualDraft by remember { mutableStateOf("") }
    var barcodeViewRef by remember { mutableStateOf<BarcodeView?>(null) }

    LaunchedEffect(lockedValue) {
        val code = lockedValue ?: return@LaunchedEffect
        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
        delay(360L)
        onScanned(code)
    }

    DisposableEffect(lifecycleOwner, barcodeViewRef) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> if (lockedValue == null) barcodeViewRef?.resume()
                Lifecycle.Event.ON_PAUSE -> barcodeViewRef?.pause()
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            runCatching {
                barcodeViewRef?.setTorch(false)
                barcodeViewRef?.pause()
            }
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color(0xFF0A0A0C)),
        ) {
            if (hasPermission) {
                AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { ctx ->
                        BarcodeView(ctx).apply {
                            decoderFactory = DefaultDecoderFactory(listOf(BarcodeFormat.QR_CODE))
                            decodeSingle(object : BarcodeCallback {
                                override fun barcodeResult(result: BarcodeResult?) {
                                    val text = result?.text?.trim().orEmpty()
                                    if (text.isNotEmpty() && lockedValue == null) {
                                        lockedValue = text
                                        pause()
                                    }
                                }

                                override fun possibleResultPoints(resultPoints: MutableList<ResultPoint>?) = Unit
                            })
                            barcodeViewRef = this
                            resume()
                        }
                    },
                    update = { view ->
                        runCatching { view.setTorch(torchEnabled) }
                    },
                )
            }

            // Optical Aperture Cutout + Luminous Corner Brackets + Volumetric Laser Curtain
            PrecisionViewfinderOverlay(
                locked = lockedValue != null,
                modifier = Modifier.fillMaxSize(),
            )

            // Top Frosted HUD
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .statusBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 14.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(
                    onClick = onDismiss,
                    modifier = Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.48f))
                        .border(1.dp, Color.White.copy(alpha = 0.16f), CircleShape),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = "关闭扫码",
                        tint = Color.White,
                        modifier = Modifier.size(20.dp),
                    )
                }

                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(Color.Black.copy(alpha = 0.52f))
                        .border(1.dp, Color.White.copy(alpha = 0.14f), RoundedCornerShape(999.dp))
                        .padding(horizontal = 14.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.QrCodeScanner,
                        contentDescription = null,
                        tint = Color(0xFFE58C6D),
                        modifier = Modifier.size(15.dp),
                    )
                    Text(
                        text = "扫码协同 · 空间 / 体检",
                        color = Color.White,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }

                IconButton(
                    onClick = { if (hasPermission) torchEnabled = !torchEnabled },
                    modifier = Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(
                            if (torchEnabled) Color(0xFFE58C6D).copy(alpha = 0.90f)
                            else Color.Black.copy(alpha = 0.48f),
                        )
                        .border(
                            1.dp,
                            if (torchEnabled) Color(0xFFFFD6C2) else Color.White.copy(alpha = 0.16f),
                            CircleShape,
                        ),
                ) {
                    Icon(
                        imageVector = if (torchEnabled) Icons.Rounded.FlashlightOn else Icons.Rounded.FlashlightOff,
                        contentDescription = "手电筒",
                        tint = if (torchEnabled) Color(0xFF161513) else Color.White,
                        modifier = Modifier.size(19.dp),
                    )
                }
            }

            // Center Permission Prompt or Lock-on Success Badge
            Box(
                modifier = Modifier.align(Alignment.Center),
                contentAlignment = Alignment.Center,
            ) {
                if (!hasPermission) {
                    Column(
                        modifier = Modifier
                            .width(248.dp)
                            .clip(RoundedCornerShape(18.dp))
                            .background(Color(0xE6181715))
                            .border(1.dp, Color.White.copy(alpha = 0.14f), RoundedCornerShape(18.dp))
                            .padding(18.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = "需要相机权限进行扫码",
                            color = Color.White,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = "或点击下方按钮直接粘贴桌面端体检 / 空间基准链接",
                            color = Color.White.copy(alpha = 0.72f),
                            fontSize = 12.sp,
                            textAlign = TextAlign.Center,
                            lineHeight = 17.sp,
                        )
                        ShieldPrimaryButton(
                            text = "授权相机权限",
                            onClick = { permissionLauncher.launch(Manifest.permission.CAMERA) },
                            containerColor = Color(0xFFE58C6D),
                            contentColor = Color(0xFF161513),
                            height = 40.dp,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }

                AnimatedVisibility(
                    visible = lockedValue != null,
                    enter = fadeIn(tween(180, easing = BoardEaseOut)) + scaleIn(
                        initialScale = 0.85f,
                        animationSpec = tween(220, easing = BoardEaseOut),
                    ),
                ) {
                    Row(
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(Color(0xEE11261D))
                            .border(1.2.dp, Color(0xFF38D59A), RoundedCornerShape(999.dp))
                            .padding(horizontal = 18.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.CheckCircle,
                            contentDescription = null,
                            tint = Color(0xFF38D59A),
                            modifier = Modifier.size(18.dp),
                        )
                        Text(
                            text = "已锁定二维码",
                            color = Color.White,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }

            // Bottom Glass Control Dock
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 16.dp)
                    .clip(RoundedCornerShape(22.dp))
                    .background(Color(0xE8161513))
                    .border(1.dp, Color.White.copy(alpha = 0.12f), RoundedCornerShape(22.dp))
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ScannerHintTag("局域网手机体检码")
                    Spacer(modifier = Modifier.width(8.dp))
                    ScannerHintTag("桌面端空间基准码")
                }

                Text(
                    text = "将二维码置于取景框内，自动对焦并实时完成体检或空间导入",
                    color = Color.White.copy(alpha = 0.72f),
                    fontSize = 12.sp,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth(),
                )

                if (showManualInput) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = manualDraft,
                            onValueChange = { manualDraft = it },
                            placeholder = {
                                Text(
                                    "粘贴 claudeshield:// 或体检链接",
                                    color = Color.White.copy(alpha = 0.45f),
                                    fontSize = 12.sp,
                                )
                            },
                            singleLine = true,
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(ShieldRadius.control),
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedTextColor = Color.White,
                                unfocusedTextColor = Color.White,
                                focusedBorderColor = Color(0xFFE58C6D),
                                unfocusedBorderColor = Color.White.copy(alpha = 0.20f),
                            ),
                        )
                        ShieldPrimaryButton(
                            text = "解析",
                            onClick = {
                                val clean = manualDraft.trim()
                                if (clean.isNotEmpty()) {
                                    lockedValue = clean
                                }
                            },
                            containerColor = Color(0xFFE58C6D),
                            contentColor = Color(0xFF161513),
                            height = 48.dp,
                        )
                    }
                } else {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        ShieldSecondaryButton(
                            text = "剪贴板识别",
                            icon = Icons.Rounded.ContentPaste,
                            onClick = {
                                val clip = clipboard.getText()?.text?.trim().orEmpty()
                                if (clip.isNotEmpty()) {
                                    lockedValue = clip
                                } else {
                                    showManualInput = true
                                }
                            },
                            tint = Color.White,
                            containerColor = Color.White.copy(alpha = 0.08f),
                            borderColor = Color.White.copy(alpha = 0.18f),
                            height = 44.dp,
                            modifier = Modifier.weight(1f),
                        )
                        ShieldSecondaryButton(
                            text = "手动粘贴链接",
                            icon = Icons.Rounded.Keyboard,
                            onClick = { showManualInput = true },
                            tint = Color.White,
                            containerColor = Color.White.copy(alpha = 0.08f),
                            borderColor = Color.White.copy(alpha = 0.18f),
                            height = 44.dp,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ScannerHintTag(text: String) {
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(999.dp))
            .background(Color.White.copy(alpha = 0.09f))
            .border(0.8.dp, Color.White.copy(alpha = 0.14f), RoundedCornerShape(999.dp))
            .padding(horizontal = 10.dp, vertical = 4.dp),
    ) {
        Text(
            text = text,
            color = Color.White.copy(alpha = 0.88f),
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
private fun PrecisionViewfinderOverlay(
    locked: Boolean,
    modifier: Modifier = Modifier,
) {
    val infinite = rememberInfiniteTransition(label = "scannerMotion")
    val beamPhase by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 2100, easing = CubicBezierEasing(0.45f, 0.05f, 0.55f, 0.95f)),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "beamPhase",
    )
    val breathe by infinite.animateFloat(
        initialValue = 1.0f,
        targetValue = 1.018f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1600, easing = BoardEaseOut),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "breathe",
    )
    val lockScale by animateFloatAsState(
        targetValue = if (locked) 0.94f else breathe,
        animationSpec = tween(durationMillis = 240, easing = BoardEaseOut),
        label = "lockScale",
    )
    val bracketColor by animateColorAsState(
        targetValue = if (locked) Color(0xFF38D59A) else Color(0xFFE58C6D),
        animationSpec = tween(durationMillis = 220, easing = BoardEaseOut),
        label = "bracketColor",
    )

    Canvas(modifier = modifier) {
        val baseBox = minOf(size.width * 0.68f, 260.dp.toPx())
        val boxSide = baseBox * lockScale
        val left = (size.width - boxSide) / 2f
        val top = (size.height - boxSide) / 2f - 28.dp.toPx()
        val corner = 24.dp.toPx()

        // Dimmed vignette with sharp EvenOdd rounded cutout
        val cutoutPath = Path().apply {
            fillType = PathFillType.EvenOdd
            addRect(Rect(0f, 0f, size.width, size.height))
            addRoundRect(RoundRect(left, top, left + boxSide, top + boxSide, CornerRadius(corner, corner)))
        }
        drawPath(cutoutPath, Color.Black.copy(alpha = 0.56f))

        // Subtle glass rim inside aperture
        drawRoundRect(
            color = Color.White.copy(alpha = if (locked) 0.35f else 0.16f),
            topLeft = Offset(left, top),
            size = Size(boxSide, boxSide),
            cornerRadius = CornerRadius(corner, corner),
            style = Stroke(width = 1.dp.toPx()),
        )

        // Volumetric sweep scan beam + soft gradient curtain
        if (!locked) {
            val pad = 16.dp.toPx()
            val y = top + pad + (boxSide - pad * 2f) * beamPhase
            val trailHeight = 46.dp.toPx()
            drawRect(
                brush = Brush.verticalGradient(
                    colors = listOf(
                        Color.Transparent,
                        bracketColor.copy(alpha = 0.28f),
                        Color.Transparent,
                    ),
                    startY = y - trailHeight / 2f,
                    endY = y + trailHeight / 2f,
                ),
                topLeft = Offset(left + 10.dp.toPx(), (y - trailHeight / 2f).coerceAtLeast(top + 4.dp.toPx())),
                size = Size(boxSide - 20.dp.toPx(), trailHeight.coerceAtMost(top + boxSide - y + trailHeight / 2f)),
            )
            drawLine(
                brush = Brush.horizontalGradient(
                    listOf(Color.Transparent, bracketColor, Color.White, bracketColor, Color.Transparent),
                    startX = left + 12.dp.toPx(),
                    endX = left + boxSide - 12.dp.toPx(),
                ),
                start = Offset(left + 12.dp.toPx(), y),
                end = Offset(left + boxSide - 12.dp.toPx(), y),
                strokeWidth = 2.2.dp.toPx(),
                cap = StrokeCap.Round,
            )
        }

        // Precision 4 Corner Brackets (with subtle glow)
        val arm = 28.dp.toPx()
        val stroke = Stroke(width = 3.8.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round)
        val glowStroke = Stroke(width = 8.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round)
        val corners = listOf(
            // Top-left
            Path().apply {
                moveTo(left, top + arm)
                lineTo(left, top + corner)
                quadraticTo(left, top, left + corner, top)
                lineTo(left + arm, top)
            },
            // Top-right
            Path().apply {
                moveTo(left + boxSide - arm, top)
                lineTo(left + boxSide - corner, top)
                quadraticTo(left + boxSide, top, left + boxSide, top + corner)
                lineTo(left + boxSide, top + arm)
            },
            // Bottom-left
            Path().apply {
                moveTo(left, top + boxSide - arm)
                lineTo(left, top + boxSide - corner)
                quadraticTo(left, top + boxSide, left + corner, top + boxSide)
                lineTo(left + arm, top + boxSide)
            },
            // Bottom-right
            Path().apply {
                moveTo(left + boxSide - arm, top + boxSide)
                lineTo(left + boxSide - corner, top + boxSide)
                quadraticTo(left + boxSide, top + boxSide, left + boxSide, top + boxSide - corner)
                lineTo(left + boxSide, top + boxSide - arm)
            },
        )
        corners.forEach { p ->
            drawPath(p, color = bracketColor.copy(alpha = 0.28f), style = glowStroke)
            drawPath(p, color = bracketColor, style = stroke)
        }
    }
}
