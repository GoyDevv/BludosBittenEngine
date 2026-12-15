package com.bludosdev.bbe

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import kotlin.math.floor
import kotlin.math.round

enum class NodeKind(val displayLabel: String, val category: String) {
    Environment("Environment", "World"),
    SunLight("SunLight", "Lighting"),
    PointLight("PointLight", "Lighting"),
    SpotLight("SpotLight", "Lighting"),
    Camera("Camera", "Camera"),
    Cube("Cube", "3D Mesh"),
    Sphere("Sphere", "3D Mesh"),
    Plane("Plane", "3D Mesh"),
    Empty("Empty Node", "Utility")
}

enum class SkyMode(val displayLabel: String) {
    Atmospheric("Atmospheric"),
    Procedural("Procedural"),
    CustomTexture("Custom Texture")
}

enum class TonemappingMode(val displayLabel: String) {
    AgX("AgX"),
    ACES("ACES Filmic"),
    Reinhard("Reinhard")
}

enum class TransformMode(val shortLabel: String, val nativeCode: Int) {
    Select("Select", 3),
    Translate("Move", 0),
    Rotate("Rotate", 1),
    Scale("Scale", 2)
}

enum class RightPanelTab(val label: String) {
    Inspector("Inspector"),
    Environment("Environment")
}

enum class PostProcessEffectKind(
    val displayLabel: String,
    val iconKey: String,
    val primaryLabel: String,
    val primaryDefault: Float,
    val primaryMin: Float,
    val primaryMax: Float,
    val secondaryLabel: String?,
    val secondaryDefault: Float,
    val secondaryMin: Float,
    val secondaryMax: Float
) {
    Bloom("Bloom", "bloom", "Intensity", 0.45f, 0f, 2f, "Threshold", 0.90f, 0.1f, 2.5f),
    Vignette("Vignette", "vignette", "Intensity", 0.30f, 0f, 1f, "Smoothness", 0.45f, 0.05f, 1f),
    Ssao("Ambient Occlusion", "filter_focus", "Intensity", 0.65f, 0f, 2f, "Radius", 0.50f, 0.1f, 2f),
    ChromaticAberration("Chromatic Aberration", "photo_filter", "Intensity", 0.18f, 0f, 1f, null, 0f, 0f, 1f),
    FilmGrain("Film Grain", "grain", "Intensity", 0.15f, 0f, 1f, "Grain Size", 1.0f, 0.5f, 3f),
    DepthOfField("Depth of Field", "lens_blur", "Focus Dist", 8.0f, 0.5f, 40f, "Aperture", 2.8f, 1.2f, 16f),
    ColorGrading("Color Grading", "thermostat", "Temperature", 0.0f, -1f, 1f, "Tint", 0.0f, -1f, 1f),
    MotionBlur("Motion Blur", "shutter_speed", "Intensity", 0.35f, 0f, 1f, "Shutter", 0.50f, 0.1f, 1f),
    Sharpening("Sharpening (CAS)", "deblur", "Strength", 0.40f, 0f, 1f, null, 0f, 0f, 1f)
}

data class PostProcessEffectInstance(
    val kind: PostProcessEffectKind,
    val enabled: Boolean = true,
    val primaryValue: Float = kind.primaryDefault,
    val secondaryValue: Float = kind.secondaryDefault
)

data class PostProcessSettings(
    val tonemapping: TonemappingMode = TonemappingMode.AgX,
    val exposure: Float = 1.00f,
    val contrast: Float = 1.00f,
    val saturation: Float = 1.00f,
    val addedEffects: List<PostProcessEffectInstance> = emptyList()
)

data class SkyColorPreset(
    val name: String,
    val swatch: Color,
    val zenith: Color,
    val horizon: Color,
    val timeOfDay: Float,
    val turbidity: Float
)

