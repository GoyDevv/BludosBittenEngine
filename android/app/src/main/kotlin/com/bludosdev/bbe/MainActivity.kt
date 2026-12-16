package com.bludosdev.bbe

import android.os.Bundle
import android.view.Surface
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge

internal inline fun safeJni(block: () -> Unit) {
    try {
        block()
    } catch (_: Throwable) {
    }
}

object BbeNativeBridge {
    init {
        System.loadLibrary("bbe_android")
    }

    external fun engineVersion(): String
    external fun activeBackendName(): String
    external fun measuredRenderFps(): Float
    external fun getCameraOrientation(): FloatArray
    external fun onSurfaceCreated(surface: Surface, width: Int, height: Int)
    external fun onSurfaceChanged(width: Int, height: Int)
    external fun onSurfaceDestroyed()
    external fun updateEnvironment(
        skyMode: Int,
        timeOfDayHours: Float,
        turbidity: Float,
        giIntensity: Float,
        exposure: Float,
        sunAngleDeg: Float,
        atmosphereDensity: Float
    )
    external fun updatePostProcess(
        tonemapMode: Int,
        ppExposure: Float,
        contrast: Float,
        saturation: Float,
        vignetteIntensity: Float,
        vignetteSmoothness: Float,
        bloomIntensity: Float,
        bloomThreshold: Float,
        aoIntensity: Float,
        grainIntensity: Float,
        temperature: Float,
        tint: Float,
        chromaticIntensity: Float,
        sharpenStrength: Float
    )
    external fun updatePostProcessExtended(
        dofFocusDist: Float,
        dofAperture: Float,
        motionBlurIntensity: Float,
        motionBlurShutter: Float
    )
    external fun updateViewportOptions(
        isOrtho: Boolean,
        shadingMode: Int,
        snapEnabled: Boolean
    )
    external fun updateSunLight(enabled: Boolean, intensity: Float, castShadows: Boolean)
    external fun orbitCamera(deltaYaw: Float, deltaPitch: Float, deltaZoom: Float)
    external fun runBbScript(source: String): String
    external fun panCamera(deltaRight: Float, deltaUp: Float)
    external fun setNodeParent(id: Long, parentId: Long)
    external fun upsertCameraNode(
        nodeId: Long,
        px: Float,
        py: Float,
        pz: Float,
        rx: Float,
        ry: Float,
        rz: Float,
        fovDeg: Float,
        nearClip: Float,
        farClip: Float,
        isMain: Boolean,
        enabled: Boolean
    )
    external fun upsertTriggerZone(
        nodeId: Long,
        px: Float,
        py: Float,
        pz: Float,
        sx: Float,
        sy: Float,
        sz: Float,
        oneShot: Boolean,
        enabled: Boolean
    )
    external fun upsertAudioSource(
        nodeId: Long,
        volume: Float,
        pitch: Float,
        looping: Boolean,
        playOnStart: Boolean,
        enabled: Boolean
    )
    external fun drainPlaytestAudioCues(): FloatArray
    external fun drainPlaytestLogs(): String
    external fun setPlaytestInput(moveX: Float, moveY: Float, pressedMask: Long)
    external fun setNodeScript(nodeId: Long, enabled: Boolean, source: String)
    external fun upsertNode2D(nodeId: Long, posX: Float, posY: Float, rotDeg: Float, enabled: Boolean)
    external fun setNode2DPhysics(
        nodeId: Long,
        bodyEnabled: Boolean,
        isStatic: Boolean,
        gravityScale: Float,
        restitution: Float,
        isTrigger: Boolean
    )
    external fun upsertTilemap2D(
        nodeId: Long,
        originX: Float,
        originY: Float,
        tileSize: Float,
        collisionEnabled: Boolean,
        flatCells: IntArray
    )
    external fun removeTilemap2D(nodeId: Long)
    external fun drainPlaytestUiUpdates(): FloatArray
    external fun drainPlaytest2DTransforms(): FloatArray
    external fun drainPlaytestParticleBursts(): IntArray
    external fun drainPlaytestSceneLoads(): IntArray
    external fun drainPlaytestVisibilityUpdates(): IntArray
    external fun stepPlaytest2D(dt: Float)
    external fun focusCameraOn(x: Float, y: Float, z: Float, distance: Float)
    external fun setGizmoMode(mode: Int)
    external fun setSelectedNode(nodeId: Long)
    external fun onViewportTap(normX: Float, normY: Float): Long
    external fun onViewportDragStart(normX: Float, normY: Float): Int
    external fun onViewportDragMove(normX: Float, normY: Float): FloatArray
    external fun onViewportDragEnd()
    external fun upsertSceneNode(
        nodeId: Long,
        kind: Int,
        px: Float,
        py: Float,
        pz: Float,
        rx: Float,
        ry: Float,
        rz: Float,
        sx: Float,
        sy: Float,
        sz: Float,
        r: Float,
        g: Float,
        b: Float,
        metallic: Float,
        roughness: Float,
        intensity: Float,
        range: Float,
        enabled: Boolean
    )
    external fun removeSceneNode(nodeId: Long)
    external fun setNodePhysics(
        nodeId: Long,
        enabled: Boolean,
        isStatic: Boolean,
        mass: Float,
        restitution: Float,
        gravityScale: Float
    )
    external fun setPlaytestMode(playing: Boolean, scriptSource: String): String
    external fun setPlaytestPaused(paused: Boolean)
    external fun exportProjectPak(
        appName: String,
        packageId: String,
        outputPath: String,
        scriptSource: String
    ): String
    external fun getActiveLightCount(): Int
    external fun getDynamicObjectCount(): Int
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            BbeEditorApp()
        }
    }
}
