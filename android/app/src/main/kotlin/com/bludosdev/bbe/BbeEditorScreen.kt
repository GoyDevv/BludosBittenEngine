package com.bludosdev.bbe

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

private fun nativeKindForNode(kind: NodeKind): Int? = when (kind) {
    NodeKind.Cube -> 0
    NodeKind.Sphere -> 1
    NodeKind.Plane -> 2
    NodeKind.PointLight -> 3
    NodeKind.SpotLight -> 4
    NodeKind.Environment, NodeKind.SunLight, NodeKind.Camera, NodeKind.Empty -> null
}

private fun upsertNodeToNative(node: SceneNode, nativeKind: Int) {
    when (node.kind) {
        NodeKind.Cube, NodeKind.Sphere, NodeKind.Plane -> {
            val mesh = node.mesh ?: MeshProps()
            safeJni {
                BbeNativeBridge.upsertSceneNode(
                    nodeId = node.id.toLong(),
                    kind = nativeKind,
                    px = mesh.posX,
                    py = mesh.posY,
                    pz = mesh.posZ,
                    rx = mesh.rotX,
                    ry = mesh.rotY,
                    rz = mesh.rotZ,
                    sx = mesh.scaleX,
                    sy = mesh.scaleY,
                    sz = mesh.scaleZ,
                    r = mesh.colorR,
                    g = mesh.colorG,
                    b = mesh.colorB,
                    metallic = mesh.metallic,
                    roughness = mesh.roughness,
                    intensity = 0f,
                    range = 0f,
                    enabled = node.visible
                )
            }
        }
        NodeKind.PointLight -> {
            val light = node.pointLight ?: PointLightProps()
            safeJni {
                BbeNativeBridge.upsertSceneNode(
                    nodeId = node.id.toLong(),
                    kind = nativeKind,
                    px = light.posX,
                    py = light.posY,
                    pz = light.posZ,
                    rx = 0f,
                    ry = 0f,
                    rz = 0f,
                    sx = 1f,
                    sy = 1f,
                    sz = 1f,
                    r = light.colorR,
                    g = light.colorG,
                    b = light.colorB,
                    metallic = 0f,
                    roughness = 0f,
                    intensity = light.intensity,
                    range = light.range,
                    enabled = node.visible && light.enabled
                )
            }
        }
        NodeKind.SpotLight -> {
            val light = node.spotLight ?: SpotLightProps()
            safeJni {
                BbeNativeBridge.upsertSceneNode(
                    nodeId = node.id.toLong(),
                    kind = nativeKind,
                    px = light.posX,
                    py = light.posY,
                    pz = light.posZ,
                    rx = light.rotX,
                    ry = light.rotY,
                    rz = light.rotZ,
                    sx = 1f,
                    sy = 1f,
                    sz = 1f,
                    r = light.colorR,
                    g = light.colorG,
                    b = light.colorB,
                    metallic = 0f,
                    roughness = 0f,
                    intensity = light.intensity,
                    range = light.range,
                    enabled = node.visible && light.enabled
                )
            }
        }
        else -> Unit
    }
}

@Composable
fun BbeEditorApp() {
    val state = remember { EditorStateHolder() }
    val engineVersion = remember {
        runCatching { BbeNativeBridge.engineVersion() }.getOrDefault("0.1.0")
    }
    var currentProject by remember { mutableStateOf<BbeProject?>(null) }

    BbeStudioTheme(useDynamicMaterialYou = state.useDynamicMaterialYou) {
        if (currentProject == null) {
            ProjectManagerScreen(
                engineVersion = engineVersion,
                onOpenProject = { project ->
                    ProjectStorage.loadProject(project)
                        .onSuccess { data ->
                            state.loadProjectData(project, data)
                            currentProject = project
                        }
                        .onFailure {
                            state.resetToEmptyScene(project)
                            currentProject = project
                        }
                }
            )
        } else {
            EditorWorkspaceScreen(
                state = state,
                engineVersion = engineVersion,
                onExitToProjects = {
                    if (state.isPlaying) {
                        safeJni { BbeNativeBridge.setPlaytestMode(false, state.scriptSource) }
                        state.updatePlayState(false, false, "Stopped")
                    }
                    currentProject = null
                }
            )
        }
    }
}

