use crate::icons;
use crate::modal::show_draggable_modal;
use crate::model::{NodeKind, SceneDocument, SceneNode};
use crate::studio::{BbeStudioUi, BottomTab, ScriptTab};
use crate::theme::Palette;
use egui::{
    Align, Area, Button, Color32, CornerRadius, FontId, Frame, Id, Key, Label, Layout, Margin,
    Order, Pos2, Rect, Response, RichText, ScrollArea, Sense, Stroke, TextEdit, UiBuilder, Vec2,
    pos2, vec2,
};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

pub const LONG_PRESS_DURATION_SECS: f64 = 0.42;
pub const LONG_PRESS_MAX_DRAG_PX: f32 = 10.0;
pub const CONTEXT_MENU_MAX_HEIGHT: f32 = 260.0;
pub const CONTEXT_MENU_WIDTH: f32 = 204.0;
const TREE_ROW_HEIGHT: f32 = 24.0;
const TREE_ROW_SPACING: f32 = 2.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExplorerContextAction {
    AddChildNode(u32),
    Duplicate(u32),
    Rename(u32),
    CopyNode(u32),
    CutNode(u32),
    PasteNode(u32),
    FocusCamera(u32),
    ToggleVisibility(u32),
    ToggleLock(u32),
    UnparentToRoot(u32),
    GroupSelected,
    Ungroup(u32),
    Delete(u32),
    DeleteSelected,
    DuplicateSelected,
    ToggleVisibilitySelected,
    ToggleLockSelected,
    UnparentSelected,
    SaveBranchAsPrefab(u32),
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ExplorerLongPressState {
    pub node_id: u32,
    pub start_pos: Pos2,
    pub start_time: f64,
    pub triggered: bool,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ExplorerContextMenuState {
    pub node_id: u32,
    pub anchor_pos: Pos2,
    pub opened_at: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ExplorerInteractionState {
    pub multi_select_mode: bool,
    pub multi_selected_ids: HashSet<u32>,
    pub long_press: Option<ExplorerLongPressState>,
    pub context_menu: Option<ExplorerContextMenuState>,
    pub clipboard_has_node: bool,
    cached_tree: Option<(u64, std::sync::Arc<ExplorerTreeCache>)>,
}

impl ExplorerInteractionState {
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_multi_select_mode(
        &mut self,
        enabled: bool,
        current_selected: Option<u32>,
    ) -> Option<u32> {
        self.multi_select_mode = enabled;
        if enabled {
            if self.multi_selected_ids.is_empty() {
                if let Some(id) = current_selected {
                    self.multi_selected_ids.insert(id);
                }
            }
            current_selected
        } else {
            let collapsed = current_selected
                .filter(|id| self.multi_selected_ids.contains(id))
                .or_else(|| self.multi_selected_ids.iter().copied().min())
                .or(current_selected);
            self.multi_selected_ids.clear();
            collapsed
        }
    }

    pub fn toggle_multi_selection(&mut self, node_id: u32) -> bool {
        if self.multi_selected_ids.remove(&node_id) {
            false
        } else {
            self.multi_selected_ids.insert(node_id);
            true
        }
    }

    pub fn clear_multi_selection(&mut self) {
        self.multi_selected_ids.clear();
    }

    pub fn selected_count(&self) -> usize {
        self.multi_selected_ids.len()
    }

    pub fn close_context_menu(&mut self) {
        self.context_menu = None;
    }

    pub fn is_context_menu_open(&self) -> bool {
        self.context_menu.is_some()
    }

    pub fn prune_missing_nodes(&mut self, scene: &SceneDocument) {
        self.multi_selected_ids
            .retain(|id| scene.node_by_id(*id).is_some());
        if let Some(menu) = self.context_menu {
            if scene.node_by_id(menu.node_id).is_none() {
                self.context_menu = None;
            }
        }
        if let Some(lp) = self.long_press {
            if scene.node_by_id(lp.node_id).is_none() {
                self.long_press = None;
            }
        }
    }

    fn get_or_build_tree_cache(
        &mut self,
        scene: &SceneDocument,
    ) -> std::sync::Arc<ExplorerTreeCache> {
        let fp = scene_tree_fingerprint(scene);
        if let Some((cached_fp, ref cache)) = self.cached_tree {
            if cached_fp == fp {
                return std::sync::Arc::clone(cache);
            }
        }
        let built = std::sync::Arc::new(ExplorerTreeCache::build(scene));
        self.cached_tree = Some((fp, std::sync::Arc::clone(&built)));
        built
    }

    fn prune_missing_nodes_cached(&mut self, cache: &ExplorerTreeCache) {
        self.multi_selected_ids.retain(|id| cache.contains(*id));
        if let Some(menu) = self.context_menu {
            if !cache.contains(menu.node_id) {
                self.context_menu = None;
            }
        }
        if let Some(lp) = self.long_press {
            if !cache.contains(lp.node_id) {
                self.long_press = None;
            }
        }
    }
}

fn scene_tree_fingerprint(scene: &SceneDocument) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x100000001b3);
    };
    mix(&mut h, scene.nodes.len() as u64);
    for node in &scene.nodes {
        mix(&mut h, node.id as u64);
        mix(&mut h, node.parent_id.map_or(u64::MAX, |p| p as u64));
        mix(
            &mut h,
            (node.visible as u64) | ((node.locked as u64) << 1),
        );
    }
    h
}

#[derive(Debug)]
struct ExplorerTreeCache {
    index_by_id: HashMap<u32, usize>,
    children_by_parent: HashMap<Option<u32>, Vec<u32>>,
    effectively_visible: HashMap<u32, bool>,
    effectively_locked: HashMap<u32, bool>,
}

impl ExplorerTreeCache {
    fn build(scene: &SceneDocument) -> Self {
        let len = scene.nodes.len();
        let mut index_by_id = HashMap::with_capacity(len);
        let mut children_by_parent: HashMap<Option<u32>, Vec<u32>> = HashMap::new();
        for (idx, node) in scene.nodes.iter().enumerate() {
            index_by_id.insert(node.id, idx);
            children_by_parent
                .entry(node.parent_id)
                .or_default()
                .push(node.id);
        }
        let mut effectively_visible = HashMap::with_capacity(len);
        let mut effectively_locked = HashMap::with_capacity(len);
        let mut stack: Vec<(u32, bool, bool)> = Vec::with_capacity(len);
        if let Some(roots) = children_by_parent.get(&None) {
            for &root_id in roots.iter().rev() {
                stack.push((root_id, true, false));
            }
        }
        let drain_stack = |stack: &mut Vec<(u32, bool, bool)>,
                           effectively_visible: &mut HashMap<u32, bool>,
                           effectively_locked: &mut HashMap<u32, bool>| {
            while let Some((id, parent_visible, parent_locked)) = stack.pop() {
                if effectively_visible.contains_key(&id) {
                    continue;
                }
                let Some(&idx) = index_by_id.get(&id) else {
                    continue;
                };
                let node = &scene.nodes[idx];
                let eff_vis = parent_visible && node.visible;
                let eff_lock = parent_locked || node.locked;
                effectively_visible.insert(id, eff_vis);
                effectively_locked.insert(id, eff_lock);
                if let Some(children) = children_by_parent.get(&Some(id)) {
                    for &child_id in children.iter().rev() {
                        stack.push((child_id, eff_vis, eff_lock));
                    }
                }
            }
        };
        drain_stack(&mut stack, &mut effectively_visible, &mut effectively_locked);
        if effectively_visible.len() < len {
            for node in &scene.nodes {
                if !effectively_visible.contains_key(&node.id)
                    && node
                        .parent_id
                        .map_or(true, |pid| !index_by_id.contains_key(&pid))
                {
                    stack.push((node.id, true, false));
                }
            }
            drain_stack(&mut stack, &mut effectively_visible, &mut effectively_locked);
            if effectively_visible.len() < len {
                for node in &scene.nodes {
                    if !effectively_visible.contains_key(&node.id) {
                        effectively_visible.insert(node.id, node.visible);
                        effectively_locked.insert(node.id, node.locked);
                    }
                }
            }
        }
        Self {
            index_by_id,
            children_by_parent,
            effectively_visible,
            effectively_locked,
        }
    }

