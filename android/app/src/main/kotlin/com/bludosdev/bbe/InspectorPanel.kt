package com.bludosdev.bbe

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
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
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val NodeTags = listOf("Untagged", "Player", "Enemy", "Ground", "Prop", "Trigger", "Light")

@Composable
fun InspectorPanel(
    state: EditorStateHolder,
    onSavePrefab: (SceneNode) -> Unit = {},
    modifier: Modifier = Modifier
) {
    Column(
        modifier = modifier
            .fillMaxHeight()
            .background(MaterialTheme.colorScheme.surface)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(30.dp)
                .background(MaterialTheme.colorScheme.surfaceContainer)
                .clickable { state.rightDockMinimized = true }
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get("tune"),
                    contentDescription = "Inspector",
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(13.dp)
                )
                Text(
                    text = "Inspector",
                    style = MaterialTheme.typography.labelLarge.copy(
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 11.5.sp
                    ),
                    color = MaterialTheme.colorScheme.onSurface
                )
            }
            Icon(
                imageVector = BbeIcons.get("chevron_right"),
                contentDescription = "Minimize Inspector",
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(14.dp)
            )
        }

        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

        NodeInspectorContent(state = state, onSavePrefab = onSavePrefab)
    }
}

@Composable
private fun NodeInspectorContent(state: EditorStateHolder, onSavePrefab: (SceneNode) -> Unit) {
    val node = state.selectedNode ?: state.environmentNode
    var renameOpen by remember { mutableStateOf(false) }

    if (node == null) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(14.dp),
            contentAlignment = Alignment.Center
        ) {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get("tune"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
                    modifier = Modifier.size(22.dp)
                )
                Text(
                    text = "No Node Selected",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurface
                )
                Text(
                    text = "Select a node from Hierarchy or tap an object in the 3D viewport.",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center
                )
            }
        }
        return
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 8.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(5.dp))
                .background(MaterialTheme.colorScheme.surfaceContainerLow)
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(5.dp))
                .padding(horizontal = 7.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                modifier = Modifier
                    .weight(1f)
                    .clickable { renameOpen = true }
            ) {
                Icon(
                    imageVector = BbeIcons.forNodeKind(node.kind),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(14.dp)
                )
                Text(
                    text = node.name,
                    style = MaterialTheme.typography.labelLarge.copy(fontSize = 11.5.sp),
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Icon(
                    imageVector = BbeIcons.get("edit"),
                    contentDescription = "Rename",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                    modifier = Modifier.size(11.dp)
                )
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                if (node.kind != NodeKind.Environment) {
                    Icon(
                        imageVector = BbeIcons.get("copy"),
                        contentDescription = "Duplicate",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .size(13.dp)
                            .clickable { state.duplicateNode(node.id) }
                    )
                }
                Text(
                    text = node.kind.displayLabel,
                    style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        }

        if (node.kind != NodeKind.Environment) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Surface(
                    shape = RoundedCornerShape(5.dp),
                    color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.55f),
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.45f)),
                    modifier = Modifier
                        .clip(RoundedCornerShape(5.dp))
                        .clickable { onSavePrefab(node) }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(
                            imageVector = BbeIcons.get("save_as"),
                            contentDescription = "Save Prefab",
                            tint = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.size(12.dp)
                        )
                        Text(
                            text = "Save Prefab",
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontSize = 10.sp,
                                fontWeight = FontWeight.SemiBold
                            ),
                            color = MaterialTheme.colorScheme.onPrimaryContainer
                        )
                    }
                }
            }
        }

        when (node.kind) {
            NodeKind.Environment -> EnvironmentSections(state)
            NodeKind.SunLight -> SunLightInspectorSection(node.sunLight ?: SunLightProps(), state)
            NodeKind.PointLight -> PointLightInspectorSection(node.pointLight ?: PointLightProps(), state)
            NodeKind.SpotLight -> SpotLightInspectorSection(node.spotLight ?: SpotLightProps(), state)
            NodeKind.Camera -> CameraInspectorSection(node.camera ?: CameraProps(), state)
            NodeKind.AudioSource -> AudioSourceInspectorSection(node.audioSource ?: AudioSourceProps(), state)
            NodeKind.TriggerZone -> TriggerZoneInspectorSection(node.triggerZone ?: TriggerZoneProps(), state)
            NodeKind.Sprite2D, NodeKind.Camera2D -> Node2DInspectorSection(node.kind, node.node2d ?: Node2DProps(), state)
            NodeKind.Tilemap2D -> Tilemap2DInspectorSection(node, node.tilemap2D ?: Tilemap2DProps(), state)
            NodeKind.ParticleEmitter -> ParticleEmitterInspectorSection(node, node.particles ?: ParticleEmitterProps(), state)
            NodeKind.ScreenGui -> ScreenGuiInspectorSection(state)
            NodeKind.UiPanel, NodeKind.UiLabel, NodeKind.UiButton, NodeKind.UiProgressBar, NodeKind.UiJoystick -> UiControlInspectorSection(node.kind, node.uiControl ?: UiControlProps(), state)
            NodeKind.Cube, NodeKind.Sphere, NodeKind.Cylinder, NodeKind.Capsule, NodeKind.Plane, NodeKind.Empty -> {
                MeshInspectorSection(
                    node = node,
                    mesh = node.mesh ?: MeshProps(),
                    state = state,
                    showMaterial = node.kind != NodeKind.Empty
                )
            }
        }

        if (node.kind != NodeKind.Environment) {
            NodeMetadataAndScriptSections(node = node, state = state)
        }
    }

    if (renameOpen) {
        var draft by remember(node.id) { mutableStateOf(node.name) }
        AlertDialog(
            onDismissRequest = { renameOpen = false },
            containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            title = { Text("Rename Node", style = MaterialTheme.typography.titleSmall) },
            text = {
                OutlinedTextField(
                    value = draft,
                    onValueChange = { draft = it },
                    singleLine = true,
                    label = { Text("Name") }
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        state.renameNode(node.id, draft)
                        renameOpen = false
                    }
                ) { Text("Save") }
            },
            dismissButton = {
                TextButton(onClick = { renameOpen = false }) { Text("Cancel") }
            }
        )
    }
}