@Composable
private fun EditorWorkspaceScreen(
    state: EditorStateHolder,
    engineVersion: String,
    onExitToProjects: () -> Unit
) {
    val context = LocalContext.current
    val syncedNativeIds = remember { mutableSetOf<Long>() }

    val env = state.environmentProps
    val hasEnv = state.hasEnvironmentNode
    val ppExposure = state.postProcess.exposure
    LaunchedEffect(
        hasEnv,
        env.skyMode,
        env.timeOfDayHours,
        env.turbidity,
        env.giIntensity,
        env.agxExposure,
        ppExposure,
        state.surfaceGeneration
    ) {
        safeJni {
            BbeNativeBridge.updateEnvironment(
                skyMode = if (hasEnv) env.skyMode.ordinal else 0,
                timeOfDayHours = if (hasEnv) env.timeOfDayHours else 0.0f,
                turbidity = env.turbidity,
                giIntensity = if (hasEnv) env.giIntensity else 0.35f,
                exposure = (env.agxExposure * ppExposure).coerceIn(0.15f, 3.0f)
            )
        }
    }

    val sunNode = state.nodes.firstOrNull { it.kind == NodeKind.SunLight }
    val sun = sunNode?.sunLight
    val sunEnabled = sunNode != null && sunNode.visible && (sun?.enabled == true)
    val sunIntensity = sun?.intensity ?: 0f
    val sunCastShadows = sun?.castShadows == true
    LaunchedEffect(sunEnabled, sunIntensity, sunCastShadows, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.updateSunLight(
                enabled = sunEnabled,
                intensity = sunIntensity,
                castShadows = sunCastShadows
            )
        }
    }

    LaunchedEffect(state.showGrid, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.upsertSceneNode(
                nodeId = 0L,
                kind = 2,
                px = 0f, py = 0f, pz = 0f,
                rx = 0f, ry = 0f, rz = 0f,
                sx = 36f, sy = 1f, sz = 36f,
                r = 0.16f, g = 0.18f, b = 0.21f,
                metallic = 0f, roughness = 0.88f,
                intensity = 0f, range = 0f,
                enabled = state.showGrid
            )
        }
    }

    LaunchedEffect(state.selectedNodeId, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.setSelectedNode(state.selectedNodeId.toLong())
        }
    }

    LaunchedEffect(state.transformMode, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.setGizmoMode(state.transformMode.nativeCode)
        }
    }

    val nodesSnapshot = state.nodes.toList()
    LaunchedEffect(nodesSnapshot, state.surfaceGeneration) {
        val currentIds = mutableSetOf<Long>()
        for (node in nodesSnapshot) {
            val nativeKind = nativeKindForNode(node.kind) ?: continue
            val nodeId = node.id.toLong()
            currentIds.add(nodeId)
            upsertNodeToNative(node, nativeKind)
        }
        val removedIds = syncedNativeIds - currentIds
        for (removedId in removedIds) {
            safeJni {
                BbeNativeBridge.removeSceneNode(removedId)
            }
        }
        syncedNativeIds.clear()
        syncedNativeIds.addAll(currentIds)
    }

    LaunchedEffect(Unit) {
        var lastFrameNs = 0L
        var accumNs = 0L
        var frames = 0
        while (true) {
            withFrameNanos { frameNs ->
                if (lastFrameNs != 0L) {
                    val deltaNs = (frameNs - lastFrameNs).coerceAtLeast(1L)
                    accumNs += deltaNs
                    frames++
                    if (accumNs >= 500_000_000L) {
                        val measured = frames * 1_000_000_000f / accumNs.toFloat()
                        state.fps = measured.roundToInt().coerceIn(1, 144).toFloat()
                        val backend = runCatching { BbeNativeBridge.activeBackendName() }.getOrDefault("None")
                        if (backend != "None") {
                            state.backendLabel = backend
                        }
                        accumNs = 0L
                        frames = 0
                    }
                }
                lastFrameNs = frameNs
            }
        }
    }

    fun performSave() {
        val proj = state.activeProject ?: return
        ProjectStorage.saveProject(proj, state)
            .onSuccess { updated ->
                state.activeProject = updated
                state.isDirty = false
                state.saveBannerText = "Saved"
                state.log("Saved '${updated.name}' to ${ProjectStorage.displayRootPath()}/${updated.id}")
            }
            .onFailure { err ->
                state.saveBannerText = "Save Failed"
                state.log("Save error: ${err.message}")
            }
    }

    Surface(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding(),
        color = MaterialTheme.colorScheme.background
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            EditorTopHeaderBar(
                state = state,
                onBackToProjects = onExitToProjects,
                onSave = { performSave() }
            )

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

            BoxWithConstraints(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
            ) {
                val leftWidth = (maxWidth * 0.23f).coerceIn(170.dp, 240.dp)
                val rightWidth = (maxWidth * 0.30f).coerceIn(220.dp, 310.dp)

                Row(modifier = Modifier.fillMaxSize()) {
                    SceneHierarchyPanel(
                        state = state,
                        modifier = Modifier.width(leftWidth)
                    )

                    VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

                    ViewportPanel(
                        state = state,
                        engineVersion = engineVersion,
                        modifier = Modifier.weight(1f)
                    )

                    VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

                    InspectorPanel(
                        state = state,
                        modifier = Modifier.width(rightWidth)
                    )
                }
            }

            if (state.isConsoleOpen) {
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)
                ConsoleStrip(state = state)
            }

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

            EditorBottomStatusBar(state = state)
        }
    }

    if (state.isScriptDrawerOpen) {
        ScriptEditorDrawer(
            state = state,
            onDismiss = { state.isScriptDrawerOpen = false }
        )
    }

    if (state.isExportDialogOpen) {
        ExportDialog(
            state = state,
            onDismiss = { state.isExportDialogOpen = false }
        )
    }

    if (state.isSettingsDialogOpen) {
        EditorSettingsDialog(
            state = state,
            onDismiss = { state.isSettingsDialogOpen = false },
            onRequestStorage = {
                runCatching {
                    context.startActivity(ProjectStorage.buildAllFilesPermissionIntent(context))
                }
            }
        )
    }

    if (state.isIconCatalogOpen) {
        StudioIconCatalogDialog(onDismiss = { state.isIconCatalogOpen = false })
    }
}