    fn node<'a>(&self, scene: &'a SceneDocument, id: u32) -> Option<&'a SceneNode> {
        self.index_by_id
            .get(&id)
            .and_then(|&idx| scene.nodes.get(idx))
    }

    fn contains(&self, id: u32) -> bool {
        self.index_by_id.contains_key(&id)
    }

    fn children(&self, parent_id: Option<u32>) -> &[u32] {
        self.children_by_parent
            .get(&parent_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn has_children(&self, id: u32) -> bool {
        !self.children(Some(id)).is_empty()
    }

    #[allow(dead_code)]
    fn is_effectively_visible(&self, id: u32) -> bool {
        self.effectively_visible.get(&id).copied().unwrap_or(false)
    }

    fn is_effectively_locked(&self, id: u32) -> bool {
        self.effectively_locked.get(&id).copied().unwrap_or(false)
    }

    fn can_reparent(&self, scene: &SceneDocument, node_id: u32, new_parent_id: u32) -> bool {
        if node_id == new_parent_id {
            return false;
        }
        let Some(node) = self.node(scene, node_id) else {
            return false;
        };
        if node.kind == NodeKind::Environment {
            return false;
        }
        if !self.contains(new_parent_id) {
            return false;
        }
        let mut cur = Some(new_parent_id);
        let mut steps = 0usize;
        while let Some(id) = cur {
            if id == node_id {
                return false;
            }
            if steps > scene.nodes.len() {
                return false;
            }
            steps += 1;
            cur = self.node(scene, id).and_then(|n| n.parent_id);
        }
        true
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct FlatTreeRow {
    id: u32,
    depth: usize,
    eff_visible: bool,
    eff_locked: bool,
    has_children: bool,
    is_expanded: bool,
}

#[derive(Copy, Clone)]
struct TreeInputSnapshot {
    now: f64,
    primary_down: bool,
    pointer_pos: Option<Pos2>,
    pointer_released: bool,
}

pub fn clamp_popup_pos(anchor: Pos2, popup_size: Vec2, screen: Rect) -> Pos2 {
    let margin = 6.0;
    let max_x = (screen.right() - popup_size.x - margin).max(screen.left() + margin);
    let max_y = (screen.bottom() - popup_size.y - margin).max(screen.top() + margin);
    pos2(
        anchor.x.clamp(screen.left() + margin, max_x),
        anchor.y.clamp(screen.top() + margin, max_y),
    )
}

pub const CREATE_NODE_CATEGORIES: &[(&str, &[NodeKind])] = &[
    (
        "3D / Geometry",
        &[
            NodeKind::Node3D,
            NodeKind::Mesh3D,
            NodeKind::Cube,
            NodeKind::Sphere,
            NodeKind::Cylinder,
            NodeKind::Capsule,
            NodeKind::Plane,
            NodeKind::Spline3D,
            NodeKind::Decal,
            NodeKind::Billboard3D,
        ],
    ),
    (
        "Animation & Rigging",
        &[
            NodeKind::Skeleton3D,
            NodeKind::Bone3D,
            NodeKind::AnimationPlayer,
        ],
    ),
    (
        "Physics & Gameplay",
        &[
            NodeKind::CharacterBody3D,
            NodeKind::Joint3D,
            NodeKind::TriggerZone,
            NodeKind::SpawnPoint,
            NodeKind::NavigationRegion3D,
            NodeKind::WindZone3D,
        ],
    ),
    (
        "World & FX",
        &[
            NodeKind::Camera,
            NodeKind::AudioSource,
            NodeKind::AudioListener3D,
            NodeKind::ParticleEmitter,
            NodeKind::ReflectionProbe,
            NodeKind::FogVolume3D,
            NodeKind::VolumetricCloud3D,
            NodeKind::WaterVolume3D,
            NodeKind::Occluder3D,
        ],
    ),
    (
        "Lighting",
        &[
            NodeKind::SunLight,
            NodeKind::DirectionalLight,
            NodeKind::PointLight,
            NodeKind::SpotLight,
            NodeKind::AreaLight,
            NodeKind::PointLightLite,
            NodeKind::SpotLightLite,
        ],
    ),
    ("Script", &[NodeKind::Script]),
    (
        "UI",
        &[
            NodeKind::Gui,
            NodeKind::UiFrame,
            NodeKind::UiTextView,
            NodeKind::UiTextButton,
            NodeKind::UiJoyStick,
            NodeKind::UiImageView,
            NodeKind::UiImageButton,
            NodeKind::UiProgressBar,
            NodeKind::UiSlider,
            NodeKind::UiToggle,
            NodeKind::UiPanel,
        ],
    ),
    (
        "2D",
        &[NodeKind::Sprite2D, NodeKind::Camera2D, NodeKind::Tilemap2D],
    ),
];

pub fn node_kind_description(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Environment => "Root scene environment with sky, fog, and post-processing.",
        NodeKind::Node3D => "Empty 3D transform node for grouping and hierarchy organization.",
        NodeKind::Cube => "3D box primitive with PBR material and optional physics.",
        NodeKind::Sphere => "3D sphere primitive with PBR material and optional physics.",
        NodeKind::Cylinder => "3D cylinder primitive with PBR material and optional physics.",
        NodeKind::Capsule => "3D capsule primitive suited for characters and props.",
        NodeKind::Plane => "Flat 3D surface for floors, terrain, and walls.",
        NodeKind::Mesh3D => "Imported 3D mesh asset node with PBR materials and physics.",
        NodeKind::Camera => "3D perspective camera used during playtest.",
        NodeKind::AudioSource => "Spatial or 2D audio emitter for sound effects and music.",
        NodeKind::TriggerZone => "Invisible 3D volume that detects overlapping actors.",
        NodeKind::ParticleEmitter => "Real-time 3D particle emitter for sparks, smoke, and bursts.",
        NodeKind::Decal => "Projected surface decal for signage, grime, and detail overlays.",
        NodeKind::ReflectionProbe => "Local environment probe for crisp specular reflections.",
        NodeKind::Skeleton3D => "Hierarchical 3D bone rig container bound to skinned meshes.",
        NodeKind::Bone3D => "Individual skeleton joint with bind-pose transform and length.",
        NodeKind::AnimationPlayer => "Animation clip controller for rigged skeletons and scene nodes.",
        NodeKind::CharacterBody3D => "Kinematic 3D character controller with slope, step, and jump tuning.",
        NodeKind::Joint3D => "Physical 3D constraint linking rigid bodies via hinge, ball, slider, or spring.",
        NodeKind::SpawnPoint => "Player or actor spawn marker with team, radius, and facing direction.",
        NodeKind::NavigationRegion3D => "Walkable 3D navigation mesh volume for pathfinding agents.",
        NodeKind::AudioListener3D => "Spatial audio receiver anchoring 3D sound attenuation and doppler.",
        NodeKind::Billboard3D => "Camera-facing 3D text label or world-space callout marker.",
        NodeKind::WaterVolume3D => "3D liquid volume with wave ripples, depth tint, and buoyancy.",
        NodeKind::Spline3D => "Smooth 3D curve path for rails, roads, cameras, and patrol routes.",
        NodeKind::FogVolume3D => "Localized volumetric fog box with density, tint, and edge falloff.",
        NodeKind::VolumetricCloud3D => "Placeable 3D volumetric smoke or cloud plume that parts and swirls around moving objects.",
        NodeKind::Occluder3D => "Occlusion culling volume that hides obscured geometry for higher FPS.",
        NodeKind::WindZone3D => "Directional or spherical wind field driving particles and foliage.",
        NodeKind::AreaLight => "Rectangular, disk, or tube area light for soft architectural lighting.",
        NodeKind::SunLight => "Directional sunlight casting shadows across the scene.",
        NodeKind::DirectionalLight => "Directional light source with configurable shadow range and bias.",
        NodeKind::PointLight => "Omnidirectional point light illuminating nearby surfaces.",
        NodeKind::SpotLight => "Focused cone spotlight with adjustable angle and range.",
        NodeKind::PointLightLite => "Lightweight fast-path point light optimized for mobile GPUs.",
        NodeKind::SpotLightLite => "Lightweight fast-path spotlight optimized for mobile GPUs.",
        NodeKind::Script => "Attachable .bb v1.0 script node with on once and on repeat hooks.",
        NodeKind::Gui => "Root GUI container node for all HUD and touch-control UI elements.",
        NodeKind::UiFrame => "Interactive 2D UI panel with background, stroke, radius, and touch drag hooks.",
        NodeKind::UiTextView => "2D text label element with font size, alignment, and live script updates.",
        NodeKind::UiTextButton => "Clickable 2D button with text label and scriptable on_click hooks.",
        NodeKind::UiJoyStick => "Touch virtual joystick returning normalized X/Y axes to .bb scripts.",
        NodeKind::UiImageView => "2D image display element with tint, rounded corners, and stroke.",
        NodeKind::UiImageButton => "Clickable 2D image button with PNG preview, fit modes, hover/pressed tint, and on_click hooks.",
        NodeKind::UiProgressBar => "Animated 2D HUD bar for health, stamina, sanity, or loading progress.",
        NodeKind::UiSlider => "Interactive 2D slider control for settings menus (volume, sensitivity, brightness).",
        NodeKind::UiToggle => "Interactive 2D on/off toggle switch for HUD and game settings.",
        NodeKind::UiPanel => "Styled glass HUD container panel with header bar for menus, inventory, and dialogue.",
        NodeKind::Sprite2D => "2D colored sprite with transform, z-index, and 2D physics.",
        NodeKind::Camera2D => "2D orthographic viewport camera with zoom control.",
        NodeKind::Tilemap2D => "Grid-based 2D tilemap with interactive paint and erase brush.",
    }
}

pub fn node_icon_and_color(kind: NodeKind) -> (&'static str, Color32) {
    match kind {
        NodeKind::Environment => (icons::GLOBE, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::SunLight => (icons::SUN, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::DirectionalLight => (icons::SUN_MEDIUM, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::PointLight => (icons::LIGHTBULB, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::SpotLight => (icons::FLASHLIGHT, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::PointLightLite => (icons::ZAP, Color32::from_rgb(0xF6, 0xD3, 0x65)),
        NodeKind::SpotLightLite => (icons::ZAP, Color32::from_rgb(0xF6, 0xD3, 0x65)),
        NodeKind::Script => (icons::FILE_CODE_2, Color32::from_rgb(0x6E, 0xC8, 0x8E)),
        NodeKind::Gui => (icons::LAYOUT_DASHBOARD, Color32::from_rgb(0xE8, 0xEC, 0xF4)),
        NodeKind::UiFrame => (icons::SQUARE, Color32::from_rgb(0xE8, 0xEC, 0xF4)),
        NodeKind::UiTextView => (icons::TYPE, Color32::from_rgb(0xE8, 0xEC, 0xF4)),
        NodeKind::UiTextButton => (icons::MOUSE_POINTER_2, Color32::from_rgb(0xE8, 0xEC, 0xF4)),
        NodeKind::UiJoyStick => (icons::GAMEPAD_2, Color32::from_rgb(0xE8, 0xEC, 0xF4)),
        NodeKind::UiImageView => (icons::IMAGE, Color32::from_rgb(0xE8, 0xEC, 0xF4)),
        NodeKind::UiImageButton => (icons::IMAGE, Color32::from_rgb(0xE8, 0xEC, 0xF4)),
        NodeKind::UiProgressBar => (icons::SLIDERS_HORIZONTAL, Color32::from_rgb(0x4E, 0xD8, 0x84)),
        NodeKind::UiSlider => (icons::SLIDERS_HORIZONTAL, Color32::from_rgb(0x66, 0xB2, 0xFF)),
        NodeKind::UiToggle => (icons::CHECK, Color32::from_rgb(0x7C, 0xE6, 0xA8)),
        NodeKind::UiPanel => (icons::LAYOUT_GRID, Color32::from_rgb(0xB8, 0xC4, 0xDC)),
        NodeKind::Cube => (icons::BOX, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Sphere => (icons::CIRCLE, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Cylinder | NodeKind::Capsule => {
            (icons::CYLINDER, Color32::from_rgb(0x7C, 0xA8, 0xF0))
        }
        NodeKind::Plane => (icons::SQUARE, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Mesh3D => (icons::CUBOID, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Node3D => (icons::BOXES, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Camera => (icons::CAMERA, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::AudioSource => (icons::VOLUME_2, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::TriggerZone => (icons::TARGET, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::ParticleEmitter => (icons::SPARKLES, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::Decal => (icons::LAYERS, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::ReflectionProbe => (icons::ORBIT, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::Skeleton3D => (icons::GIT_BRANCH, Color32::from_rgb(0xE0, 0x7A, 0xC8)),
        NodeKind::Bone3D => (icons::LINK_2, Color32::from_rgb(0xE0, 0x7A, 0xC8)),
        NodeKind::AnimationPlayer => (icons::CLAPPERBOARD, Color32::from_rgb(0xE0, 0x7A, 0xC8)),
        NodeKind::CharacterBody3D => (icons::USER, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::Joint3D => (icons::LINK, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::SpawnPoint => (icons::FLAG, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::NavigationRegion3D => (icons::COMPASS, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::AudioListener3D => (icons::HEADPHONES, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::Billboard3D => (icons::TAG, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::WaterVolume3D => (icons::WAVES, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::Spline3D => (icons::ACTIVITY, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::FogVolume3D => (icons::CLOUD_FOG, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::VolumetricCloud3D => (icons::CLOUD_FOG, Color32::from_rgb(0xC8, 0xDC, 0xF5)),
        NodeKind::Occluder3D => (icons::SHIELD, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::WindZone3D => (icons::WIND, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::AreaLight => (icons::RECTANGLE_HORIZONTAL, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::Sprite2D => (icons::IMAGE, Color32::from_rgb(0xA8, 0x8B, 0xF5)),
        NodeKind::Camera2D => (icons::CAMERA, Color32::from_rgb(0xA8, 0x8B, 0xF5)),
        NodeKind::Tilemap2D => (icons::GRID_3X3, Color32::from_rgb(0xA8, 0x8B, 0xF5)),
    }
}

pub fn render_create_node_modal(studio: &mut BbeStudioUi, ctx: &egui::Context) {
    if !studio.add_node_popup_open {
        return;
    }

    let parent_banner = studio
        .selected_node_id
        .and_then(|id| studio.scene.node_by_id(id))
        .map(|n| format!("Parent: {} ({})", n.name, n.kind.display_name()))
        .unwrap_or_else(|| "Parent: Environment".to_string());

    let mut create_kind: Option<NodeKind> = None;
    let mut footer_create = false;
    let mut close_now = false;
    let selected_label = studio.create_node_selected.display_name();
    let title = format!("{}  Create New Node", icons::PLUS);

    let modal = show_draggable_modal(
        ctx,
        "bbe_create_node_modal",
        &title,
        vec2(356.0, 420.0),
        false,
        |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            Frame::new()
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        Label::new(
                            RichText::new(&parent_banner)
                                .size(10.0)
                                .color(Palette::TEXT_SECONDARY),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });

            ui.add_space(6.0);
            Frame::new()
                .fill(Palette::BG_INPUT)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(7, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(icons::SEARCH)
                                .size(11.0)
                                .color(Palette::TEXT_MUTED),
                        );
                        let reserve = if studio.create_node_search.is_empty() {
                            2.0
                        } else {
                            18.0
                        };
                        let search_resp = ui.add(
                            TextEdit::singleline(&mut studio.create_node_search)
                                .frame(false)
                                .font(FontId::proportional(10.5))
                                .hint_text("Search node types...")
                                .desired_width((ui.available_width() - reserve).max(60.0)),
                        );
                        if studio.create_node_focus_search {
                            search_resp.request_focus();
                            studio.create_node_focus_search = false;
                        }
                        if !studio.create_node_search.is_empty()
                            && ui
                                .add(
                                    Button::new(
                                        RichText::new(icons::X)
                                            .size(10.5)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                        {
                            studio.create_node_search.clear();
                        }
                    });
                });

            ui.add_space(6.0);
            let query = studio.create_node_search.trim().to_ascii_lowercase();
            let mut first_match: Option<NodeKind> = None;
            let mut selected_visible = false;
            let list_h = (ui.available_height() - 34.0).max(64.0);

            ScrollArea::vertical()
                .id_salt("bbe_create_node_list_scroll")
                .auto_shrink([false, false])
                .max_height(list_h)
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;

                    for (cat_idx, (category, kinds)) in CREATE_NODE_CATEGORIES.iter().enumerate() {
                        let matching: Vec<NodeKind> = kinds
                            .iter()
                            .copied()
                            .filter(|k| {
                                query.is_empty()
                                    || k.display_name().to_ascii_lowercase().contains(&query)
                                    || category.to_ascii_lowercase().contains(&query)
                                    || node_kind_description(*k)
                                        .to_ascii_lowercase()
                                        .contains(&query)
                            })
                            .collect();
                        if matching.is_empty() {
                            continue;
                        }
                        if first_match.is_none() {
                            first_match = matching.first().copied();
                        }

                        let cat_id = Id::new(("bbe_create_cat", cat_idx));
                        let mut cat_open = if !query.is_empty() {
                            true
                        } else {
                            ui.ctx()
                                .data_mut(|d| *d.get_temp_mut_or(cat_id, true))
                        };

                        let arrow = if cat_open {
                            icons::CHEVRON_DOWN
                        } else {
                            icons::CHEVRON_RIGHT
                        };
                        let hdr_resp = Frame::new()
                            .fill(Palette::BG_SURFACE)
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(6, 3))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(format!("{arrow}  {category}"))
                                                .size(10.0)
                                                .strong()
                                                .color(Palette::TEXT_SECONDARY),
                                        )
                                        .selectable(false),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.add(
                                            Label::new(
                                                RichText::new(format!("{}", matching.len()))
                                                    .size(9.5)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .selectable(false),
                                        );
                                    });
                                });
                            })
                            .response;
                        let hdr_click = ui.interact(
                            hdr_resp.rect,
                            Id::new(("bbe_create_cat_hdr", cat_idx)),
                            Sense::click(),
                        );
                        if hdr_click.clicked() && query.is_empty() {
                            cat_open = !cat_open;
                            ui.ctx().data_mut(|d| d.insert_temp(cat_id, cat_open));
                        }

                        if cat_open {
                            for kind in matching {
                                let is_sel = studio.create_node_selected == kind;
                                if is_sel {
                                    selected_visible = true;
                                }
                                let (ic, ic_col) = node_icon_and_color(kind);
                                let (row_rect, click_resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width().max(80.0), 26.0),
                                    Sense::click(),
                                );
                                let row_fill = if is_sel {
                                    Palette::BG_ACTIVE
                                } else if click_resp.hovered() {
                                    Palette::BG_SURFACE
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if row_fill != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        row_fill,
                                    );
                                }
                                if is_sel {
                                    ui.painter().rect_stroke(
                                        row_rect,
                                        CornerRadius::same(4),
                                        Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                let mut quick_add_clicked = false;
                                let inner_row = row_rect.shrink2(vec2(8.0, 2.0));
                                ui.scope_builder(UiBuilder::new().max_rect(inner_row), |ui| {
                                    ui.shrink_clip_rect(inner_row);
                                    ui.horizontal_centered(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.add(
                                            Label::new(
                                                RichText::new(ic).size(12.0).color(ic_col),
                                            )
                                            .selectable(false),
                                        );
                                        ui.add(
                                            Label::new(
                                                RichText::new(kind.display_name())
                                                    .size(10.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .truncate()
                                            .selectable(false),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new(icons::PLUS)
                                                                .size(10.0)
                                                                .strong()
                                                                .color(if is_sel {
                                                                    Palette::BG_DEEP
                                                                } else {
                                                                    Palette::TEXT_PRIMARY
                                                                }),
                                                        )
                                                        .fill(if is_sel {
                                                            Palette::ACCENT
                                                        } else {
                                                            Palette::BG_SURFACE
                                                        })
                                                        .stroke(if is_sel {
                                                            Stroke::NONE
                                                        } else {
                                                            Stroke::new(1.0_f32, Palette::BORDER)
                                                        })
                                                        .corner_radius(CornerRadius::same(4))
                                                        .min_size(vec2(22.0, 18.0)),
                                                    )
                                                    .on_hover_text(format!(
                                                        "Add {}",
                                                        kind.display_name()
                                                    ))
                                                    .clicked()
                                                {
                                                    quick_add_clicked = true;
                                                }
                                                ui.add(
                                                    Label::new(
                                                        RichText::new(kind.badge())
                                                            .size(9.0)
                                                            .color(Palette::TEXT_MUTED),
                                                    )
                                                    .selectable(false),
                                                );
                                            },
                                        );
                                    });
                                });
                                if quick_add_clicked {
                                    studio.create_node_selected = kind;
                                    create_kind = Some(kind);
                                } else if click_resp.double_clicked() {
                                    studio.create_node_selected = kind;
                                    create_kind = Some(kind);
                                } else if click_resp.clicked() {
                                    studio.create_node_selected = kind;
                                }
                            }
                        }
                        ui.add_space(2.0);
                    }
                });

            if !selected_visible {
                if let Some(first) = first_match {
                    studio.create_node_selected = first;
                }
            }

            if ctx.input(|i| i.key_pressed(Key::Enter)) {
                create_kind = Some(studio.create_node_selected);
            }

            ui.add_space(4.0);
            Frame::new()
                .fill(Palette::BG_INPUT)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        Label::new(
                            RichText::new(node_kind_description(studio.create_node_selected))
                                .size(9.5)
                                .color(Palette::TEXT_MUTED),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
        },
        |ui| {
            if ui
                .add(
                    Button::new(
                        RichText::new(format!("Create {selected_label}"))
                            .size(10.5)
                            .strong()
                            .color(Palette::BG_DEEP),
                    )
                    .fill(Palette::ACCENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6))
                    .min_size(vec2(92.0, 26.0)),
                )
                .clicked()
            {
                footer_create = true;
            }
            if ui
                .add(
                    Button::new(
                        RichText::new("Cancel")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(vec2(64.0, 26.0)),
                )
                .clicked()
            {
                close_now = true;
            }
        },
    );

    if footer_create && create_kind.is_none() {
        create_kind = Some(studio.create_node_selected);
    }
    if let Some(kind) = create_kind {
        studio.add_node_and_select(kind);
        studio.add_node_popup_open = false;
    } else if close_now || modal.closed {
        studio.add_node_popup_open = false;
    }
}

fn render_multi_select_pill(ui: &mut egui::Ui, active: bool, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click());
    let fill = if active {
        Palette::BG_ACTIVE
    } else if resp.hovered() {
        Palette::BG_SURFACE
    } else {
        Palette::BG_INPUT
    };
    let stroke_col = if active {
        Palette::ACCENT
    } else if resp.hovered() {
        Palette::BORDER_BRIGHT
    } else {
        Palette::BORDER
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(5), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, stroke_col),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(vec2(5.0, 2.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        ui.shrink_clip_rect(inner);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (cb_rect, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
            if active {
                ui.painter()
                    .rect_filled(cb_rect, CornerRadius::same(2), Palette::ACCENT);
                ui.painter().text(
                    cb_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    icons::CHECK,
                    FontId::proportional(8.5),
                    Palette::BG_DEEP,
                );
            } else {
                ui.painter()
                    .rect_filled(cb_rect, CornerRadius::same(2), Palette::BG_DEEP);
                ui.painter().rect_stroke(
                    cb_rect,
                    CornerRadius::same(2),
                    Stroke::new(1.0_f32, Palette::TEXT_MUTED),
                    egui::StrokeKind::Inside,
                );
            }
            let text = RichText::new("Multi")
                .size(9.5)
                .color(if active {
                    Palette::TEXT_PRIMARY
                } else {
                    Palette::TEXT_SECONDARY
                });
            let text = if active { text.strong() } else { text };
            ui.add(Label::new(text).selectable(false));
        });
    });

    resp.on_hover_text("Toggle Multi-Select")
}

fn render_context_menu_item(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    enabled: bool,
    danger: bool,
) -> bool {
    let row_w = ui.available_width().max(120.0);
    let row_h = 28.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(row_w, row_h), sense);
    if enabled && resp.hovered() {
        let hover_fill = if danger {
            Color32::from_rgba_unmultiplied(0xEB, 0x57, 0x57, 36)
        } else {
            Palette::BG_HOVER
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), hover_fill);
    }

    let icon_col = if !enabled {
        Color32::from_rgb(0x52, 0x56, 0x62)
    } else if danger {
        Palette::DANGER
    } else {
        Palette::TEXT_SECONDARY
    };
    let text_col = if !enabled {
        Color32::from_rgb(0x5A, 0x5E, 0x6B)
    } else if danger {
        Palette::DANGER
    } else {
        Palette::TEXT_PRIMARY
    };

    let inner = rect.shrink2(vec2(8.0, 2.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        ui.shrink_clip_rect(inner);
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add(
                    Label::new(RichText::new(icon).size(11.5).color(icon_col)).selectable(false),
                );
                ui.add(
                    Label::new(RichText::new(label).size(10.5).color(text_col))
                        .truncate()
                        .selectable(false),
                );
            });
        });
    });

    enabled && resp.clicked()
}

fn is_node_effectively_locked(scene: &SceneDocument, id: u32) -> bool {
    let mut current = Some(id);
    let mut steps = 0usize;
    while let Some(cur_id) = current {
        if steps > scene.nodes.len() {
            return false;
        }
        steps += 1;
        let Some(node) = scene.node_by_id(cur_id) else {
            return false;
        };
        if node.locked {
            return true;
        }
        current = node.parent_id;
    }
    false
}

pub fn render_explorer_context_menu(
    studio: &BbeStudioUi,
    ctx: &egui::Context,
    state: &mut ExplorerInteractionState,
) -> Option<ExplorerContextAction> {
    let mut unpack_prefab_id = None;
    render_explorer_context_menu_inner(studio, ctx, state, &mut unpack_prefab_id)
}

fn render_explorer_context_menu_inner(
    studio: &BbeStudioUi,
    ctx: &egui::Context,
    state: &mut ExplorerInteractionState,
    unpack_prefab_id: &mut Option<u32>,
) -> Option<ExplorerContextAction> {
    let menu = state.context_menu?;
    let cache = state.get_or_build_tree_cache(&studio.scene);
    let Some(node) = cache.node(&studio.scene, menu.node_id) else {
        state.close_context_menu();
        return None;
    };

    let screen = ctx.screen_rect();
    let est_size = vec2(CONTEXT_MENU_WIDTH, CONTEXT_MENU_MAX_HEIGHT + 34.0);
    let clamped_pos = clamp_popup_pos(menu.anchor_pos, est_size, screen);

    let node_id = node.id;
    let is_env = node.kind == NodeKind::Environment;
    let is_eff_locked = cache.is_effectively_locked(node_id);
    let is_deletable = node.kind.is_deletable() && !is_eff_locked;
    let env_id = studio.scene.environment_id();
    let can_unparent = !is_env && !is_eff_locked && node.parent_id.is_some_and(|pid| Some(pid) != env_id);
    let can_group = if state.multi_select_mode && !state.multi_selected_ids.is_empty() {
        state.multi_selected_ids.iter().any(|&id| {
            cache
                .node(&studio.scene, id)
                .is_some_and(|n| n.kind != NodeKind::Environment)
                && !cache.is_effectively_locked(id)
        })
    } else {
        studio
            .selected_node_id
            .or(studio.scene.selected_id)
            .or(Some(node_id))
            .and_then(|id| cache.node(&studio.scene, id))
            .is_some_and(|n| {
                n.kind != NodeKind::Environment && !cache.is_effectively_locked(n.id)
            })
    };
    let can_ungroup = !is_env && !is_eff_locked && cache.has_children(node_id);
    let is_prefab = node.prefab_source.is_some();
    let has_clipboard = state.clipboard_has_node;
    let (node_ic, node_ic_col) = node_icon_and_color(node.kind);
    let vis_icon = if node.visible {
        icons::EYE_OFF
    } else {
        icons::EYE
    };
    let lock_icon = if node.locked {
        icons::UNLOCK
    } else {
        icons::LOCK
    };
    let lock_label = if node.locked {
        "Unlock Node"
    } else {
        "Lock Node"
    };
    let is_multi_ctx = state.multi_select_mode && state.multi_selected_ids.len() > 1;
    let any_multi_unlocked = is_multi_ctx
        && state.multi_selected_ids.iter().any(|&id| {
            cache
                .node(&studio.scene, id)
                .is_some_and(|n| n.kind != NodeKind::Environment && !n.locked)
        });
    let any_multi_deletable = is_multi_ctx
        && state.multi_selected_ids.iter().any(|&id| {
            cache
                .node(&studio.scene, id)
                .is_some_and(|n| n.kind.is_deletable())
                && !cache.is_effectively_locked(id)
        });
    let any_multi_unparentable = is_multi_ctx
        && state.multi_selected_ids.iter().any(|&id| {
            !cache.is_effectively_locked(id)
                && cache.node(&studio.scene, id).is_some_and(|n| {
                    n.kind != NodeKind::Environment
                        && n.parent_id.is_some_and(|pid| Some(pid) != env_id)
                })
        });

    let mut emitted: Option<ExplorerContextAction> = None;
    let mut unpack_clicked = false;

    let area_resp = Area::new(Id::new("bbe_explorer_context_menu"))
        .order(Order::Foreground)
        .fixed_pos(clamped_pos)
        .interactable(true)
        .show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::same(6))
                .shadow(ctx.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(CONTEXT_MENU_WIDTH - 12.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.add(
                            Label::new(RichText::new(node_ic).size(11.5).color(node_ic_col))
                                .selectable(false),
                        );
                        ui.add(
                            Label::new(
                                RichText::new(&node.name)
                                    .size(10.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .truncate()
                            .selectable(false),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(node.kind.badge())
                                        .size(8.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .selectable(false),
                            );
                        });
                    });

                    ui.add_space(4.0);
                    let sep_rect = ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
                    ui.painter()
                        .rect_filled(sep_rect, CornerRadius::ZERO, Palette::BORDER);
                    ui.add_space(4.0);

                    ScrollArea::vertical()
                        .id_salt("bbe_explorer_ctx_scroll")
                        .max_height(CONTEXT_MENU_MAX_HEIGHT)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 1.0;

                            if render_context_menu_item(
                                ui,
                                icons::PLUS,
                                "Add Child Node",
                                true,
                                false,
                            ) {
                                emitted = Some(ExplorerContextAction::AddChildNode(node_id));
                            }
                            if is_multi_ctx {
                                if render_context_menu_item(
                                    ui,
                                    icons::COPY,
                                    "Duplicate Selected",
                                    true,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::DuplicateSelected);
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::CLIPBOARD_PASTE,
                                    "Paste Node",
                                    has_clipboard,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::PasteNode(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::FOCUS,
                                    "Focus Camera",
                                    true,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::FocusCamera(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    vis_icon,
                                    "Toggle Visibility",
                                    true,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::ToggleVisibilitySelected);
                                }
                                if render_context_menu_item(
                                    ui,
                                    if any_multi_unlocked { icons::LOCK } else { icons::UNLOCK },
                                    if any_multi_unlocked { "Lock Selected" } else { "Unlock Selected" },
                                    true,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::ToggleLockSelected);
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::BOXES,
                                    "Group Selected",
                                    can_group,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::GroupSelected);
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::OUTDENT,
                                    "Unparent Selected",
                                    any_multi_unparentable,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::UnparentSelected);
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::TRASH_2,
                                    "Delete Selected",
                                    any_multi_deletable,
                                    true,
                            ) {
                                    emitted = Some(ExplorerContextAction::DeleteSelected);
                                }
                            } else {
                                if render_context_menu_item(
                                    ui,
                                    icons::COPY,
                                    "Duplicate",
                                    !is_env,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::Duplicate(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::PEN_TOOL,
                                    "Rename",
                                    !is_env && !is_eff_locked,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::Rename(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::CLIPBOARD_COPY,
                                    "Copy Node",
                                    !is_env,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::CopyNode(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::SCISSORS,
                                    "Cut Node",
                                    !is_env,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::CutNode(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::CLIPBOARD_PASTE,
                                    "Paste Node",
                                    has_clipboard,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::PasteNode(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::FOCUS,
                                    "Focus Camera",
                                    true,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::FocusCamera(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    vis_icon,
                                    "Toggle Visibility",
                                    true,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::ToggleVisibility(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    lock_icon,
                                    lock_label,
                                    !is_env,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::ToggleLock(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::OUTDENT,
                                    "Unparent to Root",
                                    can_unparent,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::UnparentToRoot(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::BOXES,
                                    "Group Selected",
                                    can_group,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::GroupSelected);
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::LAYERS,
                                    "Ungroup",
                                    can_ungroup,
                                    false,
                            ) {
                                    emitted = Some(ExplorerContextAction::Ungroup(node_id));
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::PACKAGE,
                                    "Save Branch as Prefab",
                                    !is_env,
                                    false,
                                ) {
                                    emitted = Some(ExplorerContextAction::SaveBranchAsPrefab(node_id));
                                }
                                if is_prefab
                                    && render_context_menu_item(
                                        ui,
                                        icons::PACKAGE,
                                        "Unpack Prefab",
                                        true,
                                        false,
                                    )
                                {
                                    unpack_clicked = true;
                                }
                                if render_context_menu_item(
                                    ui,
                                    icons::TRASH_2,
                                    "Delete",
                                    is_deletable,
                                    true,
                            ) {
                                    emitted = Some(ExplorerContextAction::Delete(node_id));
                                }
                            }
                        });
                });
        });

    if unpack_clicked {
        *unpack_prefab_id = Some(node_id);
        state.close_context_menu();
        return None;
    }
    if emitted.is_some() {
        state.close_context_menu();
        return emitted;
    }

    let popup_rect = area_resp.response.rect;
    let should_close = ctx.input(|i| {
        if i.key_pressed(Key::Escape) {
            return true;
        }
        if i.time > menu.opened_at && i.pointer.any_pressed() {
            if let Some(pos) = i.pointer.interact_pos() {
                return !popup_rect.contains(pos);
            }
            return true;
        }
        false
    });
    if should_close {
        state.close_context_menu();
    }

    None
}

pub fn render_explorer_card_with_state(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut ExplorerInteractionState,
) -> Vec<ExplorerContextAction> {
    let cache = state.get_or_build_tree_cache(&studio.scene);
    state.prune_missing_nodes_cached(&cache);
    let mut emitted_context_actions = Vec::new();

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        ui.style_mut().interaction.selectable_labels = false;
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_size(vec2(
                    (rect.width() - 16.0).max(40.0),
                    (rect.height() - 16.0).max(40.0),
                ));
                let mut actions = TreeRowActions::default();
                let multi_w = 54.0_f32;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if render_multi_select_pill(ui, state.multi_select_mode, multi_w).clicked() {
                        let next = !state.multi_select_mode;
                        let collapsed =
                            state.set_multi_select_mode(next, studio.selected_node_id);
                        if !next && studio.selected_node_id != collapsed {
                            studio.selected_node_id = collapsed;
                            studio.bump_scene_revision();
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::SHRINK)
                                        .size(10.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Collapse All")
                            .clicked()
                        {
                            let mut to_collapse: Vec<u32> = studio
                                .scene
                                .nodes
                                .iter()
                                .filter(|n| n.parent_id.is_some() && cache.has_children(n.id))
                                .map(|n| n.id)
                                .collect();
                            if to_collapse.is_empty() {
                                to_collapse = studio
                                    .scene
                                    .nodes
                                    .iter()
                                    .filter(|n| cache.has_children(n.id))
                                    .map(|n| n.id)
                                    .collect();
                            }
                            for id in to_collapse {
                                studio.collapsed_nodes.insert(id);
                            }
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::EXPAND)
                                        .size(10.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Expand All")
                            .clicked()
                        {
                            studio.collapsed_nodes.clear();
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::SEARCH)
                                        .size(11.0)
                                        .color(if studio.explorer_search_visible {
                                            Palette::TEXT_PRIMARY
                                        } else {
                                            Palette::TEXT_MUTED
                                        }),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Toggle Search")
                            .clicked()
                        {
                            studio.explorer_search_visible = !studio.explorer_search_visible;
                            if !studio.explorer_search_visible {
                                studio.explorer_search.clear();
                            }
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::PLUS)
                                        .size(12.0)
                                        .color(if studio.add_node_popup_open {
                                            Palette::ACCENT
                                        } else {
                                            Palette::TEXT_PRIMARY
                                        }),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Create New Node")
                            .clicked()
                        {
                            studio.open_create_node_modal();
                        }
                    });
                });

                if let Some(sel_id) = studio.selected_node_id {
                    if let Some(sel_node) = cache.node(&studio.scene, sel_id) {
                        let sel_kind = sel_node.kind;
                        let sel_vis = sel_node.visible;
                        let sel_locked = sel_node.locked;
                        let sel_eff_locked = cache.is_effectively_locked(sel_id);
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if sel_kind != NodeKind::Environment {
                                if ui
                                    .add_enabled(
                                        !sel_eff_locked,
                                        Button::new(
                                            RichText::new(icons::PEN_TOOL)
                                                .size(11.0)
                                                .color(if sel_eff_locked {
                                                    Palette::TEXT_MUTED
                                                } else {
                                                    Palette::TEXT_PRIMARY
                                                }),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Rename Node")
                                    .clicked()
                                {
                                    actions.start_rename = Some(sel_id);
                                }
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::COPY)
                                                .size(11.0)
                                                .color(Palette::TEXT_PRIMARY),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Duplicate Node")
                                    .clicked()
                                {
                                    actions.dup = Some(sel_id);
                                }
                            }
                            let vis_ic = if sel_vis { icons::EYE } else { icons::EYE_OFF };
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(vis_ic)
                                            .size(11.0)
                                            .color(if sel_vis {
                                                Palette::TEXT_PRIMARY
                                            } else {
                                                Palette::TEXT_MUTED
                                            }),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text(if sel_vis { "Hide" } else { "Show" })
                                .clicked()
                            {
                                actions.toggle_vis = Some(sel_id);
                            }
                            if sel_kind != NodeKind::Environment {
                                let lock_ic = if sel_locked { icons::LOCK } else { icons::UNLOCK };
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(lock_ic)
                                                .size(11.0)
                                                .color(if sel_locked {
                                                    Palette::ACCENT
                                                } else {
                                                    Palette::TEXT_MUTED
                                                }),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text(if sel_locked { "Unlock" } else { "Lock" })
                                    .clicked()
                                {
                                    actions.toggle_lock = Some(sel_id);
                                }
                            }
                            if sel_kind.is_script() {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::CODE_2)
                                                .size(11.0)
                                                .color(Color32::from_rgb(0x6E, 0xC8, 0x8E)),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Edit Script")
                                    .clicked()
                                {
                                    actions.open_script = Some(sel_id);
                                }
                            }
                            if sel_kind.is_deletable() {
                                if ui
                                    .add_enabled(
                                        !sel_eff_locked,
                                        Button::new(
                                            RichText::new(icons::TRASH_2)
                                                .size(11.0)
                                                .color(if sel_eff_locked {
                                                    Palette::TEXT_MUTED
                                                } else {
                                                    Palette::DANGER
                                                }),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Delete Node")
                                    .clicked()
                                {
                                    actions.delete = Some(sel_id);
                                }
                            }
                        });
                    }
                }

                if studio.explorer_search_visible {
                    ui.add_space(4.0);
                    let search_w = ui.available_width().max(40.0);
                    Frame::new()
                        .fill(Palette::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(6, 3))
                        .show(ui, |ui| {
                            ui.set_width((search_w - 12.0).max(28.0));
                            ui.horizontal(|ui| {
                                let reserve = if studio.explorer_search.is_empty() {
                                    2.0
                                } else {
                                    16.0
                                };
                                ui.add(
                                    TextEdit::singleline(&mut studio.explorer_search)
                                        .frame(false)
                                        .font(FontId::proportional(10.0))
                                        .hint_text("Search nodes...")
                                        .desired_width((ui.available_width() - reserve).max(24.0)),
                                );
                                if !studio.explorer_search.is_empty()
                                    && ui
                                        .add(
                                            Button::new(
                                                RichText::new(icons::X)
                                                    .size(10.5)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                {
                                    studio.explorer_search.clear();
                                }
                            });
                        });
                }

                if state.multi_select_mode {
                    ui.add_space(4.0);
                    let count = state.selected_count();
                    Frame::new()
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.add(
                                    Label::new(
                                        RichText::new(icons::CHECK_SQUARE)
                                            .size(9.5)
                                            .color(Palette::ACCENT),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    Label::new(
                                        RichText::new(format!("{count} selected"))
                                            .size(9.5)
                                            .color(Palette::TEXT_SECONDARY),
                                    )
                                    .selectable(false),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add_enabled(
                                            count > 0,
                                            Button::new(
                                                RichText::new("Clear")
                                                    .size(9.5)
                                                    .color(if count > 0 {
                                                        Palette::TEXT_PRIMARY
                                                    } else {
                                                        Palette::TEXT_MUTED
                                                    }),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        state.clear_multi_selection();
                                    }
                                });
                            });
                        });
                }

                ui.add_space(6.0);

                let query = studio.explorer_search.trim().to_ascii_lowercase();
                let flat_rows = flatten_explorer_tree(studio, &cache, &query);

                let renaming_id = studio.renaming_node_id;
                let mut rename_buf = studio.rename_node_buf.clone();
                let dragging_id = studio.explorer_drag_node_id;

                let tree_max_h = ui.available_height().max(48.0);
                let input_snap = ui.input(|i| TreeInputSnapshot {
                    now: i.time,
                    primary_down: i.pointer.primary_down(),
                    pointer_pos: i.pointer.interact_pos(),
                    pointer_released: i.pointer.primary_released(),
                });
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = TREE_ROW_SPACING;
                    let viewport_w = ui.available_width().max(40.0);
                    let mut content_w = viewport_w;
                    let font_id = FontId::proportional(10.5);
                    let multi_extra = if state.multi_select_mode { 20.0 } else { 0.0 };
                    let mut top_candidates: [(f32, usize); 3] = [(-1.0, 0); 3];
                    for (ri, row) in flat_rows.iter().enumerate() {
                        if let Some(node) = cache.node(&studio.scene, row.id) {
                            let indent_px = if row.depth > 0 {
                                ((row.depth as f32) * 8.0).min(48.0)
                            } else {
                                0.0
                            };
                            let est_w = indent_px + (node.name.chars().count() as f32) * 6.5;
                            if est_w > top_candidates[2].0 {
                                top_candidates[2] = (est_w, ri);
                                if top_candidates[2].0 > top_candidates[1].0 {
                                    top_candidates.swap(1, 2);
                                }
                                if top_candidates[1].0 > top_candidates[0].0 {
                                    top_candidates.swap(0, 1);
                                }
                            }
                        }
                    }
                    ui.fonts(|f| {
                        for &(est_w, ri) in &top_candidates {
                            if est_w < 0.0 {
                                continue;
                            }
                            let row = &flat_rows[ri];
                            if let Some(node) = cache.node(&studio.scene, row.id) {
                                let indent_px = if row.depth > 0 {
                                    ((row.depth as f32) * 8.0).min(48.0)
                                } else {
                                    0.0
                                };
                                let name_px = f
                                    .layout_no_wrap(
                                        node.name.clone(),
                                        font_id.clone(),
                                        Color32::WHITE,
                                    )
                                    .size()
                                    .x;
                                let row_w =
                                    8.0 + indent_px + 22.0 + multi_extra + 20.0 + name_px + 48.0;
                                if row_w > content_w {
                                    content_w = row_w;
                                }
                            }
                        }
                    });
                    ScrollArea::both()
                        .id_salt("bbe_explorer_tree")
                        .max_height(tree_max_h)
                        .auto_shrink([false, false])
                        .show_rows(ui, TREE_ROW_HEIGHT, flat_rows.len(), |ui, row_range| {
                            ui.set_min_width(content_w);
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = TREE_ROW_SPACING;
                            for row in &flat_rows[row_range] {
                                ui.push_id(row.id, |ui| {
                                    render_tree_node(
                                        studio,
                                        &cache,
                                        ui,
                                        *row,
                                        content_w,
                                        renaming_id,
                                        &mut rename_buf,
                                        dragging_id,
                                        input_snap,
                                        state,
                                        &mut actions,
                                    );
                                });
                            }
                        });
                });

                studio.rename_node_buf = rename_buf;
                if let Some(rename_id) = renaming_id {
                    let still_in_tree = flat_rows.iter().any(|r| r.id == rename_id);
                    if !still_in_tree
                        || !cache.contains(rename_id)
                        || cache.is_effectively_locked(rename_id)
                    {
                        studio.renaming_node_id = None;
                    }
                }

                if let Some((node_id, anchor_pos, opened_at)) = actions.open_context_menu {
                    state.context_menu = Some(ExplorerContextMenuState {
                        node_id,
                        anchor_pos,
                        opened_at,
                    });
                    studio.explorer_drag_node_id = None;
                }

                if let Some(drag_start) = actions.start_drag {
                    if !state.is_context_menu_open() && !cache.is_effectively_locked(drag_start) {
                        studio.explorer_drag_node_id = Some(drag_start);
                    }
                }
                if let Some((child_id, new_parent_id, insert_idx)) = actions.reorder {
                    if !is_node_effectively_locked(&studio.scene, child_id)
                        && studio.scene.can_reparent(child_id, new_parent_id)
                    {
                        let prev_scene = studio.scene.clone();
                        let prev_order: Vec<(u32, Option<u32>)> = studio
                            .scene
                            .nodes
                            .iter()
                            .map(|n| (n.id, n.parent_id))
                            .collect();
                        if studio
                            .scene
                            .reorder_node(child_id, new_parent_id, insert_idx)
                        {
                            let next_order: Vec<(u32, Option<u32>)> = studio
                                .scene
                                .nodes
                                .iter()
                                .map(|n| (n.id, n.parent_id))
                                .collect();
                            if next_order != prev_order {
                                studio.undo_stack.push(prev_scene);
                                studio.expand_ancestors(child_id);
                                studio.dirty = true;
                                studio.bump_scene_revision();
                                studio.log_info(format!("Reordered node #{child_id}"));
                            }
                        }
                    }
                    studio.explorer_drag_node_id = None;
                } else if let Some((child_id, new_parent_id)) = actions.reparent {
                    let already_child = studio
                        .scene
                        .node_by_id(child_id)
                        .is_some_and(|n| n.parent_id == Some(new_parent_id));
                    if !already_child
                        && !is_node_effectively_locked(&studio.scene, child_id)
                        && studio.scene.can_reparent(child_id, new_parent_id)
                    {
                        let prev_scene = studio.scene.clone();
                        if studio.scene.reparent_node(child_id, new_parent_id) {
                            studio.undo_stack.push(prev_scene);
                            studio.expand_ancestors(child_id);
                            studio.dirty = true;
                            studio.bump_scene_revision();
                            studio.log_info(format!("Reparented node #{child_id}"));
                        }
                    }
                    studio.explorer_drag_node_id = None;
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    studio.explorer_drag_node_id = None;
                    state.long_press = None;
                }

                if let Some(id) = actions.toggle_collapse {
                    if !studio.collapsed_nodes.remove(&id) {
                        studio.collapsed_nodes.insert(id);
                    }
                }
                if let Some(id) = actions.toggle_multi {
                    let now_selected = state.toggle_multi_selection(id);
                    if now_selected {
                        if studio.selected_node_id != Some(id) {
                            studio.selected_node_id = Some(id);
                            studio.bump_scene_revision();
                        }
                    } else if studio.selected_node_id == Some(id) {
                        let fallback = state
                            .multi_selected_ids
                            .iter()
                            .copied()
                            .min()
                            .or_else(|| studio.scene.environment_id());
                        if studio.selected_node_id != fallback {
                            studio.selected_node_id = fallback;
                            studio.bump_scene_revision();
                        }
                    }
                }
                if let Some(id) = actions.select {
                    if studio.selected_node_id != Some(id) {
                        studio.selected_node_id = Some(id);
                        studio.bump_scene_revision();
                    }
                    if studio.scene.node_by_id(id).is_some_and(|n| n.kind.is_ui_node()) {
                        studio.ui_mode_active = true;
                        studio.script_mode_active = false;
                        studio.top_ribbon_tab = 2;
                    }
                }
                if let Some(id) = actions.open_script {
                    studio.selected_node_id = Some(id);
                    let existing_path = studio.scene.node_by_id(id).and_then(|n| n.script_path.clone());
                    if let Some(rel) = existing_path {
                        studio.open_script_file(&rel);
                        studio.script_mode_active = true;
                        studio.top_ribbon_tab = 3;
                    } else {
                        studio.bottom_expanded = true;
                        studio.bottom_tab = BottomTab::Script;
                        studio.active_script_tab = ScriptTab::Node(id);
                        studio.refresh_syntax_check();
                    }
                }
                if let Some(id) = actions.start_rename {
                    if let Some(node) = studio.scene.node_by_id(id) {
                        if node.kind != NodeKind::Environment
                            && !is_node_effectively_locked(&studio.scene, id)
                        {
                            studio.renaming_node_id = Some(id);
                            studio.rename_node_buf = node.name.clone();
                        }
                    }
                }
                if let Some((id, new_name)) = actions.commit_rename {
                    let trimmed = new_name.trim().to_string();
                    if !trimmed.is_empty() && !is_node_effectively_locked(&studio.scene, id) {
                        let changed = studio
                            .scene
                            .node_by_id(id)
                            .is_some_and(|n| n.name != trimmed);
                        if changed {
                            studio.push_undo();
                            if let Some(node) = studio.scene.node_by_id_mut(id) {
                                node.name = trimmed;
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }
                    }
                    studio.renaming_node_id = None;
                }
                if actions.cancel_rename {
                    studio.renaming_node_id = None;
                }
                if let Some(id) = actions.toggle_vis {
                    if studio.scene.node_by_id(id).is_some() {
                        studio.push_undo();
                        if let Some(node) = studio.scene.node_by_id_mut(id) {
                            node.visible = !node.visible;
                            studio.dirty = true;
                            studio.bump_scene_revision();
                        }
                    }
                }
                if let Some(id) = actions.toggle_lock {
                    let can_toggle = studio
                        .scene
                        .node_by_id(id)
                        .is_some_and(|n| n.kind != NodeKind::Environment);
                    if can_toggle {
                        studio.push_undo();
                        if let Some(node) = studio.scene.node_by_id_mut(id) {
                            node.locked = !node.locked;
                            studio.dirty = true;
                            studio.bump_scene_revision();
                        }
                    }
                }
                if let Some(id) = actions.dup {
                    studio.duplicate_selected_or(id);
                }
                if let Some(id) = actions.delete {
                    if !is_node_effectively_locked(&studio.scene, id) {
                        studio.delete_node_by_id(id);
                    }
                }
            });
    });

    let mut unpack_prefab_id = None;
    if let Some(ctx_action) =
        render_explorer_context_menu_inner(studio, ui.ctx(), state, &mut unpack_prefab_id)
    {
        emitted_context_actions.push(ctx_action);
    }
    if let Some(id) = unpack_prefab_id {
        if studio
            .scene
            .node_by_id(id)
            .is_some_and(|n| n.prefab_source.is_some())
        {
            studio.push_undo();
            if let Some(node) = studio.scene.node_by_id_mut(id) {
                node.prefab_source = None;
            }
            studio.dirty = true;
            studio.bump_scene_revision();
            studio.log_info(format!("Unpacked prefab on node #{id}"));
        }
    }

    emitted_context_actions
}