@Composable
private fun NodeMetadataAndScriptSections(
    node: SceneNode,
    state: EditorStateHolder
) {
    CollapsibleSection(title = "Visibility & Meta", initiallyExpanded = false) {
        CompactToggleRow("Visible", node.visible) { state.toggleVisibility(node.id) }
        CompactToggleRow("Locked", node.locked) { state.toggleLock(node.id) }
        CompactDropdownRow(
            label = "Tag",
            selectedLabel = node.tag,
            options = NodeTags,
            onSelect = { idx ->
                state.updateSelectedNodeMeta { it.copy(tag = NodeTags[idx]) }
            }
        )
        CompactDropdownRow(
            label = "Layer",
            selectedLabel = "Layer ${node.layer}",
            options = (0..7).map { "Layer $it" },
            onSelect = { idx ->
                state.updateSelectedNodeMeta { it.copy(layer = idx) }
            }
        )
    }

    CollapsibleSection(title = "Process (.bb Script)", initiallyExpanded = false) {
        CompactToggleRow("Run Script", node.scriptEnabled) { enabled ->
            state.updateSelectedNodeMeta { it.copy(scriptEnabled = enabled) }
        }
        CompactDropdownRow(
            label = "Hook",
            selectedLabel = node.scriptHookName,
            options = listOf("on_repeat", "on_once", "on_trigger"),
            onSelect = { idx ->
                val hook = listOf("on_repeat", "on_once", "on_trigger")[idx]
                state.updateSelectedNodeMeta { it.copy(scriptHookName = hook) }
            }
        )
        Surface(
            shape = RoundedCornerShape(4.dp),
            color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.7f),
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.5f)),
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(4.dp))
                .clickable { state.editingScriptNodeId = node.id; state.isScriptDrawerOpen = true }
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center
            ) {
                Icon(
                    imageVector = BbeIcons.get("code"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onPrimaryContainer,
                    modifier = Modifier.size(13.dp)
                )
                Spacer(modifier = Modifier.width(5.dp))
                Text(
                    text = "Edit main.bb",
                    style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                    color = MaterialTheme.colorScheme.onPrimaryContainer
                )
            }
        }
    }
}

@Composable
private fun ScreenGuiInspectorSection(state: EditorStateHolder) {
    val uiCount = state.nodes.count { it.kind.isUiKind() && it.kind != NodeKind.ScreenGui }
    CollapsibleSection(title = "ScreenGUI Canvas", initiallyExpanded = true) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "Scale Mode",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Text(
                text = "Fit 16:9 (%)",
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.SemiBold
                ),
                color = MaterialTheme.colorScheme.primary
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "Safe Area",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Text(
                text = "Inset Guides Active",
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                color = MaterialTheme.colorScheme.onSurface
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "Controls",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Text(
                text = "$uiCount",
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                color = MaterialTheme.colorScheme.onSurface
            )
        }
    }

    CollapsibleSection(title = "Quick Add UI", initiallyExpanded = true) {
        val quickKinds = listOf(
            NodeKind.UiPanel to "+ Frame",
            NodeKind.UiButton to "+ Button",
            NodeKind.UiJoystick to "+ Joystick",
            NodeKind.UiLabel to "+ Label",
            NodeKind.UiProgressBar to "+ ProgressBar"
        )
        quickKinds.chunked(2).forEach { rowItems ->
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                rowItems.forEach { (kind, label) ->
                    Surface(
                        shape = RoundedCornerShape(5.dp),
                        color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.65f),
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.45f)),
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(5.dp))
                            .clickable { state.addNode(kind, parentId = state.selectedNodeId) }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 6.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.Center
                        ) {
                            Icon(
                                imageVector = BbeIcons.forNodeKind(kind),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(12.dp)
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelSmall.copy(
                                    fontSize = 9.5.sp,
                                    fontWeight = FontWeight.SemiBold
                                ),
                                color = MaterialTheme.colorScheme.onPrimaryContainer,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }
                }
                if (rowItems.size == 1) {
                    Spacer(modifier = Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun EnvironmentSections(state: EditorStateHolder) {
    val env = state.environmentProps
    val sun = state.activeSunProps
    val tod = evaluateTimeOfDay(env.timeOfDayHours)

    CollapsibleSection(title = "Sky & Atmosphere", initiallyExpanded = true) {
        CompactDropdownRow(
            label = "Sky Mode",
            selectedLabel = env.skyMode.displayLabel,
            options = SkyMode.entries.map { it.displayLabel },
            onSelect = { idx ->
                val mode = SkyMode.entries[idx]
                state.updateEnvironment { it.copy(skyMode = mode) }
            }
        )

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get(if (tod.isDaytime) "sun_light" else "nights_stay"),
                    contentDescription = null,
                    tint = if (tod.isDaytime) BbeColors.AccentAmber else MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(13.dp)
                )
                Text(
                    text = "${tod.phaseLabel} (${tod.celestialLabel})",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurface
                )
            }
            Text(
                text = "${tod.formattedClock} (${"%.1f".format(env.timeOfDayHours)}h)",
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontSize = 10.sp
                ),
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(10.dp)
                .clip(RoundedCornerShape(3.dp))
                .background(
                    Brush.horizontalGradient(
                        listOf(
                            Color(0xFF0A1228),
                            Color(0xFFF6A65B),
                            Color(0xFF87C5FF),
                            Color(0xFFF48C4E),
                            Color(0xFF0A1228)
                        )
                    )
                )
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(3.dp))
        )

        CompactSliderRow(
            label = "Time",
            value = env.timeOfDayHours,
            valueRange = 0f..24f,
            suffix = "h",
            decimals = 1,
            onValueChange = { v -> state.updateEnvironment { it.copy(timeOfDayHours = v) } }
        )
        CompactSliderRow(
            label = "Turbidity",
            value = env.turbidity,
            valueRange = 1f..10f,
            onValueChange = { v -> state.updateEnvironment { it.copy(turbidity = v) } }
        )
        CompactSliderRow(
            label = "Atmosphere",
            value = env.atmosphereDensity,
            valueRange = 0f..1f,
            onValueChange = { v -> state.updateEnvironment { it.copy(atmosphereDensity = v) } }
        )
        CompactSliderRow(
            label = "Sun Angle",
            value = env.sunAngleDeg,
            valueRange = 0f..360f,
            suffix = "°",
            decimals = 0,
            onValueChange = { v -> state.updateEnvironment { it.copy(sunAngleDeg = v) } }
        )
        CompactSliderRow(
            label = "GI",
            value = env.giIntensity,
            valueRange = 0f..2.5f,
            onValueChange = { v -> state.updateEnvironment { it.copy(giIntensity = v) } }
        )
        CompactSliderRow(
            label = "Exposure",
            value = env.agxExposure,
            valueRange = 0.2f..2.5f,
            onValueChange = { v -> state.updateEnvironment { it.copy(agxExposure = v) } }
        )
    }

    CollapsibleSection(title = "Sun & Lighting", initiallyExpanded = false) {
        CompactToggleRow("Sun Enabled", sun.enabled) { v ->
            state.updateWorldSun { it.copy(enabled = v) }
        }
        CompactToggleRow("Cast Shadows", sun.castShadows) { v ->
            state.updateWorldSun { it.copy(castShadows = v) }
        }
        CompactSliderRow("Intensity", sun.intensity, 0f..8f) { v ->
            state.updateWorldSun { it.copy(intensity = v) }
        }
    }

    CollapsibleSection(title = "Sky Presets", initiallyExpanded = false) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            DefaultSkyPresets.forEach { preset ->
                val active = preset.name == env.activePresetName
                Surface(
                    shape = RoundedCornerShape(5.dp),
                    color = if (active) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHigh,
                    border = BorderStroke(
                        1.dp,
                        if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(5.dp))
                        .clickable { state.applySkyPreset(preset) }
                ) {
                    Column(
                        modifier = Modifier.padding(vertical = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(2.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(9.dp)
                                .clip(CircleShape)
                                .background(preset.swatch)
                        )
                        Text(
                            text = preset.name.substringBefore(" "),
                            style = MaterialTheme.typography.labelSmall.copy(fontSize = 8.5.sp),
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1
                        )
                    }
                }
            }
        }
    }

    PostProcessEmbeddedSection(state = state)
}