val DefaultSkyPresets = listOf(
    SkyColorPreset("Dawn", Color(0xFFFFB74D), Color(0xFF283593), Color(0xFFFFCC80), 6.5f, 2.6f),
    SkyColorPreset("Clear Day", Color(0xFF4FC3F7), Color(0xFF1565C0), Color(0xFF90CAF9), 11.5f, 2.0f),
    SkyColorPreset("Sunset", Color(0xFFFF8A65), Color(0xFF3949AB), Color(0xFFFF7043), 18.25f, 4.2f),
    SkyColorPreset("Night", Color(0xFF283593), Color(0xFF060B1E), Color(0xFF1A274A), 23.0f, 1.6f),
    SkyColorPreset("Overcast", Color(0xFF90A4AE), Color(0xFF546E7A), Color(0xFFB0BEC5), 13.5f, 6.8f)
)

data class EnvironmentProps(
    val skyMode: SkyMode = SkyMode.Atmospheric,
    val timeOfDayHours: Float = 11.5f,
    val turbidity: Float = 2.0f,
    val giIntensity: Float = 1.0f,
    val agxExposure: Float = 1.0f,
    val atmosphereDensity: Float = 0.45f,
    val sunAngleDeg: Float = 38.0f,
    val zenithColor: Color = Color(0xFF1565C0),
    val horizonColor: Color = Color(0xFF90CAF9),
    val activePresetName: String = "Clear Day"
)

data class SunLightProps(
    val enabled: Boolean = true,
    val followSkyTime: Boolean = true,
    val castShadows: Boolean = true,
    val intensity: Float = 3.2f,
    val shadowDistance: Float = 80.0f
)

data class PointLightProps(
    val posX: Float = 0.0f,
    val posY: Float = 2.5f,
    val posZ: Float = 0.0f,
    val colorR: Float = 1.0f,
    val colorG: Float = 0.92f,
    val colorB: Float = 0.80f,
    val enabled: Boolean = true,
    val castShadows: Boolean = false,
    val intensity: Float = 2.5f,
    val range: Float = 12.0f
)

data class SpotLightProps(
    val posX: Float = 0.0f,
    val posY: Float = 3.5f,
    val posZ: Float = 2.0f,
    val rotX: Float = -35.0f,
    val rotY: Float = 0.0f,
    val rotZ: Float = 0.0f,
    val colorR: Float = 1.0f,
    val colorG: Float = 0.96f,
    val colorB: Float = 0.88f,
    val enabled: Boolean = true,
    val castShadows: Boolean = true,
    val intensity: Float = 4.0f,
    val range: Float = 18.0f,
    val coneAngleDeg: Float = 45.0f
)

data class PhysicsProps(
    val bodyEnabled: Boolean = false,
    val isStatic: Boolean = false,
    val mass: Float = 1.0f,
    val restitution: Float = 0.35f,
    val gravityScale: Float = 1.0f
)

data class MeshProps(
    val posX: Float = 0.0f,
    val posY: Float = 0.5f,
    val posZ: Float = 0.0f,
    val rotX: Float = 0.0f,
    val rotY: Float = 0.0f,
    val rotZ: Float = 0.0f,
    val scaleX: Float = 1.0f,
    val scaleY: Float = 1.0f,
    val scaleZ: Float = 1.0f,
    val colorR: Float = 0.78f,
    val colorG: Float = 0.80f,
    val colorB: Float = 0.84f,
    val metallic: Float = 0.15f,
    val roughness: Float = 0.45f,
    val physics: PhysicsProps = PhysicsProps()
)

data class CameraProps(
    val posX: Float = 0.0f,
    val posY: Float = 2.0f,
    val posZ: Float = 6.0f,
    val fovDeg: Float = 60.0f
)

data class SceneNode(
    val id: Int,
    val name: String,
    val kind: NodeKind,
    val visible: Boolean = true,
    val locked: Boolean = false,
    val iconKey: String = "",
    val environment: EnvironmentProps? = null,
    val sunLight: SunLightProps? = null,
    val pointLight: PointLightProps? = null,
    val spotLight: SpotLightProps? = null,
    val mesh: MeshProps? = null,
    val camera: CameraProps? = null
)

