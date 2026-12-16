package com.bludosdev.bbe

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.Settings
import androidx.compose.ui.graphics.Color
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

data class ProjectSettings(
    val appName: String = "MyBbeGame",
    val packageId: String = "com.bludosdev.mygame",
    val targetFps: Int = 60,
    val orientation: String = "Landscape",
    val rendererPreference: String = "Auto",
    val defaultScene: String = "main"
)

data class BbeProject(
    val id: String,
    val name: String,
    val description: String,
    val iconKey: String,
    val folderPath: String,
    val nodeCount: Int,
    val createdAt: Long,
    val updatedAt: Long,
    val packageId: String = "com.bludosdev.mygame",
    val targetFps: Int = 60,
    val orientation: String = "Landscape",
    val rendererPreference: String = "Auto",
    val defaultScene: String = "main"
) {
    fun toProjectSettings(): ProjectSettings = ProjectSettings(
        appName = name,
        packageId = packageId,
        targetFps = targetFps,
        orientation = orientation,
        rendererPreference = rendererPreference,
        defaultScene = defaultScene
    )
}

data class SavedSceneData(
    val sceneName: String,
    val showGrid: Boolean,
    val nodes: List<SceneNode>,
    val worldEnvironment: EnvironmentProps,
    val worldSun: SunLightProps,
    val postProcess: PostProcessSettings,
    val scriptSource: String
)

object ProjectStorage {
    private val illegalChars = Regex("[\\\\/:*?\"<>|]")

    fun hasAllFilesAccess(): Boolean {
        return Environment.isExternalStorageManager()
    }

