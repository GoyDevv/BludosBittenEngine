package com.bludosdev.bbe

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.io.File

@Composable
fun ExportDialog(
    state: EditorStateHolder,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    var appName by remember(state.projectSettings.appName, state.activeProject?.name) {
        mutableStateOf(
            state.projectSettings.appName.ifBlank { state.activeProject?.name ?: "MyBbeGame" }
        )
    }
    var packageId by remember(state.projectSettings.packageId) {
        mutableStateOf(state.projectSettings.packageId.ifBlank { "com.bludosdev.mygame" })
    }
    var exportResult by remember { mutableStateOf<String?>(null) }

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = RoundedCornerShape(28.dp),
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        title = {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "Export .bbpak Project",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.onSurface
                )
                Text(
                    text = "Package scene, materials, and .bb script into a native bundle",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                OutlinedTextField(
                    value = appName,
                    onValueChange = { appName = it },
                    label = { Text("App Name") },
                    singleLine = true,
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.fillMaxWidth()
                )

                OutlinedTextField(
                    value = packageId,
                    onValueChange = { packageId = it },
                    label = { Text("Package ID") },
                    singleLine = true,
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.fillMaxWidth()
                )

                Surface(
                    shape = RoundedCornerShape(16.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerLow,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier.padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            text = "Target Build",
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = MaterialTheme.colorScheme.primary
                        )
                        ExportSpecRow(label = "Format", value = "16 KB aligned .bbpak")
                        ExportSpecRow(label = "Platform", value = "Android 11–17")
                        ExportSpecRow(label = "ABIs", value = "arm64-v8a / armeabi-v7a / x86_64")
                    }
                }

                exportResult?.let { result ->
                    val isOk = result.startsWith("OK:")
                    Surface(
                        shape = RoundedCornerShape(14.dp),
                        color = if (isOk) {
                            MaterialTheme.colorScheme.tertiaryContainer
                        } else {
                            MaterialTheme.colorScheme.errorContainer
                        },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(
                            text = result,
                            style = MaterialTheme.typography.bodySmall,
                            fontFamily = FontFamily.Monospace,
                            color = if (isOk) {
                                MaterialTheme.colorScheme.onTertiaryContainer
                            } else {
                                MaterialTheme.colorScheme.onErrorContainer
                            },
                            modifier = Modifier.padding(12.dp)
                        )
                    }
                }
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val trimmedName = appName.trim().ifBlank { "MyBbeGame" }
                    val trimmedPackage = packageId.trim().ifBlank { "com.bludosdev.mygame" }
                    val sanitizedName = trimmedName
                        .replace(Regex("[^A-Za-z0-9._-]"), "_")
                        .ifBlank { "MyBbeGame" }
                    val outputPath = File(context.filesDir, "$sanitizedName.bbpak").absolutePath
                    exportResult = runCatching {
                        BbeNativeBridge.exportProjectPak(
                            appName = trimmedName,
                            packageId = trimmedPackage,
                            outputPath = outputPath,
                            scriptSource = state.scriptSource
                        )
                    }.getOrElse { error ->
                        "ERR: ${error.message ?: "Native bridge unavailable"}"
                    }
                },
                shape = RoundedCornerShape(16.dp)
            ) {
                Text(
                    text = "Build .bbpak Bundle",
                    fontWeight = FontWeight.SemiBold
                )
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Close")
            }
        }
    )
}

@Composable
private fun ExportSpecRow(
    label: String,
    value: String
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        Text(
            text = value,
            style = MaterialTheme.typography.labelSmall,
            fontFamily = FontFamily.Monospace,
            color = MaterialTheme.colorScheme.onSurface
        )
    }
}
