package com.bludosdev.bbe

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.roundToInt

@Composable
fun Editor2DCanvas(
    state: EditorStateHolder,
    modifier: Modifier = Modifier
) {
    var panX by remember { mutableFloatStateOf(0f) }
    var panY by remember { mutableFloatStateOf(0f) }
    var zoom by remember { mutableFloatStateOf(1.0f) }
    val nodes2D = state.nodes.filter { it.kind.is2DKind() && it.visible }
    val tilemaps2D = nodes2D.filter { it.kind == NodeKind.Tilemap2D }
    val spritesAndCams = nodes2D.filter { it.kind == NodeKind.Sprite2D || it.kind == NodeKind.Camera2D }
    val selectedTilemap = state.selectedNode?.takeIf { it.kind == NodeKind.Tilemap2D }

    fun applyTileBrush(pos: Offset, canvasW: Int, canvasH: Int) {
        val sel = state.selectedNode
        if (sel != null && sel.kind == NodeKind.Tilemap2D && !sel.locked) {
            val tm = sel.tilemap2D ?: Tilemap2DProps()
            val tileSz = tm.tileSize.coerceAtLeast(1f)
            val cx = canvasW * 0.5f + panX
            val cy = canvasH * 0.5f + panY
            val inv = 1f / zoom.coerceAtLeast(0.25f)
            val wx = (pos.x - cx) * inv
            val wy = (pos.y - cy) * inv
            val col = floor((wx - tm.originX) / tileSz).toInt()
            val row = floor((wy - tm.originY) / tileSz).toInt()
            state.toggleTilemapCell(sel.id.toLong(), col, row, state.tilemapEraseMode)
        }
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(Color(0xFF14161D))
    ) {
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(spritesAndCams, state.selectedNodeId, state.tilemapEraseMode, zoom, panX, panY) {
                    detectTapGestures { tap ->
                        val sel = state.selectedNode
                        if (sel != null && sel.kind == NodeKind.Tilemap2D) {
                            applyTileBrush(tap, size.width, size.height)
                            return@detectTapGestures
                        }
                        val cx = size.width * 0.5f + panX
                        val cy = size.height * 0.5f + panY
                        val hit = spritesAndCams.reversed().firstOrNull { node ->
                            val p = node.node2d ?: Node2DProps()
                            val nx = cx + p.posX * zoom
                            val ny = cy + p.posY * zoom
                            val hw = (p.width * 0.5f * zoom).coerceAtLeast(18f)
                            val hh = (p.height * 0.5f * zoom).coerceAtLeast(18f)
                            tap.x in (nx - hw)..(nx + hw) && tap.y in (ny - hh)..(ny + hh)
                        }
                        if (hit != null) {
                            state.selectNode(hit.id)
                        }
                    }
                }
                .pointerInput(state.selectedNodeId, state.tilemapEraseMode, zoom, panX, panY) {
                    detectDragGestures(
                        onDragStart = { startPos ->
                            val sel = state.selectedNode
                            if (sel != null && sel.kind == NodeKind.Tilemap2D) {
                                applyTileBrush(startPos, size.width, size.height)
                            }
                        },
                        onDrag = { change, dragAmount ->
                            change.consume()
                            val sel = state.selectedNode
                            if (sel != null && sel.kind == NodeKind.Tilemap2D) {
                                applyTileBrush(change.position, size.width, size.height)
                            } else if (sel != null && (sel.kind == NodeKind.Sprite2D || sel.kind == NodeKind.Camera2D) && !sel.locked) {
                                val inv = 1f / zoom.coerceAtLeast(0.25f)
                                state.updateSelectedNode2D { p ->
                                    p.copy(
                                        posX = p.posX + dragAmount.x * inv,
                                        posY = p.posY + dragAmount.y * inv
                                    )
                                }
                            } else {
                                panX += dragAmount.x
                                panY += dragAmount.y
                            }
                        }
                    )
                }
        ) {
            val cx = size.width * 0.5f + panX
            val cy = size.height * 0.5f + panY
            val step = (40f * zoom).coerceIn(14f, 120f)
            val minorColor = Color(0xFF1F2330)
            val majorColor = Color(0xFF2B3142)

            var gx = cx % step
            var idx = 0
            while (gx < size.width) {
                drawLine(if (idx % 4 == 0) majorColor else minorColor, Offset(gx, 0f), Offset(gx, size.height), 1f)
                gx += step
                idx++
            }
            var gy = cy % step
            idx = 0
            while (gy < size.height) {
                drawLine(if (idx % 4 == 0) majorColor else minorColor, Offset(0f, gy), Offset(size.width, gy), 1f)
                gy += step
                idx++
            }

            drawLine(Color(0xAAEF5350), Offset(0f, cy), Offset(size.width, cy), 1.6f)
            drawLine(Color(0xAA66BB6A), Offset(cx, 0f), Offset(cx, size.height), 1.6f)

            for (tmNode in tilemaps2D) {
                val tm = tmNode.tilemap2D ?: Tilemap2DProps()
                val tileFill = Color(tm.colorHex)
                val isSelTm = tmNode.id == state.selectedNodeId
                val tileBorder = if (isSelTm) Color(0xFFFFCA28) else Color.White.copy(alpha = 0.35f)
                val tilePx = (tm.tileSize * zoom).coerceAtLeast(4f)
                val corner = (tilePx * 0.12f).coerceIn(2f, 8f)
                for ((col, row) in tm.cells) {
                    val left = cx + (tm.originX + col * tm.tileSize) * zoom
                    val top = cy + (tm.originY + row * tm.tileSize) * zoom
                    drawRoundRect(
                        color = tileFill,
                        topLeft = Offset(left + 1f, top + 1f),
                        size = Size((tilePx - 2f).coerceAtLeast(2f), (tilePx - 2f).coerceAtLeast(2f)),
                        cornerRadius = CornerRadius(corner, corner)
                    )
                    drawRoundRect(
                        color = tileBorder,
                        topLeft = Offset(left + 1f, top + 1f),
                        size = Size((tilePx - 2f).coerceAtLeast(2f), (tilePx - 2f).coerceAtLeast(2f)),
                        cornerRadius = CornerRadius(corner, corner),
                        style = Stroke(width = if (isSelTm) 1.6f else 1.1f)
                    )
                }
            }

            for (node in spritesAndCams) {
                val p = node.node2d ?: Node2DProps()
                val nx = cx + p.posX * zoom
                val ny = cy + p.posY * zoom
                val w = (p.width * zoom).coerceAtLeast(10f)
                val h = (p.height * zoom).coerceAtLeast(10f)
                val isSel = node.id == state.selectedNodeId

                rotate(degrees = -p.rotDeg, pivot = Offset(nx, ny)) {
                    if (node.kind == NodeKind.Camera2D) {
                        val camW = (w * 2.2f / p.zoom.coerceAtLeast(0.2f)).coerceAtLeast(80f)
                        val camH = (h * 1.3f / p.zoom.coerceAtLeast(0.2f)).coerceAtLeast(45f)
                        drawRect(
                            color = Color(0x227C4DFF),
                            topLeft = Offset(nx - camW * 0.5f, ny - camH * 0.5f),
                            size = Size(camW, camH)
                        )
                        drawRect(
                            color = Color(0xFFB388FF),
                            topLeft = Offset(nx - camW * 0.5f, ny - camH * 0.5f),
                            size = Size(camW, camH),
                            style = Stroke(width = if (isSel) 2.5f else 1.5f)
                        )
                    } else {
                        val fill = Color(
                            red = p.colorR.coerceIn(0f, 1f),
                            green = p.colorG.coerceIn(0f, 1f),
                            blue = p.colorB.coerceIn(0f, 1f),
                            alpha = p.opacity.coerceIn(0.05f, 1f)
                        )
                        when (p.shape) {
                            Shape2DStyle.Rect -> {
                                drawRoundRect(
                                    color = fill,
                                    topLeft = Offset(nx - w * 0.5f, ny - h * 0.5f),
                                    size = Size(w, h),
                                    cornerRadius = CornerRadius(6f, 6f)
                                )
                            }
                            Shape2DStyle.Circle -> {
                                drawOval(
                                    color = fill,
                                    topLeft = Offset(nx - w * 0.5f, ny - h * 0.5f),
                                    size = Size(w, h)
                                )
                            }
                            Shape2DStyle.Diamond -> {
                                val path = Path().apply {
                                    moveTo(nx, ny - h * 0.5f)
                                    lineTo(nx + w * 0.5f, ny)
                                    lineTo(nx, ny + h * 0.5f)
                                    lineTo(nx - w * 0.5f, ny)
                                    close()
                                }
                                drawPath(path, color = fill)
                            }
                        }
                        if (isSel) {
                            drawRect(
                                color = Color(0xFFFFCA28),
                                topLeft = Offset(nx - w * 0.5f - 2f, ny - h * 0.5f - 2f),
                                size = Size(w + 4f, h + 4f),
                                style = Stroke(width = 2f)
                            )
                        }
                    }
                }
            }
        }

        if (state.nodes.any { it.kind == NodeKind.ParticleEmitter && it.visible } || state.particleBurstEvents.isNotEmpty()) {
            ParticleSimulationOverlay(
                state = state,
                is2DMode = true,
                modifier = Modifier.fillMaxSize()
            )
        }

        Row(
            modifier = Modifier
                .align(Alignment.TopStart)
                .padding(8.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.9f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
            ) {
                Text(
                    text = "2D Canvas  ${(zoom * 100).roundToInt()}%",
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                )
            }
            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.9f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier.pointerInput(Unit) {
                    detectTapGestures { zoom = (zoom + 0.25f).coerceAtMost(3.0f) }
                }
            ) {
                Text("+", color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp))
            }
            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.9f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier.pointerInput(Unit) {
                    detectTapGestures { zoom = (zoom - 0.25f).coerceAtLeast(0.35f) }
                }
            ) {
                Text("-", color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp))
            }
            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.9f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier.pointerInput(Unit) {
                    detectTapGestures {
                        panX = 0f
                        panY = 0f
                        zoom = 1.0f
                    }
                }
            ) {
                Text("Reset", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 7.dp, vertical = 4.dp))
            }
            if (selectedTilemap != null) {
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = if (state.tilemapEraseMode) {
                        MaterialTheme.colorScheme.errorContainer.copy(alpha = 0.92f)
                    } else {
                        MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.92f)
                    },
                    border = BorderStroke(
                        1.dp,
                        if (state.tilemapEraseMode) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary
                    ),
                    modifier = Modifier.clickable { state.tilemapEraseMode = !state.tilemapEraseMode }
                ) {
                    Text(
                        text = if (state.tilemapEraseMode) "Brush: Erase" else "Brush: Paint",
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.SemiBold
                        ),
                        color = if (state.tilemapEraseMode) {
                            MaterialTheme.colorScheme.onErrorContainer
                        } else {
                            MaterialTheme.colorScheme.onPrimaryContainer
                        },
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                    )
                }
            }
        }

        if (nodes2D.isEmpty()) {
            Column(
                modifier = Modifier.align(Alignment.Center),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get("grid"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
                    modifier = Modifier.size(28.dp)
                )
                Text(
                    text = "2D Mode",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.85f)
                )
                Text(
                    text = "Tap + in Scene to add Sprite2D, Tilemap2D, or Camera2D",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        }
    }
}