    fun buildAllFilesPermissionIntent(context: Context): Intent {
        return try {
            Intent(
                Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                Uri.parse("package:${context.packageName}")
            )
        } catch (_: Throwable) {
            Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)
        }
    }

    fun projectsRootDir(context: Context): File {
        val publicDocs = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS)
        val target = File(publicDocs, "BBE/Projects")
        if (hasAllFilesAccess()) {
            if (!target.exists()) {
                target.mkdirs()
            }
            return target
        }
        val fallback = File(context.getExternalFilesDir(Environment.DIRECTORY_DOCUMENTS) ?: context.filesDir, "BBE/Projects")
        if (!fallback.exists()) {
            fallback.mkdirs()
        }
        return fallback
    }

    fun displayRootPath(): String = "Documents/BBE/Projects"

    fun validateProjectName(rawName: String, existingProjects: List<BbeProject>, ignoreId: String? = null): String? {
        val trimmed = rawName.trim()
        if (trimmed.isEmpty()) return "Project name is required."
        if (trimmed.length < 2) return "Use at least 2 characters."
        if (trimmed.length > 48) return "Keep project name under 48 characters."
        if (illegalChars.containsMatchIn(trimmed)) return "Avoid / \\ : * ? \" < > | characters."
        val duplicate = existingProjects.any {
            it.id != ignoreId && it.name.equals(trimmed, ignoreCase = true)
        }
        if (duplicate) return "A project with this name already exists."
        return null
    }

    fun sanitizeFolderName(name: String): String {
        val cleaned = name.trim().replace(illegalChars, "_").replace(Regex("\\s+"), "_")
        return cleaned.ifBlank { "BBE_Project" }
    }

    fun listProjects(context: Context): List<BbeProject> {
        val root = projectsRootDir(context)
        val dirs = root.listFiles()?.filter { it.isDirectory } ?: return emptyList()
        val result = mutableListOf<BbeProject>()
        for (dir in dirs) {
            val metaFile = File(dir, "project.json")
            if (!metaFile.exists()) continue
            runCatching {
                val obj = JSONObject(metaFile.readText(Charsets.UTF_8))
                result.add(
                    BbeProject(
                        id = obj.optString("id", dir.name),
                        name = obj.optString("name", dir.name),
                        description = obj.optString("description", ""),
                        iconKey = obj.optString("iconKey", "rocket"),
                        folderPath = dir.absolutePath,
                        nodeCount = obj.optInt("nodeCount", 0),
                        createdAt = obj.optLong("createdAt", dir.lastModified()),
                        updatedAt = obj.optLong("updatedAt", dir.lastModified()),
                        packageId = obj.optString("packageId", "com.bludosdev.mygame"),
                        targetFps = obj.optInt("targetFps", 60),
                        orientation = obj.optString("orientation", "Landscape"),
                        rendererPreference = obj.optString("rendererPreference", "Auto"),
                        defaultScene = obj.optString("defaultScene", "main")
                    )
                )
            }
        }
        return result.sortedByDescending { it.updatedAt }
    }

    fun createProject(
        context: Context,
        name: String,
        description: String,
        iconKey: String
    ): Result<BbeProject> = runCatching {
        val root = projectsRootDir(context)
        if (!root.exists()) root.mkdirs()
        val trimmedName = name.trim()
        val baseFolder = sanitizeFolderName(trimmedName)
        var projectDir = File(root, baseFolder)
        var suffix = 2
        while (projectDir.exists()) {
            projectDir = File(root, "${baseFolder}_$suffix")
            suffix++
        }
        val scenesDir = File(projectDir, "scenes")
        val scriptsDir = File(projectDir, "scripts")
        scenesDir.mkdirs()
        scriptsDir.mkdirs()

        val now = System.currentTimeMillis()
        val initialEnv = EnvironmentProps()
        val initialNodes = listOf(
            SceneNode(
                id = 1,
                parentId = null,
                name = "Environment",
                kind = NodeKind.Environment,
                environment = initialEnv
            )
        )
        val project = BbeProject(
            id = projectDir.name,
            name = trimmedName,
            description = description.trim(),
            iconKey = iconKey.ifBlank { "rocket" },
            folderPath = projectDir.absolutePath,
            nodeCount = initialNodes.size,
            createdAt = now,
            updatedAt = now
        )

        writeProjectMeta(projectDir, project)
        File(scenesDir, "main.scene.json").writeText(
            serializeScene(
                sceneName = "main.scene",
                showGrid = true,
                nodes = initialNodes,
                worldEnvironment = initialEnv,
                worldSun = SunLightProps(),
                postProcess = PostProcessSettings()
            ).toString(2),
            Charsets.UTF_8
        )
        File(scriptsDir, "main.bb").writeText(DefaultBbScript, Charsets.UTF_8)
        project
    }

    fun sanitizeSceneName(rawName: String): String {
        val stripped = rawName.trim().removeSuffix(".scene.json").removeSuffix(".scene")
        val cleaned = stripped.replace(Regex("[^A-Za-z0-9_-]"), "_").trim('_')
        return cleaned.ifBlank { "scene" }
    }

    fun listScenes(project: BbeProject): List<String> {
        val dir = File(project.folderPath)
        val scenesDir = File(dir, "scenes")
        val names = linkedSetOf<String>()
        val mainInScenes = File(scenesDir, "main.scene.json").exists()
        val mainInRoot = File(dir, "scene.json").exists()
        if (mainInScenes || mainInRoot) {
            names.add("main")
        }
        val files = scenesDir.listFiles()?.filter { it.isFile && it.name.endsWith(".scene.json") }.orEmpty()
        files.map { it.name.removeSuffix(".scene.json") }
            .filter { it.isNotBlank() }
            .sorted()
            .forEach { names.add(it) }
        if (names.isEmpty()) {
            names.add("main")
        }
        return names.toList()
    }

    fun saveNamedScene(project: BbeProject, sceneName: String, state: EditorStateHolder): Result<BbeProject> = runCatching {
        val dir = File(project.folderPath)
        val scenesDir = File(dir, "scenes")
        val scriptsDir = File(dir, "scripts")
        scenesDir.mkdirs()
        scriptsDir.mkdirs()

        val cleanName = sanitizeSceneName(sceneName)
        val settings = state.projectSettings
        val updated = project.copy(
            name = settings.appName.ifBlank { project.name },
            nodeCount = state.nodes.size,
            updatedAt = System.currentTimeMillis(),
            packageId = settings.packageId.ifBlank { project.packageId },
            targetFps = settings.targetFps,
            orientation = settings.orientation,
            rendererPreference = settings.rendererPreference,
            defaultScene = settings.defaultScene.ifBlank { "main" }
        )
        writeProjectMeta(dir, updated)
        val sceneJson = serializeScene(
            sceneName = "$cleanName.scene",
            showGrid = state.showGrid,
            nodes = state.nodes.toList(),
            worldEnvironment = state.environmentProps,
            worldSun = state.activeSunProps,
            postProcess = state.postProcess
        )
        val serialized = sceneJson.toString(2)
        File(scenesDir, "$cleanName.scene.json").writeText(serialized, Charsets.UTF_8)
        if (cleanName == "main") {
            File(dir, "scene.json").writeText(serialized, Charsets.UTF_8)
        }
        File(scriptsDir, "main.bb").writeText(state.scriptSource, Charsets.UTF_8)
        updated
    }

    fun loadNamedScene(
        project: BbeProject,
        sceneName: String,
        state: EditorStateHolder,
        preservePlaytest: Boolean = false
    ): Boolean {
        val dir = File(project.folderPath)
        val cleanName = sanitizeSceneName(sceneName)
        val primaryFile = File(dir, "scenes/$cleanName.scene.json")
        val fallbackRoot = File(dir, "scene.json")
        val sceneFile = when {
            primaryFile.exists() -> primaryFile
            cleanName == "main" && fallbackRoot.exists() -> fallbackRoot
            else -> return false
        }
        val scriptFile = File(dir, "scripts/main.bb")
        val script = if (scriptFile.exists()) scriptFile.readText(Charsets.UTF_8) else DefaultBbScript
        return runCatching {
            val data = deserializeScene(JSONObject(sceneFile.readText(Charsets.UTF_8)), script)
            state.applyLoadedScene(cleanName, data, listScenes(project), preservePlaytest)
            true
        }.getOrDefault(false)
    }

    fun deleteNamedScene(project: BbeProject, sceneName: String): Boolean {
        val cleanName = sanitizeSceneName(sceneName)
        if (cleanName == "main") return false
        val target = File(File(project.folderPath, "scenes"), "$cleanName.scene.json")
        return target.exists() && target.delete()
    }

    fun sanitizePrefabName(rawName: String): String {
        val stripped = rawName.trim().removeSuffix(".prefab.json").removeSuffix(".prefab")
        val cleaned = stripped.replace(Regex("[^A-Za-z0-9_-]"), "_").trim('_')
        return cleaned.ifBlank { "prefab" }
    }

    fun listPrefabs(project: BbeProject): List<String> {
        val prefabsDir = File(project.folderPath, "prefabs")
        if (!prefabsDir.exists() || !prefabsDir.isDirectory) return emptyList()
        return prefabsDir.listFiles()
            ?.filter { it.isFile && it.name.endsWith(".prefab.json") }
            ?.map { it.name.removeSuffix(".prefab.json") }
            ?.filter { it.isNotBlank() }
            ?.sorted()
            .orEmpty()
    }

    fun savePrefab(project: BbeProject, prefabName: String, node: SceneNode): String {
        val prefabsDir = File(project.folderPath, "prefabs")
        if (!prefabsDir.exists()) {
            prefabsDir.mkdirs()
        }
        val cleanName = sanitizePrefabName(prefabName)
        val payload = serializeNode(node.copy(parentId = null)).toString(2)
        File(prefabsDir, "$cleanName.prefab.json").writeText(payload, Charsets.UTF_8)
        return cleanName
    }

    fun loadPrefab(project: BbeProject, prefabName: String): SceneNode? {
        val cleanName = sanitizePrefabName(prefabName)
        val file = File(File(project.folderPath, "prefabs"), "$cleanName.prefab.json")
        if (!file.exists()) return null
        return runCatching {
            deserializeNode(JSONObject(file.readText(Charsets.UTF_8)), 1)
        }.getOrNull()
    }

    fun deletePrefab(project: BbeProject, prefabName: String): Boolean {
        val cleanName = sanitizePrefabName(prefabName)
        val target = File(File(project.folderPath, "prefabs"), "$cleanName.prefab.json")
        return target.exists() && target.delete()
    }

    fun saveProjectSettings(project: BbeProject, settings: ProjectSettings): Result<BbeProject> = runCatching {
        val dir = File(project.folderPath)
        if (!dir.exists()) dir.mkdirs()
        val updated = project.copy(
            name = settings.appName.trim().ifBlank { project.name },
            packageId = settings.packageId.trim().ifBlank { "com.bludosdev.mygame" },
            targetFps = settings.targetFps,
            orientation = settings.orientation,
            rendererPreference = settings.rendererPreference,
            defaultScene = sanitizeSceneName(settings.defaultScene),
            updatedAt = System.currentTimeMillis()
        )
        writeProjectMeta(dir, updated)
        updated
    }

    fun saveProject(project: BbeProject, state: EditorStateHolder): Result<BbeProject> {
        return saveNamedScene(project, state.activeSceneName, state)
    }

    fun loadProject(project: BbeProject): Result<SavedSceneData> = runCatching {
        val dir = File(project.folderPath)
        val defaultName = sanitizeSceneName(project.defaultScene.ifBlank { "main" })
        val defaultFile = File(dir, "scenes/$defaultName.scene.json")
        val mainFile = File(dir, "scenes/main.scene.json")
        val rootFile = File(dir, "scene.json")
        val sceneFile = when {
            defaultFile.exists() -> defaultFile
            mainFile.exists() -> mainFile
            else -> rootFile
        }
        val scriptFile = File(dir, "scripts/main.bb")
        val script = if (scriptFile.exists()) scriptFile.readText(Charsets.UTF_8) else DefaultBbScript
        if (!sceneFile.exists()) {
            return@runCatching SavedSceneData(
                sceneName = "main.scene",
                showGrid = true,
                nodes = emptyList(),
                worldEnvironment = EnvironmentProps(),
                worldSun = SunLightProps(),
                postProcess = PostProcessSettings(),
                scriptSource = script
            )
        }
        deserializeScene(JSONObject(sceneFile.readText(Charsets.UTF_8)), script)
    }

    fun renameProject(context: Context, project: BbeProject, newName: String): Result<BbeProject> = runCatching {
        val oldDir = File(project.folderPath)
        val root = projectsRootDir(context)
        val trimmed = newName.trim()
        val newFolderName = sanitizeFolderName(trimmed)
        val targetDir = File(root, newFolderName)
        val finalDir = if (oldDir.absolutePath != targetDir.absolutePath && !targetDir.exists() && oldDir.renameTo(targetDir)) {
            targetDir
        } else {
            oldDir
        }
        val updated = project.copy(
            id = finalDir.name,
            name = trimmed,
            folderPath = finalDir.absolutePath,
            updatedAt = System.currentTimeMillis()
        )
        writeProjectMeta(finalDir, updated)
        updated
    }

    fun duplicateProject(context: Context, project: BbeProject): Result<BbeProject> = runCatching {
        val srcDir = File(project.folderPath)
        val root = projectsRootDir(context)
        val copyName = "${project.name} Copy"
        val baseFolder = sanitizeFolderName(copyName)
        var dstDir = File(root, baseFolder)
        var suffix = 2
        while (dstDir.exists()) {
            dstDir = File(root, "${baseFolder}_$suffix")
            suffix++
        }
        srcDir.copyRecursively(dstDir, overwrite = true)
        val now = System.currentTimeMillis()
        val copied = project.copy(
            id = dstDir.name,
            name = copyName,
            folderPath = dstDir.absolutePath,
            createdAt = now,
            updatedAt = now
        )
        writeProjectMeta(dstDir, copied)
        copied
    }

    fun deleteProject(project: BbeProject): Result<Unit> = runCatching {
        File(project.folderPath).deleteRecursively()
    }

    fun listProjectFiles(project: BbeProject?): List<String> {
        if (project == null) return emptyList()
        val root = File(project.folderPath)
        if (!root.exists()) return emptyList()
        return root.walkTopDown()
            .filter { it.isFile }
            .map { it.relativeTo(root).path }
            .sorted()
            .toList()
    }

    fun formatTimestamp(epochMs: Long): String {
        val fmt = SimpleDateFormat("MMM dd, HH:mm", Locale.getDefault())
        return fmt.format(Date(epochMs))
    }

    private fun writeProjectMeta(dir: File, project: BbeProject) {
        val meta = JSONObject().apply {
            put("id", project.id)
            put("name", project.name)
            put("description", project.description)
            put("iconKey", project.iconKey)
            put("nodeCount", project.nodeCount)
            put("createdAt", project.createdAt)
            put("updatedAt", project.updatedAt)
            put("packageId", project.packageId)
            put("targetFps", project.targetFps)
            put("orientation", project.orientation)
            put("rendererPreference", project.rendererPreference)
            put("defaultScene", project.defaultScene)
            put("engineVersion", "0.1.0")
        }
        File(dir, "project.json").writeText(meta.toString(2), Charsets.UTF_8)
    }

    private fun serializeEnvironment(env: EnvironmentProps): JSONObject = JSONObject().apply {
        put("skyMode", env.skyMode.name)
        put("timeOfDayHours", env.timeOfDayHours.toDouble())
        put("turbidity", env.turbidity.toDouble())
        put("giIntensity", env.giIntensity.toDouble())
        put("agxExposure", env.agxExposure.toDouble())
        put("atmosphereDensity", env.atmosphereDensity.toDouble())
        put("sunAngleDeg", env.sunAngleDeg.toDouble())
        put("activePresetName", env.activePresetName)
    }

    private fun deserializeEnvironment(obj: JSONObject): EnvironmentProps = EnvironmentProps(
        skyMode = runCatching { SkyMode.valueOf(obj.optString("skyMode", "Atmospheric")) }.getOrDefault(SkyMode.Atmospheric),
        timeOfDayHours = obj.optDouble("timeOfDayHours", 11.5).toFloat(),
        turbidity = obj.optDouble("turbidity", 2.0).toFloat(),
        giIntensity = obj.optDouble("giIntensity", 1.0).toFloat(),
        agxExposure = obj.optDouble("agxExposure", 1.0).toFloat(),
        atmosphereDensity = obj.optDouble("atmosphereDensity", 0.45).toFloat(),
        sunAngleDeg = obj.optDouble("sunAngleDeg", 38.0).toFloat(),
        zenithColor = Color(0xFF1565C0),
        horizonColor = Color(0xFF90CAF9),
        activePresetName = obj.optString("activePresetName", "Clear Day")
    )

    private fun serializeSun(sun: SunLightProps): JSONObject = JSONObject().apply {
        put("enabled", sun.enabled)
        put("followSkyTime", sun.followSkyTime)
        put("castShadows", sun.castShadows)
        put("intensity", sun.intensity.toDouble())
        put("shadowDistance", sun.shadowDistance.toDouble())
    }

    private fun deserializeSun(obj: JSONObject): SunLightProps = SunLightProps(
        enabled = obj.optBoolean("enabled", true),
        followSkyTime = obj.optBoolean("followSkyTime", true),
        castShadows = obj.optBoolean("castShadows", true),
        intensity = obj.optDouble("intensity", 3.2).toFloat(),
        shadowDistance = obj.optDouble("shadowDistance", 80.0).toFloat()
    )

    private fun serializeScene(
        sceneName: String,
        showGrid: Boolean,
        nodes: List<SceneNode>,
        worldEnvironment: EnvironmentProps,
        worldSun: SunLightProps,
        postProcess: PostProcessSettings
    ): JSONObject {
        val root = JSONObject()
        root.put("sceneName", sceneName)
        root.put("showGrid", showGrid)
        root.put("worldEnvironment", serializeEnvironment(worldEnvironment))
        root.put("worldSun", serializeSun(worldSun))

        val ppObj = JSONObject().apply {
            put("tonemapping", postProcess.tonemapping.name)
            put("exposure", postProcess.exposure.toDouble())
            put("contrast", postProcess.contrast.toDouble())
            put("saturation", postProcess.saturation.toDouble())
            val fxArr = JSONArray()
            for (fx in postProcess.addedEffects) {
                fxArr.put(
                    JSONObject().apply {
                        put("kind", fx.kind.name)
                        put("enabled", fx.enabled)
                        put("primaryValue", fx.primaryValue.toDouble())
                        put("secondaryValue", fx.secondaryValue.toDouble())
                    }
                )
            }
            put("addedEffects", fxArr)
        }
        root.put("postProcess", ppObj)

        val nodesArr = JSONArray()
        for (node in nodes) {
            nodesArr.put(serializeNode(node))
        }
        root.put("nodes", nodesArr)
        return root
    }

    private fun serializeNode(node: SceneNode): JSONObject = JSONObject().apply {
            put("id", node.id)
            if (node.parentId != null) put("parentId", node.parentId)
            put("name", node.name)
            put("kind", node.kind.name)
            put("visible", node.visible)
            put("locked", node.locked)
            put("tag", node.tag)
            put("layer", node.layer)
            put("scriptEnabled", node.scriptEnabled)
            put("scriptHookName", node.scriptHookName)
            put("scriptSource", node.scriptSource)
            put("iconKey", node.iconKey)
            node.environment?.let { put("environment", serializeEnvironment(it)) }
            node.sunLight?.let { put("sunLight", serializeSun(it)) }
            node.pointLight?.let { pl ->
                put("pointLight", JSONObject().apply {
                    put("posX", pl.posX.toDouble())
                    put("posY", pl.posY.toDouble())
                    put("posZ", pl.posZ.toDouble())
                    put("colorR", pl.colorR.toDouble())
                    put("colorG", pl.colorG.toDouble())
                    put("colorB", pl.colorB.toDouble())
                    put("enabled", pl.enabled)
                    put("castShadows", pl.castShadows)
                    put("intensity", pl.intensity.toDouble())
                    put("range", pl.range.toDouble())
                })
            }
            node.spotLight?.let { sl ->
                put("spotLight", JSONObject().apply {
                    put("posX", sl.posX.toDouble())
                    put("posY", sl.posY.toDouble())
                    put("posZ", sl.posZ.toDouble())
                    put("rotX", sl.rotX.toDouble())
                    put("rotY", sl.rotY.toDouble())
                    put("rotZ", sl.rotZ.toDouble())
                    put("colorR", sl.colorR.toDouble())
                    put("colorG", sl.colorG.toDouble())
                    put("colorB", sl.colorB.toDouble())
                    put("enabled", sl.enabled)
                    put("castShadows", sl.castShadows)
                    put("intensity", sl.intensity.toDouble())
                    put("range", sl.range.toDouble())
                    put("coneAngleDeg", sl.coneAngleDeg.toDouble())
                })
            }
            node.mesh?.let { m ->
                put("mesh", JSONObject().apply {
                    put("posX", m.posX.toDouble())
                    put("posY", m.posY.toDouble())
                    put("posZ", m.posZ.toDouble())
                    put("rotX", m.rotX.toDouble())
                    put("rotY", m.rotY.toDouble())
                    put("rotZ", m.rotZ.toDouble())
                    put("scaleX", m.scaleX.toDouble())
                    put("scaleY", m.scaleY.toDouble())
                    put("scaleZ", m.scaleZ.toDouble())
                    put("colorR", m.colorR.toDouble())
                    put("colorG", m.colorG.toDouble())
                    put("colorB", m.colorB.toDouble())
                    put("metallic", m.metallic.toDouble())
                    put("roughness", m.roughness.toDouble())
                    put("bodyEnabled", m.physics.bodyEnabled)
                    put("isStatic", m.physics.isStatic)
                    put("mass", m.physics.mass.toDouble())
                    put("restitution", m.physics.restitution.toDouble())
                    put("gravityScale", m.physics.gravityScale.toDouble())
                })
            }
            node.camera?.let { c ->
                put("camera", JSONObject().apply {
                    put("posX", c.posX.toDouble())
                    put("posY", c.posY.toDouble())
                    put("posZ", c.posZ.toDouble())
                    put("rotX", c.rotX.toDouble())
                    put("rotY", c.rotY.toDouble())
                    put("rotZ", c.rotZ.toDouble())
                    put("fovDeg", c.fovDeg.toDouble())
                    put("nearClip", c.nearClip.toDouble())
                    put("farClip", c.farClip.toDouble())
                    put("isMainCamera", c.isMainCamera)
                })
            }
            node.audioSource?.let { a ->
                put("audioSource", JSONObject().apply {
                    put("posX", a.posX.toDouble())
                    put("posY", a.posY.toDouble())
                    put("posZ", a.posZ.toDouble())
                    put("clipName", a.clipName)
                    put("volume", a.volume.toDouble())
                    put("pitch", a.pitch.toDouble())
                    put("spatialRange", a.spatialRange.toDouble())
                    put("loop", a.loop)
                    put("playOnStart", a.playOnStart)
                })
            }
            node.triggerZone?.let { t ->
                put("triggerZone", JSONObject().apply {
                    put("posX", t.posX.toDouble())
                    put("posY", t.posY.toDouble())
                    put("posZ", t.posZ.toDouble())
                    put("sizeX", t.sizeX.toDouble())
                    put("sizeY", t.sizeY.toDouble())
                    put("sizeZ", t.sizeZ.toDouble())
                    put("triggerTag", t.triggerTag)
                    put("oneShot", t.oneShot)
                })
            }
            node.node2d?.let { n2 ->
                put("node2d", JSONObject().apply {
                    put("posX", n2.posX.toDouble())
                    put("posY", n2.posY.toDouble())
                    put("rotDeg", n2.rotDeg.toDouble())
                    put("width", n2.width.toDouble())
                    put("height", n2.height.toDouble())
                    put("colorR", n2.colorR.toDouble())
                    put("colorG", n2.colorG.toDouble())
                    put("colorB", n2.colorB.toDouble())
                    put("opacity", n2.opacity.toDouble())
                    put("shape", n2.shape.name)
                    put("zoom", n2.zoom.toDouble())
                    put("bodyEnabled", n2.bodyEnabled)
                    put("isStatic", n2.isStatic)
                    put("gravityScale", n2.gravityScale.toDouble())
                    put("restitution", n2.restitution.toDouble())
                    put("isTrigger", n2.isTrigger)
                })
            }
            node.tilemap2D?.let { tm ->
                put("tilemap2D", JSONObject().apply {
                    put("originX", tm.originX.toDouble())
                    put("originY", tm.originY.toDouble())
                    put("tileSize", tm.tileSize.toDouble())
                    put("collisionEnabled", tm.collisionEnabled)
                    put("colorHex", tm.colorHex)
                    val cellsArr = JSONArray()
                    for ((col, row) in tm.cells) {
                        cellsArr.put(JSONArray().apply {
                            put(col)
                            put(row)
                        })
                    }
                    put("cells", cellsArr)
                })
            }
            node.uiControl?.let { u ->
                put("uiControl", JSONObject().apply {
                    put("anchor", u.anchor.name)
                    put("offsetX", u.offsetX.toDouble())
                    put("offsetY", u.offsetY.toDouble())
                    put("width", u.width.toDouble())
                    put("height", u.height.toDouble())
                    put("text", u.text)
                    put("fontSizeSp", u.fontSizeSp.toDouble())
                    put("colorR", u.colorR.toDouble())
                    put("colorG", u.colorG.toDouble())
                    put("colorB", u.colorB.toDouble())
                    put("opacity", u.opacity.toDouble())
                    put("cornerRadius", u.cornerRadius.toDouble())
                    put("progress", u.progress.toDouble())
                    put("actionId", u.actionId)
                })
            }
            node.particles?.let { pt ->
                put("particles", JSONObject().apply {
                    put("posX", pt.posX.toDouble())
                    put("posY", pt.posY.toDouble())
                    put("posZ", pt.posZ.toDouble())
                    put("rate", pt.rate.toDouble())
                    put("lifetime", pt.lifetime.toDouble())
                    put("speed", pt.speed.toDouble())
                    put("spreadDeg", pt.spreadDeg.toDouble())
                    put("size", pt.size.toDouble())
                    put("gravity", pt.gravity.toDouble())
                    put("startColorHex", pt.startColorHex)
                    put("endColorHex", pt.endColorHex)
                    put("emitting", pt.emitting)
                })
            }
        }

    private fun deserializeScene(root: JSONObject, script: String): SavedSceneData {
        val sceneName = root.optString("sceneName", "main.scene")
        val showGrid = root.optBoolean("showGrid", true)
        val worldEnv = root.optJSONObject("worldEnvironment")?.let { deserializeEnvironment(it) } ?: EnvironmentProps()
        val worldSun = root.optJSONObject("worldSun")?.let { deserializeSun(it) } ?: SunLightProps()

        val ppObj = root.optJSONObject("postProcess")
        val postProcess = if (ppObj != null) {
            val tm = runCatching { TonemappingMode.valueOf(ppObj.optString("tonemapping", "AgX")) }
                .getOrDefault(TonemappingMode.AgX)
            val fxArr = ppObj.optJSONArray("addedEffects")
            val effects = mutableListOf<PostProcessEffectInstance>()
            if (fxArr != null) {
                for (i in 0 until fxArr.length()) {
                    val f = fxArr.optJSONObject(i) ?: continue
                    val kind = runCatching { PostProcessEffectKind.valueOf(f.optString("kind")) }.getOrNull() ?: continue
                    effects.add(
                        PostProcessEffectInstance(
                            kind = kind,
                            enabled = f.optBoolean("enabled", true),
                            primaryValue = f.optDouble("primaryValue", kind.primaryDefault.toDouble()).toFloat(),
                            secondaryValue = f.optDouble("secondaryValue", kind.secondaryDefault.toDouble()).toFloat()
                        )
                    )
                }
            }
            PostProcessSettings(
                tonemapping = tm,
                exposure = ppObj.optDouble("exposure", 1.0).toFloat(),
                contrast = ppObj.optDouble("contrast", 1.0).toFloat(),
                saturation = ppObj.optDouble("saturation", 1.0).toFloat(),
                addedEffects = effects
            )
        } else {
            PostProcessSettings()
        }

        val nodesArr = root.optJSONArray("nodes")
        val nodes = mutableListOf<SceneNode>()
        if (nodesArr != null) {
            for (i in 0 until nodesArr.length()) {
                val nObj = nodesArr.optJSONObject(i) ?: continue
                deserializeNode(nObj, i + 1)?.let { nodes.add(it) }
            }
        }
        return SavedSceneData(sceneName, showGrid, nodes, worldEnv, worldSun, postProcess, script)
    }

    private fun deserializeNode(nObj: JSONObject, fallbackId: Int = 1): SceneNode? {
val kind = runCatching { NodeKind.valueOf(nObj.optString("kind")) }.getOrNull() ?: return null
        val envObj = nObj.optJSONObject("environment")
        val sunObj = nObj.optJSONObject("sunLight")
        val plObj = nObj.optJSONObject("pointLight")
        val slObj = nObj.optJSONObject("spotLight")
        val mObj = nObj.optJSONObject("mesh")
        val cObj = nObj.optJSONObject("camera")
        val aObj = nObj.optJSONObject("audioSource")
        val tObj = nObj.optJSONObject("triggerZone")
        val n2Obj = nObj.optJSONObject("node2d")
        val tmObj = nObj.optJSONObject("tilemap2D")
        val uiObj = nObj.optJSONObject("uiControl")
        val ptObj = nObj.optJSONObject("particles")
        return SceneNode(
                id = nObj.optInt("id", fallbackId),
                parentId = if (nObj.has("parentId")) nObj.optInt("parentId") else null,
                name = nObj.optString("name", kind.displayLabel),
                kind = kind,
                visible = nObj.optBoolean("visible", true),
                locked = nObj.optBoolean("locked", false),
                tag = nObj.optString("tag", "Untagged"),
                layer = nObj.optInt("layer", 0),
                scriptEnabled = nObj.optBoolean("scriptEnabled", false),
                scriptHookName = nObj.optString("scriptHookName", "on_repeat"),
                scriptSource = nObj.optString("scriptSource", ""),
                iconKey = nObj.optString("iconKey", ""),
                environment = envObj?.let { deserializeEnvironment(it) },
                sunLight = sunObj?.let { deserializeSun(it) },
                pointLight = plObj?.let {
                    PointLightProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 2.5).toFloat(),
                        posZ = it.optDouble("posZ", 0.0).toFloat(),
                        colorR = it.optDouble("colorR", 1.0).toFloat(),
                        colorG = it.optDouble("colorG", 0.92).toFloat(),
                        colorB = it.optDouble("colorB", 0.80).toFloat(),
                        enabled = it.optBoolean("enabled", true),
                        castShadows = it.optBoolean("castShadows", false),
                        intensity = it.optDouble("intensity", 2.5).toFloat(),
                        range = it.optDouble("range", 12.0).toFloat()
                    )
                },
                spotLight = slObj?.let {
                    SpotLightProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 3.5).toFloat(),
                        posZ = it.optDouble("posZ", 2.0).toFloat(),
                        rotX = it.optDouble("rotX", -35.0).toFloat(),
                        rotY = it.optDouble("rotY", 0.0).toFloat(),
                        rotZ = it.optDouble("rotZ", 0.0).toFloat(),
                        colorR = it.optDouble("colorR", 1.0).toFloat(),
                        colorG = it.optDouble("colorG", 0.96).toFloat(),
                        colorB = it.optDouble("colorB", 0.88).toFloat(),
                        enabled = it.optBoolean("enabled", true),
                        castShadows = it.optBoolean("castShadows", true),
                        intensity = it.optDouble("intensity", 4.0).toFloat(),
                        range = it.optDouble("range", 18.0).toFloat(),
                        coneAngleDeg = it.optDouble("coneAngleDeg", 45.0).toFloat()
                    )
                },
                mesh = mObj?.let {
                    MeshProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 0.5).toFloat(),
                        posZ = it.optDouble("posZ", 0.0).toFloat(),
                        rotX = it.optDouble("rotX", 0.0).toFloat(),
                        rotY = it.optDouble("rotY", 0.0).toFloat(),
                        rotZ = it.optDouble("rotZ", 0.0).toFloat(),
                        scaleX = it.optDouble("scaleX", 1.0).toFloat(),
                        scaleY = it.optDouble("scaleY", 1.0).toFloat(),
                        scaleZ = it.optDouble("scaleZ", 1.0).toFloat(),
                        colorR = it.optDouble("colorR", 0.78).toFloat(),
                        colorG = it.optDouble("colorG", 0.80).toFloat(),
                        colorB = it.optDouble("colorB", 0.84).toFloat(),
                        metallic = it.optDouble("metallic", 0.15).toFloat(),
                        roughness = it.optDouble("roughness", 0.45).toFloat(),
                        physics = PhysicsProps(
                            bodyEnabled = it.optBoolean("bodyEnabled", false),
                            isStatic = it.optBoolean("isStatic", false),
                            mass = it.optDouble("mass", 1.0).toFloat(),
                            restitution = it.optDouble("restitution", 0.35).toFloat(),
                            gravityScale = it.optDouble("gravityScale", 1.0).toFloat()
                        )
                    )
                },
                camera = cObj?.let {
                    CameraProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 2.0).toFloat(),
                        posZ = it.optDouble("posZ", 6.0).toFloat(),
                        rotX = it.optDouble("rotX", -12.0).toFloat(),
                        rotY = it.optDouble("rotY", 0.0).toFloat(),
                        rotZ = it.optDouble("rotZ", 0.0).toFloat(),
                        fovDeg = it.optDouble("fovDeg", 60.0).toFloat(),
                        nearClip = it.optDouble("nearClip", 0.1).toFloat(),
                        farClip = it.optDouble("farClip", 250.0).toFloat(),
                        isMainCamera = it.optBoolean("isMainCamera", true)
                    )
                },
                audioSource = aObj?.let {
                    AudioSourceProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 1.0).toFloat(),
                        posZ = it.optDouble("posZ", 0.0).toFloat(),
                        clipName = it.optString("clipName", "ambient_wind.ogg"),
                        volume = it.optDouble("volume", 0.85).toFloat(),
                        pitch = it.optDouble("pitch", 1.0).toFloat(),
                        spatialRange = it.optDouble("spatialRange", 16.0).toFloat(),
                        loop = it.optBoolean("loop", true),
                        playOnStart = it.optBoolean("playOnStart", true)
                    )
                },
                triggerZone = tObj?.let {
                    TriggerZoneProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 1.0).toFloat(),
                        posZ = it.optDouble("posZ", 0.0).toFloat(),
                        sizeX = it.optDouble("sizeX", 2.0).toFloat(),
                        sizeY = it.optDouble("sizeY", 2.0).toFloat(),
                        sizeZ = it.optDouble("sizeZ", 2.0).toFloat(),
                        triggerTag = it.optString("triggerTag", "Player"),
                        oneShot = it.optBoolean("oneShot", false)
                    )
                },
                node2d = n2Obj?.let {
                    Node2DProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 0.0).toFloat(),
                        rotDeg = it.optDouble("rotDeg", 0.0).toFloat(),
                        width = it.optDouble("width", 96.0).toFloat(),
                        height = it.optDouble("height", 96.0).toFloat(),
                        colorR = it.optDouble("colorR", 0.35).toFloat(),
                        colorG = it.optDouble("colorG", 0.68).toFloat(),
                        colorB = it.optDouble("colorB", 0.98).toFloat(),
                        opacity = it.optDouble("opacity", 1.0).toFloat(),
                        shape = runCatching { Shape2DStyle.valueOf(it.optString("shape", "Rect")) }.getOrDefault(Shape2DStyle.Rect),
                        zoom = it.optDouble("zoom", 1.0).toFloat(),
                        bodyEnabled = it.optBoolean("bodyEnabled", false),
                        isStatic = it.optBoolean("isStatic", false),
                        gravityScale = it.optDouble("gravityScale", 1.0).toFloat(),
                        restitution = it.optDouble("restitution", 0.2).toFloat(),
                        isTrigger = it.optBoolean("isTrigger", false)
                    )
                },
                tilemap2D = tmObj?.let {
                    val cellsArr = it.optJSONArray("cells")
                    val parsedCells = mutableListOf<Pair<Int, Int>>()
                    if (cellsArr != null) {
                        for (cIdx in 0 until cellsArr.length()) {
                            val pairArr = cellsArr.optJSONArray(cIdx)
                            if (pairArr != null && pairArr.length() >= 2) {
                                parsedCells.add(pairArr.optInt(0) to pairArr.optInt(1))
                            }
                        }
                    }
                    Tilemap2DProps(
                        originX = it.optDouble("originX", 0.0).toFloat(),
                        originY = it.optDouble("originY", 0.0).toFloat(),
                        tileSize = it.optDouble("tileSize", 48.0).toFloat(),
                        collisionEnabled = it.optBoolean("collisionEnabled", true),
                        colorHex = it.optLong("colorHex", 0xFF3E7B58L),
                        cells = parsedCells
                    )
                },
                uiControl = uiObj?.let {
                    UiControlProps(
                        anchor = runCatching { UiAnchorPreset.valueOf(it.optString("anchor", "TopLeft")) }.getOrDefault(UiAnchorPreset.TopLeft),
                        offsetX = it.optDouble("offsetX", 16.0).toFloat(),
                        offsetY = it.optDouble("offsetY", 16.0).toFloat(),
                        width = it.optDouble("width", 120.0).toFloat(),
                        height = it.optDouble("height", 40.0).toFloat(),
                        text = it.optString("text", "Label"),
                        fontSizeSp = it.optDouble("fontSizeSp", 14.0).toFloat(),
                        colorR = it.optDouble("colorR", 0.28).toFloat(),
                        colorG = it.optDouble("colorG", 0.45).toFloat(),
                        colorB = it.optDouble("colorB", 0.92).toFloat(),
                        opacity = it.optDouble("opacity", 0.88).toFloat(),
                        cornerRadius = it.optDouble("cornerRadius", 8.0).toFloat(),
                        progress = it.optDouble("progress", 0.75).toFloat(),
                        actionId = it.optInt("actionId", 1)
                    )
                },
                particles = ptObj?.let {
                    ParticleEmitterProps(
                        posX = it.optDouble("posX", 0.0).toFloat(),
                        posY = it.optDouble("posY", 0.0).toFloat(),
                        posZ = it.optDouble("posZ", 0.0).toFloat(),
                        rate = it.optDouble("rate", 18.0).toFloat(),
                        lifetime = it.optDouble("lifetime", 1.2).toFloat(),
                        speed = it.optDouble("speed", 120.0).toFloat(),
                        spreadDeg = it.optDouble("spreadDeg", 360.0).toFloat(),
                        size = it.optDouble("size", 8.0).toFloat(),
                        gravity = it.optDouble("gravity", 140.0).toFloat(),
                        startColorHex = it.optLong("startColorHex", 0xFFFFB74DL),
                        endColorHex = it.optLong("endColorHex", 0xFFE53935L),
                        emitting = it.optBoolean("emitting", true)
                    )
                }
            )
    }
}