@Composable
private fun PostProcessEmbeddedSection(state: EditorStateHolder) {
    val pp = state.postProcess
    var addFxMenuOpen by remember { mutableStateOf(false) }
    val availableToAdd = PostProcessEffectKind.entries.filter { kind ->
        pp.addedEffects.none { it.kind == kind }
    }

    CollapsibleSection(
        title = "Post-Process",
        initiallyExpanded = true,
        trailingAction = {
            Box {
                Surface(
                    shape = RoundedCornerShape(4.dp),
                    color = MaterialTheme.colorScheme.primaryContainer,
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.5f)),
                    modifier = Modifier
                        .clip(RoundedCornerShape(4.dp))
                        .clickable(enabled = availableToAdd.isNotEmpty()) { addFxMenuOpen = true }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(2.dp)
                    ) {
                        Icon(
                            imageVector = BbeIcons.get("add"),
                            contentDescription = "Add Post-Process Effect",
                            tint = MaterialTheme.colorScheme.onPrimaryContainer,
                            modifier = Modifier.size(12.dp)
                        )
                        Text(
                            text = "FX",
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 9.5.sp
                            ),
                            color = MaterialTheme.colorScheme.onPrimaryContainer
                        )
                    }
                }

                DropdownMenu(
                    expanded = addFxMenuOpen,
                    onDismissRequest = { addFxMenuOpen = false }
                ) {
                    availableToAdd.forEach { effectKind ->
                        DropdownMenuItem(
                            text = { Text(effectKind.displayLabel, style = MaterialTheme.typography.bodySmall) },
                            leadingIcon = {
                                Icon(
                                    imageVector = BbeIcons.get(effectKind.iconKey),
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.primary,
                                    modifier = Modifier.size(15.dp)
                                )
                            },
                            onClick = {
                                addFxMenuOpen = false
                                state.addPostProcessEffect(effectKind)
                            }
                        )
                    }
                }
            }
        }
    ) {
        CompactDropdownRow(
            label = "Tonemap",
            selectedLabel = pp.tonemapping.displayLabel,
            options = TonemappingMode.entries.map { it.displayLabel },
            onSelect = { idx ->
                state.updatePostProcess { it.copy(tonemapping = TonemappingMode.entries[idx]) }
            }
        )
        CompactSliderRow("Exposure", pp.exposure, 0.2f..2.5f) { v ->
            state.updatePostProcess { it.copy(exposure = v) }
        }
        CompactSliderRow("Contrast", pp.contrast, 0.5f..1.8f) { v ->
            state.updatePostProcess { it.copy(contrast = v) }
        }
        CompactSliderRow("Saturation", pp.saturation, 0f..2f) { v ->
            state.updatePostProcess { it.copy(saturation = v) }
        }

        if (pp.addedEffects.isNotEmpty()) {
            HorizontalDivider(
                color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.6f),
                thickness = 1.dp,
                modifier = Modifier.padding(vertical = 2.dp)
            )
            pp.addedEffects.forEach { fx ->
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(5.dp))
                        .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                        .border(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f), RoundedCornerShape(5.dp))
                        .padding(horizontal = 6.dp, vertical = 4.dp),
                    verticalArrangement = Arrangement.spacedBy(3.dp)
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Icon(
                                imageVector = BbeIcons.get(fx.kind.iconKey),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(12.dp)
                            )
                            Text(
                                text = fx.kind.displayLabel,
                                style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                                color = MaterialTheme.colorScheme.onSurface
                            )
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Switch(
                                checked = fx.enabled,
                                onCheckedChange = { enabled ->
                                    state.updatePostProcessEffect(fx.kind) { it.copy(enabled = enabled) }
                                },
                                modifier = Modifier.scale(0.56f)
                            )
                            Icon(
                                imageVector = BbeIcons.get("close"),
                                contentDescription = "Remove Effect",
                                tint = MaterialTheme.colorScheme.error.copy(alpha = 0.8f),
                                modifier = Modifier
                                    .size(13.dp)
                                    .clickable { state.removePostProcessEffect(fx.kind) }
                            )
                        }
                    }
                    CompactSliderRow(
                        label = fx.kind.primaryLabel,
                        value = fx.primaryValue,
                        valueRange = fx.kind.primaryMin..fx.kind.primaryMax,
                        onValueChange = { v ->
                            state.updatePostProcessEffect(fx.kind) { it.copy(primaryValue = v) }
                        }
                    )
                    fx.kind.secondaryLabel?.let { secLabel ->
                        CompactSliderRow(
                            label = secLabel,
                            value = fx.secondaryValue,
                            valueRange = fx.kind.secondaryMin..fx.kind.secondaryMax,
                            onValueChange = { v ->
                                state.updatePostProcessEffect(fx.kind) { it.copy(secondaryValue = v) }
                            }
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CollapsibleSection(
    title: String,
    initiallyExpanded: Boolean = true,
    trailingAction: (@Composable () -> Unit)? = null,
    content: @Composable () -> Unit
) {
    var expanded by remember { mutableStateOf(initiallyExpanded) }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(6.dp))
            .background(MaterialTheme.colorScheme.surfaceContainerLow)
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(6.dp))
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(27.dp)
                .background(MaterialTheme.colorScheme.surfaceContainer)
                .clickable { expanded = !expanded }
                .padding(horizontal = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get(if (expanded) "expand_more" else "chevron_right"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(14.dp)
                )
                Text(
                    text = title,
                    style = MaterialTheme.typography.labelMedium.copy(
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 11.sp
                    ),
                    color = MaterialTheme.colorScheme.onSurface
                )
            }
            trailingAction?.invoke()
        }
        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 7.dp, vertical = 6.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                content()
            }
        }
    }
}

