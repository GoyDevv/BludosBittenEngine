package com.bludosdev.bbe

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import kotlin.math.floor
import kotlin.math.round

enum class NodeKind(val displayLabel: String, val category: String) {
    Cube("Cube", "3D Mesh"),
    Sphere("Sphere", "3D Mesh"),
    Cylinder("Cylinder", "3D Mesh"),
    Capsule("Capsule", "3D Mesh"),
    Plane("Plane", "3D Mesh"),
    SunLight("SunLight", "Lighting"),
    PointLight("PointLight", "Lighting"),
    SpotLight("SpotLight", "Lighting"),
    Camera("Camera", "Camera"),
    AudioSource("AudioSource", "Audio"),
    TriggerZone("TriggerZone", "Physics"),
    Environment("Environment", "World"),
    Empty("Node3D", "Utility"),
    Sprite2D("Sprite2D", "2D"),
    Camera2D("Camera2D", "2D"),
    Tilemap2D("Tilemap2D", "2D"),
    ScreenGui("ScreenGUI", "UI"),
    UiPanel("Frame", "UI"),
    UiLabel("Label", "UI"),
    UiButton("Button", "UI"),
    UiProgressBar("ProgressBar", "UI"),
    UiJoystick("Joystick", "UI"),
    ParticleEmitter("ParticleEmitter", "FX")
}

enum class WorkspaceMode(val label: String) {
    Mode3D("3D"),
    Mode2D("2D"),
    ModeUI("UI")
}

enum class Shape2DStyle(val label: String) {
    Rect("Rect"),
    Circle("Circle"),
    Diamond("Diamond")
}

enum class UiAnchorPreset(val label: String, val normX: Float, val normY: Float) {
    TopLeft("Top-Left", 0f, 0f),
    TopCenter("Top-Center", 0.5f, 0f),
    TopRight("Top-Right", 1f, 0f),
    CenterLeft("Center-Left", 0f, 0.5f),
    Center("Center", 0.5f, 0.5f),
    CenterRight("Center-Right", 1f, 0.5f),
    BottomLeft("Bottom-Left", 0f, 1f),
    BottomCenter("Bottom-Center", 0.5f, 1f),
    BottomRight("Bottom-Right", 1f, 1f)
}

fun NodeKind.isMeshKind(): Boolean = when (this) {
    NodeKind.Cube, NodeKind.Sphere, NodeKind.Cylinder, NodeKind.Capsule, NodeKind.Plane, NodeKind.Empty -> true
    else -> false
}

fun NodeKind.is2DKind(): Boolean = when (this) {
    NodeKind.Sprite2D, NodeKind.Camera2D, NodeKind.Tilemap2D -> true
    else -> false
}

fun NodeKind.isUiKind(): Boolean = when (this) {
    NodeKind.ScreenGui, NodeKind.UiPanel, NodeKind.UiLabel, NodeKind.UiButton, NodeKind.UiProgressBar, NodeKind.UiJoystick -> true
    else -> false
}

enum class SkyMode(val displayLabel: String) {
    Atmospheric("Atmospheric"),
    Procedural("Procedural"),
    CustomTexture("Custom Texture")
}

enum class TonemappingMode(val displayLabel: String) {
    AgX("AgX"),
    ACES("ACES Filmic"),
    Reinhard("Reinhard"),
    Linear("Linear")
}

