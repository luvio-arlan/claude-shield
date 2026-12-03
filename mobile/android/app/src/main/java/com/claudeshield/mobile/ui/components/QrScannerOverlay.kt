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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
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
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.FlashlightOff
import androidx.compose.material.icons.rounded.FlashlightOn
import androidx.compose.material.icons.rounded.Keyboard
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

            // Top bar: close · title · torch
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .statusBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            ) {
                ScannerRoundButton(
                    icon = Icons.Rounded.Close,
                    label = "关闭扫码",
                    active = false,
                    onClick = onDismiss,
                    modifier = Modifier.align(Alignment.CenterStart),
                )
                Text(
                    text = "扫一扫",
                    color = Color.White,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.align(Alignment.Center),
                )
                ScannerRoundButton(
                    icon = if (torchEnabled) Icons.Rounded.FlashlightOn else Icons.Rounded.FlashlightOff,
                    label = "手电筒",
                    active = torchEnabled,
                    onClick = { if (hasPermission) torchEnabled = !torchEnabled },
                    modifier = Modifier.align(Alignment.CenterEnd),
                )
            }

            // Caption anchored right below the viewfinder (same geometry as the canvas)
            BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
                val side = minOf(maxWidth * 0.68f, 260.dp)
                val frameTop = (maxHeight - side) / 2 - ViewfinderLift
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = (frameTop + side + 28.dp).coerceAtLeast(0.dp)),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = if (lockedValue != null) "已识别" else "对准电脑上的二维码",
                        color = Color.White,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "支持手机体检码和空间码",
                        color = Color.White.copy(alpha = 0.6f),
                        fontSize = 13.sp,
                    )
                }
            }

            // Center: permission prompt or lock-on badge
            Box(
                modifier = Modifier.align(Alignment.Center),
                contentAlignment = Alignment.Center,
            ) {
                if (!hasPermission) {
                    Column(
                        modifier = Modifier
                            .width(260.dp)
                            .clip(RoundedCornerShape(20.dp))
                            .background(Color(0xF0181715))
                            .padding(20.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text("需要相机权限", color = Color.White, fontSize = 17.sp, fontWeight = FontWeight.Bold)
                        Text(
                            text = "也可以用下方「粘贴链接」",
                            color = Color.White.copy(alpha = 0.7f),
                            fontSize = 13.sp,
                            textAlign = TextAlign.Center,
                        )
                        ShieldPrimaryButton(
                            text = "允许使用相机",
                            onClick = { permissionLauncher.launch(Manifest.permission.CAMERA) },
                            containerColor = Color(0xFFE58C6D),
                            contentColor = Color(0xFF161513),
                            height = 44.dp,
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
                    Box(
                        modifier = Modifier
                            .size(72.dp)
                            .clip(CircleShape)
                            .background(Color(0xFF38D59A)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(Icons.Rounded.Check, contentDescription = "已识别", tint = Color.White, modifier = Modifier.size(40.dp))
                    }
                }
            }

            // Bottom actions (WeChat-style round buttons) or inline manual input
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 20.dp, vertical = 28.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (showManualInput) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(18.dp))
                            .background(Color(0xF0181715))
                            .padding(12.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = manualDraft,
                            onValueChange = { manualDraft = it },
                            placeholder = { Text("粘贴电脑端给的链接", color = Color.White.copy(alpha = 0.45f), fontSize = 14.sp) },
                            singleLine = true,
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(ShieldRadius.control),
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedTextColor = Color.White,
                                unfocusedTextColor = Color.White,
                                focusedBorderColor = Color(0xFFE58C6D),
                                unfocusedBorderColor = Color.White.copy(alpha = 0.2f),
                            ),
                        )
                        ShieldPrimaryButton(
                            text = "确定",
                            onClick = {
                                val clean = manualDraft.trim()
                                if (clean.isNotEmpty()) lockedValue = clean
                            },
                            containerColor = Color(0xFFE58C6D),
                            contentColor = Color(0xFF161513),
                            height = 52.dp,
                        )
                    }
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(56.dp)) {
                        ScannerActionButton(
                            icon = Icons.Rounded.ContentPaste,
                            label = "粘贴链接",
                            onClick = {
                                val clip = clipboard.getText()?.text?.trim().orEmpty()
                                if (clip.isNotEmpty()) lockedValue = clip else showManualInput = true
                            },
                        )
                        ScannerActionButton(
                            icon = Icons.Rounded.Keyboard,
                            label = "手动输入",
                            onClick = { showManualInput = true },
                        )
                    }
                }
            }
        }
    }
}

private val ViewfinderLift = 60.dp

@Composable
private fun ScannerRoundButton(
    icon: ImageVector,
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    IconButton(
        onClick = onClick,
        modifier = modifier
            .size(42.dp)
            .clip(CircleShape)
            .background(if (active) Color(0xFFE58C6D) else Color.Black.copy(alpha = 0.45f)),
    ) {
        Icon(icon, contentDescription = label, tint = if (active) Color(0xFF161513) else Color.White, modifier = Modifier.size(20.dp))
    }
}

@Composable
private fun ScannerActionButton(icon: ImageVector, label: String, onClick: () -> Unit) {
    Column(
        modifier = Modifier
            .clip(RoundedCornerShape(16.dp))
            .clickable(onClick = onClick)
            .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .size(56.dp)
                .clip(CircleShape)
                .background(Color.White.copy(alpha = 0.14f))
                .border(1.dp, Color.White.copy(alpha = 0.18f), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = Color.White, modifier = Modifier.size(24.dp))
        }
        Text(label, color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.Medium)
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
        val top = (size.height - boxSide) / 2f - ViewfinderLift.toPx()
        val corner = 24.dp.toPx()

        // Dimmed vignette with sharp EvenOdd rounded cutout
        val cutoutPath = Path().apply {
            fillType = PathFillType.EvenOdd
            addRect(Rect(0f, 0f, size.width, size.height))
            addRoundRect(RoundRect(left, top, left + boxSide, top + boxSide, CornerRadius(corner, corner)))
        }
        drawPath(cutoutPath, Color.Black.copy(alpha = 0.62f))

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