@Composable
private fun Vec3Row(
    label: String,
    x: Float,
    y: Float,
    z: Float,
    step: Float = 0.05f,
    onChange: (Float, Float, Float) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(24.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.5.sp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            modifier = Modifier.width(52.dp)
        )
        ScrubNumberField(
            value = x,
            accent = BbeColors.AxisX,
            step = step,
            onValueChange = { onChange(it, y, z) },
            modifier = Modifier.weight(1f)
        )
        ScrubNumberField(
            value = y,
            accent = BbeColors.AxisY,
            step = step,
            onValueChange = { onChange(x, it, z) },
            modifier = Modifier.weight(1f)
        )
        ScrubNumberField(
            value = z,
            accent = BbeColors.AxisZ,
            step = step,
            onValueChange = { onChange(x, y, it) },
            modifier = Modifier.weight(1f)
        )
    }
}

@Composable
private fun ScrubNumberField(
    value: Float,
    accent: Color,
    step: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier = Modifier
) {
    var editing by remember { mutableStateOf(false) }
    var draft by remember(value) { mutableStateOf("%.2f".format(value)) }

    Box(
        modifier = modifier
            .height(22.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(MaterialTheme.colorScheme.surfaceContainerLowest)
            .border(
                1.dp,
                if (editing) accent else MaterialTheme.colorScheme.outlineVariant,
                RoundedCornerShape(4.dp)
            )
            .pointerInput(value, step) {
                detectHorizontalDragGestures { _, dragAmount ->
                    if (!editing) {
                        onValueChange(value + dragAmount * step * 0.2f)
                    }
                }
            }
            .clickable {
                draft = "%.2f".format(value)
                editing = true
            },
        contentAlignment = Alignment.Center
    ) {
        Box(
            modifier = Modifier
                .align(Alignment.CenterStart)
                .width(2.dp)
                .fillMaxHeight()
                .background(accent.copy(alpha = 0.85f))
        )
        if (editing) {
            BasicTextField(
                value = draft,
                onValueChange = { text ->
                    draft = text
                    text.toFloatOrNull()?.let { onValueChange(it) }
                },
                singleLine = true,
                keyboardOptions = KeyboardOptions(
                    keyboardType = KeyboardType.Decimal,
                    imeAction = ImeAction.Done
                ),
                keyboardActions = KeyboardActions(
                    onDone = {
                        draft.toFloatOrNull()?.let { onValueChange(it) }
                        editing = false
                    }
                ),
                textStyle = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontSize = 10.sp,
                    color = MaterialTheme.colorScheme.onSurface,
                    textAlign = TextAlign.Center
                ),
                cursorBrush = SolidColor(accent),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp)
            )
        } else {
            Text(
                text = "%.1f".format(value),
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontSize = 10.sp
                ),
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1
            )
        }
    }
}

@Composable
private fun CompactSliderRow(
    label: String,
    value: Float,
    valueRange: ClosedFloatingPointRange<Float>,
    suffix: String = "",
    decimals: Int = 2,
    onValueChange: (Float) -> Unit
) {
    val formatted = "%.${decimals}f%s".format(value, suffix)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(23.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.5.sp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.width(64.dp)
        )
        Box(
            modifier = Modifier
                .width(42.dp)
                .height(20.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(4.dp)),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = formatted,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontSize = 9.5.sp
                ),
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1
            )
        }
        Slider(
            value = value.coerceIn(valueRange.start, valueRange.endInclusive),
            onValueChange = onValueChange,
            valueRange = valueRange,
            colors = SliderDefaults.colors(
                thumbColor = MaterialTheme.colorScheme.primary,
                activeTrackColor = MaterialTheme.colorScheme.primary,
                inactiveTrackColor = MaterialTheme.colorScheme.surfaceContainerHighest
            ),
            modifier = Modifier
                .weight(1f)
                .height(20.dp)
        )
    }
}

@Composable
private fun CompactToggleRow(
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(23.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.5.sp),
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            modifier = Modifier.scale(0.62f)
        )
    }
}

@Composable
private fun CompactDropdownRow(
    label: String,
    selectedLabel: String,
    options: List<String>,
    onSelect: (Int) -> Unit
) {
    var expanded by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(25.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.5.sp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(64.dp)
        )
        Box(modifier = Modifier.weight(1f)) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(23.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                    .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(4.dp))
                    .clickable { expanded = true }
                    .padding(horizontal = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = selectedLabel,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Icon(
                    imageVector = BbeIcons.get("expand_more"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(13.dp)
                )
            }
            DropdownMenu(
                expanded = expanded,
                onDismissRequest = { expanded = false }
            ) {
                options.forEachIndexed { index, opt ->
                    DropdownMenuItem(
                        text = { Text(opt, style = MaterialTheme.typography.bodySmall) },
                        onClick = {
                            expanded = false
                            onSelect(index)
                        }
                    )
                }
            }
        }
    }
}

@Composable
private fun SunLightInspectorSection(sun: SunLightProps, state: EditorStateHolder) {
    CollapsibleSection(title = "Directional Sun Light") {
        CompactToggleRow("Enabled", sun.enabled) { v ->
            state.updateSelectedSunLight { it.copy(enabled = v) }
        }
        CompactToggleRow("Follow Sky Time", sun.followSkyTime) { v ->
            state.updateSelectedSunLight { it.copy(followSkyTime = v) }
        }
        CompactToggleRow("Cast Shadows", sun.castShadows) { v ->
            state.updateSelectedSunLight { it.copy(castShadows = v) }
        }
        CompactSliderRow("Intensity", sun.intensity, 0f..8f) { v ->
            state.updateSelectedSunLight { it.copy(intensity = v) }
        }
        CompactSliderRow("Shadow Dist", sun.shadowDistance, 10f..160f, suffix = "m", decimals = 0) { v ->
            state.updateSelectedSunLight { it.copy(shadowDistance = v) }
        }
    }
}

@Composable
private fun PointLightInspectorSection(pl: PointLightProps, state: EditorStateHolder) {
    CollapsibleSection(
        title = "Transform",
        trailingAction = {
            Text(
                text = "Reset",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.resetSelectedTransform() }
            )
        }
    ) {
        Vec3Row("Position", pl.posX, pl.posY, pl.posZ) { x, y, z ->
            state.updateSelectedPointLight { it.copy(posX = x, posY = y, posZ = z) }
        }
    }
    CollapsibleSection(title = "Point Light") {
        CompactToggleRow("Enabled", pl.enabled) { v -> state.updateSelectedPointLight { it.copy(enabled = v) } }
        CompactSliderRow("Intensity", pl.intensity, 0f..15f) { v -> state.updateSelectedPointLight { it.copy(intensity = v) } }
        CompactSliderRow("Range", pl.range, 1f..30f, suffix = "m", decimals = 1) { v -> state.updateSelectedPointLight { it.copy(range = v) } }
        ColorSwatchRow("Color", pl.colorR, pl.colorG, pl.colorB)
        CompactSliderRow("Red", pl.colorR, 0f..1f) { v -> state.updateSelectedPointLight { it.copy(colorR = v) } }
        CompactSliderRow("Green", pl.colorG, 0f..1f) { v -> state.updateSelectedPointLight { it.copy(colorG = v) } }
        CompactSliderRow("Blue", pl.colorB, 0f..1f) { v -> state.updateSelectedPointLight { it.copy(colorB = v) } }
    }
}

