package com.bludosdev.bbe

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

private fun nativeKindForNode(kind: NodeKind): Int? = when (kind) {
    NodeKind.Cube -> 0
    NodeKind.Sphere -> 1
    NodeKind.PointLight -> 3
    NodeKind.SpotLight -> 4
    NodeKind.Environment, NodeKind.SunLight, NodeKind.Camera -> null
}

private fun upsertNodeToNative(node: SceneNode, nativeKind: Int) {
    when (node.kind) {
        NodeKind.Cube, NodeKind.Sphere -> {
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
        NodeKind.Environment, NodeKind.SunLight, NodeKind.Camera -> Unit
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun BbeEditorApp() {
    val state = remember { EditorStateHolder() }
    val engineVersion = remember {
        runCatching { BbeNativeBridge.engineVersion() }.getOrDefault("0.1.0")
    }
    val syncedNativeIds = remember { mutableSetOf<Long>() }

    val env = state.environmentProps
    LaunchedEffect(
        env.skyMode,
        env.timeOfDayHours,
        env.turbidity,
        env.giIntensity,
        env.agxExposure,
        state.surfaceGeneration
    ) {
        safeJni {
            BbeNativeBridge.updateEnvironment(
                skyMode = env.skyMode.ordinal,
                timeOfDayHours = env.timeOfDayHours,
                turbidity = env.turbidity,
                giIntensity = env.giIntensity,
                exposure = env.agxExposure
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

    LaunchedEffect(state.selectedNodeId, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.setSelectedNode(state.selectedNodeId.toLong())
        }
    }

    LaunchedEffect(state.transformMode, state.surfaceGeneration) {
        safeJni {
            BbeNativeBridge.setGizmoMode(state.transformMode.ordinal)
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
                    if (state.isPlaying) {
                        val sunFollows = state.nodes
                            .firstOrNull { it.kind == NodeKind.SunLight }
                            ?.sunLight?.followSkyTime == true
                        if (sunFollows) {
                            val deltaSec = deltaNs / 1_000_000_000f
                            state.updateEnvironment { currentEnv ->
                                val nextHour = (currentEnv.timeOfDayHours + deltaSec * 0.35f) % 24f
                                currentEnv.copy(timeOfDayHours = nextHour)
                            }
                        }
                    }
                    if (accumNs >= 500_000_000L) {
                        val fps = (frames * 1_000_000_000.0 / accumNs).roundToInt().coerceIn(1, 240)
                        state.liveFps = fps
                        state.frameTimeMs = (accumNs / frames.toFloat()) / 1_000_000f
                        accumNs = 0L
                        frames = 0
                    }
                }
                lastFrameNs = frameNs
            }
        }
    }

    MaterialExpressiveTheme(colorScheme = BbeDarkColorScheme) {
        Surface(
            modifier = Modifier.fillMaxSize(),
            color = MaterialTheme.colorScheme.background
        ) {
            BoxWithConstraints(
                modifier = Modifier
                    .fillMaxSize()
                    .safeDrawingPadding()
            ) {
                val compactMode = maxWidth < 760.dp
                val leftWidth = if (maxWidth >= 960.dp) 248.dp else 204.dp
                val rightWidth = if (maxWidth >= 960.dp) 292.dp else 242.dp

                Column(modifier = Modifier.fillMaxSize()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .weight(1f)
                    ) {
                        if (!compactMode || state.showLeftPanel) {
                            SceneHierarchyPanel(
                                state = state,
                                modifier = Modifier.width(leftWidth)
                            )
                            VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        }

                        ViewportPanel(
                            state = state,
                            engineVersion = engineVersion,
                            compactMode = compactMode,
                            modifier = Modifier.weight(1f)
                        )

                        if (!compactMode || state.showRightPanel) {
                            VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            InspectorPanel(
                                state = state,
                                modifier = Modifier.width(rightWidth)
                            )
                        }
                    }

                    ScriptEditorDrawer(state = state)
                }

                if (state.showExportDialog) {
                    ExportDialog(
                        state = state,
                        onDismiss = { state.showExportDialog = false }
                    )
                }
            }
        }
    }
}