#[derive(Default)]
struct TreeRowActions {
    select: Option<u32>,
    toggle_multi: Option<u32>,
    toggle_collapse: Option<u32>,
    toggle_vis: Option<u32>,
    toggle_lock: Option<u32>,
    dup: Option<u32>,
    delete: Option<u32>,
    open_script: Option<u32>,
    start_rename: Option<u32>,
    commit_rename: Option<(u32, String)>,
    cancel_rename: bool,
    start_drag: Option<u32>,
    reparent: Option<(u32, u32)>,
    reorder: Option<(u32, u32, usize)>,
    open_context_menu: Option<(u32, Pos2, f64)>,
}

fn mark_matching_subtrees(
    scene: &SceneDocument,
    cache: &ExplorerTreeCache,
    node_id: u32,
    query: &str,
    out: &mut HashSet<u32>,
    visited: &mut HashSet<u32>,
) -> bool {
    if !visited.insert(node_id) {
        return out.contains(&node_id);
    }
    let mut matched = cache.node(scene, node_id).is_some_and(|node| {
        node.name.to_ascii_lowercase().contains(query)
            || node.kind.display_name().to_ascii_lowercase().contains(query)
    });
    for &child_id in cache.children(Some(node_id)) {
        if mark_matching_subtrees(scene, cache, child_id, query, out, visited) {
            matched = true;
        }
    }
    if matched {
        out.insert(node_id);
    }
    matched
}