private data class UiNodeRect(
    val leftPx: Float,
    val topPx: Float,
    val widthPx: Float,
    val heightPx: Float
)

private fun computeUiNodeRect(
    ui: UiControlProps,
    frameWidthPx: Float,
    frameHeightPx: Float
): UiNodeRect {
    val safeW = frameWidthPx.coerceAtLeast(1f)
    val safeH = frameHeightPx.coerceAtLeast(1f)
    val widthPx = (safeW * (ui.width / 100f)).coerceIn(24f, safeW)
    val heightPx = (safeH * (ui.height / 100f)).coerceIn(16f, safeH)
    val leftPx = (safeW * ui.anchor.normX - widthPx * ui.anchor.normX + safeW * (ui.offsetX / 100f))
        .coerceIn(0f, (safeW - widthPx).coerceAtLeast(0f))
    val topPx = (safeH * ui.anchor.normY - heightPx * ui.anchor.normY + safeH * (ui.offsetY / 100f))
        .coerceIn(0f, (safeH - heightPx).coerceAtLeast(0f))
    return UiNodeRect(leftPx, topPx, widthPx, heightPx)
}

@Composable
fun EditorUiCanvas(
    state: EditorStateHolder,
    modifier: Modifier = Modifier
) {
    val uiNodes = state.nodes.filter { it.kind.isUiKind() && it.kind != NodeKind.ScreenGui && it.visible }
    val density = LocalDensity.current
    var snapGuideX by remember { mutableStateOf(false) }
    var snapGuideY by remember { mutableStateOf(false) }

    BoxWithConstraints(
        modifier = modifier
            .fillMaxSize()
            .background(Color(0xFF0E1016))
            .padding(14.dp),
        contentAlignment = Alignment.Center
    ) {
        val availW = maxWidth
        val availH = maxHeight
        val targetAspect = 16f / 9f
        val availAspect = if (availH.value > 0f) availW.value / availH.value else targetAspect
        val frameW = if (availAspect > targetAspect) availH * targetAspect else availW
        val frameH = if (availAspect > targetAspect) availH else availW / targetAspect
        val frameWidthPx = with(density) { frameW.toPx() }.coerceAtLeast(1f)
        val frameHeightPx = with(density) { frameH.toPx() }.coerceAtLeast(1f)
        val resizeHitRadiusPx = with(density) { 22.dp.toPx() }

        val latestUiNodes by rememberUpdatedState(uiNodes)
        val latestFrameW by rememberUpdatedState(frameWidthPx)
        val latestFrameH by rememberUpdatedState(frameHeightPx)
        val latestSelectedId by rememberUpdatedState(state.selectedNodeId)

        Box(
            modifier = Modifier
                .size(frameW, frameH)
                .clip(RoundedCornerShape(8.dp))
                .background(Color(0xFF1A1E29))
                .border(1.5.dp, Color(0xFF475569), RoundedCornerShape(8.dp))
                .pointerInput(Unit) {
                    detectTapGestures { tap ->
                        val hit = latestUiNodes.reversed().firstOrNull { node ->
                            val r = computeUiNodeRect(node.uiControl ?: UiControlProps(), latestFrameW, latestFrameH)
                            tap.x in r.leftPx..(r.leftPx + r.widthPx) && tap.y in r.topPx..(r.topPx + r.heightPx)
                        }
                        if (hit != null) {
                            state.selectNode(hit.id)
                        } else {
                            state.screenGuiNode?.let { state.selectNode(it.id) }
                        }
                    }
                }
                .pointerInput(Unit) {
                    var dragTargetId = -1
                    var dragResize = false
                    detectDragGestures(
                        onDragStart = { startPos ->
                            dragTargetId = -1
                            dragResize = false
                            snapGuideX = false
                            snapGuideY = false

                            val sel = latestUiNodes.firstOrNull { it.id == latestSelectedId }
                            if (sel != null && !sel.locked) {
                                val sr = computeUiNodeRect(sel.uiControl ?: UiControlProps(), latestFrameW, latestFrameH)
                                val brX = sr.leftPx + sr.widthPx
                                val brY = sr.topPx + sr.heightPx
                                if (hypot(startPos.x - brX, startPos.y - brY) <= resizeHitRadiusPx) {
                                    dragTargetId = sel.id
                                    dragResize = true
                                    state.pushUndoSnapshot()
                                    return@detectDragGestures
                                }
                            }

                            val hit = latestUiNodes.reversed().firstOrNull { node ->
                                val r = computeUiNodeRect(node.uiControl ?: UiControlProps(), latestFrameW, latestFrameH)
                                startPos.x in r.leftPx..(r.leftPx + r.widthPx) && startPos.y in r.topPx..(r.topPx + r.heightPx)
                            }
                            if (hit != null) {
                                state.selectNode(hit.id)
                                if (!hit.locked) {
                                    dragTargetId = hit.id
                                    dragResize = false
                                    state.pushUndoSnapshot()
                                }
                            }
                        },
                        onDrag = { change, dragAmount ->
                            change.consume()
                            if (dragTargetId < 0) return@detectDragGestures
                            val dxPct = (dragAmount.x / latestFrameW.coerceAtLeast(1f)) * 100f
                            val dyPct = (dragAmount.y / latestFrameH.coerceAtLeast(1f)) * 100f
                            if (dragResize) {
                                state.updateUiControlById(dragTargetId) { cur ->
                                    cur.copy(
                                        width = (cur.width + dxPct).coerceIn(4f, 100f),
                                        height = (cur.height + dyPct).coerceIn(4f, 100f)
                                    )
                                }
                                snapGuideX = false
                                snapGuideY = false
                            } else {
                                state.updateUiControlById(dragTargetId) { cur ->
                                    cur.copy(
                                        offsetX = (cur.offsetX + dxPct).coerceIn(-100f, 100f),
                                        offsetY = (cur.offsetY + dyPct).coerceIn(-100f, 100f)
                                    )
                                }
                                val updatedUi = state.nodes.firstOrNull { it.id == dragTargetId }?.uiControl
                                if (updatedUi != null) {
                                    val r = computeUiNodeRect(updatedUi, latestFrameW, latestFrameH)
                                    val centerXPct = ((r.leftPx + r.widthPx * 0.5f) / latestFrameW.coerceAtLeast(1f)) * 100f
                                    val centerYPct = ((r.topPx + r.heightPx * 0.5f) / latestFrameH.coerceAtLeast(1f)) * 100f
                                    snapGuideX = abs(centerXPct - 50f) <= 2f
                                    snapGuideY = abs(centerYPct - 50f) <= 2f
                                }
                            }
                        },
                        onDragEnd = {
                            dragTargetId = -1
                            dragResize = false
                            snapGuideX = false
                            snapGuideY = false
                        },
                        onDragCancel = {
                            dragTargetId = -1
                            dragResize = false
                            snapGuideX = false
                            snapGuideY = false
                        }
                    )
                }
        ) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val cols = 16
                val rows = 9
                val stepX = size.width / cols
                val stepY = size.height / rows
                val gridCol = Color(0xFF232938)
                for (c in 1 until cols) {
                    val x = c * stepX
                    drawLine(gridCol, Offset(x, 0f), Offset(x, size.height), 1f)
                }
                for (r in 1 until rows) {
                    val y = r * stepY
                    drawLine(gridCol, Offset(0f, y), Offset(size.width, y), 1f)
                }

                val insetX = size.width * 0.04f
                val insetY = size.height * 0.05f
                val markerLen = 14f
                val safeCol = Color(0x8864B5F6)
                drawLine(safeCol, Offset(insetX, insetY), Offset(insetX + markerLen, insetY), 1.5f)
                drawLine(safeCol, Offset(insetX, insetY), Offset(insetX, insetY + markerLen), 1.5f)
                drawLine(safeCol, Offset(size.width - insetX, insetY), Offset(size.width - insetX - markerLen, insetY), 1.5f)
                drawLine(safeCol, Offset(size.width - insetX, insetY), Offset(size.width - insetX, insetY + markerLen), 1.5f)
                drawLine(safeCol, Offset(insetX, size.height - insetY), Offset(insetX + markerLen, size.height - insetY), 1.5f)
                drawLine(safeCol, Offset(insetX, size.height - insetY), Offset(insetX, size.height - insetY - markerLen), 1.5f)
                drawLine(safeCol, Offset(size.width - insetX, size.height - insetY), Offset(size.width - insetX - markerLen, size.height - insetY), 1.5f)
                drawLine(safeCol, Offset(size.width - insetX, size.height - insetY), Offset(size.width - insetX, size.height - insetY - markerLen), 1.5f)
            }

            uiNodes.forEach { node ->
                val ui = node.uiControl ?: UiControlProps()
                val isSelected = node.id == state.selectedNodeId
                val rect = computeUiNodeRect(ui, frameWidthPx, frameHeightPx)
                val wDp = with(density) { rect.widthPx.toDp() }
                val hDp = with(density) { rect.heightPx.toDp() }

                Box(
                    modifier = Modifier
                        .offset { IntOffset(rect.leftPx.roundToInt(), rect.topPx.roundToInt()) }
                        .size(wDp, hDp)
                ) {
                    UiControlVisual(node = node, ui = ui, selected = isSelected, interactive = false)
                }
            }

            Canvas(modifier = Modifier.fillMaxSize()) {
                if (snapGuideX) {
                    drawLine(
                        color = Color(0xDD38BDF8),
                        start = Offset(size.width * 0.5f, 0f),
                        end = Offset(size.width * 0.5f, size.height),
                        strokeWidth = 1.6f
                    )
                }
                if (snapGuideY) {
                    drawLine(
                        color = Color(0xDDFFCA28),
                        start = Offset(0f, size.height * 0.5f),
                        end = Offset(size.width, size.height * 0.5f),
                        strokeWidth = 1.6f
                    )
                }

                val selectedNode = uiNodes.firstOrNull { it.id == state.selectedNodeId }
                if (selectedNode != null) {
                    val r = computeUiNodeRect(selectedNode.uiControl ?: UiControlProps(), size.width, size.height)
                    drawRect(
                        color = Color(0xFFFFCA28),
                        topLeft = Offset(r.leftPx, r.topPx),
                        size = Size(r.widthPx, r.heightPx),
                        style = Stroke(width = 2f)
                    )
                    val handleRadius = 4.5f
                    val corners = listOf(
                        Offset(r.leftPx, r.topPx),
                        Offset(r.leftPx + r.widthPx, r.topPx),
                        Offset(r.leftPx, r.topPx + r.heightPx)
                    )
                    for (pt in corners) {
                        drawCircle(color = Color.White, radius = handleRadius, center = pt)
                        drawCircle(color = Color(0xFFFFCA28), radius = handleRadius, center = pt, style = Stroke(width = 1.5f))
                    }
                    val br = Offset(r.leftPx + r.widthPx, r.topPx + r.heightPx)
                    drawCircle(color = Color(0xFF38BDF8), radius = 6.5f, center = br)
                    drawCircle(color = Color.White, radius = 6.5f, center = br, style = Stroke(width = 1.6f))
                }
            }

            Surface(
                shape = RoundedCornerShape(5.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.88f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(6.dp)
            ) {
                Text(
                    text = "ScreenGUI 16:9  •  ${uiNodes.size} controls",
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp)
                )
            }

            if (uiNodes.isEmpty()) {
                Column(
                    modifier = Modifier.align(Alignment.Center),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Icon(
                        imageVector = BbeIcons.get("view_quilt"),
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary.copy(alpha = 0.65f),
                        modifier = Modifier.size(28.dp)
                    )
                    Text(
                        text = "ScreenGUI 16:9 Frame",
                        style = MaterialTheme.typography.titleSmall,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.9f)
                    )
                    Text(
                        text = "Tap + in Hierarchy to add Frame, Label, Button, ProgressBar, or Joystick",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        }
    }
}