@Composable
private fun SpotLightInspectorSection(sl: SpotLightProps, state: EditorStateHolder) {
    CollapsibleSection(
        title = "Transform",
        trailingAction = {
            Text(
                text = "Reset",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.resetSelectedTransform() }
            )
        }
    ) {
        Vec3Row("Position", sl.posX, sl.posY, sl.posZ) { x, y, z ->
            state.updateSelectedSpotLight { it.copy(posX = x, posY = y, posZ = z) }
        }
        Vec3Row("Rotation", sl.rotX, sl.rotY, sl.rotZ, step = 1.0f) { x, y, z ->
            state.updateSelectedSpotLight { it.copy(rotX = x, rotY = y, rotZ = z) }
        }
    }
    CollapsibleSection(title = "Spot Light") {
        CompactToggleRow("Enabled", sl.enabled) { v -> state.updateSelectedSpotLight { it.copy(enabled = v) } }
        CompactSliderRow("Intensity", sl.intensity, 0f..20f) { v -> state.updateSelectedSpotLight { it.copy(intensity = v) } }
        CompactSliderRow("Range", sl.range, 1f..40f, suffix = "m", decimals = 1) { v -> state.updateSelectedSpotLight { it.copy(range = v) } }
        CompactSliderRow("Cone", sl.coneAngleDeg, 5f..85f, suffix = "°", decimals = 0) { v -> state.updateSelectedSpotLight { it.copy(coneAngleDeg = v) } }
        ColorSwatchRow("Color", sl.colorR, sl.colorG, sl.colorB)
        CompactSliderRow("Red", sl.colorR, 0f..1f) { v -> state.updateSelectedSpotLight { it.copy(colorR = v) } }
        CompactSliderRow("Green", sl.colorG, 0f..1f) { v -> state.updateSelectedSpotLight { it.copy(colorG = v) } }
        CompactSliderRow("Blue", sl.colorB, 0f..1f) { v -> state.updateSelectedSpotLight { it.copy(colorB = v) } }
    }
}

@Composable
private fun CameraInspectorSection(cam: CameraProps, state: EditorStateHolder) {
    CollapsibleSection(
        title = "Transform",
        trailingAction = {
            Text(
                text = "Reset",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.resetSelectedTransform() }
            )
        }
    ) {
        Vec3Row("Position", cam.posX, cam.posY, cam.posZ) { x, y, z ->
            state.updateSelectedCamera { it.copy(posX = x, posY = y, posZ = z) }
        }
        Vec3Row("Rotation", cam.rotX, cam.rotY, cam.rotZ, step = 1.0f) { x, y, z ->
            state.updateSelectedCamera { it.copy(rotX = x, rotY = y, rotZ = z) }
        }
    }
    CollapsibleSection(title = "Camera") {
        CompactToggleRow("Main Camera", cam.isMainCamera) { v ->
            state.updateSelectedCamera { it.copy(isMainCamera = v) }
        }
        CompactSliderRow("FOV", cam.fovDeg, 25f..110f, suffix = "°", decimals = 0) { v ->
            state.updateSelectedCamera { it.copy(fovDeg = v) }
        }
        CompactSliderRow("Near Clip", cam.nearClip, 0.01f..2.0f) { v ->
            state.updateSelectedCamera { it.copy(nearClip = v) }
        }
        CompactSliderRow("Far Clip", cam.farClip, 20f..1000f, suffix = "m", decimals = 0) { v ->
            state.updateSelectedCamera { it.copy(farClip = v) }
        }
    }
}

@Composable
private fun AudioSourceInspectorSection(audio: AudioSourceProps, state: EditorStateHolder) {
    CollapsibleSection(title = "Transform") {
        Vec3Row("Position", audio.posX, audio.posY, audio.posZ) { x, y, z ->
            state.updateSelectedAudioSource { it.copy(posX = x, posY = y, posZ = z) }
        }
    }
    CollapsibleSection(title = "Spatial Audio Source") {
        CompactDropdownRow(
            label = "Audio Clip",
            selectedLabel = audio.clipName,
            options = listOf("ambient_wind.ogg", "footstep_stone.wav", "engine_hum.ogg", "ui_click.wav"),
            onSelect = { idx ->
                val clip = listOf("ambient_wind.ogg", "footstep_stone.wav", "engine_hum.ogg", "ui_click.wav")[idx]
                state.updateSelectedAudioSource { it.copy(clipName = clip) }
            }
        )
        CompactSliderRow("Volume", audio.volume, 0f..1f) { v ->
            state.updateSelectedAudioSource { it.copy(volume = v) }
        }
        CompactSliderRow("Pitch", audio.pitch, 0.5f..2.0f) { v ->
            state.updateSelectedAudioSource { it.copy(pitch = v) }
        }
        CompactSliderRow("Range", audio.spatialRange, 1f..60f, suffix = "m", decimals = 0) { v ->
            state.updateSelectedAudioSource { it.copy(spatialRange = v) }
        }
        CompactToggleRow("Loop", audio.loop) { v ->
            state.updateSelectedAudioSource { it.copy(loop = v) }
        }
        CompactToggleRow("Play On Start", audio.playOnStart) { v ->
            state.updateSelectedAudioSource { it.copy(playOnStart = v) }
        }
    }
}

@Composable
private fun TriggerZoneInspectorSection(zone: TriggerZoneProps, state: EditorStateHolder) {
    CollapsibleSection(title = "Transform") {
        Vec3Row("Position", zone.posX, zone.posY, zone.posZ) { x, y, z ->
            state.updateSelectedTriggerZone { it.copy(posX = x, posY = y, posZ = z) }
        }
        Vec3Row("Size", zone.sizeX, zone.sizeY, zone.sizeZ) { x, y, z ->
            state.updateSelectedTriggerZone {
                it.copy(
                    sizeX = x.coerceAtLeast(0.1f),
                    sizeY = y.coerceAtLeast(0.1f),
                    sizeZ = z.coerceAtLeast(0.1f)
                )
            }
        }
    }
    CollapsibleSection(title = "Trigger Sensor") {
        CompactDropdownRow(
            label = "Target Tag",
            selectedLabel = zone.triggerTag,
            options = NodeTags,
            onSelect = { idx ->
                state.updateSelectedTriggerZone { it.copy(triggerTag = NodeTags[idx]) }
            }
        )
        CompactToggleRow("One Shot", zone.oneShot) { v ->
            state.updateSelectedTriggerZone { it.copy(oneShot = v) }
        }
    }
}

