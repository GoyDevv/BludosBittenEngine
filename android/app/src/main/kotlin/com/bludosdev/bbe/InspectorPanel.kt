package com.bludosdev.bbe

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun InspectorPanel(
    state: EditorStateHolder,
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
                .height(36.dp)
                .background(MaterialTheme.colorScheme.surfaceContainer)
                .padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            InspectorTabButton(
                label = "Inspector",
                iconKey = "info",
                selected = state.rightPanelTab == RightPanelTab.Inspector,
                onClick = { state.rightPanelTab = RightPanelTab.Inspector }
            )
            InspectorTabButton(
                label = "Post-FX",
                iconKey = "bloom",
                selected = state.rightPanelTab == RightPanelTab.PostProcess,
                onClick = { state.rightPanelTab = RightPanelTab.PostProcess }
            )
            InspectorTabButton(
                label = "Assets",
                iconKey = "folder",
                selected = state.rightPanelTab == RightPanelTab.Assets,
                onClick = { state.rightPanelTab = RightPanelTab.Assets }
            )
        }

        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

        when (state.rightPanelTab) {
            RightPanelTab.Inspector -> NodeInspectorContent(state = state)
            RightPanelTab.PostProcess -> PostProcessTabContent(state = state)
            RightPanelTab.Assets -> AssetsTabContent(state = state)
        }
    }
}