@Composable
fun PlaytestUiHudOverlay(
    state: EditorStateHolder,
    modifier: Modifier = Modifier
) {
    val uiNodes = state.nodes.filter { it.kind.isUiKind() && it.kind != NodeKind.ScreenGui && state.effectiveNodeVisible(it) }
    if (uiNodes.isEmpty()) return

    var moveX by remember { mutableFloatStateOf(0f) }
    var moveY by remember { mutableFloatStateOf(0f) }
    var pressedMask by remember { mutableLongStateOf(0L) }
    val density = LocalDensity.current

    LaunchedEffect(moveX, moveY, pressedMask) {
        safeJni {
            BbeNativeBridge.setPlaytestInput(moveX, moveY, pressedMask)
        }
    }

    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val canvasW = with(density) { maxWidth.toPx() }
        val canvasH = with(density) { maxHeight.toPx() }

        uiNodes.forEach { node ->
            val ui = node.uiControl ?: UiControlProps()
            val rect = computeUiNodeRect(ui, canvasW, canvasH)
            val wDp = with(density) { rect.widthPx.toDp() }
            val hDp = with(density) { rect.heightPx.toDp() }

            Box(
                modifier = Modifier
                    .offset { IntOffset(rect.leftPx.roundToInt(), rect.topPx.roundToInt()) }
                    .size(wDp, hDp)
            ) {
                when (node.kind) {
                    NodeKind.UiButton -> {
                        var isHeld by remember(node.id) { mutableStateOf(false) }
                        val bit = 1L shl ui.actionId.coerceIn(0, 62)
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .pointerInput(node.id, bit) {
                                    awaitEachGesture {
                                        awaitFirstDown(requireUnconsumed = false)
                                        isHeld = true
                                        pressedMask = pressedMask or bit
                                        try {
                                            while (true) {
                                                val ev = awaitPointerEvent()
                                                if (ev.changes.none { it.pressed }) break
                                            }
                                        } finally {
                                            isHeld = false
                                            pressedMask = pressedMask and bit.inv()
                                        }
                                    }
                                }
                        ) {
                            UiControlVisual(
                                node = node,
                                ui = ui,
                                selected = isHeld,
                                interactive = true
                            )
                        }
                    }
                    NodeKind.UiJoystick -> {
                        var knobX by remember(node.id) { mutableFloatStateOf(0f) }
                        var knobY by remember(node.id) { mutableFloatStateOf(0f) }
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .pointerInput(node.id) {
                                    awaitEachGesture {
                                        val down = awaitFirstDown(requireUnconsumed = false)
                                        val radius = (minOf(size.width, size.height) * 0.42f).coerceAtLeast(12f)
                                        val cx = size.width * 0.5f
                                        val cy = size.height * 0.5f
                                        fun update(pos: Offset) {
                                            val dx = pos.x - cx
                                            val dy = pos.y - cy
                                            val len = hypot(dx, dy).coerceAtLeast(1e-4f)
                                            val clamped = len.coerceAtMost(radius)
                                            val nx = (dx / len) * (clamped / radius)
                                            val ny = (dy / len) * (clamped / radius)
                                            knobX = nx
                                            knobY = ny
                                            moveX = nx
                                            moveY = -ny
                                        }
                                        update(down.position)
                                        try {
                                            while (true) {
                                                val ev = awaitPointerEvent()
                                                val active = ev.changes.firstOrNull { it.pressed } ?: break
                                                active.consume()
                                                update(active.position)
                                            }
                                        } finally {
                                            knobX = 0f
                                            knobY = 0f
                                            moveX = 0f
                                            moveY = 0f
                                        }
                                    }
                                }
                        ) {
                            UiJoystickVisual(ui = ui, knobX = knobX, knobY = knobY, selected = false)
                        }
                    }
                    else -> {
                        val liveVal = state.liveUiValues[node.id]
                        val liveProg = state.liveUiProgress[node.id]
                        val effectiveUi = when {
                            node.kind == NodeKind.UiLabel && liveVal != null -> {
                                val numStr = if (kotlin.math.abs(liveVal - liveVal.roundToInt()) < 1e-3f) {
                                    liveVal.roundToInt().toString()
                                } else {
                                    String.format("%.1f", liveVal)
                                }
                                val base = ui.text.substringBefore(":").trim().ifBlank { node.name }
                                ui.copy(text = "$base: $numStr")
                            }
                            node.kind == NodeKind.UiProgressBar && liveProg != null -> {
                                ui.copy(progress = liveProg.coerceIn(0f, 1f))
                            }
                            else -> ui
                        }
                        UiControlVisual(node = node, ui = effectiveUi, selected = false, interactive = true)
                    }
                }
            }
        }
    }
}

