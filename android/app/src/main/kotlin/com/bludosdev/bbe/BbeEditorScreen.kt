package com.bludosdev.bbe

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import kotlinx.coroutines.delay

private fun nativeKindForNode(kind: NodeKind): Int? = when (kind) {
    NodeKind.Cube -> 0
    NodeKind.Sphere -> 1
    NodeKind.Plane -> 2
    NodeKind.PointLight -> 3
    NodeKind.SpotLight -> 4
    NodeKind.Cylinder -> 5
    NodeKind.Capsule -> 6
    else -> null
}

private fun upsertNodeToNative(node: SceneNode, nativeKind: Int, visibleOverride: Boolean? = null) {
    val effectiveVisible = visibleOverride ?: node.visible
    when (node.kind) {
        NodeKind.Cube, NodeKind.Sphere, NodeKind.Plane, NodeKind.Cylinder, NodeKind.Capsule -> {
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
                    enabled = effectiveVisible
                )
                BbeNativeBridge.setNodePhysics(
                    nodeId = node.id.toLong(),
                    enabled = effectiveVisible && mesh.physics.bodyEnabled,
                    isStatic = mesh.physics.isStatic,
                    mass = mesh.physics.mass,
                    restitution = mesh.physics.restitution,
                    gravityScale = mesh.physics.gravityScale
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
                    enabled = effectiveVisible && light.enabled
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
                    enabled = effectiveVisible && light.enabled
                )
            }
        }
        else -> Unit
    }
    safeJni {
        BbeNativeBridge.setNodeParent(node.id.toLong(), (node.parentId ?: 0).toLong())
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
                        state.playtestOriginSceneName = null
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
    val syncedTilemapIds = remember { mutableSetOf<Long>() }

    val env = state.environmentProps
    LaunchedEffect(
        env.skyMode,
        env.timeOfDayHours,
        env.turbidity,
        env.giIntensity,
        env.agxExposure,
        env.sunAngleDeg,
        env.atmosphereDensity,
        state.surfaceGeneration
    ) {
        safeJni {
            BbeNativeBridge.updateEnvironment(
                skyMode = env.skyMode.ordinal,
                timeOfDayHours = env.timeOfDayHours,
                turbidity = env.turbidity,
                giIntensity = env.giIntensity,
                exposure = env.agxExposure.coerceIn(0.15f, 3.0f),
                sunAngleDeg = env.sunAngleDeg,
                atmosphereDensity = env.atmosphereDensity
            )
        }
    }

    val pp = state.postProcess
    LaunchedEffect(pp, state.surfaceGeneration) {
        val bloom = pp.addedEffects.firstOrNull { it.kind == PostProcessEffectKind.Bloom && it.enabled }
        val vig = pp.addedEffects.firstOrNull { it.kind == PostProcessEffectKind.Vignette && it.enabled }
        val ao = pp.addedEffects.firstOrNull { it.kind == PostProcessEffectKind.Ssao && it.enabled }
        val grain = pp.addedEffects.firstOrNull { it.kind == PostProcessEffectKind.FilmGrain && it.enabled }
        val grade = pp.addedEffects.firstOrNull { it.kind == PostProcessEffectKind.ColorGrading && it.enabled }
        val chroma = pp.addedEffects.firstOrNull { it.kind == PostProcessEffectKind.ChromaticAberration && it.enabled }
        val sharp = pp.addedEffects.firstOrNull { it.kind == PostProcessEffectKind.Sharpening && it.enabled }
        safeJni {
            BbeNativeBridge.updatePostProcess(
                tonemapMode = pp.tonemapping.ordinal,
                ppExposure = pp.exposure,
                contrast = pp.contrast,
                saturation = pp.saturation,
                vignetteIntensity = vig?.primaryValue ?: 0f,
                vignetteSmoothness = vig?.secondaryValue ?: 0.45f,
                bloomIntensity = bloom?.primaryValue ?: 0f,
                bloomThreshold = bloom?.secondaryValue ?: 0.90f,
                aoIntensity = ao?.primaryValue ?: 0f,
                grainIntensity = grain?.primaryValue ?: 0f,
                temperature = grade?.primaryValue ?: 0f,
                tint = grade?.secondaryValue ?: 0f,
                chromaticIntensity = chroma?.primaryValue ?: 0f,
                sharpenStrength = sharp?.primaryValue ?: 0f
            )
        }
    }

    val sun = state.activeSunProps
    LaunchedEffect(sun.enabled, sun.intensity, sun.castShadows, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.updateSunLight(
                enabled = sun.enabled,
                intensity = sun.intensity,
                castShadows = sun.castShadows
            )
        }
    }

    val shadingCode = when (state.viewportShading) {
        "Wire" -> 1
        "Unlit" -> 2
        else -> 0
    }
    LaunchedEffect(state.viewportProjection, shadingCode, state.snapEnabled, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.updateViewportOptions(
                isOrtho = state.viewportProjection == "Ortho",
                shadingMode = shadingCode,
                snapEnabled = state.snapEnabled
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
        val currentTilemapIds = mutableSetOf<Long>()
        for (node in nodesSnapshot) {
            val nodeId = node.id.toLong()
            val nativeKind = nativeKindForNode(node.kind)
            if (nativeKind != null) {
                currentIds.add(nodeId)
                upsertNodeToNative(node, nativeKind)
            } else {
                when (node.kind) {
                    NodeKind.Camera -> {
                        val cam = node.camera ?: CameraProps()
                        currentIds.add(nodeId)
                        safeJni {
                            BbeNativeBridge.upsertCameraNode(
                                nodeId = nodeId,
                                px = cam.posX,
                                py = cam.posY,
                                pz = cam.posZ,
                                rx = cam.rotX,
                                ry = cam.rotY,
                                rz = cam.rotZ,
                                fovDeg = cam.fovDeg,
                                nearClip = cam.nearClip,
                                farClip = cam.farClip,
                                isMain = cam.isMainCamera,
                                enabled = node.visible
                            )
                            BbeNativeBridge.setNodeParent(nodeId, (node.parentId ?: 0).toLong())
                        }
                    }
                    NodeKind.TriggerZone -> {
                        val tz = node.triggerZone ?: TriggerZoneProps()
                        currentIds.add(nodeId)
                        safeJni {
                            BbeNativeBridge.upsertTriggerZone(
                                nodeId = nodeId,
                                px = tz.posX,
                                py = tz.posY,
                                pz = tz.posZ,
                                sx = tz.sizeX,
                                sy = tz.sizeY,
                                sz = tz.sizeZ,
                                oneShot = tz.oneShot,
                                enabled = node.visible
                            )
                        }
                    }
                    NodeKind.AudioSource -> {
                        val aud = node.audioSource ?: AudioSourceProps()
                        currentIds.add(nodeId)
                        safeJni {
                            BbeNativeBridge.upsertAudioSource(
                                nodeId = nodeId,
                                volume = aud.volume,
                                pitch = aud.pitch,
                                looping = aud.loop,
                                playOnStart = aud.playOnStart,
                                enabled = node.visible
                            )
                        }
                    }
                    NodeKind.Sprite2D, NodeKind.Camera2D -> {
                        val n2 = node.node2d ?: Node2DProps()
                        currentIds.add(nodeId)
                        safeJni {
                            BbeNativeBridge.upsertNode2D(
                                nodeId = nodeId,
                                posX = n2.posX,
                                posY = n2.posY,
                                rotDeg = n2.rotDeg,
                                enabled = node.visible
                            )
                            if (node.kind == NodeKind.Sprite2D) {
                                BbeNativeBridge.setNode2DPhysics(
                                    nodeId = nodeId,
                                    bodyEnabled = node.visible && n2.bodyEnabled,
                                    isStatic = n2.isStatic,
                                    gravityScale = n2.gravityScale,
                                    restitution = n2.restitution,
                                    isTrigger = n2.isTrigger
                                )
                            }
                        }
                    }
                    NodeKind.Tilemap2D -> {
                        val tm = node.tilemap2D ?: Tilemap2DProps()
                        currentIds.add(nodeId)
                        if (node.visible && tm.cells.isNotEmpty()) {
                            currentTilemapIds.add(nodeId)
                            val flat = IntArray(tm.cells.size * 2)
                            for (i in tm.cells.indices) {
                                flat[i * 2] = tm.cells[i].first
                                flat[i * 2 + 1] = tm.cells[i].second
                            }
                            safeJni {
                                BbeNativeBridge.upsertTilemap2D(
                                    nodeId = nodeId,
                                    originX = tm.originX,
                                    originY = tm.originY,
                                    tileSize = tm.tileSize,
                                    collisionEnabled = tm.collisionEnabled,
                                    flatCells = flat
                                )
                            }
                        } else {
                            safeJni {
                                BbeNativeBridge.removeTilemap2D(nodeId)
                            }
                        }
                    }
                    else -> Unit
                }
            }
            safeJni {
                BbeNativeBridge.setNodeScript(
                    nodeId = nodeId,
                    enabled = node.scriptEnabled && node.scriptSource.isNotBlank(),
                    source = node.scriptSource
                )
            }
        }
        val removedIds = syncedNativeIds - currentIds
        for (removedId in removedIds) {
            safeJni {
                BbeNativeBridge.removeSceneNode(removedId)
            }
        }
        val removedTilemaps = syncedTilemapIds - currentTilemapIds
        for (removedId in removedTilemaps) {
            safeJni {
                BbeNativeBridge.removeTilemap2D(removedId)
            }
        }
        syncedNativeIds.clear()
        syncedNativeIds.addAll(currentIds)
        syncedTilemapIds.clear()
        syncedTilemapIds.addAll(currentTilemapIds)
    }

    LaunchedEffect(Unit) {
        while (true) {
            delay(350L)
            val measured = runCatching { BbeNativeBridge.measuredRenderFps() }.getOrDefault(0f)
            if (measured > 0.5f) {
                state.recordFpsSample(measured)
            } else if (state.fpsHistory.isEmpty()) {
                state.recordFpsSample(state.fps)
            }
            val orient = runCatching { BbeNativeBridge.getCameraOrientation() }.getOrNull()
            if (orient != null && orient.size >= 2) {
                state.cameraYaw = orient[0]
                state.cameraPitch = orient[1]
            }
            val backend = runCatching { BbeNativeBridge.activeBackendName() }.getOrDefault("None")
            if (backend != "None") {
                state.backendLabel = backend
            }
        }
    }

    LaunchedEffect(state.isPlaying, state.isPaused) {
        if (!state.isPlaying) {
            BbeAudioPlayer.stopAll()
            if (state.liveNodeVisibility.isNotEmpty()) {
                for ((nid, _) in state.liveNodeVisibility) {
                    val node = state.nodes.firstOrNull { it.id == nid }
                    val nk = node?.let { nativeKindForNode(it.kind) }
                    if (node != null && nk != null) {
                        upsertNodeToNative(node, nk)
                    }
                }
            }
            state.clearPlaytestLiveOverrides()
            return@LaunchedEffect
        }
        while (state.isPlaying) {
            if (!state.isPaused) {
                val cues = runCatching { BbeNativeBridge.drainPlaytestAudioCues() }.getOrNull()
                if (cues != null && cues.size >= 4) {
                    var i = 0
                    while (i + 3 < cues.size) {
                        BbeAudioPlayer.playCue(
                            soundId = cues[i].toInt(),
                            volume = cues[i + 1],
                            pitch = cues[i + 2],
                            looping = cues[i + 3] > 0.5f
                        )
                        i += 4
                    }
                }
                val logs = runCatching { BbeNativeBridge.drainPlaytestLogs() }.getOrDefault("")
                if (logs.isNotBlank()) {
                    logs.lineSequence().filter { it.isNotBlank() }.forEach { line ->
                        state.log(line)
                    }
                }
                val uiUps = runCatching { BbeNativeBridge.drainPlaytestUiUpdates() }.getOrNull()
                if (uiUps != null && uiUps.size >= 3) {
                    var u = 0
                    while (u + 2 < uiUps.size) {
                        val targetId = uiUps[u].toInt()
                        val isProg = uiUps[u + 1] > 0.5f
                        val value = uiUps[u + 2]
                        if (isProg) {
                            state.liveUiProgress[targetId] = value
                        } else {
                            state.liveUiValues[targetId] = value
                        }
                        u += 3
                    }
                }
                val bursts = runCatching { BbeNativeBridge.drainPlaytestParticleBursts() }.getOrNull()
                if (bursts != null && bursts.size >= 2) {
                    val parsed = ArrayList<Pair<Int, Int>>(bursts.size / 2)
                    var b = 0
                    while (b + 1 < bursts.size) {
                        parsed.add(bursts[b] to bursts[b + 1])
                        b += 2
                    }
                    if (parsed.isNotEmpty()) {
                        state.queueParticleBursts(parsed)
                    }
                }
                val visUps = runCatching { BbeNativeBridge.drainPlaytestVisibilityUpdates() }.getOrNull()
                if (visUps != null && visUps.size >= 2) {
                    val nextMap = state.liveNodeVisibility.toMutableMap()
                    var v = 0
                    while (v + 1 < visUps.size) {
                        val targetId = visUps[v]
                        val isVis = visUps[v + 1] != 0
                        nextMap[targetId] = isVis
                        val targetNode = state.nodes.firstOrNull { it.id == targetId }
                        if (targetNode != null) {
                            val nk = nativeKindForNode(targetNode.kind)
                            if (nk != null) {
                                upsertNodeToNative(targetNode, nk, visibleOverride = isVis)
                            }
                        }
                        v += 2
                    }
                    state.liveNodeVisibility = nextMap
                }
                val sceneLoads = runCatching { BbeNativeBridge.drainPlaytestSceneLoads() }.getOrNull()
                if (sceneLoads != null && sceneLoads.isNotEmpty()) {
                    val sceneIndex = sceneLoads.last()
                    val targetScene = state.availableScenes.getOrNull(sceneIndex)
                    val proj = state.activeProject
                    if (proj != null && targetScene != null && targetScene != state.activeSceneName) {
                        if (ProjectStorage.loadNamedScene(proj, targetScene, state, preservePlaytest = true)) {
                            state.log("Playtest loaded scene: $targetScene")
                        }
                    }
                }
            }
            delay(50L)
        }
        BbeAudioPlayer.stopAll()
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

            EditorToolStrip(state = state)

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

            BoxWithConstraints(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
            ) {
                val leftWidth = (maxWidth * 0.19f).coerceIn(148.dp, 192.dp)
                val rightWidth = (maxWidth * 0.28f).coerceIn(210.dp, 285.dp)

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
                        onSavePrefab = { node ->
                            val proj = state.activeProject
                            if (proj != null) {
                                val savedName = ProjectStorage.savePrefab(proj, node.name, node)
                                state.availablePrefabs.clear()
                                state.availablePrefabs.addAll(ProjectStorage.listPrefabs(proj))
                                state.log("Saved prefab '$savedName'")
                            }
                        },
                        modifier = Modifier.width(rightWidth)
                    )
                }
            }

            if (state.isConsoleOpen) {
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)
                ConsoleStrip(state = state)
            } else if (state.isAssetsDrawerOpen) {
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)
                AssetsStrip(state = state)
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

    if (state.showProjectSettingsDialog || state.isSettingsDialogOpen) {
        ProjectSettingsDialog(
            state = state,
            onDismiss = {
                state.showProjectSettingsDialog = false
                state.isSettingsDialogOpen = false
            },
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
    var sceneMenuExpanded by remember { mutableStateOf(false) }
    var newSceneDialogOpen by remember { mutableStateOf(false) }
    var newSceneInput by remember { mutableStateOf("") }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(34.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            Surface(
                shape = RoundedCornerShape(5.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier
                    .size(24.dp)
                    .clip(RoundedCornerShape(5.dp))
                    .clickable(onClick = onBackToProjects)
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        imageVector = BbeIcons.get("home"),
                        contentDescription = "Projects",
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(14.dp)
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                Text(
                    text = state.activeProject?.name ?: "Project",
                    style = MaterialTheme.typography.labelLarge.copy(fontSize = 11.5.sp),
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Box {
                    Surface(
                        shape = RoundedCornerShape(5.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                        modifier = Modifier
                            .height(23.dp)
                            .clip(RoundedCornerShape(5.dp))
                            .clickable {
                                val proj = state.activeProject
                                if (proj != null) {
                                    val listed = ProjectStorage.listScenes(proj)
                                    state.availableScenes.clear()
                                    state.availableScenes.addAll(listed)
                                    if (state.activeSceneName !in state.availableScenes) {
                                        state.availableScenes.add(state.activeSceneName)
                                    }
                                }
                                sceneMenuExpanded = true
                            }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(2.dp)
                        ) {
                            Text(
                                text = "${state.activeSceneName}.scene",
                                style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.sp),
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1
                            )
                            Icon(
                                imageVector = BbeIcons.get("expand_more"),
                                contentDescription = "Switch Scene",
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(12.dp)
                            )
                        }
                    }

                    DropdownMenu(
                        expanded = sceneMenuExpanded,
                        onDismissRequest = { sceneMenuExpanded = false }
                    ) {
                        state.availableScenes.toList().forEach { sceneBase ->
                            val isCurrent = sceneBase == state.activeSceneName
                            DropdownMenuItem(
                                text = {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                        modifier = Modifier.fillMaxWidth()
                                    ) {
                                        Icon(
                                            imageVector = BbeIcons.get(if (isCurrent) "check" else "layers"),
                                            contentDescription = null,
                                            tint = if (isCurrent) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.size(14.dp)
                                        )
                                        Text(
                                            text = "$sceneBase.scene",
                                            style = MaterialTheme.typography.bodySmall.copy(
                                                fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Normal
                                            ),
                                            color = if (isCurrent) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                                            modifier = Modifier.weight(1f)
                                        )
                                        if (sceneBase != "main") {
                                            Icon(
                                                imageVector = BbeIcons.get("delete"),
                                                contentDescription = "Delete Scene",
                                                tint = MaterialTheme.colorScheme.error,
                                                modifier = Modifier
                                                    .size(14.dp)
                                                    .clickable {
                                                        val proj = state.activeProject
                                                        if (proj != null) {
                                                            ProjectStorage.deleteNamedScene(proj, sceneBase)
                                                            state.availableScenes.remove(sceneBase)
                                                            if (state.activeSceneName == sceneBase) {
                                                                if (!ProjectStorage.loadNamedScene(proj, "main", state)) {
                                                                    state.switchToNewEmptyScene("main")
                                                                }
                                                            }
                                                            state.log("Deleted scene '$sceneBase.scene'")
                                                        }
                                                        sceneMenuExpanded = false
                                                    }
                                            )
                                        }
                                    }
                                },
                                onClick = {
                                    sceneMenuExpanded = false
                                    if (!isCurrent) {
                                        val proj = state.activeProject
                                        if (proj != null) {
                                            ProjectStorage.saveNamedScene(proj, state.activeSceneName, state)
                                                .onSuccess { state.activeProject = it }
                                            if (ProjectStorage.loadNamedScene(proj, sceneBase, state)) {
                                                state.log("Switched to '$sceneBase.scene'")
                                            }
                                        }
                                    }
                                }
                            )
                        }
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        DropdownMenuItem(
                            text = {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                                ) {
                                    Icon(
                                        imageVector = BbeIcons.get("add"),
                                        contentDescription = null,
                                        tint = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.size(14.dp)
                                    )
                                    Text(
                                        text = "+ New Scene",
                                        style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                        color = MaterialTheme.colorScheme.primary
                                    )
                                }
                            },
                            onClick = {
                                sceneMenuExpanded = false
                                newSceneInput = "level_${state.availableScenes.size + 1}"
                                newSceneDialogOpen = true
                            }
                        )
                    }
                }
            }

            Surface(
                shape = RoundedCornerShape(5.dp),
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
                    .height(23.dp)
                    .clip(RoundedCornerShape(5.dp))
                    .clickable(onClick = onSave)
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Icon(
                        imageVector = BbeIcons.get("save"),
                        contentDescription = "Save Project",
                        tint = if (state.isDirty) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(12.dp)
                    )
                    Text(
                        text = if (state.isDirty) "Save*" else (state.saveBannerText.ifEmpty { "Save" }),
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 10.sp
                        ),
                        color = if (state.isDirty) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface
                    )
                }
            }

            SmallHeaderIconButton(
                iconKey = "undo",
                contentDescription = "Undo",
                enabled = state.canUndo
            ) { state.undo() }

            SmallHeaderIconButton(
                iconKey = "redo",
                contentDescription = "Redo",
                enabled = state.canRedo
            ) { state.redo() }
        }

        Surface(
            shape = RoundedCornerShape(6.dp),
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
                        if (!state.isPlaying) {
                            state.playtestOriginSceneName = state.activeSceneName
                        }
                        val res = runCatching {
                            BbeNativeBridge.setPlaytestMode(true, state.scriptSource)
                        }.getOrDefault("OK: Playing")
                        val ok = !res.startsWith("ERR:")
                        if (!ok) {
                            state.playtestOriginSceneName = null
                        }
                        state.updatePlayState(ok, false, res)
                    }
                )
                TransportIconButton(
                    iconKey = "pause",
                    active = state.isPlaying && state.isPaused,
                    activeColor = BbeColors.AccentAmber,
                    onClick = {
                        if (state.isPlaying) {
                            val nextPaused = !state.isPaused
                            safeJni { BbeNativeBridge.setPlaytestPaused(nextPaused) }
                            state.updatePlayState(true, nextPaused, if (nextPaused) "Paused" else "Playing")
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
                        val origin = state.playtestOriginSceneName
                        val proj = state.activeProject
                        if (origin != null && origin != state.activeSceneName && proj != null) {
                            ProjectStorage.loadNamedScene(proj, origin, state)
                        }
                        state.playtestOriginSceneName = null
                    }
                )
            }
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            Surface(
                shape = RoundedCornerShape(5.dp),
                color = MaterialTheme.colorScheme.surfaceContainer,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
            ) {
                Row(modifier = Modifier.padding(1.dp)) {
                    ModePill("3D", state.workspaceMode == WorkspaceMode.Mode3D) { state.workspaceMode = WorkspaceMode.Mode3D }
                    ModePill("2D", state.workspaceMode == WorkspaceMode.Mode2D) { state.workspaceMode = WorkspaceMode.Mode2D }
                    ModePill("UI", state.workspaceMode == WorkspaceMode.ModeUI) { state.workspaceMode = WorkspaceMode.ModeUI }
                }
            }

            SmallHeaderIconButton("upload", "Export .bbpak") { state.isExportDialogOpen = true }
            SmallHeaderIconButton("settings", "Project Settings") { state.showProjectSettingsDialog = true }
        }
    }

    if (newSceneDialogOpen) {
        AlertDialog(
            onDismissRequest = { newSceneDialogOpen = false },
            containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            shape = RoundedCornerShape(20.dp),
            title = { Text("New Scene", style = MaterialTheme.typography.titleMedium) },
            text = {
                OutlinedTextField(
                    value = newSceneInput,
                    onValueChange = { newSceneInput = it },
                    singleLine = true,
                    label = { Text("Scene Name") },
                    supportingText = { Text("Saved as scenes/<name>.scene.json") },
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        val clean = ProjectStorage.sanitizeSceneName(newSceneInput)
                        val proj = state.activeProject
                        if (proj != null) {
                            ProjectStorage.saveNamedScene(proj, state.activeSceneName, state)
                                .onSuccess { state.activeProject = it }
                            state.switchToNewEmptyScene(clean)
                            ProjectStorage.saveNamedScene(proj, clean, state)
                                .onSuccess {
                                    state.activeProject = it
                                    state.isDirty = false
                                    state.saveBannerText = "Saved"
                                }
                            val listed = ProjectStorage.listScenes(proj)
                            state.availableScenes.clear()
                            state.availableScenes.addAll(listed)
                        } else {
                            state.switchToNewEmptyScene(clean)
                        }
                        newSceneDialogOpen = false
                    },
                    shape = RoundedCornerShape(12.dp)
                ) { Text("Create") }
            },
            dismissButton = {
                TextButton(onClick = { newSceneDialogOpen = false }) { Text("Cancel") }
            }
        )
    }
}

