package com.bludosdev.bbe

import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.hypot

@Composable
fun ViewportPanel(
    state: EditorStateHolder,
    engineVersion: String,
    modifier: Modifier = Modifier
) {
    var activeGizmoAxis by remember { mutableIntStateOf(0) }
    var objectModeMenuOpen by remember { mutableStateOf(false) }
    var objectModeLabel by remember { mutableStateOf("Object") }

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(BbeColors.CanvasBg)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(36.dp)
                .background(MaterialTheme.colorScheme.surfaceContainer)
                .padding(horizontal = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get("chevron_left"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(14.dp)
                )
                Text(
                    text = if (state.is2DMode) "2D VIEWPORT" else "3D VIEWPORT",
                    style = MaterialTheme.typography.labelLarge.copy(
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 0.8.sp
                    ),
                    color = MaterialTheme.colorScheme.onSurface
                )
                Icon(
                    imageVector = BbeIcons.get("chevron_right"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(14.dp)
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                ViewportMiniChip(
                    label = state.viewportProjection,
                    active = false,
                    onClick = {
                        state.viewportProjection = if (state.viewportProjection == "Persp") "Ortho" else "Persp"
                    }
                )
                ViewportMiniChip(
                    label = state.viewportShading,
                    active = false,
                    onClick = {
                        state.viewportShading = when (state.viewportShading) {
                            "Shaded" -> "Wire"
                            "Wire" -> "Unlit"
                            else -> "Shaded"
                        }
                    }
                )
                ViewportMiniChip(
                    label = "# Grid",
                    active = state.showGrid,
                    onClick = { state.showGrid = !state.showGrid }
                )
            }
        }

        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .background(BbeColors.CanvasBg)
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
                                                        BbeNativeBridge.orbitCamera(dx * 0.0075f, dy * 0.0065f, 0f)
                                                    }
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

            Column(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Box {
                    Surface(
                        shape = RoundedCornerShape(7.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.88f),
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                        modifier = Modifier
                            .clip(RoundedCornerShape(7.dp))
                            .clickable { objectModeMenuOpen = true }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp)
                        ) {
                            Icon(
                                imageVector = BbeIcons.get("cube"),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.size(14.dp)
                            )
                            Text(
                                text = objectModeLabel,
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.onSurface
                            )
                            Icon(
                                imageVector = BbeIcons.get("expand_more"),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(14.dp)
                            )
                        }
                    }
                    DropdownMenu(
                        expanded = objectModeMenuOpen,
                        onDismissRequest = { objectModeMenuOpen = false }
                    ) {
                        listOf("Object", "Transform", "Lighting").forEach { mode ->
                            DropdownMenuItem(
                                text = { Text(mode, style = MaterialTheme.typography.bodySmall) },
                                onClick = {
                                    objectModeLabel = mode
                                    objectModeMenuOpen = false
                                }
                            )
                        }
                    }
                }

                Surface(
                    shape = RoundedCornerShape(8.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.88f),
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
                ) {
                    Column(
                        modifier = Modifier.padding(4.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally
                    ) {
                        RailToolButton(
                            iconKey = "select",
                            contentDescription = "Select",
                            active = state.transformMode == TransformMode.Select,
                            onClick = { state.transformMode = TransformMode.Select }
                        )
                        RailToolButton(
                            iconKey = "move",
                            contentDescription = "Move",
                            active = state.transformMode == TransformMode.Translate,
                            onClick = { state.transformMode = TransformMode.Translate }
                        )
                        RailToolButton(
                            iconKey = "rotate",
                            contentDescription = "Rotate",
                            active = state.transformMode == TransformMode.Rotate,
                            onClick = { state.transformMode = TransformMode.Rotate }
                        )
                        RailToolButton(
                            iconKey = "scale",
                            contentDescription = "Scale",
                            active = state.transformMode == TransformMode.Scale,
                            onClick = { state.transformMode = TransformMode.Scale }
                        )
                        HorizontalDivider(
                            modifier = Modifier.width(20.dp),
                            color = MaterialTheme.colorScheme.outlineVariant
                        )
                        RailToolButton(
                            iconKey = "snap",
                            contentDescription = "Snap",
                            active = state.snapEnabled,
                            onClick = { state.snapEnabled = !state.snapEnabled }
                        )
                    }
                }
            }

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
                        .align(Alignment.TopEnd)
                        .padding(10.dp),
                    shape = RoundedCornerShape(6.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.9f),
                    border = BorderStroke(1.dp, axisColor)
                ) {
                    Text(
                        text = "${state.transformMode.shortLabel} $axisName",
                        style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                        color = axisColor,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                    )
                }
            }

            Surface(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(10.dp),
                shape = RoundedCornerShape(7.dp),
                color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.86f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Box(
                        modifier = Modifier
                            .size(6.dp)
                            .clip(CircleShape)
                            .background(BbeColors.AccentGreen)
                    )
                    Text(
                        text = "${state.fps.toInt()} FPS  |  ${state.backendLabel}  |  v$engineVersion",
                        style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                        color = MaterialTheme.colorScheme.onSurface
                    )
                }
            }
        }
    }
}

@Composable
private fun ViewportMiniChip(
    label: String,
    active: Boolean,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(6.dp),
        color = if (active) {
            MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.8f)
        } else {
            MaterialTheme.colorScheme.surfaceContainerHigh
        },
        border = BorderStroke(
            1.dp,
            if (active) MaterialTheme.colorScheme.primary.copy(alpha = 0.6f) else MaterialTheme.colorScheme.outlineVariant
        ),
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .clickable(onClick = onClick)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = if (active) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
        )
    }
}

@Composable
private fun RailToolButton(
    iconKey: String,
    contentDescription: String,
    active: Boolean,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(6.dp),
        color = if (active) {
            MaterialTheme.colorScheme.secondaryContainer
        } else {
            Color.Transparent
        },
        border = if (active) {
            BorderStroke(1.dp, MaterialTheme.colorScheme.secondary.copy(alpha = 0.7f))
        } else {
            null
        },
        modifier = Modifier
            .size(30.dp)
            .clip(RoundedCornerShape(6.dp))
            .clickable(onClick = onClick)
    ) {
        Box(contentAlignment = Alignment.Center) {
            Icon(
                imageVector = BbeIcons.get(iconKey),
                contentDescription = contentDescription,
                tint = if (active) {
                    MaterialTheme.colorScheme.secondary
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
                modifier = Modifier.size(16.dp)
            )
        }
    }
}
