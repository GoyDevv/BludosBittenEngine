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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private data class FlattenedTreeNode(
    val node: SceneNode,
    val depth: Int,
    val hasChildren: Boolean
)

@Composable
fun SceneHierarchyPanel(
    state: EditorStateHolder,
    modifier: Modifier = Modifier
) {
    var addMenuExpanded by remember { mutableStateOf(false) }
    var searchExpanded by remember { mutableStateOf(false) }
    var rootExpanded by remember { mutableStateOf(true) }
    val collapsedIds = remember { mutableStateMapOf<Int, Boolean>() }
    var renameTarget by remember { mutableStateOf<SceneNode?>(null) }
    var addChildParentId by remember { mutableStateOf<Int?>(null) }

    val visibleTree = remember(state.nodes.toList(), state.hierarchyFilter, collapsedIds.toMap()) {
        val all = state.nodes.toList()
        val q = state.hierarchyFilter.trim()
        if (q.isNotEmpty()) {
            all.filter {
                it.name.contains(q, ignoreCase = true) ||
                    it.kind.displayLabel.contains(q, ignoreCase = true) ||
                    it.tag.contains(q, ignoreCase = true)
            }.map { FlattenedTreeNode(it, 0, false) }
        } else {
            val idSet = all.map { it.id }.toSet()
            val byParent = all.groupBy { n ->
                if (n.parentId != null && n.parentId in idSet) n.parentId else null
            }
            val out = mutableListOf<FlattenedTreeNode>()
            fun visit(parentId: Int?, depth: Int) {
                val children = byParent[parentId].orEmpty()
                for (child in children) {
                    val kids = byParent[child.id].orEmpty()
                    val hasKids = kids.isNotEmpty()
                    out.add(FlattenedTreeNode(child, depth, hasKids))
                    if (hasKids && collapsedIds[child.id] != true) {
                        visit(child.id, depth + 1)
                    }
                }
            }
            visit(null, 0)
            out
        }
    }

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
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Icon(
                    imageVector = BbeIcons.get("layers"),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(13.dp)
                )
                Text(
                    text = "Hierarchy",
                    style = MaterialTheme.typography.labelLarge.copy(
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 11.5.sp
                    ),
                    color = MaterialTheme.colorScheme.onSurface
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(20.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(
                            if (searchExpanded || state.hierarchyFilter.isNotEmpty()) {
                                MaterialTheme.colorScheme.primaryContainer
                            } else {
                                Color.Transparent
                            }
                        )
                        .clickable {
                            searchExpanded = !searchExpanded
                            if (!searchExpanded) state.hierarchyFilter = ""
                        },
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        imageVector = BbeIcons.get("search"),
                        contentDescription = "Filter",
                        tint = if (searchExpanded || state.hierarchyFilter.isNotEmpty()) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                        modifier = Modifier.size(13.dp)
                    )
                }

                Box {
                    Surface(
                        shape = RoundedCornerShape(4.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                        modifier = Modifier
                            .size(20.dp)
                            .clip(RoundedCornerShape(4.dp))
                            .clickable { addMenuExpanded = true }
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                imageVector = BbeIcons.get("add"),
                                contentDescription = "Add Node",
                                tint = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.size(14.dp)
                            )
                        }
                    }

                    DropdownMenu(
                        expanded = addMenuExpanded,
                        onDismissRequest = { addMenuExpanded = false }
                    ) {
                        NodeKind.entries.forEach { kind ->
                            DropdownMenuItem(
                                text = {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                                    ) {
                                        Text(kind.displayLabel, style = MaterialTheme.typography.bodySmall)
                                        Text(
                                            kind.category,
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant
                                        )
                                    }
                                },
                                leadingIcon = {
                                    Icon(
                                        imageVector = BbeIcons.forNodeKind(kind),
                                        contentDescription = null,
                                        tint = nodeAccentColor(kind),
                                        modifier = Modifier.size(15.dp)
                                    )
                                },
                                onClick = {
                                    addMenuExpanded = false
                                    state.addNode(kind, parentId = null)
                                }
                            )
                        }
                    }
                }
            }
        }

        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, thickness = 1.dp)

        AnimatedVisibility(visible = searchExpanded) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 6.dp, vertical = 4.dp)
                    .height(24.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                    .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(4.dp))
                    .padding(horizontal = 6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(modifier = Modifier.weight(1f)) {
                    if (state.hierarchyFilter.isEmpty()) {
                        Text(
                            text = "Filter...",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    BasicTextField(
                        value = state.hierarchyFilter,
                        onValueChange = { state.hierarchyFilter = it },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.labelSmall.copy(
                            color = MaterialTheme.colorScheme.onSurface
                        ),
                        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                        modifier = Modifier.fillMaxWidth()
                    )
                }
                if (state.hierarchyFilter.isNotEmpty()) {
                    Icon(
                        imageVector = BbeIcons.get("close"),
                        contentDescription = "Clear",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .size(12.dp)
                            .clickable { state.hierarchyFilter = "" }
                    )
                }
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 4.dp, vertical = 3.dp)
                .height(25.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(
                    if (state.selectedNodeId < 0) {
                        MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.55f)
                    } else {
                        Color.Transparent
                    }
                )
                .clickable {
                    rootExpanded = !rootExpanded
                    state.selectedNodeId = -1
                    state.rightPanelTab = RightPanelTab.Environment
                }
                .padding(horizontal = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Icon(
                imageVector = BbeIcons.get(if (rootExpanded) "expand_more" else "chevron_right"),
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(13.dp)
            )
            Icon(
                imageVector = BbeIcons.get("cube"),
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(13.dp)
            )
            Text(
                text = "Scene",
                style = MaterialTheme.typography.labelMedium.copy(
                    fontWeight = FontWeight.Medium,
                    fontSize = 11.sp
                ),
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )
            Text(
                text = "${state.nodes.size}",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }

        if (rootExpanded) {
            if (visibleTree.isEmpty()) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(10.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Text(
                            text = if (state.nodes.isEmpty()) "Empty Scene" else "No Matches",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                        if (state.nodes.isEmpty()) {
                            Text(
                                text = "Tap + to add",
                                style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.5.sp),
                                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f)
                            )
                        }
                    }
                }
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(start = 6.dp, end = 4.dp, top = 1.dp, bottom = 6.dp),
                    verticalArrangement = Arrangement.spacedBy(1.dp)
                ) {
                    items(visibleTree, key = { it.node.id }) { item ->
                        val node = item.node
                        val isCollapsed = collapsedIds[node.id] == true
                        CompactNodeRow(
                            node = node,
                            depth = item.depth,
                            hasChildren = item.hasChildren,
                            expanded = !isCollapsed,
                            selected = node.id == state.selectedNodeId,
                            onToggleExpand = { collapsedIds[node.id] = !isCollapsed },
                            onSelect = { state.selectNode(node.id) },
                            onToggleVisible = { state.toggleVisibility(node.id) },
                            onRename = { renameTarget = node },
                            onDuplicate = { state.duplicateNode(node.id) },
                            onAddChild = { addChildParentId = node.id },
                            onFocus = {
                                val pos = state.nodeWorldPosition(node.id)
                                if (pos != null) {
                                    safeJni { BbeNativeBridge.focusCameraOn(pos.first, pos.second, pos.third, 6.0f) }
                                }
                            },
                            onMoveUp = { state.moveNodeUp(node.id) },
                            onMoveDown = { state.moveNodeDown(node.id) },
                            onUnparent = { state.reparentNode(node.id, null) },
                            onToggleLock = { state.toggleLock(node.id) },
                            onDelete = { state.removeNode(node.id) }
                        )
                    }
                }
            }
        }
    }

    renameTarget?.let { target ->
        var text by remember(target.id) { mutableStateOf(target.name) }
        AlertDialog(
            onDismissRequest = { renameTarget = null },
            containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            title = { Text("Rename Node", style = MaterialTheme.typography.titleSmall) },
            text = {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    singleLine = true,
                    label = { Text("Name") }
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        state.renameNode(target.id, text)
                        renameTarget = null
                    }
                ) { Text("Rename") }
            },
            dismissButton = {
                TextButton(onClick = { renameTarget = null }) { Text("Cancel") }
            }
        )
    }

    addChildParentId?.let { parentId ->
        val parentName = state.nodes.firstOrNull { it.id == parentId }?.name ?: "Node"
        AlertDialog(
            onDismissRequest = { addChildParentId = null },
            containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            title = { Text("Add Child to $parentName", style = MaterialTheme.typography.titleSmall) },
            text = {
                LazyColumn(
                    modifier = Modifier.height(220.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp)
                ) {
                    items(NodeKind.entries.filter { it != NodeKind.Environment }) { kind ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(5.dp))
                                .clickable {
                                    state.addNode(kind, parentId = parentId)
                                    collapsedIds[parentId] = false
                                    addChildParentId = null
                                }
                                .padding(horizontal = 8.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Icon(
                                imageVector = BbeIcons.forNodeKind(kind),
                                contentDescription = null,
                                tint = nodeAccentColor(kind),
                                modifier = Modifier.size(16.dp)
                            )
                            Text(
                                text = kind.displayLabel,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.weight(1f)
                            )
                            Text(
                                text = kind.category,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { addChildParentId = null }) { Text("Close") }
            }
        )
    }
}

@Composable
private fun CompactNodeRow(
    node: SceneNode,
    depth: Int,
    hasChildren: Boolean,
    expanded: Boolean,
    selected: Boolean,
    onToggleExpand: () -> Unit,
    onSelect: () -> Unit,
    onToggleVisible: () -> Unit,
    onRename: () -> Unit,
    onDuplicate: () -> Unit,
    onAddChild: () -> Unit,
    onFocus: () -> Unit,
    onMoveUp: () -> Unit,
    onMoveDown: () -> Unit,
    onUnparent: () -> Unit,
    onToggleLock: () -> Unit,
    onDelete: () -> Unit
) {
    var menuOpen by remember { mutableStateOf(false) }
    val bgColor = if (selected) {
        MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.72f)
    } else {
        Color.Transparent
    }
    val accent = nodeAccentColor(node.kind)
    val indentDp = (6 + depth * 12).dp

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(25.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(bgColor)
            .clickable(onClick = onSelect)
            .padding(start = indentDp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        if (hasChildren) {
            Icon(
                imageVector = BbeIcons.get(if (expanded) "expand_more" else "chevron_right"),
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier
                    .size(12.dp)
                    .clickable(onClick = onToggleExpand)
            )
        } else {
            Box(
                modifier = Modifier
                    .width(6.dp)
                    .height(1.dp)
                    .background(MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f))
            )
        }

        Icon(
            imageVector = if (node.iconKey.isNotEmpty()) BbeIcons.get(node.iconKey) else BbeIcons.forNodeKind(node.kind),
            contentDescription = node.kind.displayLabel,
            tint = if (node.visible) accent else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.4f),
            modifier = Modifier.size(13.dp)
        )
        Text(
            text = node.name,
            style = MaterialTheme.typography.bodySmall.copy(
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                fontSize = 11.sp
            ),
            color = if (node.visible) {
                MaterialTheme.colorScheme.onSurface
            } else {
                MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.48f)
            },
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f)
        )
        Icon(
            imageVector = BbeIcons.get(if (node.visible) "visibility" else "visibility_off"),
            contentDescription = "Visibility",
            tint = if (node.visible) {
                MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.72f)
            } else {
                MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.32f)
            },
            modifier = Modifier
                .size(12.dp)
                .clickable(onClick = onToggleVisible)
        )
        if (selected && node.kind != NodeKind.Environment) {
            Icon(
                imageVector = BbeIcons.get("copy"),
                contentDescription = "Duplicate",
                tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.85f),
                modifier = Modifier
                    .size(12.dp)
                    .clickable(onClick = onDuplicate)
            )
            Icon(
                imageVector = BbeIcons.get("delete"),
                contentDescription = "Delete",
                tint = MaterialTheme.colorScheme.error.copy(alpha = 0.85f),
                modifier = Modifier
                    .size(12.dp)
                    .clickable(onClick = onDelete)
            )
        }
        if (selected || node.locked) {
            Box {
                Icon(
                    imageVector = BbeIcons.get(if (node.locked) "lock" else "more_vert"),
                    contentDescription = "Node Actions",
                    tint = if (node.locked) BbeColors.AccentAmber else MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier
                        .size(13.dp)
                        .clickable { menuOpen = true }
                )
                DropdownMenu(
                    expanded = menuOpen,
                    onDismissRequest = { menuOpen = false }
                ) {
                    DropdownMenuItem(
                        text = { Text("Rename", style = MaterialTheme.typography.bodySmall) },
                        onClick = { menuOpen = false; onRename() }
                    )
                    if (node.kind != NodeKind.Environment) {
                        DropdownMenuItem(
                            text = { Text("Duplicate", style = MaterialTheme.typography.bodySmall) },
                            onClick = { menuOpen = false; onDuplicate() }
                        )
                    }
                    DropdownMenuItem(
                        text = { Text("Add Child...", style = MaterialTheme.typography.bodySmall) },
                        onClick = { menuOpen = false; onAddChild() }
                    )
                    DropdownMenuItem(
                        text = { Text("Focus Camera", style = MaterialTheme.typography.bodySmall) },
                        onClick = { menuOpen = false; onFocus() }
                    )
                    DropdownMenuItem(
                        text = { Text("Move Up", style = MaterialTheme.typography.bodySmall) },
                        onClick = { menuOpen = false; onMoveUp() }
                    )
                    DropdownMenuItem(
                        text = { Text("Move Down", style = MaterialTheme.typography.bodySmall) },
                        onClick = { menuOpen = false; onMoveDown() }
                    )
                    if (node.parentId != null) {
                        DropdownMenuItem(
                            text = { Text("Unparent to Root", style = MaterialTheme.typography.bodySmall) },
                            onClick = { menuOpen = false; onUnparent() }
                        )
                    }
                    DropdownMenuItem(
                        text = { Text(if (node.locked) "Unlock" else "Lock", style = MaterialTheme.typography.bodySmall) },
                        onClick = { menuOpen = false; onToggleLock() }
                    )
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    DropdownMenuItem(
                        text = { Text("Delete", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error) },
                        onClick = { menuOpen = false; onDelete() }
                    )
                }
            }
        }
    }
}