@Composable
private fun EditorToolStrip(state: EditorStateHolder) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(30.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLow)
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            StripIconToggle("select", "Select", state.transformMode == TransformMode.Select) {
                state.transformMode = TransformMode.Select
            }
            StripIconToggle("move", "Move", state.transformMode == TransformMode.Translate) {
                state.transformMode = TransformMode.Translate
            }
            StripIconToggle("rotate", "Rotate", state.transformMode == TransformMode.Rotate) {
                state.transformMode = TransformMode.Rotate
            }
            StripIconToggle("scale", "Scale", state.transformMode == TransformMode.Scale) {
                state.transformMode = TransformMode.Scale
            }
            StripIconToggle("snap", "Snap", state.snapEnabled) {
                state.snapEnabled = !state.snapEnabled
            }

            VerticalDivider(
                modifier = Modifier
                    .height(16.dp)
                    .padding(horizontal = 3.dp),
                color = MaterialTheme.colorScheme.outlineVariant
            )

            StripIconToggle("cube", "Add Cube", false) { state.addNode(NodeKind.Cube) }
            StripIconToggle("sun_light", "Add SunLight", false) { state.addNode(NodeKind.SunLight) }
            StripIconToggle("camera", "Add Camera", false) { state.addNode(NodeKind.Camera) }

            VerticalDivider(
                modifier = Modifier
                    .height(16.dp)
                    .padding(horizontal = 3.dp),
                color = MaterialTheme.colorScheme.outlineVariant
            )

            StripIconToggle("undo", "Undo", false, enabled = state.canUndo) { state.undo() }
            StripIconToggle("redo", "Redo", false, enabled = state.canRedo) { state.redo() }
            StripIconToggle("search", "Focus Selected", false) {
                val pos = state.nodeWorldPosition(state.selectedNodeId) ?: Triple(0f, 0.5f, 0f)
                safeJni { BbeNativeBridge.focusCameraOn(pos.first, pos.second, pos.third, 6.0f) }
            }
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            StripTextChip(
                label = if (state.viewportProjection == "Persp") "Perspective" else "Ortho",
                active = state.viewportProjection == "Ortho"
            ) {
                state.viewportProjection = if (state.viewportProjection == "Persp") "Ortho" else "Persp"
            }
            StripTextChip(
                label = state.viewportShading,
                active = state.viewportShading != "Shaded"
            ) {
                state.viewportShading = when (state.viewportShading) {
                    "Shaded" -> "Wire"
                    "Wire" -> "Unlit"
                    else -> "Shaded"
                }
            }
            StripTextChip(
                label = "# Grid",
                active = state.showGrid
            ) {
                state.showGrid = !state.showGrid
            }
        }
    }
}