@Composable
private fun InspectorTabButton(
    label: String,
    iconKey: String,
    selected: Boolean,
    onClick: () -> Unit
) {
    Column(
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Icon(
                imageVector = BbeIcons.get(iconKey),
                contentDescription = label,
                tint = if (selected) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(14.dp)
            )
            Text(
                text = label,
                style = MaterialTheme.typography.labelMedium.copy(
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal
                ),
                color = if (selected) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
        Spacer(modifier = Modifier.height(3.dp))
        Box(
            modifier = Modifier
                .width(44.dp)
                .height(2.dp)
                .background(if (selected) MaterialTheme.colorScheme.primary else Color.Transparent)
        )
    }
}

@Composable
private fun NodeInspectorContent(state: EditorStateHolder) {
    val node = state.selectedNode
    if (node == null) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(18.dp),
            contentAlignment = Alignment.Center
        ) {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get("tune"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
                    modifier = Modifier.size(26.dp)
                )
                Text(
                    text = "No Node Selected",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface
                )
                Text(
                    text = "Add a node from the Scene panel or tap an object in the 3D viewport to inspect its properties.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        }
        return
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 10.dp, vertical = 8.dp),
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
                    imageVector = BbeIcons.forNodeKind(node.kind),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(16.dp)
                )
                Text(
                    text = "${node.name} Inspector",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            Surface(
                shape = RoundedCornerShape(4.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
            ) {
                Text(
                    text = node.kind.displayLabel,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                )
            }
        }

        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

        when (node.kind) {
            NodeKind.Environment -> EnvironmentInspectorSection(state)
            NodeKind.SunLight -> SunLightInspectorSection(node.sunLight ?: SunLightProps(), state)
            NodeKind.PointLight -> PointLightInspectorSection(node.pointLight ?: PointLightProps(), state)
            NodeKind.SpotLight -> SpotLightInspectorSection(node.spotLight ?: SpotLightProps(), state)
            NodeKind.Camera -> CameraInspectorSection(node.camera ?: CameraProps(), state)
            NodeKind.Cube, NodeKind.Sphere, NodeKind.Plane, NodeKind.Empty -> {
                MeshInspectorSection(node.mesh ?: MeshProps(), state, showMaterial = node.kind != NodeKind.Empty)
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
            .clip(RoundedCornerShape(8.dp))
            .background(MaterialTheme.colorScheme.surfaceContainerLow)
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(8.dp))
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(30.dp)
                .background(MaterialTheme.colorScheme.surfaceContainer)
                .clickable { expanded = !expanded }
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get(if (expanded) "expand_more" else "chevron_right"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(15.dp)
                )
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface
                )
            }
            trailingAction?.invoke()
        }
        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                content()
            }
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
            .height(26.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.width(74.dp)
        )
        Box(
            modifier = Modifier
                .width(48.dp)
                .height(22.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(4.dp)),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = formatted,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontSize = 10.sp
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
                .height(22.dp)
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
            .height(26.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            modifier = Modifier.scale(0.68f)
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
            .height(28.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(74.dp)
        )
        Box(modifier = Modifier.weight(1f)) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(26.dp)
                    .clip(RoundedCornerShape(5.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                    .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(5.dp))
                    .clickable { expanded = true }
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = selectedLabel,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Icon(
                    imageVector = BbeIcons.get("expand_more"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(14.dp)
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
private fun EnvironmentInspectorSection(state: EditorStateHolder) {
    val env = state.environmentProps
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
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get(if (tod.isDaytime) "sun_light" else "nights_stay"),
                    contentDescription = null,
                    tint = if (tod.isDaytime) BbeColors.AccentAmber else MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(14.dp)
                )
                Text(
                    text = "${tod.phaseLabel} (${tod.celestialLabel})",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurface
                )
            }
            Text(
                text = "${tod.formattedClock} (${"%.1f".format(env.timeOfDayHours)}h)",
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(14.dp)
                .clip(RoundedCornerShape(4.dp))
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
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(4.dp))
        )

        CompactSliderRow(
            label = "Time (h)",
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
            label = "Exposure",
            value = env.agxExposure,
            valueRange = 0.2f..2.5f,
            onValueChange = { v -> state.updateEnvironment { it.copy(agxExposure = v) } }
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
            decimals = 1,
            onValueChange = { v -> state.updateEnvironment { it.copy(sunAngleDeg = v) } }
        )
        CompactSliderRow(
            label = "GI Intensity",
            value = env.giIntensity,
            valueRange = 0f..2.5f,
            onValueChange = { v -> state.updateEnvironment { it.copy(giIntensity = v) } }
        )
    }

    CollapsibleSection(title = "Sky Presets", initiallyExpanded = false) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            DefaultSkyPresets.forEach { preset ->
                val active = preset.name == env.activePresetName
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = if (active) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHigh,
                    border = BorderStroke(
                        1.dp,
                        if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(6.dp))
                        .clickable { state.applySkyPreset(preset) }
                ) {
                    Column(
                        modifier = Modifier.padding(vertical = 5.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(3.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(10.dp)
                                .clip(CircleShape)
                                .background(preset.swatch)
                        )
                        Text(
                            text = preset.name.substringBefore(" "),
                            style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.sp),
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1
                        )
                    }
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
    CollapsibleSection(title = "Transform") {
        CompactSliderRow("Pos X", pl.posX, -15f..15f) { v -> state.updateSelectedPointLight { it.copy(posX = v) } }
        CompactSliderRow("Pos Y", pl.posY, 0f..15f) { v -> state.updateSelectedPointLight { it.copy(posY = v) } }
        CompactSliderRow("Pos Z", pl.posZ, -15f..15f) { v -> state.updateSelectedPointLight { it.copy(posZ = v) } }
    }
    CollapsibleSection(title = "Point Light") {
        CompactToggleRow("Enabled", pl.enabled) { v -> state.updateSelectedPointLight { it.copy(enabled = v) } }
        CompactSliderRow("Intensity", pl.intensity, 0f..15f) { v -> state.updateSelectedPointLight { it.copy(intensity = v) } }
        CompactSliderRow("Range", pl.range, 1f..30f, suffix = "m", decimals = 1) { v -> state.updateSelectedPointLight { it.copy(range = v) } }
    }
}

@Composable
private fun SpotLightInspectorSection(sl: SpotLightProps, state: EditorStateHolder) {
    CollapsibleSection(title = "Transform") {
        CompactSliderRow("Pos X", sl.posX, -15f..15f) { v -> state.updateSelectedSpotLight { it.copy(posX = v) } }
        CompactSliderRow("Pos Y", sl.posY, 0f..15f) { v -> state.updateSelectedSpotLight { it.copy(posY = v) } }
        CompactSliderRow("Pos Z", sl.posZ, -15f..15f) { v -> state.updateSelectedSpotLight { it.copy(posZ = v) } }
    }
    CollapsibleSection(title = "Spot Light") {
        CompactToggleRow("Enabled", sl.enabled) { v -> state.updateSelectedSpotLight { it.copy(enabled = v) } }
        CompactSliderRow("Intensity", sl.intensity, 0f..20f) { v -> state.updateSelectedSpotLight { it.copy(intensity = v) } }
        CompactSliderRow("Range", sl.range, 1f..40f, suffix = "m", decimals = 1) { v -> state.updateSelectedSpotLight { it.copy(range = v) } }
        CompactSliderRow("Cone Angle", sl.coneAngleDeg, 5f..85f, suffix = "°", decimals = 0) { v -> state.updateSelectedSpotLight { it.copy(coneAngleDeg = v) } }
    }
}

@Composable
private fun CameraInspectorSection(cam: CameraProps, state: EditorStateHolder) {
    CollapsibleSection(title = "Camera") {
        CompactSliderRow("FOV", cam.fovDeg, 25f..110f, suffix = "°", decimals = 0) { v ->
            state.updateSelectedCamera { it.copy(fovDeg = v) }
        }
        CompactSliderRow("Pos X", cam.posX, -20f..20f) { v -> state.updateSelectedCamera { it.copy(posX = v) } }
        CompactSliderRow("Pos Y", cam.posY, 0f..20f) { v -> state.updateSelectedCamera { it.copy(posY = v) } }
        CompactSliderRow("Pos Z", cam.posZ, -20f..20f) { v -> state.updateSelectedCamera { it.copy(posZ = v) } }
    }
}

@Composable
private fun MeshInspectorSection(mesh: MeshProps, state: EditorStateHolder, showMaterial: Boolean) {
    CollapsibleSection(title = "Transform") {
        CompactSliderRow("Pos X", mesh.posX, -15f..15f) { v -> state.updateSelectedMesh { it.copy(posX = v) } }
        CompactSliderRow("Pos Y", mesh.posY, -5f..15f) { v -> state.updateSelectedMesh { it.copy(posY = v) } }
        CompactSliderRow("Pos Z", mesh.posZ, -15f..15f) { v -> state.updateSelectedMesh { it.copy(posZ = v) } }
        CompactSliderRow("Rot X", mesh.rotX, -180f..180f, suffix = "°", decimals = 0) { v -> state.updateSelectedMesh { it.copy(rotX = v) } }
        CompactSliderRow("Rot Y", mesh.rotY, -180f..180f, suffix = "°", decimals = 0) { v -> state.updateSelectedMesh { it.copy(rotY = v) } }
        CompactSliderRow("Rot Z", mesh.rotZ, -180f..180f, suffix = "°", decimals = 0) { v -> state.updateSelectedMesh { it.copy(rotZ = v) } }
        CompactSliderRow("Scale X", mesh.scaleX, 0.1f..8f) { v -> state.updateSelectedMesh { it.copy(scaleX = v) } }
        CompactSliderRow("Scale Y", mesh.scaleY, 0.1f..8f) { v -> state.updateSelectedMesh { it.copy(scaleY = v) } }
        CompactSliderRow("Scale Z", mesh.scaleZ, 0.1f..8f) { v -> state.updateSelectedMesh { it.copy(scaleZ = v) } }
    }
    if (showMaterial) {
        CollapsibleSection(title = "PBR Material") {
            CompactSliderRow("Albedo R", mesh.colorR, 0f..1f) { v -> state.updateSelectedMesh { it.copy(colorR = v) } }
            CompactSliderRow("Albedo G", mesh.colorG, 0f..1f) { v -> state.updateSelectedMesh { it.copy(colorG = v) } }
            CompactSliderRow("Albedo B", mesh.colorB, 0f..1f) { v -> state.updateSelectedMesh { it.copy(colorB = v) } }
            CompactSliderRow("Metallic", mesh.metallic, 0f..1f) { v -> state.updateSelectedMesh { it.copy(metallic = v) } }
            CompactSliderRow("Roughness", mesh.roughness, 0.04f..1f) { v -> state.updateSelectedMesh { it.copy(roughness = v) } }
        }
    }
}

@Composable
private fun PostProcessTabContent(state: EditorStateHolder) {
    val pp = state.postProcess
    var addFxMenuOpen by remember { mutableStateOf(false) }
    val availableToAdd = PostProcessEffectKind.entries.filter { kind ->
        pp.addedEffects.none { it.kind == kind }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text(
                text = "Post-Process Stack",
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.onSurface
            )

            Box {
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = MaterialTheme.colorScheme.primaryContainer,
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.5f)),
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .clickable(enabled = availableToAdd.isNotEmpty()) { addFxMenuOpen = true }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(
                            imageVector = BbeIcons.get("add"),
                            contentDescription = "Add Post-Process Effect",
                            tint = MaterialTheme.colorScheme.onPrimaryContainer,
                            modifier = Modifier.size(14.dp)
                        )
                        Text(
                            text = "Add FX",
                            style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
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
                                    modifier = Modifier.size(16.dp)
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

        CollapsibleSection(title = "Tonemapping & Color (Default)", initiallyExpanded = true) {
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
        }

        if (pp.addedEffects.isEmpty()) {
            Surface(
                shape = RoundedCornerShape(8.dp),
                color = MaterialTheme.colorScheme.surfaceContainerLow,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                modifier = Modifier.fillMaxWidth()
            ) {
                Text(
                    text = "Tap + Add FX above to add Bloom, Vignette, SSAO, Film Grain, Depth of Field, and more.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(10.dp)
                )
            }
        } else {
            pp.addedEffects.forEach { fx ->
                CollapsibleSection(
                    title = fx.kind.displayLabel,
                    initiallyExpanded = true,
                    trailingAction = {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Switch(
                                checked = fx.enabled,
                                onCheckedChange = { enabled ->
                                    state.updatePostProcessEffect(fx.kind) { it.copy(enabled = enabled) }
                                },
                                modifier = Modifier.scale(0.62f)
                            )
                            Icon(
                                imageVector = BbeIcons.get("close"),
                                contentDescription = "Remove Effect",
                                tint = MaterialTheme.colorScheme.error.copy(alpha = 0.8f),
                                modifier = Modifier
                                    .size(15.dp)
                                    .clickable { state.removePostProcessEffect(fx.kind) }
                            )
                        }
                    }
                ) {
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
private fun AssetsTabContent(state: EditorStateHolder) {
    val files = remember(state.activeProject, state.saveBannerText, state.exportStatus) {
        ProjectStorage.listProjectFiles(state.activeProject)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text(
            text = "Project Files",
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.onSurface
        )
        Text(
            text = state.activeProject?.folderPath ?: ProjectStorage.displayRootPath(),
            style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace, fontSize = 9.5.sp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis
        )

        if (files.isEmpty()) {
            Text(
                text = "Save project to generate scene & script files on disk.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        } else {
            files.forEach { relPath ->
                val iconKey = when {
                    relPath.endsWith(".bb") -> "code"
                    relPath.endsWith(".json") -> "data_object"
                    relPath.endsWith(".bbpak") -> "inventory"
                    else -> "description"
                }
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerLow,
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable {
                            if (relPath.endsWith(".bb")) {
                                state.isScriptDrawerOpen = true
                            }
                        }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Icon(
                            imageVector = BbeIcons.get(iconKey),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.size(15.dp)
                        )
                        Text(
                            text = relPath,
                            style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
            }
        }

        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

        OutlinedButton(
            onClick = { state.isIconCatalogOpen = true },
            shape = RoundedCornerShape(8.dp),
            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            Icon(BbeIcons.get("apps"), contentDescription = null, modifier = Modifier.size(15.dp))
            Spacer(modifier = Modifier.width(6.dp))
            Text("Studio Icon Library (${BbeIcons.Catalog.size}+)", style = MaterialTheme.typography.labelMedium)
        }
    }
}