data class TimeOfDayStatus(
    val phaseLabel: String,
    val celestialLabel: String,
    val isDaytime: Boolean,
    val formattedClock: String
)

fun evaluateTimeOfDay(hours: Float): TimeOfDayStatus {
    val wrapped = ((hours % 24f) + 24f) % 24f
    val wholeHour = floor(wrapped).toInt()
    val minutes = floor((wrapped - wholeHour) * 60f).toInt().coerceIn(0, 59)
    val clock = "%02d:%02d".format(wholeHour, minutes)
    return when {
        wrapped in 6.5f..16.75f -> TimeOfDayStatus("Day", "Sun", true, clock)
        wrapped in 16.75f..19.5f -> TimeOfDayStatus("Sunset", "Sun", true, clock)
        wrapped in 5.0f..6.5f -> TimeOfDayStatus("Dawn", "Sun", true, clock)
        else -> TimeOfDayStatus("Night", "Moon", false, clock)
    }
}

val DefaultBbScript = """
fn on_update(dt: f64) -> f64 {
    bite speed: f64 = 45.0
    bite mut spin: f64 = 0.0
    repeat 2 times {
        spin = spin + speed * dt
    }
    return spin
}
""".trimIndent()

@Stable
class EditorStateHolder {
    private var nextNodeId = 1

    val nodes = mutableStateListOf<SceneNode>()
    val consoleLogs = mutableStateListOf<String>()

    var activeProject by mutableStateOf<BbeProject?>(null)
    var sceneName by mutableStateOf("main.scene")
    var selectedNodeId by mutableIntStateOf(-1)
    var transformMode by mutableStateOf(TransformMode.Translate)
    var snapEnabled by mutableStateOf(false)
    var showGrid by mutableStateOf(true)
    var viewportProjection by mutableStateOf("Persp")
    var viewportShading by mutableStateOf("Shaded")
    var is2DMode by mutableStateOf(false)
    var rightPanelTab by mutableStateOf(RightPanelTab.Environment)
    var hierarchyFilter by mutableStateOf("")
    var worldEnvironment by mutableStateOf(EnvironmentProps())
    var worldSun by mutableStateOf(SunLightProps())
    var postProcess by mutableStateOf(PostProcessSettings())

    var isPlaying by mutableStateOf(false)
    var isPaused by mutableStateOf(false)
    var isScriptDrawerOpen by mutableStateOf(false)
    var isConsoleOpen by mutableStateOf(false)
    var isAssetsDrawerOpen by mutableStateOf(false)
    var isExportDialogOpen by mutableStateOf(false)
    var isSettingsDialogOpen by mutableStateOf(false)
    var isIconCatalogOpen by mutableStateOf(false)
    var useDynamicMaterialYou by mutableStateOf(true)

    var scriptSource by mutableStateOf(DefaultBbScript)
    var scriptOutput by mutableStateOf("Ready")
    var scriptStatusOk by mutableStateOf(true)
    var scriptRevision by mutableIntStateOf(1)
    var playtestStatus by mutableStateOf("Stopped")
    var exportStatus by mutableStateOf("")

    var fps by mutableFloatStateOf(60f)
    var cameraYaw by mutableFloatStateOf(0.75f)
    var cameraPitch by mutableFloatStateOf(0.45f)
    var backendLabel by mutableStateOf("Vulkan")
    var surfaceGeneration by mutableIntStateOf(0)

    var isDirty by mutableStateOf(false)
    var saveBannerText by mutableStateOf("")

    val selectedNode: SceneNode?
        get() = nodes.firstOrNull { it.id == selectedNodeId }

    val environmentNode: SceneNode?
        get() = nodes.firstOrNull { it.kind == NodeKind.Environment }