@Composable
private fun StripIconToggle(
    iconKey: String,
    contentDescription: String,
    active: Boolean,
    enabled: Boolean = true,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(5.dp),
        color = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHigh,
        border = BorderStroke(
            1.dp,
            if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
        ),
        modifier = Modifier
            .size(width = 28.dp, height = 22.dp)
            .clip(RoundedCornerShape(5.dp))
            .clickable(enabled = enabled, onClick = onClick)
    ) {
        Box(contentAlignment = Alignment.Center) {
            Icon(
                imageVector = BbeIcons.get(iconKey),
                contentDescription = contentDescription,
                tint = when {
                    active -> MaterialTheme.colorScheme.onPrimary
                    enabled -> MaterialTheme.colorScheme.onSurfaceVariant
                    else -> MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.32f)
                },
                modifier = Modifier.size(14.dp)
            )
        }
    }
}

@Composable
private fun StripTextChip(
    label: String,
    active: Boolean,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(5.dp),
        color = if (active) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHigh,
        border = BorderStroke(
            1.dp,
            if (active) MaterialTheme.colorScheme.primary.copy(alpha = 0.65f) else MaterialTheme.colorScheme.outlineVariant
        ),
        modifier = Modifier
            .height(22.dp)
            .clip(RoundedCornerShape(5.dp))
            .clickable(onClick = onClick)
    ) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier.padding(horizontal = 8.dp)
        ) {
            Text(
                text = label,
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.sp),
                color = if (active) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface
            )
        }
    }
}

