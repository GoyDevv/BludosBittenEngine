package com.bludosdev.bbe

import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

@Composable
fun ViewportPanel(
    state: EditorStateHolder,
    engineVersion: String,
    modifier: Modifier = Modifier
) {
    var activeGizmoAxis by remember { mutableIntStateOf(0) }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(BbeColors.CanvasBg)
    ) {
        if (state.isPlaying && state.workspaceMode == WorkspaceMode.Mode2D) {
            Playtest2DViewport(state = state, modifier = Modifier.fillMaxSize())
            PlaytestUiHudOverlay(state = state, modifier = Modifier.fillMaxSize())
            return@Box
        }
        if (!state.isPlaying && state.workspaceMode == WorkspaceMode.Mode2D) {
            Editor2DCanvas(state = state, modifier = Modifier.fillMaxSize())
            return@Box
        }
        if (!state.isPlaying && state.workspaceMode == WorkspaceMode.ModeUI) {
            EditorUiCanvas(state = state, modifier = Modifier.fillMaxSize())
            return@Box
        }
        AndroidExternalSurface(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val firstDown = awaitFirstDown(requireUnconsumed = false)
                        val widthPx = size.width.toFloat().coerceAtLeast(1f)
                        val heightPx = size.height.toFloat().coerceAtLeast(1f)
                        val startPos = firstDown.position
                        val startNormX = (startPos.x / widthPx).coerceIn(0f, 1f)
                        val startNormY = (startPos.y / heightPx).coerceIn(0f, 1f)

                        var hitAxis = runCatching {
                            BbeNativeBridge.onViewportDragStart(startNormX, startNormY)
                        }.getOrDefault(0)
                        activeGizmoAxis = hitAxis

                        var wasMultiTouch = false
                        var totalTravel = 0f
                        var lastSinglePos = startPos
                        var prevCentroid = Offset.Zero
                        var prevPinchDist = 0f
                        var hadTwoPointers = false

                        try {
                            while (true) {
                                val event = awaitPointerEvent()
                                val pressed = event.changes.filter { it.pressed }
                                if (pressed.isEmpty()) break

                                if (pressed.size >= 2) {
                                    if (!wasMultiTouch) {
                                        wasMultiTouch = true
                                        if (hitAxis != 0) {
                                            hitAxis = 0
                                            activeGizmoAxis = 0
                                            safeJni { BbeNativeBridge.onViewportDragEnd() }
                                        }
                                    }
                                    val p0 = pressed[0].position
                                    val p1 = pressed[1].position
                                    var sumX = 0f
                                    var sumY = 0f
                                    for (change in pressed) {
                                        sumX += change.position.x
                                        sumY += change.position.y
                                    }
                                    val centroid = Offset(sumX / pressed.size, sumY / pressed.size)
                                    val pinchDist = hypot(p1.x - p0.x, p1.y - p0.y)

                                    if (hadTwoPointers) {
                                        val dx = centroid.x - prevCentroid.x
                                        val dy = centroid.y - prevCentroid.y
                                        val pinchDelta = pinchDist - prevPinchDist
                                        if (dx != 0f || dy != 0f) {
                                            safeJni {
                                                BbeNativeBridge.panCamera(-dx * 0.0065f, dy * 0.0065f)
                                            }
                                        }
                                        if (pinchDelta != 0f) {
                                            safeJni {
                                                BbeNativeBridge.orbitCamera(0f, 0f, -pinchDelta * 0.012f)
                                            }
                                        }
                                    }
                                    prevCentroid = centroid
                                    prevPinchDist = pinchDist
                                    hadTwoPointers = true
                                    pressed.forEach { it.consume() }
                                } else {
                                    hadTwoPointers = false
                                    val single = pressed[0]
                                    if (!wasMultiTouch) {
                                        val pos = single.position
                                        val dx = pos.x - lastSinglePos.x
                                        val dy = pos.y - lastSinglePos.y
                                        val stepDist = hypot(dx, dy)
                                        totalTravel += stepDist
                                        lastSinglePos = pos

                                        if (stepDist > 0f) {
                                            if (hitAxis != 0) {
                                                val currNormX = (pos.x / widthPx).coerceIn(0f, 1f)
                                                val currNormY = (pos.y / heightPx).coerceIn(0f, 1f)
                                                val updated = runCatching {
                                                    BbeNativeBridge.onViewportDragMove(currNormX, currNormY)
                                                }.getOrNull()
                                                if (updated != null && updated.size >= 9) {
                                                    state.updateSelectedNodeTransform(
                                                        px = updated[0],
                                                        py = updated[1],
                                                        pz = updated[2],
                                                        rx = updated[3],
                                                        ry = updated[4],
                                                        rz = updated[5],
                                                        sx = updated[6],
                                                        sy = updated[7],
                                                        sz = updated[8]
                                                    )
                                                }
                                            } else {
                                                safeJni {
                                                    BbeNativeBridge.orbitCamera(-dx * 0.0075f, -dy * 0.0065f, 0f)
                                                }
                                                state.cameraYaw -= dx * 0.0075f
                                                state.cameraPitch = (state.cameraPitch - dy * 0.0065f).coerceIn(0.08f, 1.48f)
                                            }
                                            single.consume()
                                        }
                                    }
                                }
                            }

                            if (!wasMultiTouch && hitAxis == 0 && totalTravel < 18f) {
                                val pickedId = runCatching {
                                    BbeNativeBridge.onViewportTap(startNormX, startNormY)
                                }.getOrDefault(-1L)
                                if (pickedId > 0L && state.nodes.any { it.id == pickedId.toInt() }) {
                                    state.selectNode(pickedId.toInt())
                                }
                            }
                        } finally {
                            if (hitAxis != 0) {
                                activeGizmoAxis = 0
                                safeJni { BbeNativeBridge.onViewportDragEnd() }
                            }
                        }
                    }
                }
        ) {
            onSurface { surface, width, height ->
                safeJni {
                    BbeNativeBridge.onSurfaceCreated(surface, width, height)
                    val resolved = BbeNativeBridge.activeBackendName()
                    if (resolved != "None") {
                        state.backendLabel = resolved
                    }
                }
                state.surfaceGeneration++
                surface.onChanged { newWidth, newHeight ->
                    safeJni {
                        BbeNativeBridge.onSurfaceChanged(newWidth, newHeight)
                        val resolved = BbeNativeBridge.activeBackendName()
                        if (resolved != "None") {
                            state.backendLabel = resolved
                        }
                    }
                }
                surface.onDestroyed {
                    safeJni { BbeNativeBridge.onSurfaceDestroyed() }
                }
            }
        }

        OrientationAxesGizmo(
            yaw = state.cameraYaw,
            pitch = state.cameraPitch,
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(10.dp)
                .size(60.dp)
        )

        if (activeGizmoAxis != 0) {
            val axisName = when (activeGizmoAxis) {
                1 -> "X"
                2 -> "Y"
                else -> "Z"
            }
            val axisColor = when (activeGizmoAxis) {
                1 -> BbeColors.AxisX
                2 -> BbeColors.AxisY
                else -> BbeColors.AxisZ
            }
            Surface(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(10.dp),
                shape = RoundedCornerShape(5.dp),
                color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.9f),
                border = BorderStroke(1.dp, axisColor)
            ) {
                Text(
                    text = "${state.transformMode.shortLabel} $axisName",
                    style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                    color = axisColor,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp)
                )
            }
        }

        Surface(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .padding(8.dp),
            shape = RoundedCornerShape(6.dp),
            color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.80f),
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f))
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(5.dp)
                        .clip(CircleShape)
                        .background(
                            if (state.fps >= 45f) BbeColors.AccentGreen
                            else if (state.fps >= 25f) BbeColors.AccentAmber
                            else BbeColors.AccentRose
                        )
                )
                Text(
                    text = "${state.fps.toInt()} FPS  |  ${state.backendLabel}  |  v$engineVersion",
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontFamily = FontFamily.Monospace,
                        fontSize = 9.5.sp
                    ),
                    color = MaterialTheme.colorScheme.onSurface
                )
            }
        }

        if (state.isPlaying) {
            PlaytestUiHudOverlay(
                state = state,
                modifier = Modifier.fillMaxSize()
            )
        }
    }
}