    val environmentProps: EnvironmentProps
        get() = environmentNode?.environment ?: worldEnvironment

    val activeSunProps: SunLightProps
        get() {
            val sunNode = nodes.firstOrNull { it.kind == NodeKind.SunLight }
            if (sunNode != null) {
                val props = sunNode.sunLight ?: SunLightProps()
                return props.copy(enabled = sunNode.visible && props.enabled)
            }
            return worldSun
        }

    fun markDirty() {
        isDirty = true
        saveBannerText = ""
    }

    fun log(message: String) {
        consoleLogs.add(message)
        if (consoleLogs.size > 80) {
            consoleLogs.removeAt(0)
        }
    }

    fun resetToEmptyScene(project: BbeProject?) {
        activeProject = project
        sceneName = "main.scene"
        nodes.clear()
        nextNodeId = 1
        selectedNodeId = -1
        transformMode = TransformMode.Translate
        rightPanelTab = RightPanelTab.Environment
        worldEnvironment = EnvironmentProps()
        worldSun = SunLightProps()
        postProcess = PostProcessSettings()
        scriptSource = DefaultBbScript
        scriptRevision = 1
        scriptStatusOk = true
        scriptOutput = "Ready"
        isPlaying = false
        isPaused = false
        playtestStatus = "Stopped"
        isDirty = false
        saveBannerText = ""
        surfaceGeneration++
        log("Opened empty scene for ${project?.name ?: "Untitled"}")
    }

    fun loadProjectData(project: BbeProject, data: SavedSceneData) {
        activeProject = project
        sceneName = data.sceneName
        nodes.clear()
        nodes.addAll(data.nodes)
        nextNodeId = (data.nodes.maxOfOrNull { it.id } ?: 0) + 1
        selectedNodeId = data.nodes.firstOrNull()?.id ?: -1
        rightPanelTab = if (selectedNodeId >= 0) RightPanelTab.Inspector else RightPanelTab.Environment
        worldEnvironment = data.worldEnvironment
        worldSun = data.worldSun
        postProcess = data.postProcess
        showGrid = data.showGrid
        scriptSource = data.scriptSource.ifBlank { DefaultBbScript }
        scriptRevision = 1
        scriptStatusOk = true
        isPlaying = false
        isPaused = false
        playtestStatus = "Stopped"
        isDirty = false
        saveBannerText = "Loaded"
        surfaceGeneration++
        log("Loaded project '${project.name}' (${data.nodes.size} nodes)")
    }

    fun selectNode(id: Int) {
        selectedNodeId = id
        val node = nodes.firstOrNull { it.id == id }
        if (node != null) {
            rightPanelTab = if (node.kind == NodeKind.Environment) {
                RightPanelTab.Environment
            } else {
                RightPanelTab.Inspector
            }
        }
    }

