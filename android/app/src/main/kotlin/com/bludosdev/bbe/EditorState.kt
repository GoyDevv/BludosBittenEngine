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

enum class NodeKind(val displayLabel: String) {
    Environment("Environment"),
    SunLight("SunLight"),
    PointLight("PointLight"),
    SpotLight("SpotLight"),
    Camera("Camera"),
    Cube("Cube"),
    Sphere("Sphere")
}

enum class SkyMode(val displayLabel: String) {
    Atmospheric("Atmospheric"),
    Procedural("Procedural"),
    CustomTexture("Custom Texture")
}

enum class TransformMode(val shortLabel: String) {
    Translate("Move"),
    Rotate("Rotate"),
    Scale("Scale")
}

data class SkyColorPreset(
    val name: String,
    val swatch: Color,
    val zenith: Color,
    val horizon: Color,
    val timeOfDay: Float,
    val turbidity: Float
)

val DefaultSkyPresets = listOf(
    SkyColorPreset(
        name = "Clear Day",
        swatch = Color(0xFF4FC3F7),
        zenith = Color(0xFF1565C0),
        horizon = Color(0xFF90CAF9),
        timeOfDay = 11.5f,
        turbidity = 2.0f
    ),
    SkyColorPreset(
        name = "Golden Sunset",
        swatch = Color(0xFFFF8A65),
        zenith = Color(0xFF3949AB),
        horizon = Color(0xFFFF7043),
        timeOfDay = 18.25f,
        turbidity = 4.2f
    ),
    SkyColorPreset(
        name = "Blue Hour",
        swatch = Color(0xFF5C6BC0),
        zenith = Color(0xFF1A237E),
        horizon = Color(0xFF5C6BC0),
        timeOfDay = 19.75f,
        turbidity = 3.0f
    ),
    SkyColorPreset(
        name = "Midnight",
        swatch = Color(0xFF283593),
        zenith = Color(0xFF060B1E),
        horizon = Color(0xFF1A274A),
        timeOfDay = 23.0f,
        turbidity = 1.6f
    ),
    SkyColorPreset(
        name = "Overcast",
        swatch = Color(0xFF90A4AE),
        zenith = Color(0xFF546E7A),
        horizon = Color(0xFFB0BEC5),
        timeOfDay = 13.5f,
        turbidity = 6.8f
    )
)