@Composable
private fun UiControlVisual(
    node: SceneNode,
    ui: UiControlProps,
    selected: Boolean,
    interactive: Boolean
) {
    val bgColor = Color(
        red = ui.colorR.coerceIn(0f, 1f),
        green = ui.colorG.coerceIn(0f, 1f),
        blue = ui.colorB.coerceIn(0f, 1f),
        alpha = ui.opacity.coerceIn(0.08f, 1f)
    )
    val borderCol = when {
        selected && !interactive -> Color(0xFFFFCA28)
        selected && interactive -> Color.White
        else -> Color.White.copy(alpha = 0.25f)
    }
    val shape = RoundedCornerShape(ui.cornerRadius.coerceIn(0f, 32f).dp)

    when (node.kind) {
        NodeKind.UiPanel -> {
            Surface(
                modifier = Modifier.fillMaxSize(),
                shape = shape,
                color = bgColor,
                border = BorderStroke(if (selected) 2.dp else 1.dp, borderCol)
            ) {}
        }
        NodeKind.UiLabel -> {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .then(
                        if (selected && !interactive) {
                            Modifier.border(1.5.dp, Color(0xFFFFCA28), RoundedCornerShape(4.dp))
                        } else Modifier
                    ),
                contentAlignment = Alignment.CenterStart
            ) {
                Text(
                    text = ui.text.ifBlank { node.name },
                    color = bgColor.copy(alpha = 1f),
                    fontSize = ui.fontSizeSp.coerceIn(10f, 42f).sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 4.dp)
                )
            }
        }
        NodeKind.UiButton -> {
            Surface(
                modifier = Modifier.fillMaxSize(),
                shape = shape,
                color = if (selected && interactive) bgColor.copy(alpha = (bgColor.alpha + 0.2f).coerceAtMost(1f)) else bgColor,
                border = BorderStroke(if (selected) 2.dp else 1.dp, borderCol)
            ) {
                Box(contentAlignment = Alignment.Center, modifier = Modifier.fillMaxSize()) {
                    Text(
                        text = ui.text.ifBlank { "Button" },
                        color = Color.White,
                        fontSize = ui.fontSizeSp.coerceIn(10f, 32f).sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
        }
        NodeKind.UiProgressBar -> {
            Surface(
                modifier = Modifier.fillMaxSize(),
                shape = shape,
                color = Color(0xAA10131C),
                border = BorderStroke(if (selected) 2.dp else 1.dp, borderCol)
            ) {
                Box(modifier = Modifier.fillMaxSize().padding(2.dp)) {
                    Box(
                        modifier = Modifier
                            .fillMaxHeight()
                            .fillMaxWidth(ui.progress.coerceIn(0f, 1f))
                            .clip(shape)
                            .background(bgColor.copy(alpha = 1f))
                    )
                }
            }
        }
        NodeKind.UiJoystick -> {
            UiJoystickVisual(ui = ui, knobX = 0f, knobY = 0f, selected = selected)
        }
        else -> Unit
    }
}

@Composable
private fun UiJoystickVisual(
    ui: UiControlProps,
    knobX: Float,
    knobY: Float,
    selected: Boolean
) {
    val ringCol = Color(
        red = ui.colorR.coerceIn(0f, 1f),
        green = ui.colorG.coerceIn(0f, 1f),
        blue = ui.colorB.coerceIn(0f, 1f),
        alpha = ui.opacity.coerceIn(0.15f, 0.9f)
    )
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .clip(CircleShape)
            .background(ringCol.copy(alpha = (ringCol.alpha * 0.45f).coerceIn(0.1f, 0.5f)))
            .border(if (selected) 2.dp else 1.5.dp, if (selected) Color(0xFFFFCA28) else ringCol, CircleShape),
        contentAlignment = Alignment.Center
    ) {
        val minDim = minOf(maxWidth.value, maxHeight.value).coerceAtLeast(24f)
        val travel = minDim * 0.26f
        Box(
            modifier = Modifier
                .offset(x = (knobX * travel).dp, y = (knobY * travel).dp)
                .size((minDim * 0.42f).dp)
                .clip(CircleShape)
                .background(Color.White.copy(alpha = 0.78f))
                .border(1.dp, ringCol, CircleShape)
        )
    }
}