private data class AxisProjection(
    val label: String,
    val color: Color,
    val endX: Float,
    val endY: Float,
    val depth: Float
)

@Composable
private fun OrientationAxesGizmo(
    yaw: Float,
    pitch: Float,
    modifier: Modifier = Modifier
) {
    val labelPaint = remember {
        android.graphics.Paint().apply {
            isAntiAlias = true
            textSize = 24f
            textAlign = android.graphics.Paint.Align.CENTER
            typeface = android.graphics.Typeface.DEFAULT_BOLD
        }
    }

    Canvas(modifier = modifier) {
        val cx = size.width * 0.5f
        val cy = size.height * 0.5f
        val arm = size.minDimension * 0.34f

        val cyw = cos(yaw)
        val syw = sin(yaw)
        val cph = cos(pitch)
        val sph = sin(pitch)

        val rightX = -syw
        val rightY = 0f
        val rightZ = cyw

        val fwdX = -cyw * cph
        val fwdY = -sph
        val fwdZ = -syw * cph

        val upX = rightY * fwdZ - rightZ * fwdY
        val upY = rightZ * fwdX - rightX * fwdZ
        val upZ = rightX * fwdY - rightY * fwdX

        fun projectAxis(vx: Float, vy: Float, vz: Float, label: String, color: Color): AxisProjection {
            val sx = vx * rightX + vy * rightY + vz * rightZ
            val sy = vx * upX + vy * upY + vz * upZ
            val sz = vx * fwdX + vy * fwdY + vz * fwdZ
            return AxisProjection(
                label = label,
                color = color,
                endX = cx + sx * arm,
                endY = cy - sy * arm,
                depth = sz
            )
        }

        val axes = listOf(
            projectAxis(1f, 0f, 0f, "X", BbeColors.AxisX),
            projectAxis(0f, 1f, 0f, "Y", BbeColors.AxisY),
            projectAxis(0f, 0f, 1f, "Z", BbeColors.AxisZ)
        ).sortedByDescending { it.depth }

        drawCircle(
            color = Color(0x6612151C),
            radius = size.minDimension * 0.46f,
            center = Offset(cx, cy)
        )

        for (axis in axes) {
            val end = Offset(axis.endX, axis.endY)
            drawLine(
                color = axis.color,
                start = Offset(cx, cy),
                end = end,
                strokeWidth = 3.2f,
                cap = StrokeCap.Round
            )
            drawCircle(
                color = axis.color,
                radius = 7.5f,
                center = end
            )
            val dx = axis.endX - cx
            val dy = axis.endY - cy
            val len = hypot(dx, dy).coerceAtLeast(1f)
            val lx = axis.endX + (dx / len) * 13f
            val ly = axis.endY + (dy / len) * 13f + 7f
            labelPaint.color = android.graphics.Color.argb(
                255,
                (axis.color.red * 255).toInt(),
                (axis.color.green * 255).toInt(),
                (axis.color.blue * 255).toInt()
            )
            drawContext.canvas.nativeCanvas.drawText(axis.label, lx, ly, labelPaint)
        }

        drawCircle(
            color = Color(0xFFE2E8F0),
            radius = 3.2f,
            center = Offset(cx, cy)
        )
    }
}