@Composable
private fun ColorSwatchRow(label: String, r: Float, g: Float, b: Float) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        Box(
            modifier = Modifier
                .width(44.dp)
                .height(14.dp)
                .clip(RoundedCornerShape(3.dp))
                .background(Color(r.coerceIn(0f, 1f), g.coerceIn(0f, 1f), b.coerceIn(0f, 1f), 1f))
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(3.dp))
        )
    }
}

@Composable
private fun MeshInspectorSection(
    node: SceneNode,
    mesh: MeshProps,
    state: EditorStateHolder,
    showMaterial: Boolean
) {
    CollapsibleSection(
        title = "Transform",
        initiallyExpanded = true,
        trailingAction = {
            Text(
                text = "Reset",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.resetSelectedTransform() }
            )
        }
    ) {
        Vec3Row("Position", mesh.posX, mesh.posY, mesh.posZ, step = 0.05f) { x, y, z ->
            state.updateSelectedMesh { it.copy(posX = x, posY = y, posZ = z) }
        }
        Vec3Row("Rotation", mesh.rotX, mesh.rotY, mesh.rotZ, step = 1.0f) { x, y, z ->
            state.updateSelectedMesh { it.copy(rotX = x, rotY = y, rotZ = z) }
        }
        Vec3Row("Scale", mesh.scaleX, mesh.scaleY, mesh.scaleZ, step = 0.05f) { x, y, z ->
            state.updateSelectedMesh {
                it.copy(
                    scaleX = x.coerceAtLeast(0.05f),
                    scaleY = y.coerceAtLeast(0.05f),
                    scaleZ = z.coerceAtLeast(0.05f)
                )
            }
        }
    }

    if (showMaterial) {
        CollapsibleSection(title = "PBR Material", initiallyExpanded = false) {
            ColorSwatchRow("Base Color", mesh.colorR, mesh.colorG, mesh.colorB)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(3.dp)
            ) {
                DefaultMaterialPresets.forEach { preset ->
                    Surface(
                        shape = RoundedCornerShape(4.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(4.dp))
                            .clickable {
                                state.updateNodeMaterialPreset(
                                    name = preset.name,
                                    r = preset.r,
                                    g = preset.g,
                                    b = preset.b,
                                    metallic = preset.metallic,
                                    roughness = preset.roughness
                                )
                            }
                    ) {
                        Column(
                            modifier = Modifier.padding(vertical = 3.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(2.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(8.dp)
                                    .clip(CircleShape)
                                    .background(Color(preset.r, preset.g, preset.b, 1f))
                            )
                            Text(
                                text = preset.name,
                                style = MaterialTheme.typography.labelSmall.copy(fontSize = 7.5.sp),
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1
                            )
                        }
                    }
                }
            }
            CompactSliderRow("Albedo R", mesh.colorR, 0f..1f) { v -> state.updateSelectedMesh { it.copy(colorR = v) } }
            CompactSliderRow("Albedo G", mesh.colorG, 0f..1f) { v -> state.updateSelectedMesh { it.copy(colorG = v) } }
            CompactSliderRow("Albedo B", mesh.colorB, 0f..1f) { v -> state.updateSelectedMesh { it.copy(colorB = v) } }
            CompactSliderRow("Metallic", mesh.metallic, 0f..1f) { v -> state.updateSelectedMesh { it.copy(metallic = v) } }
            CompactSliderRow("Roughness", mesh.roughness, 0.04f..1f) { v -> state.updateSelectedMesh { it.copy(roughness = v) } }
        }
    }

    if (node.kind != NodeKind.Empty) {
        CollapsibleSection(title = "Physics", initiallyExpanded = false) {
            val phys = mesh.physics
            CompactToggleRow("Rigid Body", phys.bodyEnabled) { v ->
                state.updateSelectedMesh { it.copy(physics = it.physics.copy(bodyEnabled = v)) }
            }
            if (phys.bodyEnabled) {
                CompactToggleRow("Static Body", phys.isStatic) { v ->
                    state.updateSelectedMesh { it.copy(physics = it.physics.copy(isStatic = v)) }
                }
                if (!phys.isStatic) {
                    CompactSliderRow("Mass", phys.mass, 0.1f..50f, suffix = "kg", decimals = 1) { v ->
                        state.updateSelectedMesh { it.copy(physics = it.physics.copy(mass = v)) }
                    }
                    CompactSliderRow("Gravity", phys.gravityScale, 0f..3f) { v ->
                        state.updateSelectedMesh { it.copy(physics = it.physics.copy(gravityScale = v)) }
                    }
                }
                CompactSliderRow("Bounce", phys.restitution, 0f..1f) { v ->
                    state.updateSelectedMesh { it.copy(physics = it.physics.copy(restitution = v)) }
                }
            }
        }
    }
}