@Composable
private fun EditorTopHeaderBar(
    state: EditorStateHolder,
    onBackToProjects: () -> Unit,
    onSave: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(40.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .clickable(onClick = onBackToProjects)
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        imageVector = BbeIcons.get("home"),
                        contentDescription = "Projects",
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(16.dp)
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Text(
                    text = state.activeProject?.name ?: "Project",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = "•",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
                Text(
                    text = state.sceneName,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1
                )
            }

            Surface(
                shape = RoundedCornerShape(6.dp),
                color = if (state.isDirty) {
                    MaterialTheme.colorScheme.primaryContainer
                } else {
                    MaterialTheme.colorScheme.surfaceContainerHigh
                },
                border = BorderStroke(
                    1.dp,
                    if (state.isDirty) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                ),
                modifier = Modifier
                    .height(26.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .clickable(onClick = onSave)
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 9.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    Icon(
                        imageVector = BbeIcons.get("save"),
                        contentDescription = "Save Project",
                        tint = if (state.isDirty) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(14.dp)
                    )
                    Text(
                        text = if (state.isDirty) "Save*" else (state.saveBannerText.ifEmpty { "Save" }),
                        style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                        color = if (state.isDirty) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface
                    )
                }
            }
        }

        Surface(
            shape = RoundedCornerShape(7.dp),
            color = MaterialTheme.colorScheme.surfaceContainer,
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
        ) {
            Row(
                modifier = Modifier.padding(2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(2.dp)
            ) {
                TransportIconButton(
                    iconKey = "play",
                    active = state.isPlaying && !state.isPaused,
                    activeColor = BbeColors.AccentGreen,
                    onClick = {
                        val res = runCatching {
                            BbeNativeBridge.setPlaytestMode(true, state.scriptSource)
                        }.getOrDefault("OK: Playing")
                        val ok = !res.startsWith("ERR:")
                        state.updatePlayState(ok, false, res)
                    }
                )
                TransportIconButton(
                    iconKey = "pause",
                    active = state.isPlaying && state.isPaused,
                    activeColor = BbeColors.AccentAmber,
                    onClick = {
                        if (state.isPlaying) {
                            state.updatePlayState(true, !state.isPaused, if (!state.isPaused) "Paused" else "Playing")
                        }
                    }
                )
                TransportIconButton(
                    iconKey = "stop",
                    active = false,
                    activeColor = BbeColors.AccentRose,
                    onClick = {
                        val res = runCatching {
                            BbeNativeBridge.setPlaytestMode(false, state.scriptSource)
                        }.getOrDefault("OK: Stopped")
                        state.updatePlayState(false, false, res)
                    }
                )
            }
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainer,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
            ) {
                Row(modifier = Modifier.padding(2.dp)) {
                    ModePill("2D", state.is2DMode) { state.is2DMode = true }
                    ModePill("3D", !state.is2DMode) { state.is2DMode = false }
                }
            }

            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .clickable { state.isExportDialogOpen = true }
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        imageVector = BbeIcons.get("upload"),
                        contentDescription = "Export .bbpak",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(15.dp)
                    )
                }
            }

            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .clickable { state.isSettingsDialogOpen = true }
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        imageVector = BbeIcons.get("settings"),
                        contentDescription = "Settings",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(15.dp)
                    )
                }
            }
        }
    }
}

