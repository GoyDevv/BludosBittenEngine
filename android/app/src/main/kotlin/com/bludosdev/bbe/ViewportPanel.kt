package com.bludosdev.bbe

import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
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

    val is3dViewport = !(state.isPlaying && state.workspaceMode == WorkspaceMode.Mode2D) &&
        !(!state.isPlaying && state.workspaceMode == WorkspaceMode.Mode2D) &&
        !(!state.isPlaying && state.workspaceMode == WorkspaceMode.ModeUI)

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(BbeColors.CanvasBg)
    ) {
        when {
            state.isPlaying && state.workspaceMode == WorkspaceMode.Mode2D -> {
                Playtest2DViewport(state = state, modifier = Modifier.fillMaxSize())
                PlaytestUiHudOverlay(state = state, modifier = Modifier.fillMaxSize())
            }
            !state.isPlaying && state.workspaceMode == WorkspaceMode.Mode2D -> {
                Editor2DCanvas(state = state, modifier = Modifier.fillMaxSize())
            }
            !state.isPlaying && state.workspaceMode == WorkspaceMode.ModeUI -> {
                EditorUiCanvas(state = state, modifier = Modifier.fillMaxSize())
            }
            else -> {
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

            }
        }

        if (is3dViewport && !state.isPlaying) {
            Surface(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .padding(start = 8.dp),
                shape = RoundedCornerShape(10.dp),
                color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.88f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.75f))
            ) {
                Column(
                    modifier = Modifier.padding(4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    ViewportToolButton(
                        iconKey = "select",
                        contentDescription = "Select",
                        active = state.transformMode == TransformMode.Select
                    ) { state.transformMode = TransformMode.Select }
                    ViewportToolButton(
                        iconKey = "move",
                        contentDescription = "Move",
                        active = state.transformMode == TransformMode.Translate
                    ) { state.transformMode = TransformMode.Translate }
                    ViewportToolButton(
                        iconKey = "rotate",
                        contentDescription = "Rotate",
                        active = state.transformMode == TransformMode.Rotate
                    ) { state.transformMode = TransformMode.Rotate }
                    ViewportToolButton(
                        iconKey = "scale",
                        contentDescription = "Scale",
                        active = state.transformMode == TransformMode.Scale
                    ) { state.transformMode = TransformMode.Scale }
                    HorizontalDivider(
                        modifier = Modifier.width(20.dp),
                        color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f),
                        thickness = 1.dp
                    )
                    ViewportToolButton(
                        iconKey = "snap",
                        contentDescription = "Snap",
                        active = state.snapEnabled
                    ) { state.snapEnabled = !state.snapEnabled }
                }
            }
        }

        Column(
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(8.dp),
            horizontalAlignment = Alignment.End,
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                if (is3dViewport) {
                    ViewportHeaderPill(
                        label = state.viewportProjection,
                        active = state.viewportProjection == "Ortho"
                    ) {
                        state.viewportProjection = if (state.viewportProjection == "Persp") "Ortho" else "Persp"
                    }
                    ViewportHeaderPill(
                        label = state.viewportShading,
                        active = state.viewportShading != "Shaded"
                    ) {
                        state.viewportShading = when (state.viewportShading) {
                            "Shaded" -> "Wire"
                            "Wire" -> "Unlit"
                            else -> "Shaded"
                        }
                    }
                    ViewportHeaderPill(
                        label = "# Grid",
                        active = state.showGrid
                    ) {
                        state.showGrid = !state.showGrid
                    }
                }

                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = if (state.showProfilerOverlay) {
                        MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.92f)
                    } else {
                        MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.82f)
                    },
                    border = BorderStroke(
                        1.dp,
                        if (state.showProfilerOverlay) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.75f)
                        }
                    ),
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .clickable { state.showProfilerOverlay = !state.showProfilerOverlay }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(
                            imageVector = BbeIcons.get("insights"),
                            contentDescription = "Toggle Profiler",
                            tint = if (state.showProfilerOverlay) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                            modifier = Modifier.size(12.dp)
                        )
                        Text(
                            text = "Stats",
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontSize = 9.5.sp,
                                fontWeight = FontWeight.SemiBold
                            ),
                            color = if (state.showProfilerOverlay) {
                                MaterialTheme.colorScheme.onPrimaryContainer
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            }
                        )
                    }
                }
            }

            if (state.showProfilerOverlay) {
                EngineProfilerOverlayCard(state = state)
            } else if (is3dViewport) {
                OrientationAxesGizmo(
                    yaw = state.cameraYaw,
                    pitch = state.cameraPitch,
                    modifier = Modifier.size(60.dp)
                )
            }
        }

        if (is3dViewport && activeGizmoAxis != 0) {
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

        if (is3dViewport) {
            if (state.isPlaying || state.nodes.any { it.kind == NodeKind.ParticleEmitter && it.visible } || state.particleBurstEvents.isNotEmpty()) {
                ParticleSimulationOverlay(
                    state = state,
                    is2DMode = false,
                    modifier = Modifier.fillMaxSize()
                )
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
}

@Composable
private fun EngineProfilerOverlayCard(
    state: EditorStateHolder,
    modifier: Modifier = Modifier
) {
    val safeFps = state.fps.coerceAtLeast(1f)
    val frameTimeMs = 1000f / safeFps
    val fpsColor = when {
        safeFps >= 45f -> BbeColors.AccentGreen
        safeFps >= 25f -> BbeColors.AccentAmber
        else -> BbeColors.AccentRose
    }
    val backendDisplay = when {
        state.backendLabel.contains("Vulkan", ignoreCase = true) -> "Vulkan 1.1+"
        state.backendLabel.contains("GL", ignoreCase = true) -> "GLES 3.0"
        else -> state.backendLabel
    }
    val totalNodes = state.nodes.size
    val physicsBodies = state.nodes.count {
        it.mesh?.physics?.bodyEnabled == true || it.node2d?.bodyEnabled == true
    }
    val scriptedNodes = state.nodes.count {
        it.scriptEnabled && it.scriptSource.isNotBlank()
    }
    val samples = state.fpsHistory.toList().ifEmpty { listOf(safeFps) }

    Surface(
        modifier = modifier.width(184.dp),
        shape = RoundedCornerShape(10.dp),
        color = Color(0xD910141C),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f))
    ) {
        Column(
            modifier = Modifier.padding(8.dp),
            verticalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Box(
                        modifier = Modifier
                            .size(6.dp)
                            .clip(CircleShape)
                            .background(fpsColor)
                    )
                    Text(
                        text = "${safeFps.toInt()} FPS",
                        style = MaterialTheme.typography.labelMedium.copy(
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.Bold,
                            fontSize = 11.sp
                        ),
                        color = fpsColor
                    )
                }
                Text(
                    text = "%.1f ms".format(frameTimeMs),
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontFamily = FontFamily.Monospace,
                        fontSize = 9.5.sp
                    ),
                    color = Color(0xFFCBD5E1)
                )
            }

            FpsSparkline(
                samples = samples,
                lineColor = fpsColor,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(28.dp)
            )

            HorizontalDivider(color = Color(0x33FFFFFF), thickness = 1.dp)

            ProfilerStatRow(label = "GPU", value = backendDisplay)
            ProfilerStatRow(label = "Scene", value = "${state.activeSceneName}.scene")
            ProfilerStatRow(label = "Nodes", value = "$totalNodes")
            ProfilerStatRow(label = "Physics", value = "$physicsBodies")
            ProfilerStatRow(label = "Scripts", value = "$scriptedNodes")
        }
    }
}

