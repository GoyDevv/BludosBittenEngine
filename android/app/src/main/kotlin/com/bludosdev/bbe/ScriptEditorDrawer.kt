package com.bludosdev.bbe

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

private val BbQuickSnippets = listOf(
    "on once" to "\non once {\n    set_pos(0, 0.0, 1.0, 0.0)\n}\n",
    "on repeat" to "\non repeat(dt) {\n    rotate(0, 0.0, 45.0 * dt, 0.0)\n}\n",
    "on trigger" to "\non trigger(other) {\n    play_sound(1)\n    log(other)\n}\n",
    "act" to "\nact helper(x) {\n    give x\n}\n",
    "move" to "\n    move(0, 0.0, 0.0, 1.0 * dt)",
    "rotate" to "\n    rotate(0, 0.0, 45.0 * dt, 0.0)",
    "velocity" to "\n    set_velocity(0, 180.0, 0.0, 0.0)",
    "impulse" to "\n    apply_impulse(0, 0.0, -420.0, 0.0)",
    "input" to "\n    move(0, input_x() * 5.0 * dt, 0.0, input_y() * 5.0 * dt)",
    "ui value" to "\n    set_ui_value(1, 100.0)",
    "ui bar" to "\n    set_ui_progress(1, 0.75)",
    "sound" to "\n    play_sound(1)",
    "emit" to "\n    emit_particles(0, 24)",
    "visible" to "\n    set_visible(0, 0)",
    "scene" to "\n    load_scene(1)",
    "elapsed" to "\n    bite t = elapsed()",
    "rand" to "\n    bite r = rand()",
    "bite" to "\n    bite speed = 10.0",
    "lock" to "\n    lock MAX = 100",
    "if" to "\n    if speed > 0.0 {\n        speed += 1.0\n    }",
    "repeat" to "\n    repeat 3 times {\n        speed += 1.0\n    }",
    "give" to "\n    give speed"
)

private val BbQuickRefItems = listOf(
    "on once { ... }" to "Runs once when Playtest starts",
    "on repeat(dt) { ... }" to "Runs every frame (dt = seconds)",
    "on trigger(other) { ... }" to "Fires when a node enters a TriggerZone",
    "bite x = 10 / lock MAX = 100" to "Mutable variable / read-only constant",
    "move(id, dx, dy, dz)" to "Move node (0 = self or all scene nodes)",
    "set_pos(id, x, y, z)" to "Set node position",
    "rotate(id, rx, ry, rz)" to "Add rotation in degrees",
    "set_velocity(id, vx, vy, vz)" to "Set 2D physics linear velocity",
    "apply_impulse(id, ix, iy, iz)" to "Apply instant 2D physics impulse",
    "input_x() / input_y()" to "Read -1..1 from UI Joystick",
    "is_pressed(action_id)" to "Returns 1.0 while UI Button is held",
    "set_ui_value(id, val)" to "Update UI Label numeric value live",
    "set_ui_progress(id, 0..1)" to "Update UI ProgressBar fill live",
    "play_sound(id) / set_time(h)" to "Play SFX cue / set sky hour (0..24)",
    "emit_particles(id, count)" to "Spawn instant particle burst at node",
    "set_visible(id, visible)" to "Show (1) or hide (0) node during Playtest",
    "load_scene(index)" to "Switch to scene index in project during Playtest",
    "elapsed()" to "Seconds elapsed since Playtest started",
    "rand()" to "Deterministic pseudo-random float in 0.0..1.0"
)

