package com.bludosdev.bbe

import android.os.Bundle
import android.view.Surface
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalFloatingToolbar
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.Surface as M3Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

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

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun BbeEditorApp() {
    MaterialExpressiveTheme(colorScheme = darkColorScheme()) {
        var isPlaying by remember { mutableStateOf(false) }
        M3Surface(modifier = Modifier.fillMaxSize()) {
            Box(modifier = Modifier.fillMaxSize()) {
                AndroidExternalSurface(
                    modifier = Modifier.fillMaxSize(),
                    onInit = {
                        onSurface { surface, width, height ->
                            BbeNativeBridge.onSurfaceCreated(surface, width, height)
                            surface.onChanged { newWidth, newHeight ->
                                BbeNativeBridge.onSurfaceChanged(newWidth, newHeight)
                            }
                            surface.onDestroyed {
                                BbeNativeBridge.onSurfaceDestroyed()
                            }
                        }
                    }
                )
                HorizontalFloatingToolbar(
                    expanded = true,
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .padding(top = 12.dp)
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilledTonalButton(onClick = { isPlaying = !isPlaying }) {
                            Text(if (isPlaying) "Stop" else "Play")
                        }
                        FilledTonalButton(onClick = {}) {
                            Text("BBE ${BbeNativeBridge.engineVersion()}")
                        }
                    }
                }
            }
        }
    }
}