@Composable
private fun FpsSparkline(
    samples: List<Float>,
    lineColor: Color,
    modifier: Modifier = Modifier
) {
    Canvas(
        modifier = modifier
            .clip(RoundedCornerShape(4.dp))
            .background(Color(0x55000000))
    ) {
        val w = size.width
        val h = size.height
        if (w <= 1f || h <= 1f) return@Canvas

        val maxFps = 120f
        val y60 = h - (60f / maxFps).coerceIn(0f, 1f) * h
        drawLine(
            color = Color(0x3394A3B8),
            start = Offset(0f, y60),
            end = Offset(w, y60),
            strokeWidth = 1f
        )

        val padded = if (samples.size < 2) {
            listOf(samples.firstOrNull() ?: 60f, samples.firstOrNull() ?: 60f)
        } else {
            samples.takeLast(24)
        }
        val stepX = w / (padded.size - 1).coerceAtLeast(1)
        val strokePath = Path()
        val fillPath = Path()
        padded.forEachIndexed { idx, value ->
            val x = idx * stepX
            val norm = (value / maxFps).coerceIn(0.02f, 1f)
            val y = h - norm * (h - 4f) - 2f
            if (idx == 0) {
                strokePath.moveTo(x, y)
                fillPath.moveTo(x, h)
                fillPath.lineTo(x, y)
            } else {
                strokePath.lineTo(x, y)
                fillPath.lineTo(x, y)
            }
        }
        fillPath.lineTo(w, h)
        fillPath.close()

        drawPath(
            path = fillPath,
            color = lineColor.copy(alpha = 0.20f)
        )
        drawPath(
            path = strokePath,
            color = lineColor,
            style = Stroke(
                width = 2f,
                cap = StrokeCap.Round,
                join = StrokeJoin.Round
            )
        )
    }
}

