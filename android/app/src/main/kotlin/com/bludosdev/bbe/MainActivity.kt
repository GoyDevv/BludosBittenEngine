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
    external fun onSurfaceCreated(surface: Surface, width: Int, height: Int)
    external fun onSurfaceChanged(width: Int, height: Int)
    external fun onSurfaceDestroyed()
    external fun updateEnvironment(
        skyMode: Int,
        timeOfDayHours: Float,
        turbidity: Float,
        giIntensity: Float,
        exposure: Float
    )
    external fun updateSunLight(enabled: Boolean, intensity: Float, castShadows: Boolean)
    external fun orbitCamera(deltaYaw: Float, deltaPitch: Float, deltaZoom: Float)
    external fun runBbScript(source: String): String
    external fun panCamera(deltaRight: Float, deltaUp: Float)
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
    external fun setPlaytestMode(playing: Boolean, scriptSource: String): String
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