@Composable
private fun Node2DInspectorSection(
    kind: NodeKind,
    props: Node2DProps,
    state: EditorStateHolder
) {
    CollapsibleSection(title = "2D Transform") {
        CompactSliderRow("Pos X", props.posX, -600f..600f, "%.0f") { v ->
            state.updateSelectedNode2D { it.copy(posX = v) }
        }
        CompactSliderRow("Pos Y", props.posY, -400f..400f, "%.0f") { v ->
            state.updateSelectedNode2D { it.copy(posY = v) }
        }
        CompactSliderRow("Rotation", props.rotDeg, -180f..180f, "%.0f°") { v ->
            state.updateSelectedNode2D { it.copy(rotDeg = v) }
        }
        CompactSliderRow("Width", props.width, 16f..512f, "%.0f") { v ->
            state.updateSelectedNode2D { it.copy(width = v) }
        }
        CompactSliderRow("Height", props.height, 16f..512f, "%.0f") { v ->
            state.updateSelectedNode2D { it.copy(height = v) }
        }
    }

    if (kind == NodeKind.Camera2D) {
        CollapsibleSection(title = "Camera2D") {
            CompactSliderRow("Zoom", props.zoom, 0.25f..4.0f, "%.2fx") { v ->
                state.updateSelectedNode2D { it.copy(zoom = v) }
            }
        }
    } else {
        CollapsibleSection(title = "Sprite2D Style") {
            CompactDropdownRow(
                label = "Shape",
                selectedLabel = props.shape.label,
                options = Shape2DStyle.entries.map { it.label },
                onSelect = { idx ->
                    state.updateSelectedNode2D { it.copy(shape = Shape2DStyle.entries[idx]) }
                }
            )
            CompactSliderRow("Red", props.colorR, 0f..1f, "%.2f") { v ->
                state.updateSelectedNode2D { it.copy(colorR = v) }
            }
            CompactSliderRow("Green", props.colorG, 0f..1f, "%.2f") { v ->
                state.updateSelectedNode2D { it.copy(colorG = v) }
            }
            CompactSliderRow("Blue", props.colorB, 0f..1f, "%.2f") { v ->
                state.updateSelectedNode2D { it.copy(colorB = v) }
            }
            CompactSliderRow("Opacity", props.opacity, 0.05f..1f, "%.2f") { v ->
                state.updateSelectedNode2D { it.copy(opacity = v) }
            }
        }
        CollapsibleSection(title = "Physics 2D", initiallyExpanded = false) {
            CompactToggleRow("Body Enabled", props.bodyEnabled) { v ->
                state.updateSelectedNode2D { it.copy(bodyEnabled = v) }
            }
            CompactToggleRow("Static", props.isStatic) { v ->
                state.updateSelectedNode2D { it.copy(isStatic = v) }
            }
            CompactToggleRow("Trigger", props.isTrigger) { v ->
                state.updateSelectedNode2D { it.copy(isTrigger = v) }
            }
            CompactSliderRow("Gravity Scale", props.gravityScale, -3f..3f) { v ->
                state.updateSelectedNode2D { it.copy(gravityScale = v) }
            }
            CompactSliderRow("Restitution", props.restitution, 0f..1f) { v ->
                state.updateSelectedNode2D { it.copy(restitution = v) }
            }
        }
    }
}

private val ParticleColorSwatches = listOf(
    0xFFFFB74DL,
    0xFFE53935L,
    0xFFFFEE58L,
    0xFF4FC3F7L,
    0xFF66BB6AL,
    0xFFAB47BCL,
    0xFFFFFFFFL
)

@Composable
private fun ParticleEmitterInspectorSection(
    node: SceneNode,
    props: ParticleEmitterProps,
    state: EditorStateHolder
) {
    CollapsibleSection(
        title = "Particle Emitter",
        initiallyExpanded = true,
        trailingAction = {
            Text(
                text = "Reset",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { state.resetSelectedTransform() }
            )
        }
    ) {
        CompactToggleRow("Emitting", props.emitting) { v ->
            state.updateSelectedParticles { it.copy(emitting = v) }
        }
        Vec3Row("Position", props.posX, props.posY, props.posZ) { x, y, z ->
            state.updateSelectedParticles { it.copy(posX = x, posY = y, posZ = z) }
        }
        CompactSliderRow("Rate", props.rate, 0f..80f, suffix = "/s", decimals = 0) { v ->
            state.updateSelectedParticles { it.copy(rate = v) }
        }
        CompactSliderRow("Lifetime", props.lifetime, 0.2f..4.0f, suffix = "s", decimals = 2) { v ->
            state.updateSelectedParticles { it.copy(lifetime = v) }
        }
        CompactSliderRow("Speed", props.speed, 10f..400f, decimals = 0) { v ->
            state.updateSelectedParticles { it.copy(speed = v) }
        }
        CompactSliderRow("Spread", props.spreadDeg, 5f..360f, suffix = "°", decimals = 0) { v ->
            state.updateSelectedParticles { it.copy(spreadDeg = v) }
        }
        CompactSliderRow("Size", props.size, 2f..28f, suffix = "px", decimals = 0) { v ->
            state.updateSelectedParticles { it.copy(size = v) }
        }
        CompactSliderRow("Gravity", props.gravity, -300f..400f, decimals = 0) { v ->
            state.updateSelectedParticles { it.copy(gravity = v) }
        }
        ParticleColorSwatchPickerRow(
            label = "Start Color",
            selectedHex = props.startColorHex,
            onSelect = { hex -> state.updateSelectedParticles { it.copy(startColorHex = hex) } }
        )
        ParticleColorSwatchPickerRow(
            label = "End Color",
            selectedHex = props.endColorHex,
            onSelect = { hex -> state.updateSelectedParticles { it.copy(endColorHex = hex) } }
        )
        Surface(
            shape = RoundedCornerShape(5.dp),
            color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.85f),
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.6f)),
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(5.dp))
                .clickable { state.queueParticleBursts(listOf(node.id to 24)) }
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center
            ) {
                Icon(
                    imageVector = BbeIcons.forNodeKind(NodeKind.ParticleEmitter),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onPrimaryContainer,
                    modifier = Modifier.size(13.dp)
                )
                Spacer(modifier = Modifier.width(5.dp))
                Text(
                    text = "Test Burst (+24)",
                    style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                    color = MaterialTheme.colorScheme.onPrimaryContainer
                )
            }
        }
    }
}

@Composable
private fun ParticleColorSwatchPickerRow(
    label: String,
    selectedHex: Long,
    onSelect: (Long) -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.5.sp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(64.dp)
        )
        Row(
            modifier = Modifier.weight(1f),
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            ParticleColorSwatches.forEach { hex ->
                val active = selectedHex == hex
                Box(
                    modifier = Modifier
                        .size(16.dp)
                        .clip(CircleShape)
                        .background(Color(hex))
                        .border(
                            width = if (active) 2.dp else 1.dp,
                            color = if (active) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outlineVariant,
                            shape = CircleShape
                        )
                        .clickable { onSelect(hex) }
                )
            }
        }
    }
}

private val TilemapColorSwatches = listOf(
    0xFF3E7B58L,
    0xFF4A607AL,
    0xFFA65E46L,
    0xFF5D8A4CL,
    0xFF4F5D95L,
    0xFFC4923AL
)