@Composable
private fun TransportIconButton(
    iconKey: String,
    active: Boolean,
    activeColor: Color,
    onClick: () -> Unit
) {
    Box(
        modifier = Modifier
            .size(width = 30.dp, height = 24.dp)
            .clip(RoundedCornerShape(5.dp))
            .background(if (active) activeColor.copy(alpha = 0.2f) else Color.Transparent)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Icon(
            imageVector = BbeIcons.get(iconKey),
            contentDescription = iconKey,
            tint = if (active) activeColor else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.size(16.dp)
        )
    }
}

@Composable
private fun ModePill(label: String, selected: Boolean, onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(4.dp))
            .background(if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 3.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal
            ),
            color = if (selected) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant
        )
    }
}

@Composable
private fun EditorBottomStatusBar(state: EditorStateHolder) {
    val lineCount = state.scriptSource.lines().size
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(32.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.clickable { state.isScriptDrawerOpen = true }
        ) {
            Icon(
                imageVector = BbeIcons.get("code"),
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(15.dp)
            )
            Text(
                text = "main.bb",
                style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace),
                color = MaterialTheme.colorScheme.onSurface
            )
            Text(
                text = "•  $lineCount lines",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Surface(
                shape = RoundedCornerShape(10.dp),
                color = if (state.scriptStatusOk) {
                    BbeColors.AccentGreen.copy(alpha = 0.16f)
                } else {
                    BbeColors.AccentRose.copy(alpha = 0.16f)
                }
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Box(
                        modifier = Modifier
                            .size(5.dp)
                            .clip(CircleShape)
                            .background(if (state.scriptStatusOk) BbeColors.AccentGreen else BbeColors.AccentRose)
                    )
                    Text(
                        text = if (state.scriptStatusOk) "Syntax OK" else "Script Error",
                        style = MaterialTheme.typography.labelSmall,
                        color = if (state.scriptStatusOk) BbeColors.AccentGreen else BbeColors.AccentRose
                    )
                }
            }
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            FooterButton("Console", state.isConsoleOpen) {
                state.isConsoleOpen = !state.isConsoleOpen
            }
            FooterButton("Assets", state.rightPanelTab == RightPanelTab.Assets) {
                state.rightPanelTab = RightPanelTab.Assets
            }
            FooterButton("Open .bb", state.isScriptDrawerOpen, accent = true) {
                state.isScriptDrawerOpen = true
            }
        }
    }
}