#[allow(clippy::too_many_arguments)]
fn flatten_tree_node(
    studio: &BbeStudioUi,
    cache: &ExplorerTreeCache,
    node_id: u32,
    depth: usize,
    parent_visible: bool,
    parent_locked: bool,
    query: &str,
    matching: Option<&HashSet<u32>>,
    visited: &mut HashSet<u32>,
    out: &mut Vec<FlatTreeRow>,
) {
    if !visited.insert(node_id) {
        return;
    }
    if let Some(m) = matching {
        if !m.contains(&node_id) {
            return;
        }
    }
    let Some(node) = cache.node(&studio.scene, node_id) else {
        return;
    };
    let eff_visible = parent_visible && node.visible;
    let eff_locked = parent_locked || node.locked;
    let children = cache.children(Some(node_id));
    let has_children = !children.is_empty();
    let is_expanded = !studio.collapsed_nodes.contains(&node_id) || !query.is_empty();
    out.push(FlatTreeRow {
        id: node_id,
        depth,
        eff_visible,
        eff_locked,
        has_children,
        is_expanded,
    });
    if is_expanded {
        for &child_id in children {
            flatten_tree_node(
                studio,
                cache,
                child_id,
                depth + 1,
                eff_visible,
                eff_locked,
                query,
                matching,
                visited,
                out,
            );
        }
    }
}