private fun nodeAccentColor(kind: NodeKind): Color = when (kind) {
    NodeKind.Environment -> BbeColors.AccentCyan
    NodeKind.SunLight -> BbeColors.AccentAmber
    NodeKind.PointLight -> Color(0xFFFFD54F)
    NodeKind.SpotLight -> Color(0xFFFFB74D)
    NodeKind.Camera -> Color(0xFFB39DDB)
    NodeKind.Cube -> Color(0xFF64B5F6)
    NodeKind.Sphere -> Color(0xFF4DD0E1)
    NodeKind.Cylinder -> Color(0xFFFFB74D)
    NodeKind.Capsule -> Color(0xFF81C784)
    NodeKind.Plane -> Color(0xFF4DB6AC)
    NodeKind.AudioSource -> Color(0xFFF06292)
    NodeKind.TriggerZone -> Color(0xFFAED581)
    NodeKind.Empty -> Color(0xFF90A4AE)
    NodeKind.Sprite2D -> Color(0xFF4FC3F7)
    NodeKind.Camera2D -> Color(0xFF9575CD)
    NodeKind.Tilemap2D -> Color(0xFF56C596)
    NodeKind.UiPanel -> Color(0xFF66BB6A)
    NodeKind.UiLabel -> Color(0xFF81C784)
    NodeKind.UiButton -> Color(0xFF4CAF50)
    NodeKind.UiProgressBar -> Color(0xFF26A69A)
    NodeKind.UiJoystick -> Color(0xFF29B6F6)
    NodeKind.ParticleEmitter -> Color(0xFFFFB74D)
}