@Composable
private fun SmallHeaderIconButton(
    iconKey: String,
    contentDescription: String,
    enabled: Boolean = true,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(5.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier
            .size(24.dp)
            .clip(RoundedCornerShape(5.dp))
            .clickable(enabled = enabled, onClick = onClick)
    ) {
        Box(contentAlignment = Alignment.Center) {
            Icon(
                imageVector = BbeIcons.get(iconKey),
                contentDescription = contentDescription,
                tint = if (enabled) {
                    MaterialTheme.colorScheme.onSurfaceVariant
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.32f)
                },
                modifier = Modifier.size(14.dp)
            )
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
            .size(width = 28.dp, height = 21.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(if (active) activeColor.copy(alpha = 0.22f) else Color.Transparent)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Icon(
            imageVector = BbeIcons.get(iconKey),
            contentDescription = iconKey,
            tint = if (active) activeColor else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.size(15.dp)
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
            .padding(horizontal = 7.dp, vertical = 2.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                fontSize = 10.sp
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
            .height(28.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
            modifier = Modifier.clickable { state.isScriptDrawerOpen = true }
        ) {
            Icon(
                imageVector = BbeIcons.get("code"),
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(14.dp)
            )
            Text(
                text = "main.bb",
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontSize = 10.5.sp
                ),
                color = MaterialTheme.colorScheme.onSurface
            )
            Text(
                text = "•  $lineCount lines",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.sp),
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
                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 1.dp),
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
                        style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                        color = if (state.scriptStatusOk) BbeColors.AccentGreen else BbeColors.AccentRose
                    )
                }
            }
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            FooterButton("Console", state.isConsoleOpen) {
                val next = !state.isConsoleOpen
                state.isConsoleOpen = next
                if (next) state.isAssetsDrawerOpen = false
            }
            FooterButton("Assets", state.isAssetsDrawerOpen) {
                val next = !state.isAssetsDrawerOpen
                state.isAssetsDrawerOpen = next
                if (next) state.isConsoleOpen = false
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
        shape = RoundedCornerShape(4.dp),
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
            .clip(RoundedCornerShape(4.dp))
            .clickable(onClick = onClick)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.sp),
            color = if (accent || active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp)
        )
    }
}