@Composable
fun Playtest2DViewport(
    state: EditorStateHolder,
    modifier: Modifier = Modifier
) {
    LaunchedEffect(state.isPlaying, state.isPaused) {
        while (state.isPlaying) {
            if (!state.isPaused) {
                safeJni { BbeNativeBridge.stepPlaytest2D(1f / 60f) }
                val raw = runCatching { BbeNativeBridge.drainPlaytest2DTransforms() }.getOrNull()
                if (raw != null && raw.size >= 4) {
                    var i = 0
                    while (i + 3 < raw.size) {
                        val nid = raw[i].toInt()
                        state.live2DTransforms[nid] = Triple(raw[i + 1], raw[i + 2], raw[i + 3])
                        i += 4
                    }
                }
            }
            delay(16L)
        }
    }

    val tilemaps2D = state.nodes.filter { it.kind == NodeKind.Tilemap2D && state.effectiveNodeVisible(it) }
    val nodes2D = state.nodes.filter { it.kind == NodeKind.Sprite2D && state.effectiveNodeVisible(it) }
    val activeCam2D = state.nodes.firstOrNull { it.kind == NodeKind.Camera2D && state.effectiveNodeVisible(it) }?.node2d
    val camZoom = (activeCam2D?.zoom ?: 1.0f).coerceIn(0.25f, 4.0f)
    val camX = activeCam2D?.posX ?: 0f
    val camY = activeCam2D?.posY ?: 0f

    Box(modifier = modifier.fillMaxSize()) {
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .background(Color(0xFF10131A))
        ) {
        val cx = size.width * 0.5f - camX * camZoom
        val cy = size.height * 0.5f - camY * camZoom
        for (tmNode in tilemaps2D) {
            val tm = tmNode.tilemap2D ?: Tilemap2DProps()
            val tileFill = Color(tm.colorHex)
            val tileBorder = Color.White.copy(alpha = 0.28f)
            val tilePx = (tm.tileSize * camZoom).coerceAtLeast(4f)
            val corner = (tilePx * 0.12f).coerceIn(2f, 8f)
            for ((col, row) in tm.cells) {
                val left = cx + (tm.originX + col * tm.tileSize) * camZoom
                val top = cy + (tm.originY + row * tm.tileSize) * camZoom
                drawRoundRect(
                    color = tileFill,
                    topLeft = Offset(left + 1f, top + 1f),
                    size = Size((tilePx - 2f).coerceAtLeast(2f), (tilePx - 2f).coerceAtLeast(2f)),
                    cornerRadius = CornerRadius(corner, corner)
                )
                drawRoundRect(
                    color = tileBorder,
                    topLeft = Offset(left + 1f, top + 1f),
                    size = Size((tilePx - 2f).coerceAtLeast(2f), (tilePx - 2f).coerceAtLeast(2f)),
                    cornerRadius = CornerRadius(corner, corner),
                    style = Stroke(width = 1.1f)
                )
            }
        }
        for (node in nodes2D) {
            val p = node.node2d ?: Node2DProps()
            val live = state.live2DTransforms[node.id]
            val px = live?.first ?: p.posX
            val py = live?.second ?: p.posY
            val rot = live?.third ?: p.rotDeg
            val nx = cx + px * camZoom
            val ny = cy + py * camZoom
            val w = (p.width * camZoom).coerceAtLeast(8f)
            val h = (p.height * camZoom).coerceAtLeast(8f)
            val fill = Color(
                red = p.colorR.coerceIn(0f, 1f),
                green = p.colorG.coerceIn(0f, 1f),
                blue = p.colorB.coerceIn(0f, 1f),
                alpha = p.opacity.coerceIn(0.05f, 1f)
            )
            rotate(degrees = -rot, pivot = Offset(nx, ny)) {
                when (p.shape) {
                    Shape2DStyle.Rect -> drawRoundRect(
                        color = fill,
                        topLeft = Offset(nx - w * 0.5f, ny - h * 0.5f),
                        size = Size(w, h),
                        cornerRadius = CornerRadius(6f, 6f)
                    )
                    Shape2DStyle.Circle -> drawOval(
                        color = fill,
                        topLeft = Offset(nx - w * 0.5f, ny - h * 0.5f),
                        size = Size(w, h)
                    )
                    Shape2DStyle.Diamond -> {
                        val path = Path().apply {
                            moveTo(nx, ny - h * 0.5f)
                            lineTo(nx + w * 0.5f, ny)
                            lineTo(nx, ny + h * 0.5f)
                            lineTo(nx - w * 0.5f, ny)
                            close()
                        }
                        drawPath(path, color = fill)
                    }
                }
            }
        }
        }
        ParticleSimulationOverlay(
            state = state,
            is2DMode = true,
            modifier = Modifier.fillMaxSize()
        )
    }
}