    fun toggleVisibility(id: Int) {
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(visible = !cur.visible)
            markDirty()
        }
    }

    fun toggleLock(id: Int) {
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(locked = !cur.locked)
            markDirty()
        }
    }

    fun renameNode(id: Int, newName: String) {
        val trimmed = newName.trim()
        if (trimmed.isEmpty()) return
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx >= 0) {
            nodes[idx] = nodes[idx].copy(name = trimmed)
            markDirty()
        }
    }

    fun addNode(kind: NodeKind) {
        if (kind == NodeKind.Environment && nodes.any { it.kind == NodeKind.Environment }) {
            selectedNodeId = nodes.first { it.kind == NodeKind.Environment }.id
            rightPanelTab = RightPanelTab.Environment
            return
        }
        val count = nodes.count { it.kind == kind }
        val baseName = if (count == 0) kind.displayLabel else "${kind.displayLabel} ${count + 1}"
        val id = nextNodeId++
        val offset = (count * 1.4f) % 4.2f
        val newNode = when (kind) {
            NodeKind.Environment -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                environment = worldEnvironment
            )
            NodeKind.SunLight -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                sunLight = worldSun
            )
            NodeKind.PointLight -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                pointLight = PointLightProps(posX = offset, posY = 2.4f, posZ = 0f)
            )
            NodeKind.SpotLight -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                spotLight = SpotLightProps(posX = -offset, posY = 3.2f, posZ = 2f)
            )
            NodeKind.Camera -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                camera = CameraProps()
            )
            NodeKind.Cube -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = offset, posY = 0.5f, posZ = 0f)
            )
            NodeKind.Sphere -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = offset, posY = 0.6f, posZ = 0f, colorR = 0.55f, colorG = 0.74f, colorB = 0.94f)
            )
            NodeKind.Plane -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = 0f, posY = 0.02f, posZ = 0f, scaleX = 6f, scaleY = 1f, scaleZ = 6f, colorR = 0.32f, colorG = 0.35f, colorB = 0.40f, roughness = 0.85f)
            )
            NodeKind.Empty -> SceneNode(
                id = id,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = 0f, posY = 0f, posZ = 0f)
            )
        }
        nodes.add(newNode)
        selectedNodeId = id
        rightPanelTab = if (kind == NodeKind.Environment) RightPanelTab.Environment else RightPanelTab.Inspector
        markDirty()
        log("Added ${newNode.name}")
    }

    fun removeNode(id: Int) {
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx < 0) return
        val removed = nodes.removeAt(idx)
        if (selectedNodeId == id) {
            selectedNodeId = nodes.firstOrNull()?.id ?: -1
            if (selectedNodeId < 0) {
                rightPanelTab = RightPanelTab.Environment
            }
        }
        markDirty()
        log("Removed ${removed.name}")
    }

    fun updateEnvironment(transform: (EnvironmentProps) -> EnvironmentProps) {
        val updated = transform(environmentProps)
        worldEnvironment = updated
        val idx = nodes.indexOfFirst { it.kind == NodeKind.Environment }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(environment = updated)
        }
        markDirty()
    }

    fun updateWorldSun(transform: (SunLightProps) -> SunLightProps) {
        val updated = transform(activeSunProps)
        worldSun = updated
        val idx = nodes.indexOfFirst { it.kind == NodeKind.SunLight }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(sunLight = updated)
        }
        markDirty()
    }

    fun applySkyPreset(preset: SkyColorPreset) {
        updateEnvironment {
            it.copy(
                timeOfDayHours = preset.timeOfDay,
                turbidity = preset.turbidity,
                zenithColor = preset.zenith,
                horizonColor = preset.horizon,
                activePresetName = preset.name
            )
        }
    }

    fun updateSelectedSunLight(transform: (SunLightProps) -> SunLightProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.SunLight }
        if (idx >= 0) {
            val cur = nodes[idx]
            val updated = transform(cur.sunLight ?: SunLightProps())
            nodes[idx] = cur.copy(sunLight = updated)
            worldSun = updated
            markDirty()
        }
    }

    fun updateSelectedPointLight(transform: (PointLightProps) -> PointLightProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.PointLight }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(pointLight = transform(cur.pointLight ?: PointLightProps()))
            markDirty()
        }
    }

    fun updateSelectedSpotLight(transform: (SpotLightProps) -> SpotLightProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.SpotLight }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(spotLight = transform(cur.spotLight ?: SpotLightProps()))
            markDirty()
        }
    }

    fun updateSelectedMesh(transform: (MeshProps) -> MeshProps) {
        val idx = nodes.indexOfFirst {
            it.id == selectedNodeId && (it.kind == NodeKind.Cube || it.kind == NodeKind.Sphere || it.kind == NodeKind.Plane || it.kind == NodeKind.Empty)
        }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(mesh = transform(cur.mesh ?: MeshProps()))
            markDirty()
        }
    }

    fun updateSelectedCamera(transform: (CameraProps) -> CameraProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.Camera }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(camera = transform(cur.camera ?: CameraProps()))
            markDirty()
        }
    }

    private fun maybeSnap(v: Float, step: Float): Float {
        return if (snapEnabled && step > 0f) round(v / step) * step else v
    }

    fun updateSelectedNodeTransform(
        px: Float,
        py: Float,
        pz: Float,
        rx: Float,
        ry: Float,
        rz: Float,
        sx: Float,
        sy: Float,
        sz: Float
    ) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId }
        if (idx < 0) return
        val cur = nodes[idx]
        if (cur.locked) return
        val spx = maybeSnap(px, 0.25f)
        val spy = maybeSnap(py, 0.25f)
        val spz = maybeSnap(pz, 0.25f)
        val srx = maybeSnap(rx, 15f)
        val sry = maybeSnap(ry, 15f)
        val srz = maybeSnap(rz, 15f)
        val ssx = maybeSnap(sx, 0.1f).coerceAtLeast(0.05f)
        val ssy = maybeSnap(sy, 0.1f).coerceAtLeast(0.05f)
        val ssz = maybeSnap(sz, 0.1f).coerceAtLeast(0.05f)
        when (cur.kind) {
            NodeKind.Cube, NodeKind.Sphere, NodeKind.Plane, NodeKind.Empty -> {
                val m = cur.mesh ?: MeshProps()
                nodes[idx] = cur.copy(
                    mesh = m.copy(
                        posX = spx, posY = spy, posZ = spz,
                        rotX = srx, rotY = sry, rotZ = srz,
                        scaleX = ssx, scaleY = ssy, scaleZ = ssz
                    )
                )
                markDirty()
            }
            NodeKind.PointLight -> {
                val l = cur.pointLight ?: PointLightProps()
                nodes[idx] = cur.copy(pointLight = l.copy(posX = spx, posY = spy, posZ = spz))
                markDirty()
            }
            NodeKind.SpotLight -> {
                val l = cur.spotLight ?: SpotLightProps()
                nodes[idx] = cur.copy(
                    spotLight = l.copy(
                        posX = spx, posY = spy, posZ = spz,
                        rotX = srx, rotY = sry, rotZ = srz
                    )
                )
                markDirty()
            }
            else -> Unit
        }
    }

    fun updatePostProcess(transform: (PostProcessSettings) -> PostProcessSettings) {
        postProcess = transform(postProcess)
        markDirty()
    }

    fun addPostProcessEffect(kind: PostProcessEffectKind) {
        if (postProcess.addedEffects.any { it.kind == kind }) return
        postProcess = postProcess.copy(
            addedEffects = postProcess.addedEffects + PostProcessEffectInstance(kind = kind)
        )
        markDirty()
        log("Enabled Post-FX: ${kind.displayLabel}")
    }

    fun removePostProcessEffect(kind: PostProcessEffectKind) {
        postProcess = postProcess.copy(
            addedEffects = postProcess.addedEffects.filterNot { it.kind == kind }
        )
        markDirty()
        log("Removed Post-FX: ${kind.displayLabel}")
    }

    fun updatePostProcessEffect(
        kind: PostProcessEffectKind,
        transform: (PostProcessEffectInstance) -> PostProcessEffectInstance
    ) {
        postProcess = postProcess.copy(
            addedEffects = postProcess.addedEffects.map {
                if (it.kind == kind) transform(it) else it
            }
        )
        markDirty()
    }

    fun updateScript(newSource: String) {
        scriptSource = newSource
        scriptRevision++
        markDirty()
    }

    fun recordScriptResult(result: String) {
        scriptOutput = result
        scriptStatusOk = !result.startsWith("ERR:")
        log("[.bb] $result")
    }

    fun updatePlayState(playing: Boolean, paused: Boolean, message: String) {
        isPlaying = playing
        isPaused = paused
        playtestStatus = message
        log("[Playtest] $message")
    }
}