@Composable
private fun ConsoleStrip(state: EditorStateHolder) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .height(86.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .padding(horizontal = 10.dp, vertical = 5.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text("Output", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
                text = "Clear",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.consoleLogs.clear() }
            )
        }
        Spacer(modifier = Modifier.height(3.dp))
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
private fun AssetsStrip(state: EditorStateHolder) {
    var activeTab by remember { mutableStateOf(0) }
    LaunchedEffect(state.activeProject) {
        val proj = state.activeProject
        state.availablePrefabs.clear()
        if (proj != null) {
            state.availablePrefabs.addAll(ProjectStorage.listPrefabs(proj))
        }
    }
    val files = remember(state.activeProject, state.saveBannerText, state.exportStatus, state.availablePrefabs.size) {
        ProjectStorage.listProjectFiles(state.activeProject)
    }
    val materialLibrary = remember {
        listOf(
            Triple("Gold", Color(0xFFFFCA28), Triple(1.0f, 0.78f, 0.22f) to (0.95f to 0.22f)),
            Triple("Chrome", Color(0xFFE0E6ED), Triple(0.92f, 0.94f, 0.96f) to (1.0f to 0.08f)),
            Triple("Cyan Neon", Color(0xFF26C6DA), Triple(0.15f, 0.85f, 0.95f) to (0.15f to 0.18f)),
            Triple("Emerald", Color(0xFF4CAF50), Triple(0.18f, 0.78f, 0.42f) to (0.35f to 0.25f)),
            Triple("Lava Red", Color(0xFFEF5350), Triple(0.92f, 0.24f, 0.18f) to (0.1f to 0.45f)),
            Triple("Matte Clay", Color(0xFFBCAAA4), Triple(0.72f, 0.65f, 0.62f) to (0.0f to 0.92f)),
            Triple("Obsidian", Color(0xFF263238), Triple(0.10f, 0.12f, 0.16f) to (0.65f to 0.15f))
        )
    }
    val templates = remember {
        listOf(
            "3d_sandbox" to "3D Physics Sandbox",
            "3d_player" to "3D Playable Starter",
            "2d_arcade" to "2D Arcade Starter",
            "2d_platformer" to "2D Platformer",
            "day_night" to "Day/Night Demo"
        )
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .height(96.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .padding(horizontal = 10.dp, vertical = 5.dp),
        verticalArrangement = Arrangement.spacedBy(5.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                listOf("Materials", "Templates", "Prefabs (${state.availablePrefabs.size})", "Files (${files.size})").forEachIndexed { idx, label ->
                    Text(
                        text = label,
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontWeight = if (activeTab == idx) FontWeight.Bold else FontWeight.Normal
                        ),
                        color = if (activeTab == idx) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.clickable { activeTab = idx }
                    )
                }
            }
            Text(
                text = "Icons (${BbeIcons.Catalog.size}+)",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.isIconCatalogOpen = true }
            )
        }
        if (activeTab == 0) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                materialLibrary.forEach { (name, swatch, spec) ->
                    val (rgb, mr) = spec
                    Surface(
                        shape = RoundedCornerShape(6.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer,
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                        modifier = Modifier.clickable {
                            state.updateNodeMaterialPreset(
                                name = name,
                                r = rgb.first,
                                g = rgb.second,
                                b = rgb.third,
                                metallic = mr.first,
                                roughness = mr.second
                            )
                        }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 7.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(10.dp)
                                    .clip(CircleShape)
                                    .background(swatch)
                            )
                            Text(
                                text = name,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurface
                            )
                        }
                    }
                }
            }
        } else if (activeTab == 1) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                templates.forEach { (tid, label) ->
                    Surface(
                        shape = RoundedCornerShape(6.dp),
                        color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.55f),
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.45f)),
                        modifier = Modifier.clickable {
                            state.applyStarterTemplate(tid)
                        }
                    ) {
                        Text(
                            text = label,
                            style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Medium),
                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                            modifier = Modifier.padding(horizontal = 9.dp, vertical = 5.dp)
                        )
                    }
                }
            }
        } else if (activeTab == 2) {
            if (state.availablePrefabs.isEmpty()) {
                Text(
                    text = "Select any node -> Save Prefab",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            } else {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    state.availablePrefabs.toList().forEach { prefabName ->
                        Surface(
                            shape = RoundedCornerShape(6.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                            modifier = Modifier.clickable {
                                val proj = state.activeProject
                                if (proj != null) {
                                    val template = ProjectStorage.loadPrefab(proj, prefabName)
                                    if (template != null) {
                                        state.spawnPrefabNode(template)
                                    }
                                }
                            }
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(5.dp)
                            ) {
                                Icon(
                                    imageVector = BbeIcons.get("widgets"),
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.primary,
                                    modifier = Modifier.size(13.dp)
                                )
                                Text(
                                    text = prefabName,
                                    style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Medium),
                                    color = MaterialTheme.colorScheme.onSurface,
                                    maxLines = 1
                                )
                                Icon(
                                    imageVector = BbeIcons.get("delete"),
                                    contentDescription = "Delete Prefab",
                                    tint = MaterialTheme.colorScheme.error,
                                    modifier = Modifier
                                        .size(13.dp)
                                        .clickable {
                                            val proj = state.activeProject
                                            if (proj != null && ProjectStorage.deletePrefab(proj, prefabName)) {
                                                state.availablePrefabs.clear()
                                                state.availablePrefabs.addAll(ProjectStorage.listPrefabs(proj))
                                                state.log("Deleted prefab '$prefabName'")
                                            }
                                        }
                                )
                            }
                        }
                    }
                }
            }
        } else if (files.isEmpty()) {
            Text(
                text = "Save project to write scene and script files to ${ProjectStorage.displayRootPath()}.",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                verticalArrangement = Arrangement.spacedBy(3.dp)
            ) {
                items(files) { relPath ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(4.dp))
                            .clickable {
                                if (relPath.endsWith(".bb")) {
                                    state.isScriptDrawerOpen = true
                                }
                            }
                            .padding(horizontal = 4.dp, vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        val iconKey = when {
                            relPath.endsWith(".bb") -> "code"
                            relPath.endsWith(".json") -> "data_object"
                            relPath.endsWith(".bbpak") -> "inventory"
                            else -> "description"
                        }
                        Icon(
                            imageVector = BbeIcons.get(iconKey),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.size(13.dp)
                        )
                        Text(
                            text = relPath,
                            style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace, fontSize = 10.sp),
                            color = MaterialTheme.colorScheme.onSurface
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ProjectSettingsDialog(
    state: EditorStateHolder,
    onDismiss: () -> Unit,
    onRequestStorage: () -> Unit
) {
    val hasStorage = ProjectStorage.hasAllFilesAccess()
    var appName by remember(state.projectSettings.appName, state.activeProject?.name) {
        mutableStateOf(state.projectSettings.appName.ifBlank { state.activeProject?.name ?: "MyBbeGame" })
    }
    var packageId by remember(state.projectSettings.packageId) {
        mutableStateOf(state.projectSettings.packageId.ifBlank { "com.bludosdev.mygame" })
    }
    var targetFps by remember(state.projectSettings.targetFps) {
        mutableStateOf(state.projectSettings.targetFps)
    }
    var orientation by remember(state.projectSettings.orientation) {
        mutableStateOf(state.projectSettings.orientation)
    }
    var rendererPref by remember(state.projectSettings.rendererPreference) {
        mutableStateOf(state.projectSettings.rendererPreference)
    }

    fun persistSettings(
        nextName: String = appName,
        nextPackage: String = packageId,
        nextFps: Int = targetFps,
        nextOrientation: String = orientation,
        nextRenderer: String = rendererPref
    ) {
        val next = state.projectSettings.copy(
            appName = nextName.trim().ifBlank { state.activeProject?.name ?: "MyBbeGame" },
            packageId = nextPackage.trim().ifBlank { "com.bludosdev.mygame" },
            targetFps = nextFps,
            orientation = nextOrientation,
            rendererPreference = nextRenderer
        )
        state.projectSettings = next
        val proj = state.activeProject
        if (proj != null) {
            ProjectStorage.saveProjectSettings(proj, next)
                .onSuccess { state.activeProject = it }
        }
    }

    AlertDialog(
        onDismissRequest = {
            persistSettings()
            onDismiss()
        },
        shape = RoundedCornerShape(24.dp),
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        title = { Text("Project Settings", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                OutlinedTextField(
                    value = appName,
                    onValueChange = {
                        appName = it
                        persistSettings(nextName = it)
                    },
                    label = { Text("App Name") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )

                OutlinedTextField(
                    value = packageId,
                    onValueChange = {
                        packageId = it
                        persistSettings(nextPackage = it)
                    },
                    label = { Text("Package ID") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )

                SettingsChoiceRow(
                    label = "Target FPS",
                    options = listOf("30", "60", "120"),
                    selected = targetFps.toString(),
                    onSelect = { choice ->
                        val parsed = choice.toIntOrNull() ?: 60
                        targetFps = parsed
                        persistSettings(nextFps = parsed)
                    }
                )

                SettingsChoiceRow(
                    label = "Orientation",
                    options = listOf("Landscape", "Portrait"),
                    selected = orientation,
                    onSelect = { choice ->
                        orientation = choice
                        persistSettings(nextOrientation = choice)
                    }
                )

                SettingsChoiceRow(
                    label = "Renderer",
                    options = listOf("Auto", "Vulkan", "GLES"),
                    selected = rendererPref,
                    onSelect = { choice ->
                        rendererPref = choice
                        persistSettings(nextRenderer = choice)
                    }
                )

                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Material You Dynamic Colors", style = MaterialTheme.typography.bodySmall)
                        Text(
                            "Tint studio accents from wallpaper (Android 12+)",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = state.useDynamicMaterialYou,
                        onCheckedChange = { state.useDynamicMaterialYou = it }
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Documents/BBE/Projects Access", style = MaterialTheme.typography.bodySmall)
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

                OutlinedButton(
                    onClick = {
                        persistSettings()
                        onDismiss()
                        state.isIconCatalogOpen = true
                    },
                    shape = RoundedCornerShape(8.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(BbeIcons.get("apps"), contentDescription = null, modifier = Modifier.size(15.dp))
                    Spacer(modifier = Modifier.width(6.dp))
                    Text("Studio Icon Library (${BbeIcons.Catalog.size}+)", style = MaterialTheme.typography.labelMedium)
                }
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    persistSettings()
                    state.log("Saved project settings (${state.projectSettings.packageId}, ${state.projectSettings.targetFps} FPS)")
                    onDismiss()
                },
                shape = RoundedCornerShape(12.dp)
            ) { Text("Done") }
        }
    )
}

@Composable
private fun SettingsChoiceRow(
    label: String,
    options: List<String>,
    selected: String,
    onSelect: (String) -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            options.forEach { option ->
                val isSelected = option.equals(selected, ignoreCase = true)
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = if (isSelected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerLow,
                    border = BorderStroke(
                        1.dp,
                        if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(10.dp))
                        .clickable { onSelect(option) }
                ) {
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier.padding(vertical = 6.dp)
                    ) {
                        Text(
                            text = option,
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal
                            ),
                            color = if (isSelected) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface
                        )
                    }
                }
            }
        }
    }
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