fn flatten_explorer_tree(
    studio: &BbeStudioUi,
    cache: &ExplorerTreeCache,
    query: &str,
) -> Vec<FlatTreeRow> {
    let mut roots: Vec<u32> = cache.children(None).to_vec();
    roots.sort_by_key(|id| {
        cache
            .node(&studio.scene, *id)
            .map(|n| match n.kind {
                NodeKind::Environment => 0,
                _ => 2,
            })
            .unwrap_or(3)
    });

    let matching = if query.is_empty() {
        None
    } else {
        let mut matched_set = HashSet::new();
        let mut visited = HashSet::with_capacity(studio.scene.nodes.len());
        for &root_id in &roots {
            mark_matching_subtrees(
                &studio.scene,
                cache,
                root_id,
                query,
                &mut matched_set,
                &mut visited,
            );
        }
        Some(matched_set)
    };

    let mut out = Vec::with_capacity(studio.scene.nodes.len());
    let mut visited = HashSet::with_capacity(studio.scene.nodes.len());
    for root_id in roots {
        flatten_tree_node(
            studio,
            cache,
            root_id,
            0,
            true,
            false,
            query,
            matching.as_ref(),
            &mut visited,
            &mut out,
        );
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_tree_node(
    studio: &BbeStudioUi,
    cache: &ExplorerTreeCache,
    ui: &mut egui::Ui,
    row: FlatTreeRow,
    content_w: f32,
    renaming_id: Option<u32>,
    rename_buf: &mut String,
    dragging_id: Option<u32>,
    input: TreeInputSnapshot,
    state: &mut ExplorerInteractionState,
    actions: &mut TreeRowActions,
) {
    let node_id = row.id;
    let Some(node) = cache.node(&studio.scene, node_id) else {
        return;
    };
    let depth = row.depth;
    let has_children = row.has_children;
    let is_expanded = row.is_expanded;
    let effectively_visible = row.eff_visible;
    let effectively_locked = row.eff_locked;
    let is_selected = studio.selected_node_id == Some(node_id);
    let multi_mode = state.multi_select_mode;
    let is_multi_selected = multi_mode && state.multi_selected_ids.contains(&node_id);
    let is_renaming = renaming_id == Some(node_id);
    let (icon_glyph, base_icon_col) = node_icon_and_color(node.kind);

    let TreeInputSnapshot {
        now,
        primary_down,
        pointer_pos,
        pointer_released,
    } = input;
    let row_h = TREE_ROW_HEIGHT;
    let avail_w = content_w.max(ui.available_width()).max(40.0);
    let row_sense = Sense::click();
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(avail_w, row_h), row_sense);

    let can_drop_onto = dragging_id.is_some_and(|did| cache.can_reparent(&studio.scene, did, node_id));
    let can_drop_sibling = dragging_id.is_some_and(|did| {
        did != node_id
            && node
                .parent_id
                .is_some_and(|pid| cache.can_reparent(&studio.scene, did, pid))
    });
    let drop_zone: Option<u8> = if let Some(p) = pointer_pos {
        if row_rect.contains(p) && (can_drop_onto || can_drop_sibling) {
            let rel_y = ((p.y - row_rect.top()) / row_h.max(1.0)).clamp(0.0, 1.0);
            if can_drop_sibling && rel_y < 0.25 {
                Some(0)
            } else if can_drop_sibling && rel_y > 0.75 {
                Some(2)
            } else if can_drop_onto {
                Some(1)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if let (Some(zone), Some(did)) = (drop_zone, dragging_id) {
        if pointer_released {
            match zone {
                0 | 2 => {
                    if let Some(pid) = node.parent_id {
                        let siblings = cache.children(Some(pid));
                        let pos = siblings.iter().position(|&sid| sid == node_id).unwrap_or(0);
                        let insert_idx = if zone == 0 { pos } else { pos + 1 };
                        actions.reorder = Some((did, pid, insert_idx));
                    }
                }
                _ => {
                    actions.reparent = Some((did, node_id));
                }
            }
        }
    }

    let is_prefab = node.prefab_source.is_some();
    let prefab_accent = Color32::from_rgb(0x5E, 0xC2, 0xD6);
    let drop_onto = drop_zone == Some(1);
    let row_fill = if drop_onto {
        Palette::BG_ACTIVE
    } else if is_multi_selected {
        Palette::BG_ACTIVE
    } else if is_selected {
        Palette::BG_ELEVATED
    } else if row_resp.hovered() {
        Palette::BG_SURFACE
    } else if is_prefab {
        Color32::from_rgba_unmultiplied(0x5E, 0xC2, 0xD6, 18)
    } else {
        Color32::TRANSPARENT
    };
    if row_fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(4), row_fill);
    }
    if drop_zone == Some(0) {
        ui.painter().line_segment(
            [
                pos2(row_rect.left() + 4.0, row_rect.top()),
                pos2(row_rect.right() - 4.0, row_rect.top()),
            ],
            Stroke::new(2.0_f32, Palette::ACCENT),
        );
    } else if drop_zone == Some(2) {
        ui.painter().line_segment(
            [
                pos2(row_rect.left() + 4.0, row_rect.bottom()),
                pos2(row_rect.right() - 4.0, row_rect.bottom()),
            ],
            Stroke::new(2.0_f32, Palette::ACCENT),
        );
    } else if drop_onto {
        ui.painter().rect_stroke(
            row_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, Palette::ACCENT),
            egui::StrokeKind::Inside,
        );
    } else if is_multi_selected {
        ui.painter().rect_stroke(
            row_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
            egui::StrokeKind::Inside,
        );
    }

    let mut action_clicked = false;
    let inner_rect = row_rect.shrink2(vec2(4.0, 1.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.shrink_clip_rect(inner_rect);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if depth > 0 {
                let indent_px = ((depth as f32) * 8.0).min(48.0);
                ui.add_space(indent_px);
            }

            if has_children {
                let chevron = if is_expanded {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                };
                if ui
                    .add_sized(
                        vec2(18.0, 22.0),
                        Button::new(
                            RichText::new(chevron)
                                .size(12.0)
                                .color(Palette::TEXT_SECONDARY),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    actions.toggle_collapse = Some(node_id);
                    action_clicked = true;
                }
            } else {
                ui.add_space(18.0);
            }

            if multi_mode {
                let (cb_rect, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
                if is_multi_selected {
                    ui.painter()
                        .rect_filled(cb_rect, CornerRadius::same(2), Palette::ACCENT);
                    ui.painter().text(
                        cb_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        icons::CHECK,
                        FontId::proportional(8.5),
                        Palette::BG_DEEP,
                    );
                } else {
                    ui.painter()
                        .rect_filled(cb_rect, CornerRadius::same(2), Palette::BG_INPUT);
                    ui.painter().rect_stroke(
                        cb_rect,
                        CornerRadius::same(2),
                        Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                        egui::StrokeKind::Inside,
                    );
                }
            }

            let can_drag = is_selected
                && !multi_mode
                && node.kind != NodeKind::Environment
                && !effectively_locked;

            let icon_col = if !effectively_visible {
                Palette::TEXT_MUTED
            } else {
                base_icon_col
            };
            ui.add(
                Label::new(RichText::new(icon_glyph).size(11.5).color(icon_col)).selectable(false),
            );

            let trailing_w = {
                let mut w = 0.0;
                if can_drag {
                    w += 24.0;
                }
                if is_prefab {
                    w += 14.0;
                }
                if node.locked && node.kind != NodeKind::Environment {
                    w += 14.0;
                }
                if !node.visible {
                    w += 14.0;
                }
                w
            };

            let name_w = (ui.available_width() - trailing_w).max(24.0);
            if is_renaming {
                let edit_resp = ui.add(
                    TextEdit::singleline(rename_buf)
                        .font(FontId::proportional(10.5))
                        .desired_width(name_w),
                );
                if edit_resp.lost_focus() {
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        actions.cancel_rename = true;
                    } else {
                        actions.commit_rename = Some((node_id, rename_buf.clone()));
                    }
                } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                    actions.commit_rename = Some((node_id, rename_buf.clone()));
                } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                    actions.cancel_rename = true;
                } else {
                    edit_resp.request_focus();
                }
                action_clicked = true;
            } else {
                let name_col = if !effectively_visible {
                    Palette::TEXT_MUTED
                } else if is_prefab && !is_selected && !is_multi_selected {
                    Color32::from_rgb(0x8E, 0xD8, 0xE8)
                } else if is_selected || is_multi_selected {
                    Palette::TEXT_PRIMARY
                } else {
                    Color32::from_rgb(0xD4, 0xD7, 0xDF)
                };
                ui.allocate_ui_with_layout(
                    vec2(name_w, 18.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(RichText::new(&node.name).size(10.5).color(name_col))
                                .wrap_mode(egui::TextWrapMode::Extend)
                                .selectable(false),
                        );
                    },
                );
            }

            if can_drag
                || is_prefab
                || (node.locked && node.kind != NodeKind::Environment)
                || !node.visible
            {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if can_drag {
                        let (grip_rect, grip_resp) =
                            ui.allocate_exact_size(vec2(24.0, 22.0), Sense::drag());
                        let grip_col = if grip_resp.hovered() || grip_resp.dragged() {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        };
                        ui.painter().text(
                            grip_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "≡",
                            FontId::proportional(13.0),
                            grip_col,
                        );
                        if grip_resp.drag_started() {
                            actions.start_drag = Some(node_id);
                            state.long_press = None;
                            action_clicked = true;
                        }
                        grip_resp.on_hover_text("Drag to reparent");
                    }
                    if is_prefab {
                        let pf_col = if effectively_visible {
                            prefab_accent
                        } else {
                            Palette::TEXT_MUTED
                        };
                        let pf_tip = node
                            .prefab_source
                            .as_deref()
                            .map(|src| format!("Prefab: {src}"))
                            .unwrap_or_else(|| "Prefab".to_string());
                        ui.add(
                            Label::new(RichText::new(icons::PACKAGE).size(9.5).color(pf_col))
                                .selectable(false),
                        )
                        .on_hover_text(pf_tip);
                    }
                    if node.locked && node.kind != NodeKind::Environment {
                        ui.add(
                            Label::new(
                                RichText::new(icons::LOCK)
                                    .size(9.5)
                                    .color(Palette::ACCENT),
                            )
                            .selectable(false),
                        );
                    }
                    if !node.visible {
                        ui.add(
                            Label::new(
                                RichText::new(icons::EYE_OFF)
                                    .size(9.5)
                                    .color(Palette::TEXT_MUTED),
                            )
                            .selectable(false),
                        );
                    }
                });
            }
        });
    });

    if !action_clicked && !is_renaming {
        if row_resp.secondary_clicked() {
            let anchor = pointer_pos.unwrap_or(row_rect.center());
            actions.open_context_menu = Some((node_id, anchor, now));
        }

        if primary_down && row_resp.is_pointer_button_down_on() {
            let pos = pointer_pos.unwrap_or(row_rect.center());
            match state.long_press.as_mut() {
                Some(lp) if lp.node_id == node_id => {
                    if !lp.triggered {
                        if pos.distance(lp.start_pos) >= LONG_PRESS_MAX_DRAG_PX {
                            state.long_press = None;
                        } else if now - lp.start_time >= LONG_PRESS_DURATION_SECS {
                            lp.triggered = true;
                            actions.open_context_menu = Some((node_id, pos, now));
                        } else {
                            ui.ctx().request_repaint_after(Duration::from_millis(32));
                        }
                    }
                }
                None => {
                    state.long_press = Some(ExplorerLongPressState {
                        node_id,
                        start_pos: pos,
                        start_time: now,
                        triggered: false,
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(32));
                }
                _ => {}
            }
        }

        let suppress_click = state
            .long_press
            .is_some_and(|lp| lp.node_id == node_id && lp.triggered);

        if !suppress_click {
            if multi_mode {
                if row_resp.clicked() {
                    actions.toggle_multi = Some(node_id);
                }
            } else if row_resp.double_clicked() {
                if node.kind.is_script() {
                    actions.open_script = Some(node_id);
                } else if node.kind != NodeKind::Environment && !effectively_locked {
                    actions.start_rename = Some(node_id);
                }
            } else if row_resp.clicked() {
                actions.select = Some(node_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("bbe_explorer_test_{tag}_{nanos}"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn run_explorer_frame(
        studio: &mut BbeStudioUi,
        state: &mut ExplorerInteractionState,
        ctx: &egui::Context,
        time: f64,
        events: Vec<Event>,
    ) -> (Vec<ExplorerContextAction>, egui::FullOutput) {
        let mut raw = RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 480.0)));
        raw.time = Some(time);
        raw.events = events;
        let mut emitted = Vec::new();
        let full = ctx.run(raw, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let rect = Rect::from_min_size(pos2(8.0, 8.0), vec2(196.0, 420.0));
                emitted = render_explorer_card_with_state(studio, ui, rect, state);
            });
        });
        (emitted, full)
    }

    fn click_pt(
        studio: &mut BbeStudioUi,
        state: &mut ExplorerInteractionState,
        ctx: &egui::Context,
        t: f64,
        pt: Pos2,
        button: PointerButton,
    ) -> (Vec<ExplorerContextAction>, egui::FullOutput) {
        let _ = run_explorer_frame(studio, state, ctx, t, vec![Event::PointerMoved(pt)]);
        let _ = run_explorer_frame(
            studio,
            state,
            ctx,
            t + 0.02,
            vec![
                Event::PointerMoved(pt),
                Event::PointerButton {
                    pos: pt,
                    button,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run_explorer_frame(
            studio,
            state,
            ctx,
            t + 0.05,
            vec![
                Event::PointerMoved(pt),
                Event::PointerButton {
                    pos: pt,
                    button,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        )
    }

    fn find_text_rect(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<Rect> {
        for clipped in shapes {
            if let Some(r) = find_text_rect_inner(&clipped.shape, needle) {
                return Some(r);
            }
        }
        None
    }

    fn find_text_rect_inner(shape: &egui::Shape, needle: &str) -> Option<Rect> {
        match shape {
            egui::Shape::Text(t) if t.galley.job.text == needle => {
                Some(Rect::from_min_size(t.pos, t.galley.size()))
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    if let Some(r) = find_text_rect_inner(s, needle) {
                        return Some(r);
                    }
                }
                None
            }
            _ => None,
        }
    }

    #[test]
    fn multi_select_state_toggles_and_collapses_cleanly() {
        let mut state = ExplorerInteractionState::new();
        assert!(!state.multi_select_mode);
        assert_eq!(state.selected_count(), 0);

        let cur = state.set_multi_select_mode(true, Some(2));
        assert_eq!(cur, Some(2));
        assert!(state.multi_select_mode);
        assert!(state.multi_selected_ids.contains(&2));
        assert_eq!(state.selected_count(), 1);

        assert!(state.toggle_multi_selection(3));
        assert!(state.toggle_multi_selection(4));
        assert_eq!(state.selected_count(), 3);
        assert!(!state.toggle_multi_selection(3));
        assert_eq!(state.selected_count(), 2);

        let collapsed = state.set_multi_select_mode(false, Some(4));
        assert!(!state.multi_select_mode);
        assert_eq!(collapsed, Some(4));
        assert_eq!(state.selected_count(), 0);
    }

    #[test]
    fn popup_position_clamps_inside_screen_bounds() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 360.0));
        let size = vec2(204.0, 294.0);
        let p = clamp_popup_pos(pos2(600.0, 340.0), size, screen);
        assert!(p.x >= 6.0 && p.x + size.x <= screen.right() - 5.9);
        assert!(p.y >= 6.0 && p.y + size.y <= screen.bottom() - 5.9);
    }

    #[test]
    fn explorer_multi_select_ui_and_long_press_context_menu() {
        let root = temp_dir("multi_and_ctx");
        let mut studio = BbeStudioUi::new(root.clone());
        let cube_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.name == "HeroCube")
            .unwrap()
            .id;
        let floor_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.name == "Floor")
            .unwrap()
            .id;
        studio.selected_node_id = Some(cube_id);

        let ctx = egui::Context::default();
        crate::theme::apply_studio_theme(&ctx);
        let mut state = ExplorerInteractionState::new();

        let (_, out0) = run_explorer_frame(&mut studio, &mut state, &ctx, 1.0, vec![]);
        let multi_rect = find_text_rect(&out0.shapes, "Multi").expect("Multi pill must render");

        let _ = click_pt(
            &mut studio,
            &mut state,
            &ctx,
            1.1,
            multi_rect.center(),
            PointerButton::Primary,
        );
        assert!(state.multi_select_mode);
        assert!(state.multi_selected_ids.contains(&cube_id));

        let (_, out_after_multi) = run_explorer_frame(&mut studio, &mut state, &ctx, 1.3, vec![]);
        let floor_pt = find_text_rect(&out_after_multi.shapes, "Floor")
            .expect("Floor row must render")
            .center();
        let _ = click_pt(
            &mut studio,
            &mut state,
            &ctx,
            1.4,
            floor_pt,
            PointerButton::Primary,
        );
        assert!(state.multi_selected_ids.contains(&cube_id));
        assert!(state.multi_selected_ids.contains(&floor_id));
        assert_eq!(state.selected_count(), 2);

        let _ = run_explorer_frame(&mut studio, &mut state, &ctx, 2.0, vec![Event::PointerMoved(floor_pt)]);
        let _ = run_explorer_frame(
            &mut studio,
            &mut state,
            &ctx,
            2.02,
            vec![
                Event::PointerMoved(floor_pt),
                Event::PointerButton {
                    pos: floor_pt,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert!(!state.is_context_menu_open());

        let _ = run_explorer_frame(
            &mut studio,
            &mut state,
            &ctx,
            2.50,
            vec![Event::PointerMoved(floor_pt + vec2(3.0, 2.0))],
        );
        assert!(state.is_context_menu_open());
        assert_eq!(state.context_menu.unwrap().node_id, floor_id);
        let (_, out_menu) = run_explorer_frame(
            &mut studio,
            &mut state,
            &ctx,
            2.52,
            vec![Event::PointerMoved(floor_pt + vec2(3.0, 2.0))],
        );
        let focus_rect =
            find_text_rect(&out_menu.shapes, "Focus Camera").expect("Focus Camera must render");
        assert!(find_text_rect(&out_menu.shapes, "Add Child Node").is_some());
        assert!(find_text_rect(&out_menu.shapes, "Paste Node").is_some());

        let _ = run_explorer_frame(
            &mut studio,
            &mut state,
            &ctx,
            2.55,
            vec![
                Event::PointerMoved(floor_pt),
                Event::PointerButton {
                    pos: floor_pt,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );

        let (emitted, _) = click_pt(
            &mut studio,
            &mut state,
            &ctx,
            2.60,
            focus_rect.center(),
            PointerButton::Primary,
        );
        assert_eq!(emitted, vec![ExplorerContextAction::FocusCamera(floor_id)]);
        assert!(!state.is_context_menu_open());

        let _ = click_pt(
            &mut studio,
            &mut state,
            &ctx,
            3.0,
            floor_pt,
            PointerButton::Secondary,
        );
        assert!(state.is_context_menu_open());
        assert_eq!(state.context_menu.unwrap().node_id, floor_id);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn context_menu_closes_on_outside_tap() {
        let root = temp_dir("ctx_outside");
        let mut studio = BbeStudioUi::new(root.clone());
        let cube_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.name == "HeroCube")
            .unwrap()
            .id;

        let ctx = egui::Context::default();
        let mut state = ExplorerInteractionState::new();
        state.context_menu = Some(ExplorerContextMenuState {
            node_id: cube_id,
            anchor_pos: pos2(60.0, 80.0),
            opened_at: 1.0,
        });

        let _ = run_explorer_frame(&mut studio, &mut state, &ctx, 1.0, vec![]);
        assert!(state.is_context_menu_open());

        let outside_pt = pos2(700.0, 420.0);
        let _ = run_explorer_frame(
            &mut studio,
            &mut state,
            &ctx,
            1.2,
            vec![
                Event::PointerMoved(outside_pt),
                Event::PointerButton {
                    pos: outside_pt,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert!(!state.is_context_menu_open());

        let _ = std::fs::remove_dir_all(&root);
    }

    fn count_text_shapes_inner(shape: &egui::Shape, prefix: &str) -> usize {
        match shape {
            egui::Shape::Text(t) => usize::from(t.galley.job.text.starts_with(prefix)),
            egui::Shape::Vec(v) => v.iter().map(|s| count_text_shapes_inner(s, prefix)).sum(),
            _ => 0,
        }
    }

    fn count_text_shapes(shapes: &[egui::epaint::ClippedShape], prefix: &str) -> usize {
        shapes
            .iter()
            .map(|c| count_text_shapes_inner(&c.shape, prefix))
            .sum()
    }

    #[test]
    fn explorer_tree_cache_matches_scene_and_virtualizes_232_nodes() {
        let root = temp_dir("cache_232");
        let mut studio = BbeStudioUi::new(root.clone());
        let env_id = studio.scene.environment_id().unwrap();
        let house_id = studio.scene.add_node(NodeKind::Node3D, Some(env_id));
        if let Some(n) = studio.scene.node_by_id_mut(house_id) {
            n.name = "HouseRoot".to_string();
        }
        let mut group_ids = Vec::new();
        for g in 0..8 {
            let gid = studio.scene.add_node(NodeKind::Node3D, Some(house_id));
            if let Some(n) = studio.scene.node_by_id_mut(gid) {
                n.name = format!("HouseRoom_{g:02}");
                if g == 2 {
                    n.visible = false;
                }
                if g == 3 {
                    n.locked = true;
                }
            }
            group_ids.push(gid);
        }
        let mut idx = 0usize;
        while studio.scene.nodes.len() < 232 {
            let parent = group_ids[idx % group_ids.len()];
            let nid = studio.scene.add_node(NodeKind::Mesh3D, Some(parent));
            if let Some(n) = studio.scene.node_by_id_mut(nid) {
                n.name = format!("HousePart_{idx:03}");
            }
            idx += 1;
        }
        assert_eq!(studio.scene.nodes.len(), 232);

        let cache = ExplorerTreeCache::build(&studio.scene);
        for node in &studio.scene.nodes {
            assert_eq!(cache.node(&studio.scene, node.id).map(|n| n.id), Some(node.id));
            assert_eq!(
                cache.children(Some(node.id)),
                studio.scene.children_of(Some(node.id)).as_slice()
            );
            assert_eq!(
                cache.is_effectively_visible(node.id),
                studio.scene.is_effectively_visible(node.id)
            );
            assert_eq!(
                cache.is_effectively_locked(node.id),
                is_node_effectively_locked(&studio.scene, node.id)
            );
            assert_eq!(
                cache.can_reparent(&studio.scene, node.id, house_id),
                studio.scene.can_reparent(node.id, house_id)
            );
        }

        let flat_all = flatten_explorer_tree(&studio, &cache, "");
        assert_eq!(flat_all.len(), 232);
        for row in &flat_all {
            assert_eq!(row.eff_visible, studio.scene.is_effectively_visible(row.id));
            assert_eq!(row.eff_locked, is_node_effectively_locked(&studio.scene, row.id));
        }

        studio.collapsed_nodes.insert(house_id);
        let flat_collapsed = flatten_explorer_tree(&studio, &cache, "");
        assert!(flat_collapsed.len() < 20);
        let flat_searched = flatten_explorer_tree(&studio, &cache, "housepart_005");
        assert!(flat_searched.iter().any(|r| {
            cache
                .node(&studio.scene, r.id)
                .is_some_and(|n| n.name == "HousePart_005")
        }));
        studio.collapsed_nodes.clear();

        let ctx = egui::Context::default();
        crate::theme::apply_studio_theme(&ctx);
        let mut state = ExplorerInteractionState::new();
        let (_, out) = run_explorer_frame(&mut studio, &mut state, &ctx, 1.0, vec![]);
        let rendered_parts = count_text_shapes(&out.shapes, "House");
        assert!(rendered_parts > 0 && rendered_parts < 40);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_tree_cache_seeds_orphan_node_visibility_and_lock() {
        let root = temp_dir("cache_orphan");
        let mut studio = BbeStudioUi::new(root.clone());

        let orphan_vis = studio.scene.add_node(NodeKind::Mesh3D, None);
        if let Some(n) = studio.scene.node_by_id_mut(orphan_vis) {
            n.parent_id = Some(999_991);
            n.visible = true;
            n.locked = false;
        }

        let orphan_locked = studio.scene.add_node(NodeKind::Node3D, None);
        if let Some(n) = studio.scene.node_by_id_mut(orphan_locked) {
            n.parent_id = Some(999_992);
            n.visible = false;
            n.locked = true;
        }

        let orphan_child = studio.scene.add_node(NodeKind::Mesh3D, Some(orphan_locked));
        if let Some(n) = studio.scene.node_by_id_mut(orphan_child) {
            n.visible = true;
            n.locked = false;
        }

        let cache = ExplorerTreeCache::build(&studio.scene);
        assert!(cache.is_effectively_visible(orphan_vis));
        assert!(!cache.is_effectively_locked(orphan_vis));
        assert!(!cache.is_effectively_visible(orphan_locked));
        assert!(cache.is_effectively_locked(orphan_locked));
        assert!(!cache.is_effectively_visible(orphan_child));
        assert!(cache.is_effectively_locked(orphan_child));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_tree_cache_reuses_arc_until_scene_structure_changes() {
        let root = temp_dir("cache_reuse");
        let mut studio = BbeStudioUi::new(root.clone());
        let mut state = ExplorerInteractionState::default();
        let c1 = state.get_or_build_tree_cache(&studio.scene);
        let c2 = state.get_or_build_tree_cache(&studio.scene);
        assert!(std::sync::Arc::ptr_eq(&c1, &c2));

        let n_id = studio.scene.add_node(NodeKind::Cube, None);
        let c3 = state.get_or_build_tree_cache(&studio.scene);
        assert!(!std::sync::Arc::ptr_eq(&c1, &c3));
        assert!(c3.contains(n_id));

        if let Some(n) = studio.scene.node_by_id_mut(n_id) {
            n.locked = true;
        }
        let c4 = state.get_or_build_tree_cache(&studio.scene);
        assert!(!std::sync::Arc::ptr_eq(&c3, &c4));
        assert!(c4.is_effectively_locked(n_id));

        let mut locked = HashSet::new();
        studio.scene.collect_effectively_locked_ids(&mut locked);
        assert!(locked.contains(&(n_id as u64)));
        assert_eq!(locked.len(), 1);

        let _ = std::fs::remove_dir_all(&root);
    }
}