@Composable
private fun Tilemap2DInspectorSection(
    node: SceneNode,
    props: Tilemap2DProps,
    state: EditorStateHolder
) {
    CollapsibleSection(
        title = "Tilemap 2D",
        initiallyExpanded = true,
        trailingAction = {
            Surface(
                shape = RoundedCornerShape(4.dp),
                color = MaterialTheme.colorScheme.primaryContainer,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.5f))
            ) {
                Text(
                    text = "${props.cells.size} tiles",
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontFamily = FontFamily.Monospace,
                        fontSize = 9.sp
                    ),
                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                    modifier = Modifier.padding(horizontal = 5.dp, vertical = 1.dp)
                )
            }
        }
    ) {
        CompactSliderRow(
            label = "Tile Size",
            value = props.tileSize,
            valueRange = 16f..128f,
            suffix = "px",
            decimals = 0
        ) { v ->
            state.updateSelectedTilemap2D { it.copy(tileSize = v) }
        }
        CompactToggleRow("Collision Enabled", props.collisionEnabled) { v ->
            state.updateSelectedTilemap2D { it.copy(collisionEnabled = v) }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            Text(
                text = "Tile Color",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.5.sp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.width(64.dp)
            )
            Row(
                modifier = Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                TilemapColorSwatches.forEach { hex ->
                    val active = props.colorHex == hex
                    Box(
                        modifier = Modifier
                            .size(18.dp)
                            .clip(CircleShape)
                            .background(Color(hex))
                            .border(
                                width = if (active) 2.dp else 1.dp,
                                color = if (active) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outlineVariant,
                                shape = CircleShape
                            )
                            .clickable {
                                state.updateSelectedTilemap2D { it.copy(colorHex = hex) }
                            }
                    )
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Surface(
                shape = RoundedCornerShape(5.dp),
                color = if (!state.tilemapEraseMode) {
                    MaterialTheme.colorScheme.primaryContainer
                } else {
                    MaterialTheme.colorScheme.surfaceContainerHigh
                },
                border = BorderStroke(
                    1.dp,
                    if (!state.tilemapEraseMode) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                ),
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(5.dp))
                    .clickable { state.tilemapEraseMode = false }
            ) {
                Row(
                    modifier = Modifier.padding(vertical = 5.dp),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(
                        imageVector = BbeIcons.get("brush"),
                        contentDescription = "Paint",
                        tint = if (!state.tilemapEraseMode) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(12.dp)
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = "Paint",
                        style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                        color = if (!state.tilemapEraseMode) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
            Surface(
                shape = RoundedCornerShape(5.dp),
                color = if (state.tilemapEraseMode) {
                    MaterialTheme.colorScheme.errorContainer
                } else {
                    MaterialTheme.colorScheme.surfaceContainerHigh
                },
                border = BorderStroke(
                    1.dp,
                    if (state.tilemapEraseMode) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.outlineVariant
                ),
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(5.dp))
                    .clickable { state.tilemapEraseMode = true }
            ) {
                Row(
                    modifier = Modifier.padding(vertical = 5.dp),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(
                        imageVector = BbeIcons.get("clear"),
                        contentDescription = "Erase",
                        tint = if (state.tilemapEraseMode) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(12.dp)
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = "Erase",
                        style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                        color = if (state.tilemapEraseMode) MaterialTheme.colorScheme.onErrorContainer else MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        }

        Surface(
            shape = RoundedCornerShape(4.dp),
            color = MaterialTheme.colorScheme.errorContainer.copy(alpha = 0.45f),
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.error.copy(alpha = 0.55f)),
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(4.dp))
                .clickable { state.clearTilemapCells(node.id.toLong()) }
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center
            ) {
                Icon(
                    imageVector = BbeIcons.get("delete_outline"),
                    contentDescription = "Clear All",
                    tint = MaterialTheme.colorScheme.error,
                    modifier = Modifier.size(13.dp)
                )
                Spacer(modifier = Modifier.width(4.dp))
                Text(
                    text = "Clear All",
                    style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                    color = MaterialTheme.colorScheme.error
                )
            }
        }
    }
}

@Composable
private fun UiControlInspectorSection(
    kind: NodeKind,
    ui: UiControlProps,
    state: EditorStateHolder
) {
    CollapsibleSection(title = "Control Layout") {
        CompactDropdownRow(
            label = "Anchor",
            selectedLabel = ui.anchor.label,
            options = UiAnchorPreset.entries.map { it.label },
            onSelect = { idx ->
                state.updateSelectedUiControl { it.copy(anchor = UiAnchorPreset.entries[idx]) }
            }
        )
        CompactSliderRow("Offset X", ui.offsetX, -100f..100f, suffix = "%", decimals = 1) { v ->
            state.updateSelectedUiControl { it.copy(offsetX = v) }
        }
        CompactSliderRow("Offset Y", ui.offsetY, -100f..100f, suffix = "%", decimals = 1) { v ->
            state.updateSelectedUiControl { it.copy(offsetY = v) }
        }
        CompactSliderRow("Width", ui.width, 4f..100f, suffix = "%", decimals = 1) { v ->
            state.updateSelectedUiControl { it.copy(width = v) }
        }
        CompactSliderRow("Height", ui.height, 4f..100f, suffix = "%", decimals = 1) { v ->
            state.updateSelectedUiControl { it.copy(height = v) }
        }
    }

    CollapsibleSection(title = "Control Properties") {
        if (kind == NodeKind.UiLabel || kind == NodeKind.UiButton) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Text(
                    text = "Text",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.width(56.dp)
                )
                Surface(
                    shape = RoundedCornerShape(4.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                    modifier = Modifier.weight(1f)
                ) {
                    BasicTextField(
                        value = ui.text,
                        onValueChange = { next ->
                            state.updateSelectedUiControl { it.copy(text = next) }
                        },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.labelSmall.copy(
                            color = MaterialTheme.colorScheme.onSurface
                        ),
                        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp)
                    )
                }
            }
            CompactSliderRow("Font Size", ui.fontSizeSp, 10f..36f, "%.0f sp") { v ->
                state.updateSelectedUiControl { it.copy(fontSizeSp = v) }
            }
        }
        if (kind == NodeKind.UiButton) {
            CompactSliderRow("Action ID", ui.actionId.toFloat(), 1f..32f, "%.0f") { v ->
                state.updateSelectedUiControl { it.copy(actionId = v.toInt().coerceIn(1, 32)) }
            }
        }
        if (kind == NodeKind.UiProgressBar) {
            CompactSliderRow("Progress", ui.progress, 0f..1f, "%.2f") { v ->
                state.updateSelectedUiControl { it.copy(progress = v) }
            }
        }
        CompactSliderRow("Radius", ui.cornerRadius, 0f..32f, "%.0f") { v ->
            state.updateSelectedUiControl { it.copy(cornerRadius = v) }
        }
        CompactSliderRow("Red", ui.colorR, 0f..1f, "%.2f") { v ->
            state.updateSelectedUiControl { it.copy(colorR = v) }
        }
        CompactSliderRow("Green", ui.colorG, 0f..1f, "%.2f") { v ->
            state.updateSelectedUiControl { it.copy(colorG = v) }
        }
        CompactSliderRow("Blue", ui.colorB, 0f..1f, "%.2f") { v ->
            state.updateSelectedUiControl { it.copy(colorB = v) }
        }
        CompactSliderRow("Opacity", ui.opacity, 0.08f..1f, "%.2f") { v ->
            state.updateSelectedUiControl { it.copy(opacity = v) }
        }
    }
}
