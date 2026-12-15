package com.bludosdev.bbe

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

@Composable
fun InspectorPanel(
    state: EditorStateHolder,
    modifier: Modifier = Modifier
) {
    val node = state.selectedNode

    Surface(
        modifier = modifier.fillMaxHeight(),
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        tonalElevation = 2.dp
    ) {
        Column(modifier = Modifier.fillMaxHeight()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                if (node != null) {
                    Icon(
                        imageVector = iconForNodeKind(node.kind),
                        contentDescription = node.kind.displayLabel,
                        modifier = Modifier.size(18.dp),
                        tint = MaterialTheme.colorScheme.primary
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = node.name,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        Text(
                            text = "${node.kind.displayLabel} Inspector",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                } else {
                    Text(
                        text = "Inspector",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                        color = MaterialTheme.colorScheme.onSurface
                    )
                }
            }

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

            if (node == null) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .padding(16.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = "Select a scene node",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            } else {
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    when (node.kind) {
                        NodeKind.Environment -> {
                            node.environment?.let { props ->
                                EnvironmentInspectorSection(props = props, state = state)
                            }
                        }
                        NodeKind.SunLight -> {
                            node.sunLight?.let { props ->
                                SunLightInspectorSection(props = props, state = state)
                            }
                        }
                        NodeKind.PointLight -> {
                            node.pointLight?.let { props ->
                                PointLightInspectorSection(props = props, state = state)
                            }
                        }
                        NodeKind.SpotLight -> {
                            node.spotLight?.let { props ->
                                SpotLightInspectorSection(props = props, state = state)
                            }
                        }
                        NodeKind.Cube, NodeKind.Sphere -> {
                            node.mesh?.let { props ->
                                MeshInspectorSection(props = props, state = state)
                            }
                        }
                        NodeKind.Camera -> {
                            node.camera?.let { props ->
                                CameraInspectorSection(props = props, state = state)
                            }
                        }
                    }
                    Spacer(modifier = Modifier.height(8.dp))
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun EnvironmentInspectorSection(
    props: EnvironmentProps,
    state: EditorStateHolder
) {
    var skyDropdownOpen by remember { mutableStateOf(false) }
    val tod = evaluateTimeOfDay(props.timeOfDayHours)

    SectionHeader(title = "Sky & Atmosphere")

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(26.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(
                Brush.verticalGradient(
                    colors = listOf(props.zenithColor, props.horizonColor)
                )
            )
    )

    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(
            text = "Sky Mode",
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        Box {
            Surface(
                shape = RoundedCornerShape(12.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .clickable { skyDropdownOpen = true }
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = props.skyMode.displayLabel,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurface
                    )
                    Text(
                        text = "v",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
            DropdownMenu(
                expanded = skyDropdownOpen,
                onDismissRequest = { skyDropdownOpen = false }
            ) {
                SkyMode.entries.forEach { mode ->
                    DropdownMenuItem(
                        text = { Text(mode.displayLabel) },
                        onClick = {
                            state.updateEnvironment { it.copy(skyMode = mode) }
                            skyDropdownOpen = false
                        }
                    )
                }
            }
        }
    }

    Surface(
        shape = RoundedCornerShape(14.dp),
        color = MaterialTheme.colorScheme.surfaceContainer
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Icon(
                        imageVector = if (tod.isDaytime) BbeIcons.Sun else BbeIcons.Moon,
                        contentDescription = tod.celestialLabel,
                        modifier = Modifier.size(16.dp),
                        tint = if (tod.isDaytime) {
                            MaterialTheme.colorScheme.secondary
                        } else {
                            MaterialTheme.colorScheme.primary
                        }
                    )
                    Text(
                        text = "${tod.phaseLabel} (${tod.celestialLabel})",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = MaterialTheme.colorScheme.onSurface
                    )
                }
                Text(
                    text = "${"%.1f".format(props.timeOfDayHours)}h  ${tod.formattedClock}",
                    style = MaterialTheme.typography.labelMedium,
                    fontFamily = FontFamily.Monospace,
                    color = MaterialTheme.colorScheme.primary
                )
            }
            Slider(
                value = props.timeOfDayHours,
                onValueChange = { value ->
                    state.updateEnvironment {
                        it.copy(timeOfDayHours = value, activePresetName = "Custom")
                    }
                },
                valueRange = 0f..24f
            )
        }
    }

    LabeledSlider(
        label = "Turbidity",
        value = props.turbidity,
        valueRange = 1f..10f,
        valueText = "%.2f".format(props.turbidity),
        onValueChange = { value ->
            state.updateEnvironment { it.copy(turbidity = value, activePresetName = "Custom") }
        }
    )

    SectionHeader(title = "Lighting & Tonemapping")

    LabeledSlider(
        label = "GI Intensity",
        value = props.giIntensity,
        valueRange = 0f..3f,
        valueText = "%.2f".format(props.giIntensity),
        onValueChange = { value ->
            state.updateEnvironment { it.copy(giIntensity = value) }
        }
    )

    LabeledSlider(
        label = "AgX Exposure",
        value = props.agxExposure,
        valueRange = 0.2f..3f,
        valueText = "%.2f EV".format(props.agxExposure),
        onValueChange = { value ->
            state.updateEnvironment { it.copy(agxExposure = value) }
        }
    )

    SectionHeader(title = "Sky Color Presets")

    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        DefaultSkyPresets.forEach { preset ->
            val selected = props.activePresetName == preset.name
            FilterChip(
                selected = selected,
                onClick = { state.applySkyPreset(preset) },
                label = {
                    Text(
                        text = preset.name,
                        style = MaterialTheme.typography.labelSmall
                    )
                },
                leadingIcon = {
                    Box(
                        modifier = Modifier
                            .size(10.dp)
                            .clip(CircleShape)
                            .background(preset.swatch)
                    )
                }
            )
        }
    }
}

@Composable
private fun SunLightInspectorSection(
    props: SunLightProps,
    state: EditorStateHolder
) {
    SectionHeader(title = "Directional Sun")

    LabeledSwitch(
        label = "Enabled",
        checked = props.enabled,
        onCheckedChange = { checked ->
            state.updateSelectedSunLight { it.copy(enabled = checked) }
        }
    )
    LabeledSwitch(
        label = "Follow Sky Time",
        checked = props.followSkyTime,
        onCheckedChange = { checked ->
            state.updateSelectedSunLight { it.copy(followSkyTime = checked) }
        }
    )
    LabeledSwitch(
        label = "Cast Shadows",
        checked = props.castShadows,
        onCheckedChange = { checked ->
            state.updateSelectedSunLight { it.copy(castShadows = checked) }
        }
    )
    LabeledSlider(
        label = "Intensity",
        value = props.intensity,
        valueRange = 0f..10f,
        valueText = "%.2f".format(props.intensity),
        onValueChange = { value ->
            state.updateSelectedSunLight { it.copy(intensity = value) }
        }
    )
    LabeledSlider(
        label = "Shadow Distance",
        value = props.shadowDistance,
        valueRange = 10f..250f,
        valueText = "%.0f m".format(props.shadowDistance),
        onValueChange = { value ->
            state.updateSelectedSunLight { it.copy(shadowDistance = value) }
        }
    )
}

@Composable
private fun PointLightInspectorSection(
    props: PointLightProps,
    state: EditorStateHolder
) {
    SectionHeader(title = "Point Light")

    LabeledSwitch(
        label = "Enabled",
        checked = props.enabled,
        onCheckedChange = { checked ->
            state.updateSelectedPointLight { it.copy(enabled = checked) }
        }
    )
    LabeledSwitch(
        label = "Cast Shadows",
        checked = props.castShadows,
        onCheckedChange = { checked ->
            state.updateSelectedPointLight { it.copy(castShadows = checked) }
        }
    )
    LabeledSlider(
        label = "Intensity",
        value = props.intensity,
        valueRange = 0f..10f,
        valueText = "%.2f".format(props.intensity),
        onValueChange = { value ->
            state.updateSelectedPointLight { it.copy(intensity = value) }
        }
    )
    LabeledSlider(
        label = "Range",
        value = props.range,
        valueRange = 1f..50f,
        valueText = "%.1f m".format(props.range),
        onValueChange = { value ->
            state.updateSelectedPointLight { it.copy(range = value) }
        }
    )
}

@Composable
private fun SpotLightInspectorSection(
    props: SpotLightProps,
    state: EditorStateHolder
) {
    SectionHeader(title = "Spot Light")

    LabeledSwitch(
        label = "Enabled",
        checked = props.enabled,
        onCheckedChange = { checked ->
            state.updateSelectedSpotLight { it.copy(enabled = checked) }
        }
    )
    LabeledSwitch(
        label = "Cast Shadows",
        checked = props.castShadows,
        onCheckedChange = { checked ->
            state.updateSelectedSpotLight { it.copy(castShadows = checked) }
        }
    )
    LabeledSlider(
        label = "Intensity",
        value = props.intensity,
        valueRange = 0f..10f,
        valueText = "%.2f".format(props.intensity),
        onValueChange = { value ->
            state.updateSelectedSpotLight { it.copy(intensity = value) }
        }
    )
    LabeledSlider(
        label = "Range",
        value = props.range,
        valueRange = 1f..60f,
        valueText = "%.1f m".format(props.range),
        onValueChange = { value ->
            state.updateSelectedSpotLight { it.copy(range = value) }
        }
    )
    LabeledSlider(
        label = "Cone Angle",
        value = props.coneAngleDeg,
        valueRange = 10f..120f,
        valueText = "%.0f deg".format(props.coneAngleDeg),
        onValueChange = { value ->
            state.updateSelectedSpotLight { it.copy(coneAngleDeg = value) }
        }
    )
}

@Composable
private fun MeshInspectorSection(
    props: MeshProps,
    state: EditorStateHolder
) {
    SectionHeader(title = "Transform")

    LabeledSlider(
        label = "Position X",
        value = props.posX,
        valueRange = -20f..20f,
        valueText = "%.2f".format(props.posX),
        onValueChange = { value ->
            state.updateSelectedMesh { it.copy(posX = value) }
        }
    )
    LabeledSlider(
        label = "Position Y",
        value = props.posY,
        valueRange = -20f..20f,
        valueText = "%.2f".format(props.posY),
        onValueChange = { value ->
            state.updateSelectedMesh { it.copy(posY = value) }
        }
    )
    LabeledSlider(
        label = "Position Z",
        value = props.posZ,
        valueRange = -20f..20f,
        valueText = "%.2f".format(props.posZ),
        onValueChange = { value ->
            state.updateSelectedMesh { it.copy(posZ = value) }
        }
    )

    SectionHeader(title = "PBR Material")

    LabeledSlider(
        label = "Metallic",
        value = props.metallic,
        valueRange = 0f..1f,
        valueText = "%.2f".format(props.metallic),
        onValueChange = { value ->
            state.updateSelectedMesh { it.copy(metallic = value) }
        }
    )
    LabeledSlider(
        label = "Roughness",
        value = props.roughness,
        valueRange = 0.04f..1f,
        valueText = "%.2f".format(props.roughness),
        onValueChange = { value ->
            state.updateSelectedMesh { it.copy(roughness = value) }
        }
    )
}

@Composable
private fun CameraInspectorSection(
    props: CameraProps,
    state: EditorStateHolder
) {
    SectionHeader(title = "Camera")

    LabeledSlider(
        label = "Field of View",
        value = props.fovDeg,
        valueRange = 30f..110f,
        valueText = "%.0f deg".format(props.fovDeg),
        onValueChange = { value ->
            state.updateSelectedCamera { it.copy(fovDeg = value) }
        }
    )
    LabeledSlider(
        label = "Position X",
        value = props.posX,
        valueRange = -30f..30f,
        valueText = "%.2f".format(props.posX),
        onValueChange = { value ->
            state.updateSelectedCamera { it.copy(posX = value) }
        }
    )
    LabeledSlider(
        label = "Position Y",
        value = props.posY,
        valueRange = -30f..30f,
        valueText = "%.2f".format(props.posY),
        onValueChange = { value ->
            state.updateSelectedCamera { it.copy(posY = value) }
        }
    )
    LabeledSlider(
        label = "Position Z",
        value = props.posZ,
        valueRange = -30f..30f,
        valueText = "%.2f".format(props.posZ),
        onValueChange = { value ->
            state.updateSelectedCamera { it.copy(posZ = value) }
        }
    )
}

@Composable
private fun SectionHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.labelLarge,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.primary
    )
}

@Composable
private fun LabeledSwitch(
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface
        )
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange
        )
    }
}

@Composable
private fun LabeledSlider(
    label: String,
    value: Float,
    valueRange: ClosedFloatingPointRange<Float>,
    valueText: String,
    onValueChange: (Float) -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = label,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Text(
                text = valueText,
                style = MaterialTheme.typography.labelMedium,
                fontFamily = FontFamily.Monospace,
                color = MaterialTheme.colorScheme.onSurface
            )
        }
        Slider(
            value = value,
            onValueChange = onValueChange,
            valueRange = valueRange
        )
    }
}