enum class TransformMode(val shortLabel: String, val nativeCode: Int) {
    Select("Select", 3),
    Translate("Move", 0),
    Rotate("Rotate", 1),
    Scale("Scale", 2)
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
    DepthOfField("Depth of Field", "lens_blur", "Focus Dist", 8.0f, 0.5f, 40f, "Aperture", 0.65f, 0.0f, 2.0f),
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

data class MaterialPreset(
    val name: String,
    val r: Float,
    val g: Float,
    val b: Float,
    val metallic: Float,
    val roughness: Float
)

val DefaultMaterialPresets = listOf(
    MaterialPreset("Matte", 0.78f, 0.80f, 0.84f, 0.0f, 0.85f),
    MaterialPreset("Plastic", 0.25f, 0.58f, 0.92f, 0.0f, 0.28f),
    MaterialPreset("Steel", 0.82f, 0.84f, 0.88f, 0.95f, 0.24f),
    MaterialPreset("Gold", 0.98f, 0.78f, 0.32f, 1.0f, 0.16f),
    MaterialPreset("Copper", 0.92f, 0.54f, 0.36f, 0.95f, 0.28f),
    MaterialPreset("Rubber", 0.14f, 0.15f, 0.18f, 0.0f, 0.92f)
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
    val rotX: Float = -12.0f,
    val rotY: Float = 0.0f,
    val rotZ: Float = 0.0f,
    val fovDeg: Float = 60.0f,
    val nearClip: Float = 0.1f,
    val farClip: Float = 250.0f,
    val isMainCamera: Boolean = true
)

data class AudioSourceProps(
    val posX: Float = 0.0f,
    val posY: Float = 1.0f,
    val posZ: Float = 0.0f,
    val clipName: String = "ambient_wind.ogg",
    val volume: Float = 0.85f,
    val pitch: Float = 1.0f,
    val spatialRange: Float = 16.0f,
    val loop: Boolean = true,
    val playOnStart: Boolean = true
)

data class TriggerZoneProps(
    val posX: Float = 0.0f,
    val posY: Float = 1.0f,
    val posZ: Float = 0.0f,
    val sizeX: Float = 2.0f,
    val sizeY: Float = 2.0f,
    val sizeZ: Float = 2.0f,
    val triggerTag: String = "Player",
    val oneShot: Boolean = false
)

data class Node2DProps(
    val posX: Float = 0.0f,
    val posY: Float = 0.0f,
    val rotDeg: Float = 0.0f,
    val width: Float = 96.0f,
    val height: Float = 96.0f,
    val colorR: Float = 0.35f,
    val colorG: Float = 0.68f,
    val colorB: Float = 0.98f,
    val opacity: Float = 1.0f,
    val shape: Shape2DStyle = Shape2DStyle.Rect,
    val zoom: Float = 1.0f,
    val bodyEnabled: Boolean = false,
    val isStatic: Boolean = false,
    val gravityScale: Float = 1.0f,
    val restitution: Float = 0.2f,
    val isTrigger: Boolean = false
)

data class Tilemap2DProps(
    val originX: Float = 0f,
    val originY: Float = 0f,
    val tileSize: Float = 48f,
    val collisionEnabled: Boolean = true,
    val colorHex: Long = 0xFF3E7B58L,
    val cells: List<Pair<Int, Int>> = listOf(
        -4 to 3, -3 to 3, -2 to 3, -1 to 3, 0 to 3, 1 to 3, 2 to 3, 3 to 3, 4 to 3
    )
)

data class ParticleEmitterProps(
    val posX: Float = 0f,
    val posY: Float = 0f,
    val posZ: Float = 0f,
    val rate: Float = 18f,
    val lifetime: Float = 1.2f,
    val speed: Float = 120f,
    val spreadDeg: Float = 360f,
    val size: Float = 8f,
    val gravity: Float = 140f,
    val startColorHex: Long = 0xFFFFB74DL,
    val endColorHex: Long = 0xFFE53935L,
    val emitting: Boolean = true
)

data class UiControlProps(
    val anchor: UiAnchorPreset = UiAnchorPreset.TopLeft,
    val offsetX: Float = 4.0f,
    val offsetY: Float = 4.0f,
    val width: Float = 22.0f,
    val height: Float = 10.0f,
    val text: String = "Label",
    val fontSizeSp: Float = 14.0f,
    val colorR: Float = 0.28f,
    val colorG: Float = 0.45f,
    val colorB: Float = 0.92f,
    val opacity: Float = 0.88f,
    val cornerRadius: Float = 8.0f,
    val progress: Float = 0.75f,
    val actionId: Int = 1
)

data class SceneNode(
    val id: Int,
    val parentId: Int? = null,
    val name: String,
    val kind: NodeKind,
    val visible: Boolean = true,
    val locked: Boolean = false,
    val tag: String = "Untagged",
    val layer: Int = 0,
    val scriptEnabled: Boolean = false,
    val scriptHookName: String = "on_repeat",
    val scriptSource: String = "",
    val iconKey: String = "",
    val environment: EnvironmentProps? = null,
    val sunLight: SunLightProps? = null,
    val pointLight: PointLightProps? = null,
    val spotLight: SpotLightProps? = null,
    val mesh: MeshProps? = null,
    val camera: CameraProps? = null,
    val audioSource: AudioSourceProps? = null,
    val triggerZone: TriggerZoneProps? = null,
    val node2d: Node2DProps? = null,
    val tilemap2D: Tilemap2DProps? = null,
    val uiControl: UiControlProps? = null,
    val particles: ParticleEmitterProps? = null
)

data class EditorUndoSnapshot(
    val nodes: List<SceneNode>,
    val selectedNodeId: Int,
    val worldEnvironment: EnvironmentProps,
    val worldSun: SunLightProps,
    val postProcess: PostProcessSettings,
    val scriptSource: String = DefaultBbScript,
    val workspaceMode: WorkspaceMode = WorkspaceMode.Mode3D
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
# BludosBitten Script
on once {
    set_pos(0, 0.0, 1.0, 0.0)
}

on repeat(dt) {
    bite speed = 45.0
    rotate(0, 0.0, speed * dt, 0.0)
}
""".trimIndent()

@Stable
class EditorStateHolder {
    private var nextNodeId = 1
    private val undoStack = mutableStateListOf<EditorUndoSnapshot>()
    private val redoStack = mutableStateListOf<EditorUndoSnapshot>()

    val nodes = mutableStateListOf<SceneNode>()
    val consoleLogs = mutableStateListOf<String>()

    var activeProject by mutableStateOf<BbeProject?>(null)
    var activeSceneName by mutableStateOf("main")
    val availableScenes = mutableStateListOf("main")
    var projectSettings by mutableStateOf(ProjectSettings())
    var showProjectSettingsDialog by mutableStateOf(false)
    var showProfilerOverlay by mutableStateOf(false)
    val fpsHistory = mutableStateListOf<Float>()
    var sceneName by mutableStateOf("main.scene")
    var selectedNodeId by mutableIntStateOf(-1)
    var transformMode by mutableStateOf(TransformMode.Translate)
    var snapEnabled by mutableStateOf(false)
    var showGrid by mutableStateOf(true)
    var viewportProjection by mutableStateOf("Persp")
    var viewportShading by mutableStateOf("Shaded")
    var workspaceMode by mutableStateOf(WorkspaceMode.Mode3D)
    val is2DMode: Boolean get() = workspaceMode == WorkspaceMode.Mode2D
    var leftDockMinimized by mutableStateOf(false)
    var rightDockMinimized by mutableStateOf(false)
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
    var editingScriptNodeId by mutableStateOf<Int?>(null)
    val liveUiValues = mutableStateMapOf<Int, Float>()
    val liveUiProgress = mutableStateMapOf<Int, Float>()
    val live2DTransforms = mutableStateMapOf<Int, Triple<Float, Float, Float>>()
    var particleBurstEvents by mutableStateOf<List<Pair<Int, Int>>>(emptyList())
    var liveNodeVisibility by mutableStateOf<Map<Int, Boolean>>(emptyMap())
    var playtestOriginSceneName by mutableStateOf<String?>(null)
    val availablePrefabs = mutableStateListOf<String>()
    var saveBannerText by mutableStateOf("")
    var tilemapEraseMode by mutableStateOf(false)

    val canUndo: Boolean
        get() = undoStack.isNotEmpty()

    val canRedo: Boolean
        get() = redoStack.isNotEmpty()

    val selectedNode: SceneNode?
        get() = nodes.firstOrNull { it.id == selectedNodeId }

    val environmentNode: SceneNode?
        get() = nodes.firstOrNull { it.kind == NodeKind.Environment }

    val screenGuiNode: SceneNode?
        get() = nodes.firstOrNull { it.kind == NodeKind.ScreenGui }

    init {
        ensureHierarchyRoots()
    }

    fun ensureHierarchyRoots() {
        var maxId = nodes.maxOfOrNull { it.id } ?: 0
        if (nextNodeId <= maxId) {
            nextNodeId = maxId + 1
        }
        var envIdx = nodes.indexOfFirst { it.kind == NodeKind.Environment }
        val envId = if (envIdx < 0) {
            val newId = nextNodeId++
            val envNode = SceneNode(
                id = newId,
                parentId = null,
                name = "Environment",
                kind = NodeKind.Environment,
                environment = worldEnvironment
            )
            nodes.add(0, envNode)
            newId
        } else {
            val cur = nodes[envIdx]
            if (cur.parentId != null) {
                nodes[envIdx] = cur.copy(parentId = null)
            }
            cur.id
        }

        val hasOrphanUi = nodes.any {
            it.kind.isUiKind() && it.kind != NodeKind.ScreenGui && it.parentId == null
        }
        var guiId = nodes.firstOrNull { it.kind == NodeKind.ScreenGui }?.id
        if (hasOrphanUi && guiId == null) {
            val newGuiId = nextNodeId++
            nodes.add(
                SceneNode(
                    id = newGuiId,
                    parentId = null,
                    name = "ScreenGUI",
                    kind = NodeKind.ScreenGui
                )
            )
            guiId = newGuiId
        }

        for (i in nodes.indices) {
            val n = nodes[i]
            if (n.kind == NodeKind.Environment || n.kind == NodeKind.ScreenGui) {
                if (n.parentId != null) {
                    nodes[i] = n.copy(parentId = null)
                }
            } else if (n.kind.isUiKind()) {
                if (n.parentId == null && guiId != null) {
                    nodes[i] = n.copy(parentId = guiId)
                }
            } else {
                if (n.parentId == null) {
                    nodes[i] = n.copy(parentId = envId)
                }
            }
        }

        if (selectedNodeId < 0 || nodes.none { it.id == selectedNodeId }) {
            selectedNodeId = envId
        }
    }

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

    fun effectiveNodeVisible(node: SceneNode): Boolean =
        if (isPlaying) (liveNodeVisibility[node.id] ?: node.visible) else node.visible

    fun recordFpsSample(sample: Float) {
        val clamped = sample.coerceIn(1f, 240f)
        fps = clamped
        fpsHistory.add(clamped)
        if (fpsHistory.size > 24) {
            fpsHistory.removeAt(0)
        }
    }

    private fun captureSnapshot(): EditorUndoSnapshot = EditorUndoSnapshot(
        nodes = nodes.toList(),
        selectedNodeId = selectedNodeId,
        worldEnvironment = worldEnvironment,
        worldSun = worldSun,
        postProcess = postProcess,
        scriptSource = scriptSource,
        workspaceMode = workspaceMode
    )

    fun pushUndoSnapshot() {
        undoStack.add(captureSnapshot())
        if (undoStack.size > 40) {
            undoStack.removeAt(0)
        }
        redoStack.clear()
    }

    fun undo() {
        if (undoStack.isEmpty()) return
        redoStack.add(captureSnapshot())
        if (redoStack.size > 40) {
            redoStack.removeAt(0)
        }
        val prev = undoStack.removeAt(undoStack.lastIndex)
        restoreSnapshot(prev)
        log("Undo")
    }

    fun redo() {
        if (redoStack.isEmpty()) return
        undoStack.add(captureSnapshot())
        if (undoStack.size > 40) {
            undoStack.removeAt(0)
        }
        val next = redoStack.removeAt(redoStack.lastIndex)
        restoreSnapshot(next)
        log("Redo")
    }

    private fun restoreSnapshot(snap: EditorUndoSnapshot) {
        nodes.clear()
        nodes.addAll(snap.nodes)
        selectedNodeId = snap.selectedNodeId
        worldEnvironment = snap.worldEnvironment
        worldSun = snap.worldSun
        postProcess = snap.postProcess
        scriptSource = snap.scriptSource
        workspaceMode = snap.workspaceMode
        ensureHierarchyRoots()
        scriptRevision++
        markDirty()
    }

    fun clearScene() {
        if (nodes.size <= 1 && nodes.any { it.kind == NodeKind.Environment }) return
        pushUndoSnapshot()
        nodes.clear()
        nextNodeId = 1
        selectedNodeId = -1
        ensureHierarchyRoots()
        markDirty()
        log("Cleared scene")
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
        projectSettings = project?.toProjectSettings() ?: ProjectSettings()
        activeSceneName = "main"
        sceneName = "main.scene"
        availableScenes.clear()
        availablePrefabs.clear()
        if (project != null) {
            availableScenes.addAll(ProjectStorage.listScenes(project))
            availablePrefabs.addAll(ProjectStorage.listPrefabs(project))
        } else {
            availableScenes.add("main")
        }
        nodes.clear()
        undoStack.clear()
        redoStack.clear()
        nextNodeId = 1
        selectedNodeId = -1
        transformMode = TransformMode.Translate
        worldEnvironment = EnvironmentProps()
        worldSun = SunLightProps()
        postProcess = PostProcessSettings()
        ensureHierarchyRoots()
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
        projectSettings = project.toProjectSettings()
        availablePrefabs.clear()
        availablePrefabs.addAll(ProjectStorage.listPrefabs(project))
        val cleanName = ProjectStorage.sanitizeSceneName(data.sceneName)
        applyLoadedScene(cleanName, data, ProjectStorage.listScenes(project))
        log("Loaded project '${project.name}' (${data.nodes.size} nodes)")
    }

    fun applyLoadedScene(sceneBaseName: String, data: SavedSceneData, scenes: List<String>, preservePlaytest: Boolean = false) {
        val clean = ProjectStorage.sanitizeSceneName(sceneBaseName)
        activeSceneName = clean
        sceneName = "$clean.scene"
        availableScenes.clear()
        availableScenes.addAll(scenes)
        if (clean !in availableScenes) {
            availableScenes.add(clean)
        }
        nodes.clear()
        nodes.addAll(data.nodes)
        undoStack.clear()
        redoStack.clear()
        clearPlaytestLiveOverrides()
        nextNodeId = (data.nodes.maxOfOrNull { it.id } ?: 0) + 1
        worldEnvironment = data.worldEnvironment
        worldSun = data.worldSun
        postProcess = data.postProcess
        selectedNodeId = data.nodes.firstOrNull()?.id ?: -1
        ensureHierarchyRoots()
        showGrid = data.showGrid
        scriptSource = data.scriptSource.ifBlank { DefaultBbScript }
        scriptRevision++
        scriptStatusOk = true
        if (!preservePlaytest) {
            isPlaying = false
            isPaused = false
            playtestStatus = "Stopped"
        }
        isDirty = false
        saveBannerText = "Loaded"
        surfaceGeneration++
    }

    fun switchToNewEmptyScene(sceneBaseName: String) {
        val clean = ProjectStorage.sanitizeSceneName(sceneBaseName)
        activeSceneName = clean
        sceneName = "$clean.scene"
        if (clean !in availableScenes) {
            availableScenes.add(clean)
        }
        nodes.clear()
        undoStack.clear()
        redoStack.clear()
        clearPlaytestLiveOverrides()
        nextNodeId = 1
        selectedNodeId = -1
        worldEnvironment = EnvironmentProps()
        worldSun = SunLightProps()
        postProcess = PostProcessSettings()
        ensureHierarchyRoots()
        isPlaying = false
        isPaused = false
        playtestStatus = "Stopped"
        isDirty = false
        saveBannerText = ""
        surfaceGeneration++
        log("Created new scene '$clean.scene'")
    }

    fun selectNode(id: Int) {
        selectedNodeId = id
    }

    fun nodeWorldPosition(id: Int): Triple<Float, Float, Float>? {
        val node = nodes.firstOrNull { it.id == id } ?: return null
        return when {
            node.mesh != null -> Triple(node.mesh.posX, node.mesh.posY, node.mesh.posZ)
            node.pointLight != null -> Triple(node.pointLight.posX, node.pointLight.posY, node.pointLight.posZ)
            node.spotLight != null -> Triple(node.spotLight.posX, node.spotLight.posY, node.spotLight.posZ)
            node.camera != null -> Triple(node.camera.posX, node.camera.posY, node.camera.posZ)
            node.audioSource != null -> Triple(node.audioSource.posX, node.audioSource.posY, node.audioSource.posZ)
            node.triggerZone != null -> Triple(node.triggerZone.posX, node.triggerZone.posY, node.triggerZone.posZ)
            node.particles != null -> Triple(node.particles.posX, node.particles.posY, node.particles.posZ)
            else -> Triple(0f, 0.5f, 0f)
        }
    }

    fun toggleVisibility(id: Int) {
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx >= 0) {
            pushUndoSnapshot()
            val cur = nodes[idx]
            nodes[idx] = cur.copy(visible = !cur.visible)
            markDirty()
        }
    }

    fun toggleLock(id: Int) {
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx >= 0) {
            pushUndoSnapshot()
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
            pushUndoSnapshot()
            nodes[idx] = nodes[idx].copy(name = trimmed)
            markDirty()
        }
    }

    fun updateSelectedNodeMeta(transform: (SceneNode) -> SceneNode) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId }
        if (idx >= 0) {
            nodes[idx] = transform(nodes[idx])
            markDirty()
        }
    }

    fun addNode(kind: NodeKind, parentId: Int? = null, recordUndo: Boolean = true) {
        ensureHierarchyRoots()
        if (kind == NodeKind.Environment) {
            selectedNodeId = nodes.first { it.kind == NodeKind.Environment }.id
            return
        }
        if (recordUndo) {
            pushUndoSnapshot()
        }
        val resolvedParentId: Int? = when {
            kind == NodeKind.ScreenGui -> null
            kind.isUiKind() -> {
                val existingGui = nodes.firstOrNull { it.kind == NodeKind.ScreenGui }
                val guiRootId = if (existingGui != null) {
                    existingGui.id
                } else {
                    val newGuiId = nextNodeId++
                    nodes.add(
                        SceneNode(
                            id = newGuiId,
                            parentId = null,
                            name = "ScreenGUI",
                            kind = NodeKind.ScreenGui
                        )
                    )
                    newGuiId
                }
                when {
                    parentId != null -> parentId
                    selectedNode?.kind == NodeKind.ScreenGui || selectedNode?.kind == NodeKind.UiPanel -> selectedNode!!.id
                    else -> guiRootId
                }
            }
            else -> {
                parentId ?: nodes.first { it.kind == NodeKind.Environment }.id
            }
        }
        val count = nodes.count { it.kind == kind }
        val baseName = if (count == 0) kind.displayLabel else "${kind.displayLabel} ${count + 1}"
        val id = nextNodeId++
        val offset = (count * 1.4f) % 4.2f
        val newNode = when (kind) {
            NodeKind.Environment -> SceneNode(
                id = id,
                parentId = null,
                name = baseName,
                kind = kind,
                environment = worldEnvironment
            )
            NodeKind.ScreenGui -> SceneNode(
                id = id,
                parentId = null,
                name = baseName,
                kind = kind
            )
            NodeKind.SunLight -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                sunLight = worldSun
            )
            NodeKind.PointLight -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                pointLight = PointLightProps(posX = offset, posY = 2.4f, posZ = 0f)
            )
            NodeKind.SpotLight -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                spotLight = SpotLightProps(posX = -offset, posY = 3.2f, posZ = 2f)
            )
            NodeKind.Camera -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                camera = CameraProps()
            )
            NodeKind.Cube -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = offset, posY = 0.5f, posZ = 0f)
            )
            NodeKind.Sphere -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = offset, posY = 0.6f, posZ = 0f, colorR = 0.55f, colorG = 0.74f, colorB = 0.94f)
            )
            NodeKind.Cylinder -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = offset, posY = 0.5f, posZ = 0f, colorR = 0.88f, colorG = 0.72f, colorB = 0.45f)
            )
            NodeKind.Capsule -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = offset, posY = 0.7f, posZ = 0f, colorR = 0.56f, colorG = 0.84f, colorB = 0.66f)
            )
            NodeKind.Plane -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = 0f, posY = 0.02f, posZ = 0f, scaleX = 6f, scaleY = 1f, scaleZ = 6f, colorR = 0.32f, colorG = 0.35f, colorB = 0.40f, roughness = 0.85f)
            )
            NodeKind.AudioSource -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                audioSource = AudioSourceProps(posX = offset, posY = 1.0f, posZ = 0f)
            )
            NodeKind.TriggerZone -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                triggerZone = TriggerZoneProps(posX = offset, posY = 1.0f, posZ = 0f)
            )
            NodeKind.Empty -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                mesh = MeshProps(posX = 0f, posY = 0f, posZ = 0f)
            )
            NodeKind.Sprite2D -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                node2d = Node2DProps(posX = count * 36f, posY = 0f)
            )
            NodeKind.Camera2D -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                node2d = Node2DProps(posX = 0f, posY = 0f, width = 160f, height = 90f, zoom = 1.0f)
            )
            NodeKind.Tilemap2D -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                tilemap2D = Tilemap2DProps()
            )
            NodeKind.UiPanel -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                uiControl = UiControlProps(
                    anchor = UiAnchorPreset.TopLeft,
                    offsetX = 4f,
                    offsetY = 4f,
                    width = 28f,
                    height = 22f,
                    colorR = 0.12f,
                    colorG = 0.15f,
                    colorB = 0.22f,
                    opacity = 0.82f
                )
            )
            NodeKind.UiLabel -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                uiControl = UiControlProps(
                    anchor = UiAnchorPreset.TopLeft,
                    offsetX = 5f,
                    offsetY = 5f,
                    width = 24f,
                    height = 9f,
                    text = "Score: 0",
                    fontSizeSp = 15f,
                    colorR = 0.95f,
                    colorG = 0.97f,
                    colorB = 1.0f,
                    opacity = 1.0f
                )
            )
            NodeKind.UiButton -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                uiControl = UiControlProps(
                    anchor = UiAnchorPreset.BottomRight,
                    offsetX = -5f,
                    offsetY = -6f,
                    width = 16f,
                    height = 12f,
                    text = "Jump",
                    fontSizeSp = 14f,
                    colorR = 0.35f,
                    colorG = 0.48f,
                    colorB = 0.96f,
                    opacity = 0.85f,
                    cornerRadius = 10f,
                    actionId = (count + 1).coerceIn(1, 32)
                )
            )
            NodeKind.UiProgressBar -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                uiControl = UiControlProps(
                    anchor = UiAnchorPreset.TopCenter,
                    offsetX = 0f,
                    offsetY = 5f,
                    width = 28f,
                    height = 6f,
                    colorR = 0.25f,
                    colorG = 0.84f,
                    colorB = 0.48f,
                    opacity = 0.92f,
                    cornerRadius = 9f,
                    progress = 0.8f
                )
            )
            NodeKind.UiJoystick -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                uiControl = UiControlProps(
                    anchor = UiAnchorPreset.BottomLeft,
                    offsetX = 6f,
                    offsetY = -6f,
                    width = 15f,
                    height = 26f,
                    colorR = 0.65f,
                    colorG = 0.74f,
                    colorB = 0.95f,
                    opacity = 0.62f
                )
            )
            NodeKind.ParticleEmitter -> SceneNode(
                id = id,
                parentId = resolvedParentId,
                name = baseName,
                kind = kind,
                particles = ParticleEmitterProps()
            )
        }
        nodes.add(newNode)
        selectedNodeId = id
        if (kind.isUiKind()) {
            workspaceMode = WorkspaceMode.ModeUI
        } else if (kind.is2DKind()) {
            workspaceMode = WorkspaceMode.Mode2D
        }
        markDirty()
        log("Added ${newNode.name}")
    }

    fun duplicateNode(id: Int): SceneNode? {
        val src = nodes.firstOrNull { it.id == id } ?: return null
        if (src.kind == NodeKind.Environment) return null
        pushUndoSnapshot()
        val newId = nextNodeId++
        val clone = src.copy(
            id = newId,
            name = "${src.name} Copy",
            mesh = src.mesh?.copy(posX = src.mesh.posX + 0.5f),
            pointLight = src.pointLight?.copy(posX = src.pointLight.posX + 0.5f),
            spotLight = src.spotLight?.copy(posX = src.spotLight.posX + 0.5f),
            camera = src.camera?.copy(posX = src.camera.posX + 0.5f),
            audioSource = src.audioSource?.copy(posX = src.audioSource.posX + 0.5f),
            triggerZone = src.triggerZone?.copy(posX = src.triggerZone.posX + 0.5f),
            node2d = src.node2d?.copy(posX = src.node2d.posX + 24f, posY = src.node2d.posY + 24f),
            tilemap2D = src.tilemap2D?.copy(originX = src.tilemap2D.originX + 24f, originY = src.tilemap2D.originY + 24f),
            uiControl = src.uiControl?.copy(offsetX = src.uiControl.offsetX + 3f, offsetY = src.uiControl.offsetY + 3f),
            particles = src.particles?.copy(posX = src.particles.posX + 0.5f)
        )
        nodes.add(clone)
        selectedNodeId = newId
        markDirty()
        log("Duplicated ${src.name}")
        return clone
    }

    fun spawnPrefabNode(templateNode: SceneNode): SceneNode {
        ensureHierarchyRoots()
        pushUndoSnapshot()
        val targetParentId = when {
            templateNode.kind == NodeKind.Environment || templateNode.kind == NodeKind.ScreenGui -> null
            templateNode.kind.isUiKind() -> {
                val existingGui = nodes.firstOrNull { it.kind == NodeKind.ScreenGui }
                if (existingGui != null) {
                    existingGui.id
                } else {
                    val newGuiId = nextNodeId++
                    nodes.add(SceneNode(id = newGuiId, parentId = null, name = "ScreenGUI", kind = NodeKind.ScreenGui))
                    newGuiId
                }
            }
            else -> nodes.firstOrNull { it.kind == NodeKind.Environment }?.id
        }
        val newId = nextNodeId++
        val spawned = templateNode.copy(
            id = newId,
            parentId = targetParentId
        )
        nodes.add(spawned)
        selectedNodeId = newId
        markDirty()
        log("Spawned prefab ${templateNode.name}")
        return spawned
    }

    fun moveNodeUp(id: Int) {
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx <= 0) return
        pushUndoSnapshot()
        val item = nodes.removeAt(idx)
        nodes.add(idx - 1, item)
        markDirty()
    }

    fun moveNodeDown(id: Int) {
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx < 0 || idx >= nodes.lastIndex) return
        pushUndoSnapshot()
        val item = nodes.removeAt(idx)
        nodes.add(idx + 1, item)
        markDirty()
    }

    fun reparentNode(id: Int, newParentId: Int?) {
        if (id == newParentId) return
        val idx = nodes.indexOfFirst { it.id == id }
        if (idx < 0) return
        var cursor = newParentId
        while (cursor != null) {
            if (cursor == id) return
            cursor = nodes.firstOrNull { it.id == cursor }?.parentId
        }
        pushUndoSnapshot()
        nodes[idx] = nodes[idx].copy(parentId = newParentId)
        markDirty()
    }

    fun removeNode(id: Int) {
        val target = nodes.firstOrNull { it.id == id } ?: return
        if (target.kind == NodeKind.Environment) return
        pushUndoSnapshot()
        val toRemove = mutableSetOf(id)
        var grew = true
        while (grew) {
            grew = false
            for (n in nodes) {
                if (n.parentId in toRemove && n.id !in toRemove) {
                    toRemove.add(n.id)
                    grew = true
                }
            }
        }
        nodes.removeAll { it.id in toRemove }
        ensureHierarchyRoots()
        if (selectedNodeId in toRemove) {
            selectedNodeId = nodes.firstOrNull()?.id ?: -1
        }
        markDirty()
        log("Removed ${target.name}")
    }

    fun resetSelectedTransform() {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId }
        if (idx < 0) return
        val cur = nodes[idx]
        if (cur.locked) return
        pushUndoSnapshot()
        when {
            cur.mesh != null -> nodes[idx] = cur.copy(
                mesh = cur.mesh.copy(
                    posX = 0f, posY = 0.5f, posZ = 0f,
                    rotX = 0f, rotY = 0f, rotZ = 0f,
                    scaleX = 1f, scaleY = 1f, scaleZ = 1f
                )
            )
            cur.pointLight != null -> nodes[idx] = cur.copy(
                pointLight = cur.pointLight.copy(posX = 0f, posY = 2.5f, posZ = 0f)
            )
            cur.spotLight != null -> nodes[idx] = cur.copy(
                spotLight = cur.spotLight.copy(posX = 0f, posY = 3.5f, posZ = 2f, rotX = -35f, rotY = 0f, rotZ = 0f)
            )
            cur.camera != null -> nodes[idx] = cur.copy(
                camera = cur.camera.copy(posX = 0f, posY = 2f, posZ = 6f, rotX = -12f, rotY = 0f, rotZ = 0f)
            )
            cur.audioSource != null -> nodes[idx] = cur.copy(
                audioSource = cur.audioSource.copy(posX = 0f, posY = 1f, posZ = 0f)
            )
            cur.triggerZone != null -> nodes[idx] = cur.copy(
                triggerZone = cur.triggerZone.copy(posX = 0f, posY = 1f, posZ = 0f, sizeX = 2f, sizeY = 2f, sizeZ = 2f)
            )
            cur.particles != null -> nodes[idx] = cur.copy(
                particles = cur.particles.copy(posX = 0f, posY = 0f, posZ = 0f)
            )
        }
        markDirty()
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
        pushUndoSnapshot()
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
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind.isMeshKind() }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(mesh = transform(cur.mesh ?: MeshProps()))
            markDirty()
        }
    }

    fun updateNodeMaterialPreset(
        name: String,
        r: Float,
        g: Float,
        b: Float,
        metallic: Float,
        roughness: Float
    ) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind.isMeshKind() }
        if (idx < 0) return
        pushUndoSnapshot()
        val cur = nodes[idx]
        nodes[idx] = cur.copy(
            mesh = (cur.mesh ?: MeshProps()).copy(
                colorR = r,
                colorG = g,
                colorB = b,
                metallic = metallic,
                roughness = roughness
            )
        )
        markDirty()
        log("Applied material '$name'")
    }

    fun updateSelectedCamera(transform: (CameraProps) -> CameraProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.Camera }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(camera = transform(cur.camera ?: CameraProps()))
            markDirty()
        }
    }

    fun updateSelectedAudioSource(transform: (AudioSourceProps) -> AudioSourceProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.AudioSource }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(audioSource = transform(cur.audioSource ?: AudioSourceProps()))
            markDirty()
        }
    }

    fun updateSelectedTriggerZone(transform: (TriggerZoneProps) -> TriggerZoneProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.TriggerZone }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(triggerZone = transform(cur.triggerZone ?: TriggerZoneProps()))
            markDirty()
        }
    }

    fun updateSelectedNode2D(transform: (Node2DProps) -> Node2DProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && (it.kind == NodeKind.Sprite2D || it.kind == NodeKind.Camera2D) }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(node2d = transform(cur.node2d ?: Node2DProps()))
            markDirty()
        }
    }

    fun updateSelectedTilemap2D(transform: (Tilemap2DProps) -> Tilemap2DProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.Tilemap2D }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(tilemap2D = transform(cur.tilemap2D ?: Tilemap2DProps()))
            markDirty()
        }
    }

    fun toggleTilemapCell(nodeId: Long, col: Int, row: Int, erase: Boolean) {
        val idx = nodes.indexOfFirst { it.id.toLong() == nodeId && it.kind == NodeKind.Tilemap2D }
        if (idx < 0) return
        val cur = nodes[idx]
        if (cur.locked) return
        val tm = cur.tilemap2D ?: Tilemap2DProps()
        val cell = col to row
        val nextCells = if (erase) {
            if (cell !in tm.cells) return
            tm.cells.filterNot { it == cell }
        } else {
            if (cell in tm.cells) return
            tm.cells + cell
        }
        nodes[idx] = cur.copy(tilemap2D = tm.copy(cells = nextCells))
        markDirty()
    }

    fun clearTilemapCells(nodeId: Long) {
        val idx = nodes.indexOfFirst { it.id.toLong() == nodeId && it.kind == NodeKind.Tilemap2D }
        if (idx < 0) return
        val cur = nodes[idx]
        if (cur.locked) return
        val tm = cur.tilemap2D ?: Tilemap2DProps()
        if (tm.cells.isEmpty()) return
        pushUndoSnapshot()
        nodes[idx] = cur.copy(tilemap2D = tm.copy(cells = emptyList()))
        markDirty()
    }

    fun updateSelectedUiControl(transform: (UiControlProps) -> UiControlProps) {
        updateUiControlById(selectedNodeId, transform)
    }

    fun updateUiControlById(nodeId: Int, transform: (UiControlProps) -> UiControlProps) {
        val idx = nodes.indexOfFirst { it.id == nodeId && it.kind.isUiKind() && it.kind != NodeKind.ScreenGui }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(uiControl = transform(cur.uiControl ?: UiControlProps()))
            markDirty()
        }
    }

    fun updateSelectedParticles(transform: (ParticleEmitterProps) -> ParticleEmitterProps) {
        val idx = nodes.indexOfFirst { it.id == selectedNodeId && it.kind == NodeKind.ParticleEmitter }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(particles = transform(cur.particles ?: ParticleEmitterProps()))
            markDirty()
        }
    }

    fun queueParticleBursts(bursts: List<Pair<Int, Int>>) {
        if (bursts.isEmpty()) return
        particleBurstEvents = particleBurstEvents + bursts
    }

    fun consumeParticleBursts(): List<Pair<Int, Int>> {
        val current = particleBurstEvents
        if (current.isNotEmpty()) {
            particleBurstEvents = emptyList()
        }
        return current
    }

    fun updateNodeScriptSource(nodeId: Int, source: String) {
        val idx = nodes.indexOfFirst { it.id == nodeId }
        if (idx >= 0) {
            val cur = nodes[idx]
            nodes[idx] = cur.copy(scriptEnabled = source.isNotBlank(), scriptSource = source)
            scriptRevision++
            markDirty()
        }
    }

    fun clearPlaytestLiveOverrides() {
        liveUiValues.clear()
        liveUiProgress.clear()
        live2DTransforms.clear()
        particleBurstEvents = emptyList()
        liveNodeVisibility = emptyMap()
    }

    fun applyStarterTemplate(templateId: String) {
        pushUndoSnapshot()
        nodes.clear()
        nextNodeId = 1
        clearPlaytestLiveOverrides()
        ensureHierarchyRoots()
        when (templateId) {
            "3d_sandbox" -> {
                workspaceMode = WorkspaceMode.Mode3D
                addNode(kind = NodeKind.Environment, recordUndo = false)
                addNode(kind = NodeKind.SunLight, recordUndo = false)
                addNode(kind = NodeKind.Plane, recordUndo = false)
                addNode(kind = NodeKind.Cube, recordUndo = false)
                val cubeIdx = nodes.indexOfLast { it.kind == NodeKind.Cube }
                if (cubeIdx >= 0) {
                    val c = nodes[cubeIdx]
                    nodes[cubeIdx] = c.copy(
                        mesh = (c.mesh ?: MeshProps()).copy(
                            posY = 3.2f,
                            physics = PhysicsProps(bodyEnabled = true, isStatic = false, mass = 1.5f, restitution = 0.45f)
                        )
                    )
                }
                addNode(kind = NodeKind.Sphere, recordUndo = false)
                val sphIdx = nodes.indexOfLast { it.kind == NodeKind.Sphere }
                if (sphIdx >= 0) {
                    val sp = nodes[sphIdx]
                    nodes[sphIdx] = sp.copy(
                        mesh = (sp.mesh ?: MeshProps()).copy(
                            posX = 1.6f,
                            posY = 4.6f,
                            physics = PhysicsProps(bodyEnabled = true, isStatic = false, mass = 1.0f, restitution = 0.7f)
                        )
                    )
                }
                addNode(kind = NodeKind.Camera, recordUndo = false)
                scriptSource = """
                    # 3D Physics Sandbox
                    on once {
                        log(1.0)
                    }
                """.trimIndent()
                log("Loaded template: 3D Physics Sandbox")
            }
            "3d_player" -> {
                workspaceMode = WorkspaceMode.Mode3D
                addNode(kind = NodeKind.Environment, recordUndo = false)
                addNode(kind = NodeKind.SunLight, recordUndo = false)
                addNode(kind = NodeKind.Plane, recordUndo = false)
                addNode(kind = NodeKind.Cube, recordUndo = false)
                val playerId = nodes.last { it.kind == NodeKind.Cube }.id
                addNode(kind = NodeKind.TriggerZone, recordUndo = false)
                val tzIdx = nodes.indexOfLast { it.kind == NodeKind.TriggerZone }
                if (tzIdx >= 0) {
                    val tz = nodes[tzIdx]
                    nodes[tzIdx] = tz.copy(
                        triggerZone = (tz.triggerZone ?: TriggerZoneProps()).copy(posX = 2.5f, posY = 0.8f, posZ = 0f)
                    )
                }
                addNode(kind = NodeKind.AudioSource, recordUndo = false)
                addNode(kind = NodeKind.UiJoystick, recordUndo = false)
                addNode(kind = NodeKind.UiButton, recordUndo = false)
                addNode(kind = NodeKind.UiLabel, recordUndo = false)
                val lblId = nodes.last { it.kind == NodeKind.UiLabel }.id
                workspaceMode = WorkspaceMode.Mode3D
                scriptSource = """
                    # Playable 3D Starter
                    on once {
                        set_ui_value($lblId, 0.0)
                    }

                    on repeat(dt) {
                        move($playerId, input_x() * 4.5 * dt, 0.0, -input_y() * 4.5 * dt)
                        if is_pressed(1) > 0.0 {
                            rotate($playerId, 0.0, 180.0 * dt, 0.0)
                        }
                    }

                    on trigger(other) {
                        play_sound(1)
                        set_ui_value($lblId, 10.0)
                    }
                """.trimIndent()
                selectedNodeId = playerId
                log("Loaded template: 3D Playable Starter")
            }
            "2d_arcade" -> {
                addNode(kind = NodeKind.Sprite2D, recordUndo = false)
                val heroId = nodes.last { it.kind == NodeKind.Sprite2D }.id
                addNode(kind = NodeKind.Camera2D, recordUndo = false)
                addNode(kind = NodeKind.UiJoystick, recordUndo = false)
                addNode(kind = NodeKind.UiButton, recordUndo = false)
                workspaceMode = WorkspaceMode.Mode2D
                scriptSource = """
                    # 2D Arcade Starter
                    on repeat(dt) {
                        move($heroId, input_x() * 180.0 * dt, input_y() * 180.0 * dt, 0.0)
                        if is_pressed(1) > 0.0 {
                            rotate($heroId, 0.0, 0.0, 240.0 * dt)
                        }
                    }
                """.trimIndent()
                selectedNodeId = heroId
                log("Loaded template: 2D Arcade Starter")
            }
            "2d_platformer" -> {
                addNode(kind = NodeKind.Tilemap2D, recordUndo = false)
                val tmIdx = nodes.indexOfLast { it.kind == NodeKind.Tilemap2D }
                if (tmIdx >= 0) {
                    val tmNode = nodes[tmIdx]
                    val floorAndPlatforms = buildList {
                        for (c in -6..6) add(c to 3)
                        for (c in -4..-2) add(c to 1)
                        for (c in 2..4) add(c to 0)
                    }
                    nodes[tmIdx] = tmNode.copy(
                        name = "Level Tiles",
                        tilemap2D = Tilemap2DProps(
                            originX = 0f,
                            originY = 0f,
                            tileSize = 48f,
                            collisionEnabled = true,
                            colorHex = 0xFF3E7B58L,
                            cells = floorAndPlatforms
                        )
                    )
                }
                addNode(kind = NodeKind.Sprite2D, recordUndo = false)
                val heroIdx = nodes.indexOfLast { it.kind == NodeKind.Sprite2D }
                val heroId = nodes[heroIdx].id
                nodes[heroIdx] = nodes[heroIdx].copy(
                    name = "Hero",
                    node2d = Node2DProps(
                        posX = 0f,
                        posY = 0f,
                        width = 48f,
                        height = 48f,
                        colorR = 0.25f,
                        colorG = 0.78f,
                        colorB = 0.98f,
                        bodyEnabled = true,
                        isStatic = false,
                        gravityScale = 1.0f,
                        restitution = 0.1f,
                        isTrigger = false
                    )
                )
                addNode(kind = NodeKind.Camera2D, recordUndo = false)
                addNode(kind = NodeKind.UiJoystick, recordUndo = false)
                addNode(kind = NodeKind.UiButton, recordUndo = false)
                val btnIdx = nodes.indexOfLast { it.kind == NodeKind.UiButton }
                if (btnIdx >= 0) {
                    val btn = nodes[btnIdx]
                    nodes[btnIdx] = btn.copy(
                        name = "Jump Button",
                        uiControl = (btn.uiControl ?: UiControlProps()).copy(
                            text = "Jump",
                            actionId = 1
                        )
                    )
                }
                workspaceMode = WorkspaceMode.Mode2D
                scriptSource = """
                    # 2D Platformer Starter
                    bite jump_cd = 0.0

                    on repeat(dt) {
                        if jump_cd > 0.0 {
                            jump_cd -= dt
                        }
                        if input_x() > 0.1 {
                            set_velocity($heroId, input_x() * 220.0, 0.0, 0.0)
                        }
                        if input_x() < -0.1 {
                            set_velocity($heroId, input_x() * 220.0, 0.0, 0.0)
                        }
                        if is_pressed(1) > 0.0 {
                            if jump_cd <= 0.0 {
                                apply_impulse($heroId, 0.0, -420.0, 0.0)
                                jump_cd = 0.45
                            }
                        }
                    }
                """.trimIndent()
                selectedNodeId = heroId
                log("Loaded template: 2D Platformer")
            }
            "day_night" -> {
                workspaceMode = WorkspaceMode.Mode3D
                addNode(kind = NodeKind.Environment, recordUndo = false)
                addNode(kind = NodeKind.SunLight, recordUndo = false)
                addNode(kind = NodeKind.Cube, recordUndo = false)
                addNode(kind = NodeKind.Sphere, recordUndo = false)
                scriptSource = """
                    # Dynamic Day/Night Cycle
                    on once {
                        set_time(6.5)
                    }

                    on repeat(dt) {
                        rotate(0, 0.0, 35.0 * dt, 0.0)
                    }
                """.trimIndent()
                log("Loaded template: Day/Night Demo")
            }
        }
        markDirty()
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
        when {
            cur.kind.isMeshKind() -> {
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
            cur.kind == NodeKind.PointLight -> {
                val l = cur.pointLight ?: PointLightProps()
                nodes[idx] = cur.copy(pointLight = l.copy(posX = spx, posY = spy, posZ = spz))
                markDirty()
            }
            cur.kind == NodeKind.SpotLight -> {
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
        pushUndoSnapshot()
        postProcess = postProcess.copy(
            addedEffects = postProcess.addedEffects + PostProcessEffectInstance(kind = kind)
        )
        markDirty()
        log("Enabled Post-FX: ${kind.displayLabel}")
    }

    fun removePostProcessEffect(kind: PostProcessEffectKind) {
        pushUndoSnapshot()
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
