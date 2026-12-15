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
    external fun onSurfaceCreated(surface: Surface, width: Int, height: Int)
    external fun onSurfaceChanged(width: Int, height: Int)
    external fun onSurfaceDestroyed()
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