@Composable
private fun ProfilerStatRow(
    label: String,
    value: String
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.sp),
            color = Color(0xFF94A3B8)
        )
        Text(
            text = value,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = FontFamily.Monospace,
                fontSize = 9.sp,
                fontWeight = FontWeight.Medium
            ),
            color = Color(0xFFE2E8F0)
        )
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

        val fwdX = -cos(pitch) * sin(yaw)
        val fwdY = -sin(pitch)
        val fwdZ = -cos(pitch) * cos(yaw)

        val rightX = cos(yaw)
        val rightY = 0f
        val rightZ = -sin(yaw)

        val upX = -sin(yaw) * sin(pitch)
        val upY = cos(pitch)
        val upZ = -cos(yaw) * sin(pitch)

        fun projectAxis(ax: Float, ay: Float, az: Float, label: String, color: Color): AxisProjection {
            val sx = ax * rightX + ay * rightY + az * rightZ
            val sy = ax * upX + ay * upY + az * upZ
            val sz = ax * fwdX + ay * fwdY + az * fwdZ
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


@Composable
private fun ViewportToolButton(
    iconKey: String,
    contentDescription: String,
    active: Boolean,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(7.dp),
        color = if (active) MaterialTheme.colorScheme.primary else Color.Transparent,
        modifier = Modifier
            .size(28.dp)
            .clip(RoundedCornerShape(7.dp))
            .clickable(onClick = onClick)
    ) {
        Box(contentAlignment = Alignment.Center) {
            Icon(
                imageVector = BbeIcons.get(iconKey),
                contentDescription = contentDescription,
                tint = if (active) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(15.dp)
            )
        }
    }
}

@Composable
private fun ViewportHeaderPill(
    label: String,
    active: Boolean,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(6.dp),
        color = if (active) {
            MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.92f)
        } else {
            MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.82f)
        },
        border = BorderStroke(
            1.dp,
            if (active) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.75f)
            }
        ),
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .clickable(onClick = onClick)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(
                fontSize = 9.5.sp,
                fontWeight = FontWeight.SemiBold
            ),
            color = if (active) {
                MaterialTheme.colorScheme.onPrimaryContainer
            } else {
                MaterialTheme.colorScheme.onSurface
            },
            modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp)
        )
    }
}