@Composable
fun ScriptEditorDrawer(
    state: EditorStateHolder,
    onDismiss: () -> Unit
) {
    var showRef by remember { mutableStateOf(false) }
    val selectedNode = state.selectedNode
    val editingNode = state.editingScriptNodeId?.let { id ->
        state.nodes.firstOrNull { it.id == id }
    }
    val activeSource = if (editingNode != null) {
        editingNode.scriptSource.ifBlank {
            "# ${editingNode.name} (.bb)\non repeat(dt) {\n    rotate(0, 0.0, 45.0 * dt, 0.0)\n}\n"
        }
    } else {
        state.scriptSource
    }
    fun updateActiveSource(next: String) {
        if (editingNode != null) {
            state.updateNodeScriptSource(editingNode.id, next)
        } else {
            state.updateScript(next)
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            modifier = Modifier
                .fillMaxWidth(0.90f)
                .padding(14.dp),
            shape = RoundedCornerShape(12.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
        ) {
            Column(
                modifier = Modifier.padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(
                            imageVector = BbeIcons.get("code"),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.size(18.dp)
                        )
                        Surface(
                            shape = RoundedCornerShape(6.dp),
                            color = if (editingNode == null) {
                                MaterialTheme.colorScheme.primaryContainer
                            } else {
                                MaterialTheme.colorScheme.surfaceContainerHighest
                            },
                            border = BorderStroke(
                                1.dp,
                                if (editingNode == null) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                            ),
                            modifier = Modifier.clickable { state.editingScriptNodeId = null }
                        ) {
                            Text(
                                text = "main.bb",
                                style = MaterialTheme.typography.labelMedium.copy(
                                    fontFamily = FontFamily.Monospace,
                                    fontWeight = FontWeight.SemiBold
                                ),
                                color = if (editingNode == null) {
                                    MaterialTheme.colorScheme.onPrimaryContainer
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                            )
                        }
                        if (selectedNode != null && selectedNode.kind != NodeKind.Environment) {
                            val isNodeTab = editingNode?.id == selectedNode.id
                            Surface(
                                shape = RoundedCornerShape(6.dp),
                                color = if (isNodeTab) {
                                    MaterialTheme.colorScheme.primaryContainer
                                } else {
                                    MaterialTheme.colorScheme.surfaceContainerHighest
                                },
                                border = BorderStroke(
                                    1.dp,
                                    if (isNodeTab) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                                ),
                                modifier = Modifier.clickable { state.editingScriptNodeId = selectedNode.id }
                            ) {
                                Text(
                                    text = "${selectedNode.name}.bb",
                                    style = MaterialTheme.typography.labelMedium.copy(
                                        fontFamily = FontFamily.Monospace,
                                        fontWeight = FontWeight.SemiBold
                                    ),
                                    color = if (isNodeTab) {
                                        MaterialTheme.colorScheme.onPrimaryContainer
                                    } else {
                                        MaterialTheme.colorScheme.onSurfaceVariant
                                    },
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                                )
                            }
                        }
                        Surface(
                            shape = RoundedCornerShape(6.dp),
                            color = if (state.scriptStatusOk) {
                                BbeColors.AccentGreen.copy(alpha = 0.16f)
                            } else {
                                BbeColors.AccentRose.copy(alpha = 0.16f)
                            },
                            border = BorderStroke(
                                1.dp,
                                if (state.scriptStatusOk) BbeColors.AccentGreen else BbeColors.AccentRose
                            )
                        ) {
                            Text(
                                text = if (state.scriptStatusOk) "OK" else "Error",
                                style = MaterialTheme.typography.labelSmall,
                                color = if (state.scriptStatusOk) BbeColors.AccentGreen else BbeColors.AccentRose,
                                modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp)
                            )
                        }
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        OutlinedButton(
                            onClick = { showRef = !showRef },
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Text(if (showRef) "Editor" else "Quick Ref", style = MaterialTheme.typography.labelMedium)
                        }
                        Button(
                            onClick = {
                                val res = runCatching {
                                    BbeNativeBridge.runBbScript(activeSource)
                                }.getOrElse { "ERR: ${it.message}" }
                                val ok = !res.startsWith("ERR:")
                                state.scriptStatusOk = ok
                                state.scriptOutput = res
                                state.log("Script check: $res")
                            },
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Icon(
                                imageVector = BbeIcons.get("play"),
                                contentDescription = null,
                                modifier = Modifier.size(14.dp)
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text("Run & Check", style = MaterialTheme.typography.labelMedium)
                        }
                        TextButton(
                            onClick = onDismiss,
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Text("Close", style = MaterialTheme.typography.labelMedium)
                        }
                    }
                }

                if (showRef) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(220.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(8.dp))
                            .verticalScroll(rememberScrollState())
                            .padding(10.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            text = "BludosBitten (.bb) v1.0 Quick Reference",
                            style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Bold),
                            color = MaterialTheme.colorScheme.primary
                        )
                        BbQuickRefItems.forEach { (syntax, desc) ->
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text(
                                    text = syntax,
                                    style = MaterialTheme.typography.labelSmall.copy(
                                        fontFamily = FontFamily.Monospace,
                                        fontWeight = FontWeight.SemiBold
                                    ),
                                    color = MaterialTheme.colorScheme.onSurface,
                                    modifier = Modifier.weight(0.46f)
                                )
                                Text(
                                    text = desc,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.weight(0.54f)
                                )
                            }
                        }
                    }
                } else {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(5.dp)
                    ) {
                        BbQuickSnippets.forEach { (label, snippet) ->
                            Surface(
                                shape = RoundedCornerShape(6.dp),
                                color = MaterialTheme.colorScheme.surfaceContainerHighest,
                                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                                modifier = Modifier.clickable {
                                    updateActiveSource(activeSource.trimEnd() + snippet + "\n")
                                }
                            ) {
                                Text(
                                    text = "+ $label",
                                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                                    color = MaterialTheme.colorScheme.primary,
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                                )
                            }
                        }
                    }

                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

                    val lineCount = activeSource.count { it == '\n' } + 1
                    val gutterText = remember(lineCount) {
                        (1..lineCount).joinToString("\n") { it.toString().padStart(2, ' ') }
                    }
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(210.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(8.dp))
                            .verticalScroll(rememberScrollState())
                            .padding(8.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text(
                            text = gutterText,
                            style = TextStyle(
                                fontFamily = FontFamily.Monospace,
                                fontSize = 12.sp,
                                lineHeight = 18.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.55f)
                            )
                        )
                        BasicTextField(
                            value = activeSource,
                            onValueChange = { updateActiveSource(it) },
                            textStyle = TextStyle(
                                fontFamily = FontFamily.Monospace,
                                fontSize = 12.sp,
                                lineHeight = 18.sp,
                                color = MaterialTheme.colorScheme.onSurface
                            ),
                            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                            modifier = Modifier.weight(1f)
                        )
                    }
                }

                Text(
                    text = "Output: ${state.scriptOutput}",
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                    color = if (state.scriptStatusOk) MaterialTheme.colorScheme.onSurfaceVariant else BbeColors.AccentRose,
                    maxLines = 2
                )
            }
        }
    }
}