data class EnvironmentProps(
    val skyMode: SkyMode = SkyMode.Atmospheric,
    val timeOfDayHours: Float = 11.5f,
    val turbidity: Float = 2.0f,
    val giIntensity: Float = 1.0f,
    val agxExposure: Float = 1.0f,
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

data class MeshProps(
    val posX: Float = 0.0f,
    val posY: Float = 0.0f,
    val posZ: Float = 0.0f,
    val rotX: Float = 0.0f,
    val rotY: Float = 0.0f,
    val rotZ: Float = 0.0f,
    val scaleX: Float = 1.0f,
    val scaleY: Float = 1.0f,
    val scaleZ: Float = 1.0f,
    val colorR: Float = 0.78f,
    val colorG: Float = 0.78f,
    val colorB: Float = 0.82f,
    val metallic: Float = 0.15f,
    val roughness: Float = 0.45f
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
fn update_patrol(stamina: i32, on_ground: bool, stunned: bool) -> f64 {
    bite min_stamina = 25
    bite can_boost = stamina >= min_stamina and (on_ground or stamina >= 50) and not stunned
    bite mut pos = Vec3(0.0, 1.0, 0.0)
    bite mut speed = 0.5
    if can_boost {
        speed = 1.25
    }
    bite step = Vec3(speed, 0.0, 0.25)
    repeat 4 times {
        pos = pos + step * 0.016
    }
    return vec3_dot(pos, Vec3(1.0, 0.0, 0.0))
}
""".trimIndent()

data class BbScriptCheck(
    val isValid: Boolean,
    val summary: String
)

fun inspectBbScript(source: String): BbScriptCheck {
    var braceDepth = 0
    var parenDepth = 0
    for (ch in source) {
        when (ch) {
            '{' -> braceDepth++
            '}' -> braceDepth--
            '(' -> parenDepth++
            ')' -> parenDepth--
        }
        if (braceDepth < 0 || parenDepth < 0) {
            return BbScriptCheck(false, "Unmatched delimiter")
        }
    }
    if (braceDepth != 0 || parenDepth != 0) {
        return BbScriptCheck(false, "Unclosed block or call")
    }
    val hasBite = Regex("\\bbite\\b").containsMatchIn(source)
    return if (hasBite) {
        BbScriptCheck(true, "Syntax OK")
    } else {
        BbScriptCheck(true, "Ready")
    }
}

@Stable
class EditorStateHolder {
    private var nextId = 4

    val nodes = mutableStateListOf(
        SceneNode(
            id = 1,
            name = "Environment",
            kind = NodeKind.Environment,
            visible = true,
            environment = EnvironmentProps()
        ),
        SceneNode(
            id = 2,
            name = "SunLight",
            kind = NodeKind.SunLight,
            visible = true,
            sunLight = SunLightProps()
        ),
        SceneNode(
            id = 3,
            name = "Cube",
            kind = NodeKind.Cube,
            visible = true,
            mesh = MeshProps()
        )
    )

    var selectedNodeId by mutableIntStateOf(1)
    var isPlaying by mutableStateOf(false)
    var playtestStatus by mutableStateOf("")
    var showExportDialog by mutableStateOf(false)
    var transformMode by mutableStateOf(TransformMode.Translate)
    var scriptDrawerOpen by mutableStateOf(false)
    var scriptText by mutableStateOf(DefaultBbScript)
    var scriptRevision by mutableIntStateOf(1)
    var liveFps by mutableIntStateOf(60)
    var frameTimeMs by mutableFloatStateOf(16.6f)
    var backendLabel by mutableStateOf("Vulkan")
    var showLeftPanel by mutableStateOf(true)
    var showRightPanel by mutableStateOf(true)
    var surfaceGeneration by mutableIntStateOf(0)

    val selectedNode: SceneNode?
        get() = nodes.firstOrNull { it.id == selectedNodeId }

    val environmentNode: SceneNode?
        get() = nodes.firstOrNull { it.kind == NodeKind.Environment }

    val environmentProps: EnvironmentProps
        get() = environmentNode?.environment ?: EnvironmentProps()

    fun selectNode(id: Int) {
        if (nodes.any { it.id == id }) {
            selectedNodeId = id
        }
    }

    fun selectEnvironment() {
        environmentNode?.let { selectedNodeId = it.id }
    }

    fun addNode(kind: NodeKind) {
        val count = nodes.count { it.kind == kind }
        val name = if (count == 0) kind.displayLabel else "${kind.displayLabel} ${count + 1}"
        val id = nextId++
        val node = when (kind) {
            NodeKind.Cube -> SceneNode(
                id = id,
                name = name,
                kind = kind,
                mesh = MeshProps(posX = count * 1.5f)
            )
            NodeKind.Sphere -> SceneNode(
                id = id,
                name = name,
                kind = kind,
                mesh = MeshProps(posX = -1.5f + count * 1.5f, posY = 0.5f, metallic = 0.6f, roughness = 0.25f)
            )
            NodeKind.PointLight -> SceneNode(
                id = id,
                name = name,
                kind = kind,
                pointLight = PointLightProps()
            )
            NodeKind.SpotLight -> SceneNode(
                id = id,
                name = name,
                kind = kind,
                spotLight = SpotLightProps()
            )
            NodeKind.Camera -> SceneNode(
                id = id,
                name = name,
                kind = kind,
                camera = CameraProps()
            )
            NodeKind.SunLight -> SceneNode(
                id = id,
                name = name,
                kind = kind,
                sunLight = SunLightProps()
            )
            NodeKind.Environment -> SceneNode(
                id = id,
                name = name,
                kind = kind,
                environment = EnvironmentProps()
            )
        }
        nodes.add(node)
        selectedNodeId = id
    }

    fun toggleVisibility(id: Int) {
        val index = nodes.indexOfFirst { it.id == id }
        if (index >= 0) {
            val current = nodes[index]
            nodes[index] = current.copy(visible = !current.visible)
        }
    }

    fun deleteNode(id: Int) {
        val index = nodes.indexOfFirst { it.id == id }
        if (index < 0) return
        if (nodes[index].kind == NodeKind.Environment) return
        nodes.removeAt(index)
        if (selectedNodeId == id) {
            selectedNodeId = nodes.firstOrNull()?.id ?: -1
        }
    }

    fun updateEnvironment(transform: (EnvironmentProps) -> EnvironmentProps) {
        val index = nodes.indexOfFirst { it.kind == NodeKind.Environment }
        if (index >= 0) {
            val current = nodes[index]
            val updated = transform(current.environment ?: EnvironmentProps())
            nodes[index] = current.copy(environment = updated)
        }
    }

    fun applySkyPreset(preset: SkyColorPreset) {
        updateEnvironment {
            it.copy(
                zenithColor = preset.zenith,
                horizonColor = preset.horizon,
                timeOfDayHours = preset.timeOfDay,
                turbidity = preset.turbidity,
                activePresetName = preset.name
            )
        }
    }

    fun updateSelectedSunLight(transform: (SunLightProps) -> SunLightProps) {
        val index = nodes.indexOfFirst { it.id == selectedNodeId }
        if (index >= 0) {
            val current = nodes[index]
            val props = current.sunLight ?: return
            nodes[index] = current.copy(sunLight = transform(props))
        }
    }

    fun updateSelectedPointLight(transform: (PointLightProps) -> PointLightProps) {
        val index = nodes.indexOfFirst { it.id == selectedNodeId }
        if (index >= 0) {
            val current = nodes[index]
            val props = current.pointLight ?: return
            nodes[index] = current.copy(pointLight = transform(props))
        }
    }

    fun updateSelectedSpotLight(transform: (SpotLightProps) -> SpotLightProps) {
        val index = nodes.indexOfFirst { it.id == selectedNodeId }
        if (index >= 0) {
            val current = nodes[index]
            val props = current.spotLight ?: return
            nodes[index] = current.copy(spotLight = transform(props))
        }
    }

    fun updateSelectedMesh(transform: (MeshProps) -> MeshProps) {
        val index = nodes.indexOfFirst { it.id == selectedNodeId }
        if (index >= 0) {
            val current = nodes[index]
            val props = current.mesh ?: return
            nodes[index] = current.copy(mesh = transform(props))
        }
    }

    fun updateSelectedCamera(transform: (CameraProps) -> CameraProps) {
        val index = nodes.indexOfFirst { it.id == selectedNodeId }
        if (index >= 0) {
            val current = nodes[index]
            val props = current.camera ?: return
            nodes[index] = current.copy(camera = transform(props))
        }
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
        val index = nodes.indexOfFirst { it.id == selectedNodeId }
        if (index < 0) return
        val current = nodes[index]
        when {
            current.mesh != null -> {
                nodes[index] = current.copy(
                    mesh = current.mesh.copy(
                        posX = px,
                        posY = py,
                        posZ = pz,
                        rotX = rx,
                        rotY = ry,
                        rotZ = rz,
                        scaleX = sx,
                        scaleY = sy,
                        scaleZ = sz
                    )
                )
            }
            current.pointLight != null -> {
                nodes[index] = current.copy(
                    pointLight = current.pointLight.copy(
                        posX = px,
                        posY = py,
                        posZ = pz
                    )
                )
            }
            current.spotLight != null -> {
                nodes[index] = current.copy(
                    spotLight = current.spotLight.copy(
                        posX = px,
                        posY = py,
                        posZ = pz,
                        rotX = rx,
                        rotY = ry,
                        rotZ = rz
                    )
                )
            }
            current.camera != null -> {
                nodes[index] = current.copy(
                    camera = current.camera.copy(
                        posX = px,
                        posY = py,
                        posZ = pz
                    )
                )
            }
        }
    }

    fun resetScript() {
        scriptText = DefaultBbScript
        scriptRevision++
    }

    fun applyScript() {
        scriptRevision++
    }
}
