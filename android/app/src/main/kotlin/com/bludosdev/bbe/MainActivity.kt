package com.bludosdev.bbe

import android.os.Bundle
import android.view.Surface
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge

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