@Composable
private fun FooterButton(
    label: String,
    active: Boolean,
    accent: Boolean = false,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(5.dp),
        color = when {
            active -> MaterialTheme.colorScheme.primaryContainer
            accent -> MaterialTheme.colorScheme.primary.copy(alpha = 0.14f)
            else -> MaterialTheme.colorScheme.surfaceContainerHigh
        },
        border = BorderStroke(
            1.dp,
            if (active || accent) MaterialTheme.colorScheme.primary.copy(alpha = 0.5f) else MaterialTheme.colorScheme.outlineVariant
        ),
        modifier = Modifier
            .clip(RoundedCornerShape(5.dp))
            .clickable(onClick = onClick)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = if (accent || active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp)
        )
    }
}

@Composable
private fun ConsoleStrip(state: EditorStateHolder) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .height(92.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .padding(horizontal = 10.dp, vertical = 6.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text("Console Output", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
                text = "Clear",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.consoleLogs.clear() }
            )
        }
        Spacer(modifier = Modifier.height(4.dp))
        LazyColumn(modifier = Modifier.fillMaxSize()) {
            items(state.consoleLogs.reversed()) { line ->
                Text(
                    text = line,
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace, fontSize = 10.sp),
                    color = MaterialTheme.colorScheme.onSurface
                )
            }
        }
    }
}

@Composable
private fun EditorSettingsDialog(
    state: EditorStateHolder,
    onDismiss: () -> Unit,
    onRequestStorage: () -> Unit
) {
    val hasStorage = ProjectStorage.hasAllFilesAccess()
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        title = { Text("Editor Settings", style = MaterialTheme.typography.titleMedium) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Material You Dynamic Colors", style = MaterialTheme.typography.bodyMedium)
                        Text(
                            "Tint studio accents from your device wallpaper (Android 12+)",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = state.useDynamicMaterialYou,
                        onCheckedChange = { state.useDynamicMaterialYou = it }
                    )
                }
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Documents/BBE/Projects Access", style = MaterialTheme.typography.bodyMedium)
                        Text(
                            if (hasStorage) "All-Files storage access granted" else "Tap Grant to save in shared Documents",
                            style = MaterialTheme.typography.labelSmall,
                            color = if (hasStorage) BbeColors.AccentGreen else BbeColors.AccentAmber
                        )
                    }
                    if (!hasStorage) {
                        TextButton(onClick = onRequestStorage) { Text("Grant") }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Done") }
        }
    )
}

@Composable
private fun StudioIconCatalogDialog(onDismiss: () -> Unit) {
    var query by remember { mutableStateOf("") }
    val filtered = remember(query) {
        val q = query.trim()
        if (q.isEmpty()) BbeIcons.Catalog
        else BbeIcons.Catalog.filter {
            it.label.contains(q, ignoreCase = true) ||
                it.category.contains(q, ignoreCase = true) ||
                it.key.contains(q, ignoreCase = true)
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        title = { Text("Studio Icon Catalog (${BbeIcons.Catalog.size} icons)", style = MaterialTheme.typography.titleMedium) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(260.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(30.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                        .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(6.dp))
                        .padding(horizontal = 8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(BbeIcons.get("search"), null, tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(14.dp))
                    Spacer(modifier = Modifier.width(6.dp))
                    BasicTextField(
                        value = query,
                        onValueChange = { query = it },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.bodySmall.copy(color = MaterialTheme.colorScheme.onSurface),
                        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                        modifier = Modifier.fillMaxWidth()
                    )
                }
                LazyVerticalGrid(
                    columns = GridCells.Adaptive(minSize = 68.dp),
                    contentPadding = PaddingValues(2.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.fillMaxSize()
                ) {
                    items(filtered, key = { it.key }) { item ->
                        Surface(
                            shape = RoundedCornerShape(6.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
                        ) {
                            Column(
                                modifier = Modifier.padding(6.dp),
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(3.dp)
                            ) {
                                Icon(item.vector, contentDescription = item.label, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(18.dp))
                                Text(
                                    text = item.label,
                                    style = MaterialTheme.typography.labelSmall.copy(fontSize = 8.5.sp),
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Close") }
        }
    )
}
