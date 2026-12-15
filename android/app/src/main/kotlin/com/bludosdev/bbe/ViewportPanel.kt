package com.bludosdev.bbe

import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalFloatingToolbar
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.hypot

private val ExportIcon: ImageVector by lazy {
    ImageVector.Builder(
        name = "Export",
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f
    ).apply {
        path(
            stroke = SolidColor(Color.White),
            strokeLineWidth = 1.8f,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round
        ) {
            moveTo(12f, 15f)
            verticalLineTo(4f)
            moveTo(8f, 8f)
            lineTo(12f, 4f)
            lineTo(16f, 8f)
            moveTo(4f, 15f)
            verticalLineTo(19f)
            horizontalLineTo(20f)
            verticalLineTo(15f)
        }
    }.build()
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ViewportPanel(
    state: EditorStateHolder,
    engineVersion: String,
    compactMode: Boolean,
    modifier: Modifier = Modifier
) {
    val tod = evaluateTimeOfDay(state.environmentProps.timeOfDayHours)
    var activeBackend by remember {
        mutableStateOf(
            runCatching { BbeNativeBridge.activeBackendName() }.getOrDefault(state.backendLabel)
        )
    }
    var activeGizmoAxis by remember { mutableIntStateOf(0) }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(Color.Black)
    ) {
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
                                if (pressed.isEmpty()) {
                                    break
                                }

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
                                                BbeNativeBridge.panCamera(-dx * 0.006f, dy * 0.006f)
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
                                                    BbeNativeBridge.orbitCamera(
                                                        dx * 0.008f,
                                                        dy * 0.008f,
                                                        0f
                                                    )
                                                }
                                            }
                                        }
                                        single.consume()
                                    } else {
                                        lastSinglePos = single.position
                                        single.consume()
                                    }
                                }
                            }
                        } finally {
                            activeGizmoAxis = 0
                            safeJni { BbeNativeBridge.onViewportDragEnd() }
                        }

                        if (!wasMultiTouch && totalTravel < 14f) {
                            val pickedId = runCatching {
                                BbeNativeBridge.onViewportTap(startNormX, startNormY)
                            }.getOrDefault(-1L)
                            if (pickedId >= 0L) {
                                state.selectNode(pickedId.toInt())
                            }
                        }
                    }
                },
            onInit = {
                onSurface { surface, width, height ->
                    safeJni {
                        BbeNativeBridge.onSurfaceCreated(surface, width, height)
                        val resolvedBackend = BbeNativeBridge.activeBackendName()
                        activeBackend = resolvedBackend
                        state.backendLabel = resolvedBackend
                        state.surfaceGeneration++
                    }
                    surface.onChanged { newWidth, newHeight ->
                        safeJni {
                            BbeNativeBridge.onSurfaceChanged(newWidth, newHeight)
                            val resolvedBackend = BbeNativeBridge.activeBackendName()
                            activeBackend = resolvedBackend
                            state.backendLabel = resolvedBackend
                        }
                    }
                    surface.onDestroyed {
                        safeJni {
                            BbeNativeBridge.onSurfaceDestroyed()
                        }
                    }
                }
            }
        )

        HorizontalFloatingToolbar(
            expanded = true,
            modifier = Modifier
                .align(Alignment.TopCenter)
                .padding(top = 10.dp, start = 8.dp, end = 8.dp)
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                FilledTonalButton(
                    onClick = {
                        val nextPlaying = !state.isPlaying
                        val result = runCatching {
                            BbeNativeBridge.setPlaytestMode(nextPlaying, state.scriptText)
                        }.getOrElse { error ->
                            "ERR: ${error.message ?: "Native bridge unavailable"}"
                        }
                        if (result.startsWith("OK:")) {
                            state.isPlaying = nextPlaying
                            state.playtestStatus = result
                        } else {
                            state.isPlaying = false
                            state.playtestStatus = result
                        }
                    },
                    colors = if (state.isPlaying) {
                        ButtonDefaults.filledTonalButtonColors(
                            containerColor = MaterialTheme.colorScheme.errorContainer,
                            contentColor = MaterialTheme.colorScheme.onErrorContainer
                        )
                    } else {
                        ButtonDefaults.filledTonalButtonColors(
                            containerColor = MaterialTheme.colorScheme.primaryContainer,
                            contentColor = MaterialTheme.colorScheme.onPrimaryContainer
                        )
                    },
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.height(34.dp)
                ) {
                    Icon(
                        imageVector = if (state.isPlaying) BbeIcons.Stop else BbeIcons.Play,
                        contentDescription = if (state.isPlaying) "Stop" else "Play",
                        modifier = Modifier.size(16.dp)
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = if (state.isPlaying) "Stop" else "Play",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold
                    )
                }

                TransformModeSelector(
                    selected = state.transformMode,
                    onSelect = { mode ->
                        state.transformMode = mode
                        safeJni { BbeNativeBridge.setGizmoMode(mode.ordinal) }
                    }
                )

                Surface(
                    shape = RoundedCornerShape(16.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                    modifier = Modifier
                        .height(34.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .clickable { state.selectEnvironment() }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp)
                    ) {
                        Icon(
                            imageVector = if (tod.isDaytime) BbeIcons.Sun else BbeIcons.Moon,
                            contentDescription = tod.celestialLabel,
                            modifier = Modifier.size(15.dp),
                            tint = if (tod.isDaytime) {
                                MaterialTheme.colorScheme.secondary
                            } else {
                                MaterialTheme.colorScheme.primary
                            }
                        )
                        Text(
                            text = "${tod.formattedClock} ${tod.phaseLabel}",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurface
                        )
                    }
                }

                FilledTonalButton(
                    onClick = { state.showExportDialog = true },
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = MaterialTheme.colorScheme.tertiaryContainer,
                        contentColor = MaterialTheme.colorScheme.onTertiaryContainer
                    ),
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.height(34.dp)
                ) {
                    Icon(
                        imageVector = ExportIcon,
                        contentDescription = "Export",
                        modifier = Modifier.size(15.dp)
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = "Export",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold
                    )
                }
            }
        }

        val hasPlaytestError = state.playtestStatus.isNotBlank() && !state.playtestStatus.startsWith("OK:")
        if (state.isPlaying || hasPlaytestError || activeGizmoAxis in 1..3) {
            Column(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .padding(top = 58.dp, start = 12.dp, end = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                if (state.isPlaying) {
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = MaterialTheme.colorScheme.tertiaryContainer.copy(alpha = 0.92f),
                        tonalElevation = 4.dp
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(Color(0xFF66BB6A))
                            )
                            Text(
                                text = "PLAYING",
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                fontWeight = FontWeight.Bold,
                                color = MaterialTheme.colorScheme.onTertiaryContainer
                            )
                        }
                    }
                }

                if (hasPlaytestError) {
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = MaterialTheme.colorScheme.errorContainer.copy(alpha = 0.94f),
                        tonalElevation = 4.dp,
                        modifier = Modifier
                            .widthIn(max = 360.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .clickable { state.playtestStatus = "" }
                    ) {
                        Text(
                            text = state.playtestStatus,
                            style = MaterialTheme.typography.labelSmall,
                            fontFamily = FontFamily.Monospace,
                            color = MaterialTheme.colorScheme.onErrorContainer,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp)
                        )
                    }
                }

                if (activeGizmoAxis in 1..3) {
                    val axisLabel = when (activeGizmoAxis) {
                        1 -> "X"
                        2 -> "Y"
                        else -> "Z"
                    }
                    val axisColor = when (activeGizmoAxis) {
                        1 -> Color(0xFFEF5350)
                        2 -> Color(0xFF66BB6A)
                        else -> Color(0xFF42A5F5)
                    }
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerLowest.copy(alpha = 0.88f),
                        tonalElevation = 4.dp
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(8.dp)
                                    .clip(CircleShape)
                                    .background(axisColor)
                            )
                            Text(
                                text = axisLabel,
                                style = MaterialTheme.typography.labelMedium,
                                fontFamily = FontFamily.Monospace,
                                fontWeight = FontWeight.Bold,
                                color = axisColor
                            )
                        }
                    }
                }
            }
        }

        if (compactMode) {
            Row(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(10.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.88f),
                    modifier = Modifier
                        .clip(RoundedCornerShape(12.dp))
                        .clickable { state.showLeftPanel = !state.showLeftPanel }
                ) {
                    Text(
                        text = if (state.showLeftPanel) "Hide Scene" else "Scene",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
                    )
                }
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.88f),
                    modifier = Modifier
                        .clip(RoundedCornerShape(12.dp))
                        .clickable { state.showRightPanel = !state.showRightPanel }
                ) {
                    Text(
                        text = if (state.showRightPanel) "Hide Inspector" else "Inspector",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
                    )
                }
            }
        }

        Surface(
            shape = RoundedCornerShape(14.dp),
            color = MaterialTheme.colorScheme.surfaceContainerLowest.copy(alpha = 0.84f),
            tonalElevation = 4.dp,
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(10.dp)
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(
                            if (state.liveFps >= 55) Color(0xFF66BB6A) else MaterialTheme.colorScheme.secondary
                        )
                )
                Text(
                    text = "${state.liveFps} FPS",
                    style = MaterialTheme.typography.labelMedium,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.onSurface
                )
                Text(
                    text = "$activeBackend  v$engineVersion",
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        }
    }
}

@Composable
private fun TransformModeSelector(
    selected: TransformMode,
    onSelect: (TransformMode) -> Unit
) {
    Surface(
        shape = RoundedCornerShape(14.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = Modifier.height(34.dp)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 3.dp, vertical = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp)
        ) {
            TransformMode.entries.forEach { mode ->
                val active = mode == selected
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(11.dp))
                        .background(
                            if (active) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent
                        )
                        .clickable { onSelect(mode) }
                        .padding(horizontal = 10.dp, vertical = 5.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = mode.shortLabel,
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        color = if (active) {
                            MaterialTheme.colorScheme.onSecondaryContainer
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        }
                    )
                }
            }
        }
    }
}
