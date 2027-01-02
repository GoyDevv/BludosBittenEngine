#![deny(warnings)]

pub mod audio_bridge;
pub mod crash_guard;
pub mod frame_status;
pub mod input_queue;
pub mod engine_bridge;
pub mod net_bridge;
mod studio_host;
pub use studio_host::*;
#[cfg(not(target_os = "android"))]
pub mod desktop_api;

use bbe_bb::HostCommand;

use bbe_bb::heap::ObjKind;
use bbe_bb::{LineIndex, Value, Vm, compile_source};
use bbe_core::Vec3;
use bbe_engine::export::{
    ExportConfig, ExportManifestOptions, ExtraPakAsset, export_project_bbpak_with_options,
};
use bbe_engine::gizmo::{
    CameraRay, GizmoAxis, GizmoMode, Ray3, camera_ray_from_norm, compute_gizmo_scale,
    drag_gizmo_oriented, pick_gizmo_axis_oriented, pick_mesh_triangles_with_bounds,
    pick_node_aabb_oriented, world_delta_to_local,
};
use bbe_engine::playtest::{
    NodeScriptAttachment, PhysicsBodyConfig, PlaytestSession, TransformSnapshot, TriggerEvent,
    JointSceneConfig, TriggerZoneConfig, WaterVolumeConfig, WindZoneConfig,
};
use std::collections::{HashMap, HashSet};
use bbe_engine::scene::SkyMode;
use bbe_renderer::{
    LiveLight, LiveSceneObject, LiveSceneParams, PlaytestCameraOverride, PrimitiveShape,
};
use jni::EnvUnowned;
use jni::objects::{JByteArray, JClass, JFloatArray, JIntArray, JObject, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;

const BACKEND_NONE: u8 = 0;
const BACKEND_VULKAN: u8 = 1;
const BACKEND_GLES3: u8 = 2;

static ACTIVE_BACKEND: AtomicU8 = AtomicU8::new(BACKEND_NONE);
static RENDER_FPS_X10: AtomicU32 = AtomicU32::new(0);
static IMPORT_PROGRESS_BRIDGE: OnceLock<Mutex<Option<bbe_editor_ui::ImportProgressState>>> =
    OnceLock::new();
static IMPORT_PROGRESS_VERSION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn import_progress_bridge() -> &'static Mutex<Option<bbe_editor_ui::ImportProgressState>> {
    IMPORT_PROGRESS_BRIDGE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn import_progress_version() -> u64 {
    IMPORT_PROGRESS_VERSION.load(Ordering::Acquire)
}

pub(crate) fn set_import_progress_bridge(state: bbe_editor_ui::ImportProgressState) {
    if let Ok(mut guard) = import_progress_bridge().lock() {
        *guard = Some(state);
        IMPORT_PROGRESS_VERSION.fetch_add(1, Ordering::Release);
    }
}

pub(crate) fn update_import_progress_bridge(
    f: impl FnOnce(&mut bbe_editor_ui::ImportProgressState),
) {
    if let Ok(mut guard) = import_progress_bridge().lock() {
        let state = guard.get_or_insert_with(bbe_editor_ui::ImportProgressState::default);
        f(state);
        IMPORT_PROGRESS_VERSION.fetch_add(1, Ordering::Release);
    }
}

pub(crate) fn clone_import_progress_bridge() -> Option<bbe_editor_ui::ImportProgressState> {
    import_progress_bridge()
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

pub(crate) fn clear_import_progress_bridge() {
    if let Ok(mut guard) = import_progress_bridge().lock() {
        *guard = None;
        IMPORT_PROGRESS_VERSION.fetch_add(1, Ordering::Relaxed);
    }
}

enum RenderCmd {
    Create {
        window: usize,
        width: u32,
        height: u32,
        params: Box<LiveSceneParams>,
    },
    Resize {
        width: u32,
        height: u32,
    },
    SyncParams(Box<LiveSceneParams>),
    Destroy,
}

enum LiveBackend {
    Vulkan(Box<bbe_renderer::VulkanLiveRenderer>),
    #[cfg(target_os = "android")]
    Gles(Box<bbe_renderer::gles::GlesFallbackRenderer>),
}

impl LiveBackend {
    #[allow(dead_code)]
    fn set_params(&mut self, params: LiveSceneParams) {
        match self {
            Self::Vulkan(v) => v.set_params(params),
            #[cfg(target_os = "android")]
            Self::Gles(_) => {}
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        use bbe_renderer::RenderBackend;
        match self {
            Self::Vulkan(v) => {
                let _ = v.resize(width, height);
            }
            #[cfg(target_os = "android")]
            Self::Gles(g) => {
                let _ = g.resize(width, height);
            }
        }
    }

    #[allow(dead_code)]
    fn render_frame(&mut self) {
        use bbe_renderer::RenderBackend;
        match self {
            Self::Vulkan(v) => {
                let _ = v.render_frame();
            }
            #[cfg(target_os = "android")]
            Self::Gles(g) => {
                let _ = g.render_frame();
            }
        }
    }

    #[allow(dead_code)]
    fn render_frame_with_egui_layered(
        &mut self,
        params: &LiveSceneParams,
        pixels_per_point: f32,
        textures_delta: &egui::TexturesDelta,
        primitives: &[egui::ClippedPrimitive],
        foreground_egui_start: Option<usize>,
    ) -> Result<(), String> {
        match self {
            Self::Vulkan(v) => v.render_frame_with_egui_layered(
                params,
                pixels_per_point,
                textures_delta,
                primitives,
                foreground_egui_start,
            ),
            #[cfg(target_os = "android")]
            Self::Gles(g) => {
                use bbe_renderer::RenderBackend;
                g.render_frame().map_err(|err| format!("{err:?}"))
            }
        }
    }
}

struct ActiveDrag {
    node_id: u64,
    axis: GizmoAxis,
    mode: GizmoMode,
    start_ray: CameraRay,
    start_origin: [f32; 3],
    start_pos: [f32; 3],
    start_rot: [f32; 3],
    start_scale: [f32; 3],
    gizmo_rot_deg: [f32; 3],
}

pub(crate) fn snap_active_component(
    mode: GizmoMode,
    axis: GizmoAxis,
    pos: &mut [f32; 3],
    rot: &mut [f32; 3],
    scale: &mut [f32; 3],
    translate_snap: f32,
    rotate_snap_deg: f32,
    scale_snap: f32,
) {
    let t_step = translate_snap.max(0.01);
    let r_step = rotate_snap_deg.max(0.1);
    let s_step = scale_snap.max(0.01);
    let axes: &[usize] = match axis {
        GizmoAxis::X | GizmoAxis::NegX => &[0],
        GizmoAxis::Y | GizmoAxis::NegY => &[1],
        GizmoAxis::Z | GizmoAxis::NegZ => &[2],
        GizmoAxis::XY => &[0, 1],
        GizmoAxis::XZ => &[0, 2],
        GizmoAxis::YZ => &[1, 2],
        GizmoAxis::All => &[0, 1, 2],
        GizmoAxis::None => &[],
    };
    for &i in axes {
        match mode {
            GizmoMode::Translate => {
                pos[i] = (pos[i] / t_step).round() * t_step;
            }
            GizmoMode::Rotate => {
                rot[i] = (rot[i] / r_step).round() * r_step;
            }
            GizmoMode::Scale => {
                scale[i] = ((scale[i] / s_step).round() * s_step).max(0.05);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct CameraNodeConfig {
    node_id: u64,
    position: [f32; 3],
    rotation_deg: [f32; 3],
    fov_deg: f32,
    near_clip: f32,
    far_clip: f32,
    cull_mask: u32,
    orthographic: bool,
    ortho_size: f32,
    clear_color: [f32; 3],
    priority: i32,
    is_main: bool,
    enabled: bool,
}

#[derive(Clone, Copy, Debug)]
struct AudioSourceConfig {
    volume: f32,
    pitch: f32,
    looping: bool,
    play_on_start: bool,
    enabled: bool,
    position: [f32; 3],
    spatial: bool,
    min_distance: f32,
    max_distance: f32,
    rolloff_mode: u8,
    spatial_blend: f32,
    has_native_clip: bool,
}

impl Default for AudioSourceConfig {
    fn default() -> Self {
        Self {
            volume: 0.8,
            pitch: 1.0,
            looping: false,
            play_on_start: false,
            enabled: true,
            position: [0.0, 0.0, 0.0],
            spatial: false,
            min_distance: 1.0,
            max_distance: 25.0,
            rolloff_mode: 0,
            spatial_blend: 1.0,
            has_native_clip: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct AudioCueEvent {
    sound_id: u32,
    volume: f32,
    pitch: f32,
    looping: bool,
}

#[derive(Clone, Copy, Debug)]
struct UiUpdateEvent {
    node_id: u64,
    is_progress: bool,
    value: f32,
}

#[derive(Clone, Copy, Debug)]
struct Node2DState {
    pos_x: f32,
    pos_y: f32,
    rot_deg: f32,
    half_w: f32,
    half_h: f32,
    enabled: bool,
    body_enabled: bool,
    is_static: bool,
    gravity_scale: f32,
    vx: f32,
    vy: f32,
    restitution: f32,
    is_trigger: bool,
    grounded: bool,
}

impl Node2DState {
    fn new(pos_x: f32, pos_y: f32, rot_deg: f32, enabled: bool) -> Self {
        Self {
            pos_x,
            pos_y,
            rot_deg,
            half_w: 48.0,
            half_h: 48.0,
            enabled,
            body_enabled: false,
            is_static: false,
            gravity_scale: 1.0,
            vx: 0.0,
            vy: 0.0,
            restitution: 0.0,
            is_trigger: false,
            grounded: false,
        }
    }
}

#[derive(Clone, Debug)]
struct Tilemap2DCollider {
    node_id: u32,
    origin_x: f32,
    origin_y: f32,
    tile_size: f32,
    cells: Vec<(i32, i32)>,
    collision_enabled: bool,
}

#[derive(Clone, Copy, Debug)]
enum LightUpdateEvent {
    Enabled { node_id: u32, enabled: bool },
    Intensity { node_id: u32, intensity: f32 },
    Color { node_id: u32, color: [f32; 3] },
    Range { node_id: u32, range: f32 },
}

struct SharedEditorScene {
    params: LiveSceneParams,
    aspect: f32,
    drag: Option<ActiveDrag>,
    playtest: Option<PlaytestSession>,
    physics_configs: HashMap<u64, PhysicsBodyConfig>,
    parent_map: HashMap<u64, u64>,
    camera_nodes: HashMap<u64, CameraNodeConfig>,
    trigger_zones: HashMap<u64, TriggerZoneConfig>,
    audio_sources: HashMap<u64, AudioSourceConfig>,
    audio_listener_pose: Option<([f32; 3], [f32; 3])>,
    pending_audio_cues: Vec<AudioCueEvent>,
    pending_console_logs: Vec<String>,
    saved_time_of_day: Option<f32>,
    input_x: f32,
    input_y: f32,
    input_pressed_mask: u64,
    node_scripts: Vec<(u64, String)>,
    pending_ui_updates: Vec<UiUpdateEvent>,
    pending_particle_bursts: Vec<(u32, u32)>,
    pending_scene_loads: Vec<u32>,
    pending_scene_name: Option<String>,
    pending_scene_instances: Vec<(String, [f32; 3])>,
    pending_restart_scene: bool,
    pending_visibility_updates: Vec<(u32, bool)>,
    pending_light_updates: Vec<LightUpdateEvent>,
    node_metadata: Vec<(u64, String, Option<u64>)>,
    joints: Vec<JointSceneConfig>,
    water_volumes: Vec<WaterVolumeConfig>,
    navmeshes: Vec<bbe_engine::NavMesh>,
    project_action_bindings: Vec<bbe_engine::playtest::ProjectActionBinding>,
    playtest_keys_down: std::collections::HashSet<String>,
    playtest_mouse_dx: f32,
    playtest_mouse_dy: f32,
    pending_apk_install_path: Option<String>,
    signing_key_vault_dir: Option<std::path::PathBuf>,
    android_template_apk_path: Option<std::path::PathBuf>,
    standalone_game_pak_path: Option<std::path::PathBuf>,
    pending_key_mirror_path: Option<String>,
    pending_clipboard_text: Option<String>,
    wind_zones: Vec<WindZoneConfig>,
    pending_ui_text_updates: Vec<(u64, String)>,
    pending_ui_color_updates: Vec<(u64, [f32; 4])>,
    pending_ui_pos_updates: Vec<(u64, [f32; 2])>,
    pending_ui_checked_updates: Vec<(u64, bool)>,
    pending_ui_anim_updates: Vec<(u64, Option<String>)>,
    pending_active_camera: Option<u64>,
    pending_camera_pos_updates: Vec<(u64, [f32; 3])>,
    pending_camera_rot_updates: Vec<(u64, [f32; 3])>,
    nodes_2d: HashMap<u64, Node2DState>,
    saved_nodes_2d: Option<HashMap<u64, Node2DState>>,
    tilemaps_2d: HashMap<u64, Tilemap2DCollider>,
    active_2d_overlaps: HashSet<(u64, u64)>,
    light_transforms: HashMap<u64, ([f32; 3], [f32; 3])>,
    locked_ids: HashSet<u64>,
    environment_id: Option<u64>,
    objects_in_world_space: bool,
    translate_snap: f32,
    rotate_snap_deg: f32,
    scale_snap: f32,
    physics_gravity_y: f32,
    physics_solver_iterations: u32,
    physics_fixed_timestep_hz: u32,
    project_app_name: String,
    project_version_name: String,
    project_target_fps: u32,
    project_window_width: u32,
    project_window_height: u32,
    project_vsync: bool,
    project_gi_quality: String,
    custom_mesh_bounds: HashMap<String, ([f32; 3], [f32; 3])>,
    non_mesh_physics_transforms: HashMap<u64, ([f32; 3], [f32; 3], [f32; 3])>,
    saved_playtest_objects: Option<Vec<LiveSceneObject>>,
    saved_parent_map: Option<HashMap<u64, u64>>,
    saved_playtest_env: Option<(bool, f32, [f32; 3], f32, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32)>,
    saved_playtest_gi: Option<bbe_renderer::LiveGlobalIlluminationParams>,
    camera_shake_intensity: f32,
    camera_shake_duration: f32,
    camera_shake_remaining: f32,
    camera_shake_phase: f32,
    pending_haptics: Vec<(u32, f32)>,
    audio_bus_volumes: HashMap<String, f32>,
}

impl Default for SharedEditorScene {
    fn default() -> Self {
        Self {
            params: LiveSceneParams::default(),
            aspect: 16.0 / 9.0,
            drag: None,
            playtest: None,
            physics_configs: HashMap::new(),
            parent_map: HashMap::new(),
            camera_nodes: HashMap::new(),
            trigger_zones: HashMap::new(),
            audio_sources: HashMap::new(),
            audio_listener_pose: None,
            pending_audio_cues: Vec::new(),
            pending_console_logs: Vec::new(),
            saved_time_of_day: None,
            input_x: 0.0,
            input_y: 0.0,
            input_pressed_mask: 0,
            node_scripts: Vec::new(),
            pending_ui_updates: Vec::new(),
            pending_particle_bursts: Vec::new(),
            pending_scene_loads: Vec::new(),
            pending_scene_name: None,
            pending_scene_instances: Vec::new(),
            pending_restart_scene: false,
            pending_visibility_updates: Vec::new(),
            pending_light_updates: Vec::new(),
            node_metadata: Vec::new(),
            joints: Vec::new(),
            water_volumes: Vec::new(),
            navmeshes: Vec::new(),
            project_action_bindings: Vec::new(),
            playtest_keys_down: std::collections::HashSet::new(),
            playtest_mouse_dx: 0.0,
            playtest_mouse_dy: 0.0,
            pending_apk_install_path: None,
            signing_key_vault_dir: None,
            android_template_apk_path: None,
            standalone_game_pak_path: None,
            pending_key_mirror_path: None,
            pending_clipboard_text: None,
            wind_zones: Vec::new(),
            pending_ui_text_updates: Vec::new(),
            pending_ui_color_updates: Vec::new(),
            pending_ui_pos_updates: Vec::new(),
            pending_ui_checked_updates: Vec::new(),
            pending_ui_anim_updates: Vec::new(),
            pending_active_camera: None,
            pending_camera_pos_updates: Vec::new(),
            pending_camera_rot_updates: Vec::new(),
            nodes_2d: HashMap::new(),
            saved_nodes_2d: None,
            tilemaps_2d: HashMap::new(),
            active_2d_overlaps: HashSet::new(),
            light_transforms: HashMap::new(),
            locked_ids: HashSet::new(),
            environment_id: None,
            objects_in_world_space: false,
            translate_snap: 0.5,
            rotate_snap_deg: 15.0,
            scale_snap: 0.1,
            physics_gravity_y: -9.81,
            physics_solver_iterations: 8,
            physics_fixed_timestep_hz: 60,
            project_app_name: String::new(),
            project_version_name: "1.0.0".to_string(),
            project_target_fps: 60,
            project_window_width: 1280,
            project_window_height: 720,
            project_vsync: true,
            project_gi_quality: "studio".to_string(),
            custom_mesh_bounds: HashMap::new(),
            non_mesh_physics_transforms: HashMap::new(),
            saved_playtest_objects: None,
            saved_parent_map: None,
            saved_playtest_env: None,
            saved_playtest_gi: None,
            camera_shake_intensity: 0.0,
            camera_shake_duration: 0.0,
            camera_shake_remaining: 0.0,
            camera_shake_phase: 0.0,
            pending_haptics: Vec::new(),
            audio_bus_volumes: HashMap::from([
                ("sfx".to_string(), 1.0),
                ("music".to_string(), 1.0),
                ("ambient".to_string(), 1.0),
                ("voice".to_string(), 1.0),
            ]),
        }
    }
}

impl SharedEditorScene {
    fn gizmo_scale_for(&self, origin: [f32; 3]) -> f32 {
        let dist = if self.params.is_ortho {
            self.params.camera_dist
        } else {
            let cam_pos = self.params.camera_position();
            (cam_pos - Vec3::from_array(origin)).length()
        };
        compute_gizmo_scale(dist, self.params.camera_fov_deg)
    }

    fn cast_ray(&self, norm_x: f32, norm_y: f32) -> CameraRay {
        let inv_vp = self.params.inv_view_proj_matrix(self.aspect);
        camera_ray_from_norm(norm_x, norm_y, inv_vp)
    }

    fn selected_world_origin(&self, node_id: u64) -> Option<[f32; 3]> {
        let by_id: HashMap<u64, &LiveSceneObject> =
            self.params.objects.iter().map(|o| (o.id, o)).collect();
        if let Some(obj) = by_id.get(&node_id) {
            let (wp, wr, ws) = if self.objects_in_world_space || self.parent_map.is_empty() {
                (obj.position, obj.rotation_deg, obj.scale)
            } else {
                self.compose_with_parents(obj.id, obj.position, obj.rotation_deg, obj.scale, &by_id)
            };
            if let Some(mp) = obj.mesh_path.as_deref() {
                if let Some(&(bmin, bmax)) = self.custom_mesh_bounds.get(mp) {
                    let cx = (bmin[0] + bmax[0]) * 0.5;
                    let cy = (bmin[1] + bmax[1]) * 0.5;
                    let cz = (bmin[2] + bmax[2]) * 0.5;
                    if (cx * cx + cy * cy + cz * cz).sqrt() > 1e-3 {
                        let q = bbe_engine::gizmo::euler_yxz_deg_to_quat(wr);
                        let offset = q * Vec3::new(ws[0] * cx, ws[1] * cy, ws[2] * cz);
                        return Some([wp[0] + offset.x, wp[1] + offset.y, wp[2] + offset.z]);
                    }
                }
            }
            return Some(wp);
        }
        if let Some(light) = self.params.lights.iter().find(|l| l.id == node_id) {
            let (wp, _, _) = if self.parent_map.is_empty() {
                (light.position, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
            } else {
                self.compose_with_parents(
                    light.id,
                    light.position,
                    [0.0, 0.0, 0.0],
                    [1.0, 1.0, 1.0],
                    &by_id,
                )
            };
            return Some(wp);
        }
        if self.params.selected_node_id == Some(node_id) {
            return self.params.selected_origin;
        }
        None
    }

    fn parent_world_rot_scale(
        &self,
        node_id: u64,
        by_id: &HashMap<u64, &LiveSceneObject>,
    ) -> ([f32; 3], [f32; 3]) {
        if let Some(&pid) = self.parent_map.get(&node_id) {
            if let Some(parent) = by_id.get(&pid) {
                let (_, p_wr, p_ws) = self.compose_with_parents(
                    pid,
                    parent.position,
                    parent.rotation_deg,
                    parent.scale,
                    by_id,
                );
                return (p_wr, p_ws);
            }
        }
        ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    }

    fn pick_node(&self, norm_x: f32, norm_y: f32) -> Option<u64> {
        let ray = self.cast_ray(norm_x, norm_y);
        let ray3 = Ray3 {
            origin: ray.origin,
            dir: ray.dir,
        };
        let by_id: HashMap<u64, &LiveSceneObject> =
            self.params.objects.iter().map(|o| (o.id, o)).collect();
        let mut best: Option<(f32, u64)> = None;
        for obj in &self.params.objects {
            if obj.id == 0
                || self.locked_ids.contains(&obj.id)
                || self.environment_id == Some(obj.id)
            {
                continue;
            }
            let (wp, wr, ws) = if self.objects_in_world_space || self.parent_map.is_empty() {
                (obj.position, obj.rotation_deg, obj.scale)
            } else {
                self.compose_with_parents(obj.id, obj.position, obj.rotation_deg, obj.scale, &by_id)
            };
            let hit_t = if let Some((mesh_path, mesh)) = obj
                .mesh_path
                .as_ref()
                .and_then(|p| self.params.custom_meshes.get(p).map(|m| (p, m)))
            {
                let (bmin, bmax) = if let Some(&bounds) = self.custom_mesh_bounds.get(mesh_path) {
                    bounds
                } else {
                    let mut bmin = [f32::INFINITY; 3];
                    let mut bmax = [f32::NEG_INFINITY; 3];
                    for p in &mesh.positions {
                        for k in 0..3 {
                            bmin[k] = bmin[k].min(p[k]);
                            bmax[k] = bmax[k].max(p[k]);
                        }
                    }
                    (bmin, bmax)
                };
                if bmin[0].is_finite() && bmax[0].is_finite() {
                    pick_mesh_triangles_with_bounds(
                        ray3,
                        wp,
                        wr,
                        ws,
                        &mesh.positions,
                        &mesh.indices,
                        bmin,
                        bmax,
                    )
                } else {
                    None
                }
            } else if obj.shape == PrimitiveShape::Plane {
                let hx = (ws[0].abs() * 0.5).max(0.25);
                let hy = 0.04_f32;
                let hz = (ws[2].abs() * 0.5).max(0.25);
                pick_node_aabb_oriented(ray3, wp, wr, [1.0, 1.0, 1.0], [-hx, -hy, -hz], [hx, hy, hz])
            } else {
                let hx = (ws[0].abs() * 0.5).max(0.25);
                let hy = (ws[1].abs() * 0.5).max(0.25);
                let hz = (ws[2].abs() * 0.5).max(0.25);
                pick_node_aabb_oriented(ray3, wp, wr, [1.0, 1.0, 1.0], [-hx, -hy, -hz], [hx, hy, hz])
            };
            if let Some(t) = hit_t {
                if best.map_or(true, |(bt, _)| t < bt) {
                    best = Some((t, obj.id));
                }
            }
        }
        for light in &self.params.lights {
            if self.locked_ids.contains(&light.id) || self.environment_id == Some(light.id) {
                continue;
            }
            let (wp, wr, _) = if self.objects_in_world_space || self.parent_map.is_empty() {
                (light.position, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
            } else {
                self.compose_with_parents(
                    light.id,
                    light.position,
                    [0.0, 0.0, 0.0],
                    [1.0, 1.0, 1.0],
                    &by_id,
                )
            };
            if let Some(t) = pick_node_aabb_oriented(
                ray3,
                wp,
                wr,
                [1.0, 1.0, 1.0],
                [-0.35, -0.35, -0.35],
                [0.35, 0.35, 0.35],
            ) {
                if best.map_or(true, |(bt, _)| t < bt) {
                    best = Some((t, light.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    fn start_drag(&mut self, norm_x: f32, norm_y: f32) -> i32 {
        self.drag = None;
        let Some(mode) = GizmoMode::from_wire_u32(self.params.gizmo_mode) else {
            self.params.active_gizmo_axis = 0;
            return 0;
        };
        let (node_id, origin) = if let Some(origin) = self.params.selected_origin {
            let nid = self.params.selected_node_id.unwrap_or(0);
            if nid != 0
                && (self.environment_id == Some(nid) || self.locked_ids.contains(&nid))
            {
                return 0;
            }
            (nid, origin)
        } else {
            let Some(nid) = self.params.selected_node_id else {
                return 0;
            };
            if self.environment_id == Some(nid) || self.locked_ids.contains(&nid) {
                return 0;
            }
            let Some(orig) = self.selected_world_origin(nid) else {
                return 0;
            };
            (nid, orig)
        };
        let ray = self.cast_ray(norm_x, norm_y);
        let scale = self.gizmo_scale_for(origin);
        let gizmo_rot_deg = self.params.gizmo_rotation_deg;
        let axis = pick_gizmo_axis_oriented(ray, origin, gizmo_rot_deg, scale, mode);
        if axis == GizmoAxis::None {
            self.params.active_gizmo_axis = 0;
            return 0;
        }
        let (start_pos, start_rot, start_scale) =
            if let Some(obj) = self.params.objects.iter().find(|o| o.id == node_id) {
                (obj.position, obj.rotation_deg, obj.scale)
            } else if let Some(light) = self.params.lights.iter().find(|l| l.id == node_id) {
                let (rot, sc) = self
                    .light_transforms
                    .get(&node_id)
                    .copied()
                    .unwrap_or(([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
                (light.position, rot, sc)
            } else {
                (origin, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
            };
        self.params.active_gizmo_axis = axis as u32;
        self.drag = Some(ActiveDrag {
            node_id,
            axis,
            mode,
            start_ray: ray,
            start_origin: origin,
            start_pos,
            start_rot,
            start_scale,
            gizmo_rot_deg,
        });
        axis as i32
    }

    fn move_drag(&mut self, norm_x: f32, norm_y: f32) -> Option<[f32; 9]> {
        let drag = self.drag.as_ref()?;
        let node_id = drag.node_id;
        let axis = drag.axis;
        let mode = drag.mode;
        let start_ray = drag.start_ray;
        let start_origin = drag.start_origin;
        let start_pos = drag.start_pos;
        let start_rot = drag.start_rot;
        let start_scale = drag.start_scale;
        let gizmo_rot_deg = drag.gizmo_rot_deg;
        let curr_ray = self.cast_ray(norm_x, norm_y);

        let (p_rot, p_scale) = {
            let by_id: HashMap<u64, &LiveSceneObject> =
                self.params.objects.iter().map(|o| (o.id, o)).collect();
            self.parent_world_rot_scale(node_id, &by_id)
        };

        let (new_world_pos, mut final_rot, mut final_scale) = drag_gizmo_oriented(
            axis,
            mode,
            start_ray,
            curr_ray,
            start_origin,
            start_origin,
            start_rot,
            start_scale,
            gizmo_rot_deg,
        );
        let world_delta = [
            new_world_pos[0] - start_origin[0],
            new_world_pos[1] - start_origin[1],
            new_world_pos[2] - start_origin[2],
        ];
        let local_delta = world_delta_to_local(world_delta, p_rot, p_scale);
        let mut final_pos = [
            start_pos[0] + local_delta[0],
            start_pos[1] + local_delta[1],
            start_pos[2] + local_delta[2],
        ];
        if self.params.snap_enabled {
            snap_active_component(
                mode,
                axis,
                &mut final_pos,
                &mut final_rot,
                &mut final_scale,
                self.translate_snap,
                self.rotate_snap_deg,
                self.scale_snap,
            );
        }

        if let Some(obj) = self.params.objects.iter_mut().find(|o| o.id == node_id) {
            obj.position = final_pos;
            obj.rotation_deg = final_rot;
            obj.scale = final_scale;
            return Some([
                final_pos[0],
                final_pos[1],
                final_pos[2],
                final_rot[0],
                final_rot[1],
                final_rot[2],
                final_scale[0],
                final_scale[1],
                final_scale[2],
            ]);
        }

        if let Some(light) = self.params.lights.iter_mut().find(|l| l.id == node_id) {
            light.position = final_pos;
            self.light_transforms.insert(node_id, (final_rot, final_scale));
            return Some([
                final_pos[0],
                final_pos[1],
                final_pos[2],
                final_rot[0],
                final_rot[1],
                final_rot[2],
                final_scale[0],
                final_scale[1],
                final_scale[2],
            ]);
        }

        if self.params.selected_node_id == Some(node_id) && self.params.selected_origin.is_some() {
            self.params.selected_origin = Some(final_pos);
            return Some([
                final_pos[0],
                final_pos[1],
                final_pos[2],
                final_rot[0],
                final_rot[1],
                final_rot[2],
                final_scale[0],
                final_scale[1],
                final_scale[2],
            ]);
        }

        None
    }

    fn end_drag(&mut self) {
        self.drag = None;
        self.params.active_gizmo_axis = 0;
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert_node(
        &mut self,
        node_id: u64,
        kind: i32,
        pos: [f32; 3],
        rot: [f32; 3],
        scale: [f32; 3],
        color: [f32; 3],
        metallic: f32,
        roughness: f32,
        intensity: f32,
        range: f32,
        enabled: bool,
    ) {
        if node_id == 0 {
            self.params.show_grid = enabled;
            return;
        }
        match kind {
            0 | 1 | 2 | 5 | 6 => {
                if !enabled {
                    self.params.objects.retain(|o| o.id != node_id);
                    return;
                }
                let shape = PrimitiveShape::from_u32(kind as u32);
                let obj = LiveSceneObject {
                    id: node_id,
                    shape,
                    position: pos,
                    rotation_deg: rot,
                    scale: [scale[0].max(0.05), scale[1].max(0.05), scale[2].max(0.05)],
                    base_color: color,
                    metallic: metallic.clamp(0.0, 1.0),
                    roughness: roughness.clamp(0.04, 1.0),
                    emissive: [0.0, 0.0, 0.0],
                    mesh_path: None,
                    ..LiveSceneObject::default()
                };
                if let Some(existing) = self.params.objects.iter_mut().find(|o| o.id == node_id) {
                    *existing = obj;
                } else {
                    self.params.objects.push(obj);
                }
            }
            3 | 4 => {
                if !enabled {
                    self.params.lights.retain(|l| l.id != node_id);
                    self.light_transforms.remove(&node_id);
                    return;
                }
                self.light_transforms.insert(
                    node_id,
                    (
                        rot,
                        [scale[0].max(0.05), scale[1].max(0.05), scale[2].max(0.05)],
                    ),
                );
                let light = LiveLight {
                    id: node_id,
                    position: pos,
                    color,
                    intensity: intensity.max(0.0),
                    range: range.max(0.5),
                    direction: [0.0, -1.0, 0.0],
                    spot_angle_deg: if kind == 4 { 35.0 } else { 0.0 },
                    inner_cone_cos: 0.0,
                    ..LiveLight::default()
                };
                if let Some(existing) = self.params.lights.iter_mut().find(|l| l.id == node_id) {
                    *existing = light;
                } else {
                    self.params.lights.push(light);
                }
            }
            _ => {}
        }
    }

    fn remove_node(&mut self, node_id: u64) {
        if node_id != 0 {
            self.params.objects.retain(|o| o.id != node_id);
            self.params.lights.retain(|l| l.id != node_id);
            self.light_transforms.remove(&node_id);
            self.physics_configs.remove(&node_id);
            self.parent_map.remove(&node_id);
            self.camera_nodes.remove(&node_id);
            self.trigger_zones.remove(&node_id);
            self.audio_sources.remove(&node_id);
            self.node_scripts.retain(|(nid, _)| *nid != node_id);
            self.nodes_2d.remove(&node_id);
            self.tilemaps_2d.remove(&node_id);
        }
        if self.params.selected_node_id == Some(node_id) {
            self.params.selected_node_id = None;
        }
    }

    fn set_node_physics(
        &mut self,
        node_id: u64,
        enabled: bool,
        is_static: bool,
        mass: f32,
        restitution: f32,
        gravity_scale: f32,
    ) {
        if !enabled {
            self.physics_configs.remove(&node_id);
            return;
        }
        let shape_kind = self
            .params
            .objects
            .iter()
            .find(|o| o.id == node_id)
            .map(|o| o.shape as u32)
            .unwrap_or(0);
        self.physics_configs.insert(
            node_id,
            PhysicsBodyConfig {
                shape_kind,
                enabled: true,
                is_static,
                mass: mass.max(0.05),
                restitution: restitution.clamp(0.0, 1.0),
                gravity_scale: gravity_scale.clamp(-5.0, 5.0),
                ..PhysicsBodyConfig::default()
            },
        );
    }

    fn set_node_physics_config(&mut self, node_id: u64, mut cfg: PhysicsBodyConfig) {
        if !cfg.enabled {
            self.physics_configs.remove(&node_id);
            return;
        }
        let shape_kind = self
            .params
            .objects
            .iter()
            .find(|o| o.id == node_id)
            .map(|o| o.shape as u32)
            .unwrap_or(0);
        cfg.shape_kind = shape_kind;
        cfg.mass = cfg.mass.max(0.05);
        cfg.restitution = cfg.restitution.clamp(0.0, 1.0);
        cfg.gravity_scale = cfg.gravity_scale.clamp(-5.0, 5.0);
        cfg.friction = cfg.friction.clamp(0.0, 5.0);
        cfg.linear_damping = cfg.linear_damping.clamp(0.0, 100.0);
        cfg.angular_damping = cfg.angular_damping.clamp(0.0, 100.0);
        self.physics_configs.insert(node_id, cfg);
    }

    fn set_playtest_paused(&mut self, paused: bool) {
        if let Some(session) = self.playtest.as_mut() {
            session.set_paused(paused);
        }
    }

    pub(crate) fn set_playtest_keys_down(&mut self, keys: std::collections::HashSet<String>) {
        self.playtest_keys_down = keys;
        if let Some(session) = self.playtest.as_mut() {
            session.set_raw_keys_down(self.playtest_keys_down.clone());
        }
    }

    fn set_node_parent(&mut self, id: u64, parent_id: Option<u64>) {
        match parent_id {
            Some(pid) if pid != 0 && pid != id => {
                self.parent_map.insert(id, pid);
            }
            _ => {
                self.parent_map.remove(&id);
            }
        }
    }

    fn upsert_camera_node(&mut self, cfg: CameraNodeConfig) {
        if cfg.node_id == 0 {
            return;
        }
        self.camera_nodes.insert(cfg.node_id, cfg);
    }

    fn upsert_trigger_zone(&mut self, cfg: TriggerZoneConfig) {
        if cfg.node_id == 0 {
            return;
        }
        self.trigger_zones.insert(cfg.node_id, cfg);
    }

    fn upsert_audio_source(&mut self, node_id: u64, cfg: AudioSourceConfig) {
        if node_id == 0 {
            return;
        }
        self.audio_sources.insert(node_id, cfg);
    }

    fn drain_audio_cues(&mut self) -> Vec<AudioCueEvent> {
        std::mem::take(&mut self.pending_audio_cues)
    }

    fn drain_console_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_console_logs)
    }

    fn drain_particle_bursts(&mut self) -> Vec<(u32, u32)> {
        std::mem::take(&mut self.pending_particle_bursts)
    }

    fn drain_scene_loads(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.pending_scene_loads)
    }

    fn take_pending_scene_name(&mut self) -> Option<String> {
        self.pending_scene_name.take()
    }

    fn drain_scene_instances(&mut self) -> Vec<(String, [f32; 3])> {
        std::mem::take(&mut self.pending_scene_instances)
    }

    fn take_pending_restart_scene(&mut self) -> bool {
        std::mem::take(&mut self.pending_restart_scene)
    }

    fn drain_light_updates(&mut self) -> Vec<LightUpdateEvent> {
        std::mem::take(&mut self.pending_light_updates)
    }

    pub fn dispatch_ui_joystick(&mut self, node_id: u64, x: f32, y: f32) {
        let cmds = match self.playtest.as_mut() {
            Some(session) => match session.set_ui_joystick(node_id, x, y) {
                Ok(c) => c,
                Err(err) => {
                    self.pending_console_logs.push(format!("[.bb] {err}"));
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        self.apply_ui_host_commands(&cmds);
    }

    pub fn dispatch_ui_button(&mut self, node_id: u64, pressed: bool, clicked: bool) {
        let cmds = match self.playtest.as_mut() {
            Some(session) => match session.set_ui_button(node_id, pressed, clicked) {
                Ok(c) => c,
                Err(err) => {
                    self.pending_console_logs.push(format!("[.bb] {err}"));
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        self.apply_ui_host_commands(&cmds);
    }

    pub fn dispatch_ui_slider(&mut self, node_id: u64, value: f32) {
        let cmds = match self.playtest.as_mut() {
            Some(session) => match session.set_ui_slider(node_id, value) {
                Ok(c) => c,
                Err(err) => {
                    self.pending_console_logs.push(format!("[.bb] {err}"));
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        self.apply_ui_host_commands(&cmds);
    }

    pub fn dispatch_ui_toggle(&mut self, node_id: u64, checked: bool) {
        let cmds = match self.playtest.as_mut() {
            Some(session) => match session.set_ui_toggle(node_id, checked) {
                Ok(c) => c,
                Err(err) => {
                    self.pending_console_logs.push(format!("[.bb] {err}"));
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        self.apply_ui_host_commands(&cmds);
    }

    pub fn sync_ui_control_state(&mut self, node_id: u64, progress: f32, checked: bool) {
        if let Some(session) = self.playtest.as_mut() {
            session.sync_ui_control_state(node_id, progress, checked);
        }
    }

    pub fn dispatch_ui_touch(&mut self, node_id: u64, phase: u8, x: f32, y: f32, dx: f32, dy: f32) {
        let touch_phase = match phase {
            0 => bbe_engine::playtest::UiTouchPhase::Down,
            1 => bbe_engine::playtest::UiTouchPhase::Drag,
            _ => bbe_engine::playtest::UiTouchPhase::Up,
        };
        let cmds = match self.playtest.as_mut() {
            Some(session) => match session.fire_ui_touch(node_id, touch_phase, x, y, dx, dy) {
                Ok(c) => c,
                Err(err) => {
                    self.pending_console_logs.push(format!("[.bb] {err}"));
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        self.apply_ui_host_commands(&cmds);
    }

    fn apply_ui_host_commands(&mut self, cmds: &[HostCommand]) {
        for cmd in cmds {
            match *cmd {
                HostCommand::SetPos { id, pos } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.position = pos;
                            obj.world_matrix = None;
                        }
                    }
                    for (&nid, entry) in &mut self.non_mesh_physics_transforms {
                        if id == 0 || nid == id {
                            entry.0 = pos;
                        }
                    }
                    for (&nid, cam) in &mut self.camera_nodes {
                        if cam.enabled && (id == 0 || nid == id) {
                            cam.position = pos;
                            self.pending_camera_pos_updates.push((nid, pos));
                        }
                    }
                }
                HostCommand::SetRot { id, rot_deg } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.rotation_deg = rot_deg;
                            obj.world_matrix = None;
                        }
                    }
                    for (&nid, entry) in &mut self.non_mesh_physics_transforms {
                        if id == 0 || nid == id {
                            entry.1 = rot_deg;
                        }
                    }
                    for (&nid, cam) in &mut self.camera_nodes {
                        if cam.enabled && (id == 0 || nid == id) {
                            cam.rotation_deg = rot_deg;
                            self.pending_camera_rot_updates.push((nid, rot_deg));
                        }
                    }
                }
                HostCommand::SetScale { id, scale } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.scale = [scale[0].max(0.05), scale[1].max(0.05), scale[2].max(0.05)];
                        }
                    }
                }
                HostCommand::LogValue { value } => {
                    self.pending_console_logs.push(format!("[.bb] {:.3}", value));
                }
                HostCommand::LogText { ref text } => {
                    self.pending_console_logs.push(text.clone());
                }
                HostCommand::SetUiText { id, ref text } => {
                    self.pending_ui_text_updates.push((id, text.clone()));
                }
                HostCommand::SetUiColor { id, rgba } => {
                    self.pending_ui_color_updates.push((id, rgba));
                }
                HostCommand::SetUiPos { id, x, y } => {
                    self.pending_ui_pos_updates.push((id, [x, y]));
                }
                HostCommand::SetUiChecked { id, checked } => {
                    self.pending_ui_checked_updates.push((id, checked));
                }
                HostCommand::PlayUiAnim { id, ref preset } => {
                    self.pending_ui_anim_updates.push((id, Some(preset.clone())));
                }
                HostCommand::StopUiAnim { id } => {
                    self.pending_ui_anim_updates.push((id, None));
                }
                HostCommand::SetActiveCamera { node_id } => {
                    self.pending_active_camera = if node_id == 0 { None } else { Some(u64::from(node_id)) };
                }
                HostCommand::SetFov { node_id, fov_deg } => {
                    for (&nid, cam) in &mut self.camera_nodes {
                        if node_id == 0 || nid == u64::from(node_id) {
                            cam.fov_deg = fov_deg.clamp(20.0, 120.0);
                        }
                    }
                }
                HostCommand::SaveVar { .. }
                | HostCommand::DeleteSaveVar { .. }
                | HostCommand::SaveStr { .. } => {}
                HostCommand::SetVisible { node_id, visible } => {
                    self.pending_visibility_updates.push((node_id, visible));
                }
                _ => {}
            }
        }
    }

    fn drain_ui_text_updates(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.pending_ui_text_updates)
    }

    fn drain_ui_color_updates(&mut self) -> Vec<(u64, [f32; 4])> {
        std::mem::take(&mut self.pending_ui_color_updates)
    }

    fn drain_ui_pos_updates(&mut self) -> Vec<(u64, [f32; 2])> {
        std::mem::take(&mut self.pending_ui_pos_updates)
    }

    fn drain_ui_checked_updates(&mut self) -> Vec<(u64, bool)> {
        std::mem::take(&mut self.pending_ui_checked_updates)
    }

    fn drain_ui_anim_updates(&mut self) -> Vec<(u64, Option<String>)> {
        std::mem::take(&mut self.pending_ui_anim_updates)
    }

    fn take_pending_active_camera(&mut self) -> Option<u64> {
        self.pending_active_camera.take()
    }

    fn drain_camera_pos_updates(&mut self) -> Vec<(u64, [f32; 3])> {
        std::mem::take(&mut self.pending_camera_pos_updates)
    }

    fn drain_camera_rot_updates(&mut self) -> Vec<(u64, [f32; 3])> {
        std::mem::take(&mut self.pending_camera_rot_updates)
    }

    fn drain_visibility_updates(&mut self) -> Vec<(u32, bool)> {
        std::mem::take(&mut self.pending_visibility_updates)
    }

    fn upsert_node_2d(
        &mut self,
        node_id: u64,
        pos_x: f32,
        pos_y: f32,
        rot_deg: f32,
        enabled: bool,
        half_w: f32,
        half_h: f32,
    ) {
        let hw = if half_w.is_finite() && half_w > 0.0 {
            half_w
        } else {
            48.0
        };
        let hh = if half_h.is_finite() && half_h > 0.0 {
            half_h
        } else {
            48.0
        };
        if let Some(existing) = self.nodes_2d.get_mut(&node_id) {
            existing.pos_x = pos_x;
            existing.pos_y = pos_y;
            existing.rot_deg = rot_deg;
            existing.enabled = enabled;
            existing.half_w = hw;
            existing.half_h = hh;
        } else {
            let mut state = Node2DState::new(pos_x, pos_y, rot_deg, enabled);
            state.half_w = hw;
            state.half_h = hh;
            self.nodes_2d.insert(node_id, state);
        }
    }

    fn set_node_2d_physics(
        &mut self,
        node_id: u64,
        body_enabled: bool,
        is_static: bool,
        gravity_scale: f32,
        restitution: f32,
        is_trigger: bool,
    ) {
        let entry = self
            .nodes_2d
            .entry(node_id)
            .or_insert_with(|| Node2DState::new(0.0, 0.0, 0.0, true));
        entry.body_enabled = body_enabled;
        entry.is_static = is_static;
        entry.gravity_scale = if gravity_scale.is_finite() {
            gravity_scale.clamp(-5.0, 5.0)
        } else {
            1.0
        };
        entry.restitution = if restitution.is_finite() {
            restitution.clamp(0.0, 1.0)
        } else {
            0.0
        };
        entry.is_trigger = is_trigger;
    }

    fn upsert_tilemap_2d(
        &mut self,
        node_id: u64,
        origin_x: f32,
        origin_y: f32,
        tile_size: f32,
        collision_enabled: bool,
        flat_cells: &[i32],
    ) {
        let mut cells = Vec::with_capacity(flat_cells.len() / 2);
        let mut i = 0usize;
        while i + 1 < flat_cells.len() {
            cells.push((flat_cells[i], flat_cells[i + 1]));
            i += 2;
        }
        self.tilemaps_2d.insert(
            node_id,
            Tilemap2DCollider {
                node_id: node_id.min(u32::MAX as u64) as u32,
                origin_x,
                origin_y,
                tile_size: if tile_size.is_finite() { tile_size.max(1.0) } else { 32.0 },
                cells,
                collision_enabled,
            },
        );
    }

    fn remove_tilemap_2d(&mut self, node_id: u64) {
        self.tilemaps_2d.remove(&node_id);
    }

    fn compose_with_parents(
        &self,
        node_id: u64,
        mut pos: [f32; 3],
        mut rot: [f32; 3],
        mut scale: [f32; 3],
        by_id: &HashMap<u64, &LiveSceneObject>,
    ) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let mut cur = node_id;
        let mut depth = 0usize;
        while let Some(&pid) = self.parent_map.get(&cur) {
            if depth >= 16 || pid == node_id {
                break;
            }
            if let Some(parent) = by_id.get(&pid) {
                pos[0] = parent.position[0] + pos[0] * parent.scale[0];
                pos[1] = parent.position[1] + pos[1] * parent.scale[1];
                pos[2] = parent.position[2] + pos[2] * parent.scale[2];
                rot[0] = (parent.rotation_deg[0] + rot[0]).rem_euclid(360.0);
                rot[1] = (parent.rotation_deg[1] + rot[1]).rem_euclid(360.0);
                rot[2] = (parent.rotation_deg[2] + rot[2]).rem_euclid(360.0);
                scale[0] *= parent.scale[0];
                scale[1] *= parent.scale[1];
                scale[2] *= parent.scale[2];
                cur = pid;
                depth += 1;
            } else {
                break;
            }
        }
        (pos, rot, scale)
    }

    fn render_params(&self) -> LiveSceneParams {
        let mut out = self.params.clone();
        let by_id: Option<HashMap<u64, &LiveSceneObject>> =
            if !self.objects_in_world_space && !self.parent_map.is_empty() {
                Some(self.params.objects.iter().map(|o| (o.id, o)).collect())
            } else {
                None
            };
        if let Some(ref map) = by_id {
            for obj in &mut out.objects {
                if obj.id == 0 {
                    continue;
                }
                let (wp, wr, ws) = self.compose_with_parents(
                    obj.id,
                    obj.position,
                    obj.rotation_deg,
                    obj.scale,
                    map,
                );
                obj.position = wp;
                obj.rotation_deg = wr;
                obj.scale = ws;
            }
        }
        if self.playtest.is_some() {
            out.selected_node_id = None;
            out.selected_ids.clear();
            out.highlight_selected = false;
            let active_cam = self
                .camera_nodes
                .values()
                .filter(|c| c.enabled)
                .min_by_key(|c| (!c.is_main, std::cmp::Reverse(c.priority), c.node_id));
            if let Some(cam) = active_cam {
                let (wp, wr, _) = if let Some(ref map) = by_id {
                    self.compose_with_parents(
                        cam.node_id,
                        cam.position,
                        cam.rotation_deg,
                        [1.0, 1.0, 1.0],
                        map,
                    )
                } else {
                    (cam.position, cam.rotation_deg, [1.0, 1.0, 1.0])
                };
                let default_clear = [0.08_f32, 0.10, 0.14];
                let clear_color = if (cam.clear_color[0] - default_clear[0]).abs() > 1e-4
                    || (cam.clear_color[1] - default_clear[1]).abs() > 1e-4
                    || (cam.clear_color[2] - default_clear[2]).abs() > 1e-4
                {
                    Some(cam.clear_color)
                } else {
                    None
                };
                let shake_off = if self.camera_shake_remaining > 0.0 && self.camera_shake_duration > 1e-4 {
                    let decay = (self.camera_shake_remaining / self.camera_shake_duration).clamp(0.0, 1.0);
                    let amp = self.camera_shake_intensity * decay * decay;
                    let ph = self.camera_shake_phase;
                    [
                        (ph * 37.0).sin() * amp,
                        (ph * 53.0 + 1.3).cos() * amp,
                        (ph * 29.0 + 2.7).sin() * amp * 0.5,
                    ]
                } else {
                    [0.0; 3]
                };
                out.active_camera_override = Some(PlaytestCameraOverride {
                    position: [wp[0] + shake_off[0], wp[1] + shake_off[1], wp[2] + shake_off[2]],
                    rotation_deg: wr,
                    fov_deg: cam.fov_deg,
                    near_clip: cam.near_clip,
                    far_clip: cam.far_clip,
                    cull_mask: cam.cull_mask,
                    orthographic: cam.orthographic,
                    ortho_size: cam.ortho_size,
                    clear_color,
                });
            } else {
                out.active_camera_override = None;
            }
        } else {
            // Preserve active_camera_override when in Game preview tab (non-playtest)
            // so editing Camera3D properties never flickers back to the editor orbit camera.
            out.active_camera_override = self.params.active_camera_override;
        }
        out
    }

    fn set_playtest_mode(&mut self, playing: bool, script_source: &str) -> String {
        if playing {
            let mut snapshots: Vec<TransformSnapshot> = self
                .params
                .objects
                .iter()
                .filter(|o| o.id != 0)
                .map(|o| {
                    let mut phys = self.physics_configs.get(&o.id).cloned().unwrap_or_default();
                    phys.shape_kind = o.shape as u32;
                    TransformSnapshot {
                        id: o.id,
                        position: o.position,
                        rotation_deg: o.rotation_deg,
                        scale: o.scale,
                        physics: phys,
                    }
                })
                .collect();
            let mesh_ids: HashSet<u64> = snapshots.iter().map(|s| s.id).collect();
            let mut non_mesh_ids: Vec<u64> = self.non_mesh_physics_transforms.keys().copied().collect();
            non_mesh_ids.sort_unstable();
            for nid in non_mesh_ids {
                if mesh_ids.contains(&nid) {
                    continue;
                }
                if let (Some(&(pos, rot, scale)), Some(phys)) = (
                    self.non_mesh_physics_transforms.get(&nid),
                    self.physics_configs.get(&nid),
                ) {
                    snapshots.push(TransformSnapshot {
                        id: nid,
                        position: pos,
                        rotation_deg: rot,
                        scale,
                        physics: phys.clone(),
                    });
                }
            }
            let known_ids: HashSet<u64> = snapshots.iter().map(|s| s.id).collect();
            let mut cam_ids: Vec<u64> = self.camera_nodes.keys().copied().collect();
            cam_ids.sort_unstable();
            for nid in cam_ids {
                if let Some(cam) = self.camera_nodes.get(&nid) {
                    if cam.enabled && !known_ids.contains(&nid) {
                        snapshots.push(TransformSnapshot {
                            id: nid,
                            position: cam.position,
                            rotation_deg: cam.rotation_deg,
                            scale: [1.0, 1.0, 1.0],
                            physics: PhysicsBodyConfig::default(),
                        });
                    }
                }
            }
            let mut n2_ids: Vec<u64> = self.nodes_2d.keys().copied().collect();
            n2_ids.sort_unstable();
            for nid in n2_ids {
                if let Some(n2) = self.nodes_2d.get(&nid) {
                    if n2.enabled {
                        snapshots.push(TransformSnapshot {
                            id: nid,
                            position: [n2.pos_x, n2.pos_y, 0.0],
                            rotation_deg: [0.0, 0.0, n2.rot_deg],
                            scale: [1.0, 1.0, 1.0],
                            physics: PhysicsBodyConfig::default(),
                        });
                    }
                }
            }
            match PlaytestSession::start_deferred(script_source, snapshots) {
                Ok(mut session) => {
                    session.set_physics_settings(
                        self.physics_gravity_y,
                        self.physics_solver_iterations.max(1) as usize,
                        1.0 / (self.physics_fixed_timestep_hz.max(15) as f32),
                    );
                    session.apply_project_runtime_settings(
                        &self.project_app_name,
                        &self.project_version_name,
                        self.project_target_fps,
                        self.physics_gravity_y,
                        self.project_window_width,
                        self.project_window_height,
                        self.project_vsync,
                        &self.project_gi_quality,
                    );
                    let triggers: Vec<TriggerZoneConfig> =
                        self.trigger_zones.values().copied().collect();
                    session.set_triggers(triggers);
                    session.set_node_metadata(self.node_metadata.clone());
                    session.set_joints(self.joints.clone());
                    session.set_water_volumes(self.water_volumes.clone());
                    session.set_navmeshes(self.navmeshes.clone());
                    session.set_action_bindings(self.project_action_bindings.clone());
                    session.set_raw_keys_down(self.playtest_keys_down.clone());
                    session.set_wind_zones(self.wind_zones.clone());
                    self.pending_ui_text_updates.clear();
                    self.pending_ui_checked_updates.clear();
                    self.pending_ui_anim_updates.clear();
                    self.pending_ui_color_updates.clear();
                    self.pending_ui_pos_updates.clear();
                    self.pending_active_camera = None;
                    self.pending_camera_pos_updates.clear();
                    self.pending_camera_rot_updates.clear();
                    self.saved_time_of_day = Some(self.params.time_of_day_hours);
                    self.saved_playtest_objects = Some(self.params.objects.clone());
                    self.saved_parent_map = Some(self.parent_map.clone());
                    self.saved_playtest_env = Some((
                        self.params.fog_enabled,
                        self.params.fog_density,
                        self.params.fog_color,
                        self.params.exposure,
                        self.params.pp_exposure,
                        self.params.contrast,
                        self.params.saturation,
                        self.params.vignette_intensity,
                        self.params.bloom_intensity,
                        self.params.grain_intensity,
                        self.params.chromatic_intensity,
                        self.params.sharpen_strength,
                        self.params.temperature,
                        self.params.tint,
                        self.params.lens_distortion,
                        self.params.motion_blur_intensity,
                    ));
                    self.saved_playtest_gi = Some(self.params.env_gi.clone());
                    session.set_host_gi(bbe_bb::HostGiState {
                        enabled: self.params.env_gi.enabled,
                        intensity: self.params.env_gi.intensity,
                        bounce_strength: self.params.env_gi.bounce_strength,
                        multi_bounce: self.params.env_gi.multi_bounce,
                        sky_strength: self.params.env_gi.sky_strength,
                        sun_bounce: self.params.env_gi.sun_bounce,
                        ground_factor: self.params.env_gi.ground_factor,
                        bounce_albedo: self.params.env_gi.bounce_albedo,
                        ambient: self.params.env_gi.ambient,
                        probe_range: self.params.env_gi.probe_range,
                    });
                    let attachments: Vec<NodeScriptAttachment> = self
                        .node_scripts
                        .iter()
                        .map(|(nid, src)| NodeScriptAttachment {
                            node_id: *nid,
                            source: src.clone(),
                        })
                        .collect();
                    if let Err(err) = session.attach_node_scripts(attachments) {
                        self.playtest = None;
                        return format!("ERR: {err}");
                    }
                    if let Err(err) = session.run_start_hooks() {
                        self.playtest = None;
                        return format!("ERR: {err}");
                    }
                    for n2 in self.nodes_2d.values_mut() {
                        n2.vx = 0.0;
                        n2.vy = 0.0;
                        n2.grounded = false;
                    }
                    self.saved_nodes_2d = Some(self.nodes_2d.clone());
                    self.active_2d_overlaps.clear();
                    self.pending_audio_cues.clear();
                    self.pending_console_logs.clear();
                    self.pending_ui_updates.clear();
                    self.pending_particle_bursts.clear();
                    self.pending_scene_loads.clear();
            self.pending_scene_name = None;
            self.pending_scene_instances.clear();
                    self.pending_restart_scene = false;
                    self.pending_visibility_updates.clear();
                    self.pending_light_updates.clear();
                    let (listener_pos, listener_fwd) = self.audio_listener_pose.unwrap_or_else(|| {
                        let p = self.params.active_camera_override.map(|c| c.position).unwrap_or(self.params.camera_target);
                        (p, [0.0, 0.0, -1.0])
                    });
                    crate::audio_bridge::set_native_listener(
                        listener_pos[0],
                        listener_pos[1],
                        listener_pos[2],
                        listener_fwd[0],
                        listener_fwd[1],
                        listener_fwd[2],
                    );
                    for (&nid, src) in &self.audio_sources {
                        if src.enabled && src.play_on_start {
                            if src.has_native_clip {
                                let _ = crate::audio_bridge::play_native_clip(
                                    nid as u32,
                                    src.volume.clamp(0.0, 2.0),
                                    src.pitch.clamp(0.25, 4.0),
                                    src.looping,
                                    if src.looping { 3 } else { 0 },
                                    src.spatial,
                                    src.position[0],
                                    src.position[1],
                                    src.position[2],
                                );
                            } else {
                                let spatial_mult = if src.spatial {
                                    bbe_engine::compute_spatial_volume(
                                        listener_pos,
                                        listener_fwd,
                                        src.position,
                                        src.min_distance,
                                        src.max_distance,
                                        src.rolloff_mode,
                                        src.spatial_blend,
                                    )
                                } else {
                                    1.0
                                };
                                self.pending_audio_cues.push(AudioCueEvent {
                                    sound_id: nid as u32,
                                    volume: (src.volume * spatial_mult).clamp(0.0, 1.0),
                                    pitch: src.pitch,
                                    looping: src.looping,
                                });
                            }
                        }
                    }
                    self.playtest = Some(session);
                    "OK: Playing".to_string()
                }
                Err(err) => {
                    self.playtest = None;
                    err
                }
            }
        } else {
            if let Some(session) = self.playtest.take() {
                let restored = session.stop();
                for snap in restored {
                    if let Some(obj) = self.params.objects.iter_mut().find(|o| o.id == snap.id) {
                        obj.position = snap.position;
                        obj.rotation_deg = snap.rotation_deg;
                        obj.scale = snap.scale;
                    }
                }
            }
            if let Some(t) = self.saved_time_of_day.take() {
                self.params.time_of_day_hours = t;
            }
            if let Some(objs) = self.saved_playtest_objects.take() {
                self.params.objects = objs;
            }
            if let Some(pmap) = self.saved_parent_map.take() {
                self.parent_map = pmap;
            }
            if let Some((
                fog_en, fog_den, fog_col, exp, pp_exp, con, sat, vig, bloom, grain, chroma,
                sharp, temp, tint, lens, mblur,
            )) = self.saved_playtest_env.take()
            {
                self.params.fog_enabled = fog_en;
                self.params.fog_density = fog_den;
                self.params.fog_color = fog_col;
                self.params.exposure = exp;
                self.params.pp_exposure = pp_exp;
                self.params.contrast = con;
                self.params.saturation = sat;
                self.params.vignette_intensity = vig;
                self.params.bloom_intensity = bloom;
                self.params.grain_intensity = grain;
                self.params.chromatic_intensity = chroma;
                self.params.sharpen_strength = sharp;
                self.params.temperature = temp;
                self.params.tint = tint;
                self.params.lens_distortion = lens;
                self.params.motion_blur_intensity = mblur;
            }
            if let Some(saved_gi) = self.saved_playtest_gi.take() {
                self.params.env_gi = saved_gi;
            }
            self.camera_shake_intensity = 0.0;
            self.camera_shake_duration = 0.0;
            self.camera_shake_remaining = 0.0;
            self.camera_shake_phase = 0.0;
            self.pending_haptics.clear();
            if let Some(saved2d) = self.saved_nodes_2d.take() {
                self.nodes_2d = saved2d;
            }
            crate::audio_bridge::stop_all_native_audio();
            self.active_2d_overlaps.clear();
            self.pending_audio_cues.clear();
            self.pending_ui_updates.clear();
            self.pending_particle_bursts.clear();
            self.pending_scene_loads.clear();
            self.pending_scene_name = None;
            self.pending_scene_instances.clear();
            self.pending_restart_scene = false;
            self.pending_visibility_updates.clear();
            self.pending_light_updates.clear();
            self.input_x = 0.0;
            self.input_y = 0.0;
            self.input_pressed_mask = 0;
            "OK: Stopped".to_string()
        }
    }

    #[cfg(test)]
    fn step_playtest_frame_for_test(&mut self, dt: f32) -> Option<LiveSceneParams> {
        self.step_playtest_if_active(dt)
    }

    fn apply_host_commands(&mut self, commands: &[HostCommand]) {
        for cmd in commands {
            match *cmd {
                HostCommand::MoveNode { id, delta } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.position[0] += delta[0];
                            obj.position[1] += delta[1];
                            obj.position[2] += delta[2];
                            obj.world_matrix = None;
                        }
                    }
                    for (&nid, cam) in &mut self.camera_nodes {
                        if cam.enabled && (id == 0 || nid == id) {
                            cam.position[0] += delta[0];
                            cam.position[1] += delta[1];
                            cam.position[2] += delta[2];
                        }
                    }
                    for (&nid, n2) in &mut self.nodes_2d {
                        if n2.enabled && (id == 0 || nid == id) {
                            n2.pos_x += delta[0];
                            n2.pos_y += delta[1];
                        }
                    }
                }
                HostCommand::SetPos { id, pos } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.position = pos;
                        }
                    }
                    for (&nid, entry) in &mut self.non_mesh_physics_transforms {
                        if id == 0 || nid == id {
                            entry.0 = pos;
                        }
                    }
                    for (&nid, cam) in &mut self.camera_nodes {
                        if cam.enabled && (id == 0 || nid == id) {
                            cam.position = pos;
                            self.pending_camera_pos_updates.push((nid, pos));
                        }
                    }
                    for (&nid, n2) in &mut self.nodes_2d {
                        if n2.enabled && (id == 0 || nid == id) {
                            n2.pos_x = pos[0];
                            n2.pos_y = pos[1];
                        }
                    }
                }
                HostCommand::RotateNode { id, delta_deg } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.rotation_deg[0] = (obj.rotation_deg[0] + delta_deg[0]).rem_euclid(360.0);
                            obj.rotation_deg[1] = (obj.rotation_deg[1] + delta_deg[1]).rem_euclid(360.0);
                            obj.rotation_deg[2] = (obj.rotation_deg[2] + delta_deg[2]).rem_euclid(360.0);
                            obj.world_matrix = None;
                        }
                    }
                    for (&nid, cam) in &mut self.camera_nodes {
                        if cam.enabled && (id == 0 || nid == id) {
                            cam.rotation_deg[0] = (cam.rotation_deg[0] + delta_deg[0]).rem_euclid(360.0);
                            cam.rotation_deg[1] = (cam.rotation_deg[1] + delta_deg[1]).rem_euclid(360.0);
                            cam.rotation_deg[2] = (cam.rotation_deg[2] + delta_deg[2]).rem_euclid(360.0);
                        }
                    }
                    for (&nid, n2) in &mut self.nodes_2d {
                        if n2.enabled && (id == 0 || nid == id) {
                            let d = if delta_deg[2].abs() > 1e-5 { delta_deg[2] } else { delta_deg[1] };
                            n2.rot_deg = (n2.rot_deg + d).rem_euclid(360.0);
                        }
                    }
                }
                HostCommand::SetRot { id, rot_deg } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.rotation_deg = rot_deg;
                            obj.world_matrix = None;
                        }
                    }
                    for (&nid, entry) in &mut self.non_mesh_physics_transforms {
                        if id == 0 || nid == id {
                            entry.1 = rot_deg;
                        }
                    }
                    for (&nid, cam) in &mut self.camera_nodes {
                        if cam.enabled && (id == 0 || nid == id) {
                            cam.rotation_deg = rot_deg;
                            self.pending_camera_rot_updates.push((nid, rot_deg));
                        }
                    }
                    for (&nid, n2) in &mut self.nodes_2d {
                        if n2.enabled && (id == 0 || nid == id) {
                            n2.rot_deg = rot_deg[2].rem_euclid(360.0);
                        }
                    }
                }
                HostCommand::SetScale { id, scale } => {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (id == 0 || obj.id == id) {
                            obj.scale = [
                                scale[0].max(0.05),
                                scale[1].max(0.05),
                                scale[2].max(0.05),
                            ];
                            obj.world_matrix = None;
                        }
                    }
                }
                HostCommand::SetTime { hours } => {
                    self.params.time_of_day_hours = hours.rem_euclid(24.0);
                }
                HostCommand::LogValue { value } => {
                    let msg = if (value - value.round()).abs() < 1e-6 {
                        format!("[.bb] {}", value.round() as i64)
                    } else {
                        format!("[.bb] {:.3}", value)
                    };
                    self.pending_console_logs.push(msg);
                }
                HostCommand::PlaySound { id: sound_id } => {
                    let src = self
                        .audio_sources
                        .get(&(sound_id as u64))
                        .copied()
                        .filter(|a| a.enabled);
                    let (listener_pos, listener_fwd) = self.audio_listener_pose.unwrap_or_else(|| {
                        let p = self.params.active_camera_override.map(|c| c.position).unwrap_or(self.params.camera_target);
                        (p, [0.0, 0.0, -1.0])
                    });
                    crate::audio_bridge::set_native_listener(
                        listener_pos[0],
                        listener_pos[1],
                        listener_pos[2],
                        listener_fwd[0],
                        listener_fwd[1],
                        listener_fwd[2],
                    );
                    let bus_gain = self.audio_bus_volumes.get("sfx").copied().unwrap_or(1.0);
                    if let Some(a) = src.filter(|a| a.has_native_clip) {
                        let _ = crate::audio_bridge::play_native_clip(
                            sound_id as u32,
                            (a.volume * bus_gain).clamp(0.0, 2.0),
                            a.pitch.clamp(0.25, 4.0),
                            a.looping,
                            if a.looping { 3 } else { 0 },
                            a.spatial,
                            a.position[0],
                            a.position[1],
                            a.position[2],
                        );
                    } else {
                        let (volume, pitch, looping) = match src {
                            Some(a) => {
                                let spatial_mult = if a.spatial {
                                    bbe_engine::compute_spatial_volume(
                                        listener_pos,
                                        listener_fwd,
                                        a.position,
                                        a.min_distance,
                                        a.max_distance,
                                        a.rolloff_mode,
                                        a.spatial_blend,
                                    )
                                } else {
                                    1.0
                                };
                                ((a.volume * spatial_mult).clamp(0.0, 1.0), a.pitch, a.looping)
                            }
                            None => (0.85, 1.0, false),
                        };
                        self.pending_audio_cues.push(AudioCueEvent {
                            sound_id: sound_id as u32,
                            volume,
                            pitch,
                            looping,
                        });
                    }
                }
                HostCommand::SetUiValue { id, value } => {
                    self.pending_ui_updates.push(UiUpdateEvent {
                        node_id: id,
                        is_progress: false,
                        value: value as f32,
                    });
                }
                HostCommand::SetUiProgress { id, progress } => {
                    self.pending_ui_updates.push(UiUpdateEvent {
                        node_id: id,
                        is_progress: true,
                        value: progress.clamp(0.0, 1.0),
                    });
                }
                HostCommand::SetVelocity { node_id, vx, vy, .. } => {
                    for (&nid, n2) in &mut self.nodes_2d {
                        if n2.enabled && (node_id == 0 || nid == u64::from(node_id)) {
                            n2.vx = vx;
                            n2.vy = vy;
                        }
                    }
                }
                HostCommand::ApplyImpulse { node_id, ix, iy, .. } => {
                    for (&nid, n2) in &mut self.nodes_2d {
                        if n2.enabled && (node_id == 0 || nid == u64::from(node_id)) {
                            n2.vx += ix;
                            n2.vy += iy;
                        }
                    }
                }
                HostCommand::EmitParticles { node_id, count } => {
                    self.pending_particle_bursts.push((node_id, count));
                }
                HostCommand::LoadScene { scene_index } => {
                    self.pending_scene_loads.push(scene_index);
                }
                HostCommand::SetVisible { node_id, visible } => {
                    if let Some(n2) = self.nodes_2d.get_mut(&u64::from(node_id)) {
                        n2.enabled = visible;
                    }
                    self.pending_visibility_updates.push((node_id, visible));
                }
                HostCommand::LogText { ref text } => {
                    self.pending_console_logs.push(text.clone());
                }
                HostCommand::SetUiText { id, ref text } => {
                    self.pending_ui_text_updates.push((id, text.clone()));
                }
                HostCommand::SetUiColor { id, rgba } => {
                    self.pending_ui_color_updates.push((id, rgba));
                }
                HostCommand::SetUiPos { id, x, y } => {
                    self.pending_ui_pos_updates.push((id, [x, y]));
                }
                HostCommand::SetUiChecked { id, checked } => {
                    self.pending_ui_checked_updates.push((id, checked));
                }
                HostCommand::PlayUiAnim { id, ref preset } => {
                    self.pending_ui_anim_updates.push((id, Some(preset.clone())));
                }
                HostCommand::StopUiAnim { id } => {
                    self.pending_ui_anim_updates.push((id, None));
                }
                HostCommand::SetActiveCamera { node_id } => {
                    self.pending_active_camera = if node_id == 0 { None } else { Some(u64::from(node_id)) };
                }
                HostCommand::PlayAnim { .. }
                | HostCommand::StopAnim { .. }
                | HostCommand::SetAnimSpeed { .. }
                | HostCommand::MoveAndSlide { .. }
                | HostCommand::ApplyForce { .. }
                | HostCommand::ApplyTorque { .. }
                | HostCommand::SetAngularVelocity { .. }
                | HostCommand::SetVar { .. }
                | HostCommand::NavMoveTo { .. }
                | HostCommand::NavStop { .. }
                | HostCommand::PhysicsExplosion { .. }
                | HostCommand::JointSetMotor { .. }
                | HostCommand::GrabProp { .. }
                | HostCommand::UpdateHeldProp { .. }
                | HostCommand::ReleaseProp { .. }
                | HostCommand::AiRegister { .. }
                | HostCommand::AiNotifySound { .. }
                | HostCommand::AiSetPeek { .. }
                | HostCommand::NavAddLink { .. } => {}
                HostCommand::HotelGenerate { seed, floors, rooms_per_floor } => {
                    let _ = crate::net_bridge::generate_hotel_summary_json(seed, floors, rooms_per_floor);
                }
                HostCommand::CoopPlaceProp { prop_id, x, y, z } => {
                    let _ = crate::net_bridge::place_coop_prop(prop_id, [x, y, z]);
                }
                HostCommand::CoopSnapPhoto { floor_idx, cx, cy, cz, fx, fy, fz } => {
                    let _ = crate::net_bridge::snap_coop_photo(floor_idx, [cx, cy, cz], [fx, fy, fz]);
                }
                HostCommand::QualitySetPreset { preset_id } => {
                    let _ = crate::engine_bridge::set_quality_preset(preset_id);
                    let preset = bbe_engine::MobileQualityPreset::from_u8(preset_id);
                    let q = preset.settings();
                    self.params.render_scale = q.render_scale;
                    self.params.shadow_distance = q.shadow_distance;
                    self.params.max_lights = u32::from(q.max_dynamic_lights);
                    self.params.dynamic_resolution_target_fps = q.target_fps;
                }
                HostCommand::SetLightEnabled { node_id, enabled } => {
                    self.pending_light_updates.push(LightUpdateEvent::Enabled { node_id, enabled });
                }
                HostCommand::SetLightIntensity { node_id, intensity } => {
                    self.pending_light_updates.push(LightUpdateEvent::Intensity { node_id, intensity });
                }
                HostCommand::SetLightColor { node_id, color } => {
                    self.pending_light_updates.push(LightUpdateEvent::Color { node_id, color });
                }
                HostCommand::SetLightRange { node_id, range } => {
                    self.pending_light_updates.push(LightUpdateEvent::Range { node_id, range });
                }
                HostCommand::RestartScene => {
                    self.pending_restart_scene = true;
                }
                HostCommand::StopSound { .. } => {
                    crate::audio_bridge::stop_all_native_audio();
                }
                HostCommand::PlaySound3d { id: sound_id, pos, volume: base_vol } => {
                    let (listener_pos, listener_fwd) = self.audio_listener_pose.unwrap_or_else(|| {
                        let p = self.params.active_camera_override.map(|c| c.position).unwrap_or(self.params.camera_target);
                        (p, [0.0, 0.0, -1.0])
                    });
                    crate::audio_bridge::set_native_listener(
                        listener_pos[0],
                        listener_pos[1],
                        listener_pos[2],
                        listener_fwd[0],
                        listener_fwd[1],
                        listener_fwd[2],
                    );
                    let src = self
                        .audio_sources
                        .get(&(sound_id as u64))
                        .copied()
                        .filter(|a| a.enabled);
                    let bus_gain = self.audio_bus_volumes.get("sfx").copied().unwrap_or(1.0);
                    if let Some(a) = src.filter(|a| a.has_native_clip) {
                        let _ = crate::audio_bridge::play_native_clip(
                            sound_id as u32,
                            (base_vol * a.volume * bus_gain).clamp(0.0, 2.0),
                            a.pitch.clamp(0.25, 4.0),
                            a.looping,
                            0,
                            true,
                            pos[0],
                            pos[1],
                            pos[2],
                        );
                    } else {
                        let (min_d, max_d, rolloff, blend, pitch, looping) = match src {
                            Some(a) => (a.min_distance, a.max_distance, a.rolloff_mode, a.spatial_blend.max(0.5), a.pitch, a.looping),
                            None => (1.5, 32.0, 1u8, 1.0, 1.0, false),
                        };
                        let spatial_mult = bbe_engine::compute_spatial_volume(
                            listener_pos,
                            listener_fwd,
                            pos,
                            min_d,
                            max_d,
                            rolloff,
                            blend,
                        );
                        self.pending_audio_cues.push(AudioCueEvent {
                            sound_id: sound_id as u32,
                            volume: (base_vol * spatial_mult).clamp(0.0, 1.0),
                            pitch,
                            looping,
                        });
                    }
                }
                HostCommand::SetFov { node_id, fov_deg } => {
                    for (&nid, cam) in &mut self.camera_nodes {
                        if node_id == 0 || nid == u64::from(node_id) {
                            cam.fov_deg = fov_deg.clamp(20.0, 120.0);
                        }
                    }
                }
                HostCommand::SaveVar { .. }
                | HostCommand::DeleteSaveVar { .. }
                | HostCommand::SaveStr { .. }
                | HostCommand::TweenPos { .. }
                | HostCommand::TweenRot { .. }
                | HostCommand::TweenScale { .. }
                | HostCommand::StopTweens { .. }
                | HostCommand::AnimCreate { .. }
                | HostCommand::AnimAddKeyPos { .. }
                | HostCommand::AnimAddKeyRot { .. }
                | HostCommand::AnimAddKeyScale { .. }
                | HostCommand::AnimPlayScripted { .. }
                | HostCommand::TimerSet { .. }
                | HostCommand::EmitSignal { .. } => {}
                HostCommand::SpawnPrimitive {
                    node_id,
                    ref kind,
                    pos,
                    scale,
                } => {
                    let shape = match kind.to_ascii_lowercase().as_str() {
                        "sphere" | "ball" => PrimitiveShape::Sphere,
                        "plane" | "floor" => PrimitiveShape::Plane,
                        "cylinder" => PrimitiveShape::Cylinder,
                        "capsule" => PrimitiveShape::Capsule,
                        _ => PrimitiveShape::Cube,
                    };
                    let obj = LiveSceneObject {
                        id: u64::from(node_id),
                        shape,
                        position: pos,
                        rotation_deg: [0.0; 3],
                        scale: [scale[0].max(0.05), scale[1].max(0.05), scale[2].max(0.05)],
                        ..LiveSceneObject::default()
                    };
                    if let Some(existing) = self.params.objects.iter_mut().find(|o| o.id == obj.id) {
                        *existing = obj;
                    } else {
                        self.params.objects.push(obj);
                    }
                }
                HostCommand::CloneNode {
                    new_node_id,
                    src_node_id,
                    pos,
                } => {
                    let cloned = self
                        .params
                        .objects
                        .iter()
                        .find(|o| o.id == u64::from(src_node_id))
                        .cloned()
                        .unwrap_or_default();
                    let mut obj = cloned;
                    obj.id = u64::from(new_node_id);
                    obj.position = pos;
                    obj.world_matrix = None;
                    self.params.objects.push(obj);
                }
                HostCommand::DestroyNode { node_id } => {
                    let nid = u64::from(node_id);
                    self.params.objects.retain(|o| o.id != nid);
                    self.parent_map.remove(&nid);
                    self.parent_map.retain(|_, p| *p != nid);
                    self.camera_nodes.remove(&nid);
                }
                HostCommand::SetParent {
                    child_id,
                    parent_id,
                } => {
                    let cid = u64::from(child_id);
                    if parent_id == 0 {
                        self.parent_map.remove(&cid);
                    } else {
                        self.parent_map.insert(cid, u64::from(parent_id));
                    }
                }
                HostCommand::SetMaterialColor { node_id, rgba } => {
                    let nid = u64::from(node_id);
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (node_id == 0 || obj.id == nid) {
                            obj.base_color = [rgba[0], rgba[1], rgba[2]];
                            obj.opacity = rgba[3].clamp(0.0, 1.0);
                        }
                    }
                }
                HostCommand::SetMaterialPbr {
                    node_id,
                    metallic,
                    roughness,
                } => {
                    let nid = u64::from(node_id);
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (node_id == 0 || obj.id == nid) {
                            obj.metallic = metallic.clamp(0.0, 1.0);
                            obj.roughness = roughness.clamp(0.04, 1.0);
                        }
                    }
                }
                HostCommand::SetEmissive {
                    node_id,
                    color,
                    strength,
                } => {
                    let nid = u64::from(node_id);
                    let s = strength.max(0.0);
                    for obj in &mut self.params.objects {
                        if obj.id != 0 && (node_id == 0 || obj.id == nid) {
                            obj.emissive = [color[0] * s, color[1] * s, color[2] * s];
                        }
                    }
                }
                HostCommand::SetFog {
                    enabled,
                    density,
                    color,
                } => {
                    self.params.fog_enabled = enabled;
                    self.params.fog_density = density.max(0.0);
                    self.params.fog_color = color;
                }
                HostCommand::SetPostfxParam { slot, value } => match slot {
                    0 => self.params.pp_exposure = value.clamp(0.1, 3.0),
                    1 => self.params.contrast = value.clamp(0.4, 2.0),
                    2 => self.params.saturation = value.clamp(0.0, 2.5),
                    3 => self.params.vignette_intensity = value.clamp(0.0, 1.0),
                    4 => self.params.bloom_intensity = value.clamp(0.0, 2.5),
                    5 => self.params.grain_intensity = value.clamp(0.0, 1.0),
                    6 => self.params.chromatic_intensity = value.clamp(0.0, 1.0),
                    7 => self.params.sharpen_strength = value.clamp(0.0, 1.0),
                    8 => self.params.temperature = value.clamp(-1.0, 1.0),
                    9 => self.params.tint = value.clamp(-1.0, 1.0),
                    10 => self.params.lens_distortion = value.clamp(-1.0, 1.0),
                    11 => self.params.motion_blur_intensity = value.clamp(0.0, 1.0),
                    _ => {}
                },
                HostCommand::SetSkyExposure { exposure } => {
                    self.params.exposure = exposure.clamp(0.05, 4.0);
                }
                HostCommand::SetGiParam { slot, value } => match slot {
                    0 => self.params.env_gi.enabled = value > 0.5,
                    1 => self.params.env_gi.intensity = value.clamp(0.0, 3.0),
                    2 => self.params.env_gi.bounce_strength = value.clamp(0.0, 2.0),
                    3 => self.params.env_gi.multi_bounce = value > 0.5,
                    4 => self.params.env_gi.sky_strength = value.clamp(0.0, 2.5),
                    5 => self.params.env_gi.sun_bounce = value.clamp(0.0, 2.5),
                    6 => self.params.env_gi.ground_factor = value.clamp(0.0, 1.5),
                    7 => self.params.env_gi.bounce_albedo = value.clamp(0.0, 1.0),
                    8 => self.params.env_gi.ambient = value.clamp(0.0, 1.5),
                    9 => self.params.env_gi.probe_range = value.clamp(6.0, 64.0),
                    _ => {}
                },
                HostCommand::SetGiPreset { ref preset } => {
                    let mut st = bbe_bb::HostGiState {
                        enabled: self.params.env_gi.enabled,
                        intensity: self.params.env_gi.intensity,
                        bounce_strength: self.params.env_gi.bounce_strength,
                        multi_bounce: self.params.env_gi.multi_bounce,
                        sky_strength: self.params.env_gi.sky_strength,
                        sun_bounce: self.params.env_gi.sun_bounce,
                        ground_factor: self.params.env_gi.ground_factor,
                        bounce_albedo: self.params.env_gi.bounce_albedo,
                        ambient: self.params.env_gi.ambient,
                        probe_range: self.params.env_gi.probe_range,
                    };
                    st.apply_preset(&preset);
                    self.params.env_gi.enabled = st.enabled;
                    self.params.env_gi.intensity = st.intensity;
                    self.params.env_gi.bounce_strength = st.bounce_strength;
                    self.params.env_gi.multi_bounce = st.multi_bounce;
                    self.params.env_gi.sky_strength = st.sky_strength;
                    self.params.env_gi.sun_bounce = st.sun_bounce;
                    self.params.env_gi.ground_factor = st.ground_factor;
                    self.params.env_gi.bounce_albedo = st.bounce_albedo;
                    self.params.env_gi.ambient = st.ambient;
                    self.params.env_gi.probe_range = st.probe_range;
                }
                HostCommand::CameraShake {
                    intensity,
                    duration,
                } => {
                    let dur = duration.max(0.01);
                    self.camera_shake_intensity = self.camera_shake_intensity.max(intensity.max(0.0));
                    self.camera_shake_duration = dur;
                    self.camera_shake_remaining = dur;
                }
                HostCommand::Vibrate {
                    duration_ms,
                    amplitude,
                } => {
                    self.pending_haptics.push((duration_ms, amplitude.clamp(0.0, 1.0)));
                }
                HostCommand::SetBusVolume { ref bus, volume } => {
                    self.audio_bus_volumes
                        .insert(bus.to_ascii_lowercase(), volume.clamp(0.0, 2.0));
                }
                HostCommand::SetNodeAudioVolume { node_id, volume } => {
                    if let Some(src) = self.audio_sources.get_mut(&u64::from(node_id)) {
                        src.volume = volume.clamp(0.0, 2.0);
                    }
                }
                HostCommand::ProjectSetNum { .. }
                | HostCommand::ProjectSetText { .. } => {
                    // Applied directly to PlaytestSession project settings in bbe-engine.
                }
                HostCommand::LoadSceneName { ref name } => {
                    self.pending_scene_name = Some(name.clone());
                }
                HostCommand::InstanceScene { ref name, pos } => {
                    self.pending_scene_instances.push((name.clone(), pos));
                }
                HostCommand::SetNodePropNum { node_id, ref key, value } => {
                    let _ = (node_id, key, value);
                }
                HostCommand::SetNodePropText { node_id, ref key, ref value } => {
                    let _ = (node_id, key, value);
                }
                HostCommand::AddNodeTag { .. }
                | HostCommand::RemoveNodeTag { .. }
                | HostCommand::CallNodeMethod { .. } => {
                    // Handled directly inside PlaytestSession.
                }
            }
        }
    }

    fn step_2d_physics(&mut self, dt: f32) -> Vec<TriggerEvent> {
        if !dt.is_finite() || dt <= 0.0 || self.nodes_2d.is_empty() {
            return Vec::new();
        }

        let mut static_boxes: Vec<(u64, f32, f32, f32, f32)> = Vec::new();
        for (&nid, n2) in &self.nodes_2d {
            if n2.enabled && n2.body_enabled && n2.is_static && !n2.is_trigger {
                static_boxes.push((nid, n2.pos_x, n2.pos_y, n2.half_w, n2.half_h));
            }
        }
        for tm in self.tilemaps_2d.values() {
            if !tm.collision_enabled || tm.tile_size <= 0.0 {
                continue;
            }
            let half = tm.tile_size * 0.5;
            let owner = u64::from(tm.node_id);
            for &(col, row) in &tm.cells {
                let cx = tm.origin_x + (col as f32 + 0.5) * tm.tile_size;
                let cy = tm.origin_y + (row as f32 + 0.5) * tm.tile_size;
                static_boxes.push((owner, cx, cy, half, half));
            }
        }

        let mut dynamic_ids: Vec<u64> = self
            .nodes_2d
            .iter()
            .filter(|(_, n2)| n2.enabled && n2.body_enabled && !n2.is_static && !n2.is_trigger)
            .map(|(&nid, _)| nid)
            .collect();
        dynamic_ids.sort_unstable();

        for nid in dynamic_ids {
            if let Some(n2) = self.nodes_2d.get_mut(&nid) {
                n2.vy += 680.0 * n2.gravity_scale * dt;
                n2.pos_x += n2.vx * dt;
                n2.pos_y += n2.vy * dt;
                n2.grounded = false;

                for &(sid, sx, sy, shx, shy) in &static_boxes {
                    if sid == nid {
                        continue;
                    }
                    let dx = n2.pos_x - sx;
                    let dy = n2.pos_y - sy;
                    let overlap_x = (n2.half_w + shx) - dx.abs();
                    let overlap_y = (n2.half_h + shy) - dy.abs();
                    if overlap_x > 0.0 && overlap_y > 0.0 {
                        if overlap_x < overlap_y {
                            if dx < 0.0 {
                                n2.pos_x -= overlap_x;
                                if n2.vx > 0.0 {
                                    n2.vx = -n2.vx * n2.restitution;
                                }
                            } else {
                                n2.pos_x += overlap_x;
                                if n2.vx < 0.0 {
                                    n2.vx = -n2.vx * n2.restitution;
                                }
                            }
                        } else if dy < 0.0 {
                            n2.pos_y -= overlap_y;
                            if n2.vy >= 0.0 {
                                n2.grounded = true;
                                let bounced = -n2.vy * n2.restitution;
                                n2.vy = if bounced.abs() < 25.0 { 0.0 } else { bounced };
                            }
                        } else {
                            n2.pos_y += overlap_y;
                            if n2.vy < 0.0 {
                                n2.vy = -n2.vy * n2.restitution;
                            }
                        }
                    }
                }
            }
        }

        let mut trigger_ids: Vec<u64> = self
            .nodes_2d
            .iter()
            .filter(|(_, n2)| n2.enabled && n2.is_trigger)
            .map(|(&nid, _)| nid)
            .collect();
        if trigger_ids.is_empty() {
            self.active_2d_overlaps.clear();
            return Vec::new();
        }
        trigger_ids.sort_unstable();

        let mut other_ids: Vec<u64> = self
            .nodes_2d
            .iter()
            .filter(|(_, n2)| n2.enabled && !n2.is_trigger)
            .map(|(&nid, _)| nid)
            .collect();
        other_ids.sort_unstable();

        let mut next_overlaps = HashSet::new();
        let mut events = Vec::new();
        for trig_id in trigger_ids {
            let trig = self.nodes_2d[&trig_id];
            for &other_id in &other_ids {
                if other_id == trig_id {
                    continue;
                }
                let other = self.nodes_2d[&other_id];
                let overlaps = (other.pos_x - trig.pos_x).abs() < (other.half_w + trig.half_w)
                    && (other.pos_y - trig.pos_y).abs() < (other.half_h + trig.half_h);
                if overlaps {
                    next_overlaps.insert((trig_id, other_id));
                    if !self.active_2d_overlaps.contains(&(trig_id, other_id)) {
                        events.push(TriggerEvent {
                            zone_node_id: trig_id,
                            entered_node_id: other_id,
                        });
                    }
                }
            }
        }
        self.active_2d_overlaps = next_overlaps;
        events
    }

    fn step_playtest_single_frame(&mut self, dt: f32) -> Option<LiveSceneParams> {
        let was_paused = self.playtest.as_ref().is_some_and(|s| s.is_paused());
        if was_paused {
            if let Some(s) = self.playtest.as_mut() {
                s.set_paused(false);
            }
        }
        let res = self.step_playtest_if_active(dt);
        if was_paused {
            if let Some(s) = self.playtest.as_mut() {
                s.set_paused(true);
            }
        }
        res
    }

    fn step_playtest_if_active(&mut self, dt: f32) -> Option<LiveSceneParams> {
        if self.camera_shake_remaining > 0.0 && dt.is_finite() && dt > 0.0 {
            self.camera_shake_remaining = (self.camera_shake_remaining - dt).max(0.0);
            self.camera_shake_phase += dt;
            if self.camera_shake_remaining <= 0.0 {
                self.camera_shake_intensity = 0.0;
            }
        }
        let input_x = self.input_x;
        let input_y = self.input_y;
        let input_pressed_mask = self.input_pressed_mask;
        let session = self.playtest.as_mut()?;
        if session.is_paused() {
            return None;
        }
        session.set_input(input_x, input_y, input_pressed_mask);
        session.set_mouse_delta(self.playtest_mouse_dx, self.playtest_mouse_dy);
        self.playtest_mouse_dx = 0.0;
        self.playtest_mouse_dy = 0.0;
        if let Some((lp, lf)) = self.audio_listener_pose {
            crate::audio_bridge::set_native_listener(lp[0], lp[1], lp[2], lf[0], lf[1], lf[2]);
        } else if let Some(cam) = self.params.active_camera_override {
            let q = bbe_core::euler_yxz_deg_to_quat(cam.rotation_deg);
            let fwd = (q * bbe_core::Vec3::NEG_Z).to_array();
            crate::audio_bridge::set_native_listener(
                cam.position[0],
                cam.position[1],
                cam.position[2],
                fwd[0],
                fwd[1],
                fwd[2],
            );
        }
        session.set_host_gi(bbe_bb::HostGiState {
            enabled: self.params.env_gi.enabled,
            intensity: self.params.env_gi.intensity,
            bounce_strength: self.params.env_gi.bounce_strength,
            multi_bounce: self.params.env_gi.multi_bounce,
            sky_strength: self.params.env_gi.sky_strength,
            sun_bounce: self.params.env_gi.sun_bounce,
            ground_factor: self.params.env_gi.ground_factor,
            bounce_albedo: self.params.env_gi.bounce_albedo,
            ambient: self.params.env_gi.ambient,
            probe_range: self.params.env_gi.probe_range,
        });
        match session.step(dt) {
            Ok(tick) => {
                for update in &tick.body_updates {
                    if let Some(obj) = self.params.objects.iter_mut().find(|o| o.id == update.id) {
                        obj.position = update.position;
                        obj.rotation_deg = update.rotation_deg;
                        obj.world_matrix = None;
                    } else if let Some(entry) = self.non_mesh_physics_transforms.get_mut(&update.id) {
                        entry.0 = update.position;
                        entry.1 = update.rotation_deg;
                    }
                }
                self.apply_host_commands(&tick.host_commands);
                let triggers_2d = self.step_2d_physics(dt);
                if let Some(session) = self.playtest.as_mut() {
                    for (&nid, n2) in &self.nodes_2d {
                        if n2.enabled {
                            session.sync_node_position(nid, [n2.pos_x, n2.pos_y, 0.0]);
                        }
                    }
                    if !triggers_2d.is_empty() {
                        if let Ok(extra_cmds) = session.fire_external_triggers(&triggers_2d) {
                            self.apply_host_commands(&extra_cmds);
                        }
                    }
                }
                for ev in tick.trigger_events.iter().chain(triggers_2d.iter()) {
                    self.pending_console_logs.push(format!(
                        "[Trigger] Node #{} entered zone #{}",
                        ev.entered_node_id, ev.zone_node_id
                    ));
                }
                if tick.rotation_delta_y_deg.abs() > 1e-6 {
                    for obj in &mut self.params.objects {
                        if obj.id != 0 {
                            let has_phys = self
                                .physics_configs
                                .get(&obj.id)
                                .map(|p| p.enabled)
                                .unwrap_or(false);
                            if !has_phys {
                                obj.rotation_deg[1] =
                                    (obj.rotation_deg[1] + tick.rotation_delta_y_deg).rem_euclid(360.0);
                                obj.world_matrix = None;
                            }
                        }
                    }
                }
                Some(self.render_params())
            }
            Err(e) => {
                self.pending_console_logs
                    .push(format!("Playtest runtime error: {e}"));
                let _ = self.set_playtest_mode(false, "");
                self.input_x = 0.0;
                self.input_y = 0.0;
                self.input_pressed_mask = 0;
                None
            }
        }
    }

    fn serialize_scene_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\"environment\":{\"sky_mode\":");
        out.push_str(&self.params.sky_mode.to_string());
        out.push_str(",\"time_of_day_hours\":");
        out.push_str(&format!("{:.3}", self.params.time_of_day_hours));
        out.push_str(",\"turbidity\":");
        out.push_str(&format!("{:.3}", self.params.turbidity));
        out.push_str(",\"exposure\":");
        out.push_str(&format!("{:.3}", self.params.exposure));
        out.push_str("},\"sun_light\":{\"enabled\":");
        out.push_str(if self.params.sun_enabled { "true" } else { "false" });
        out.push_str(",\"intensity\":");
        out.push_str(&format!("{:.3}", self.params.sun_intensity));
        out.push_str(",\"cast_shadows\":");
        out.push_str(if self.params.cast_shadows { "true" } else { "false" });
        out.push_str("},\"objects\":[");
        for (idx, obj) in self.params.objects.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"id\":{},\"shape\":{},\"pos\":[{:.3},{:.3},{:.3}],\"rot\":[{:.3},{:.3},{:.3}],\"scale\":[{:.3},{:.3},{:.3}],\"metallic\":{:.3},\"roughness\":{:.3}}}",
                obj.id,
                obj.shape as u32,
                obj.position[0],
                obj.position[1],
                obj.position[2],
                obj.rotation_deg[0],
                obj.rotation_deg[1],
                obj.rotation_deg[2],
                obj.scale[0],
                obj.scale[1],
                obj.scale[2],
                obj.metallic,
                obj.roughness
            ));
        }
        out.push_str("],\"lights\":[");
        for (idx, light) in self.params.lights.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"id\":{},\"pos\":[{:.3},{:.3},{:.3}],\"color\":[{:.3},{:.3},{:.3}],\"intensity\":{:.3},\"range\":{:.3}}}",
                light.id,
                light.position[0],
                light.position[1],
                light.position[2],
                light.color[0],
                light.color[1],
                light.color[2],
                light.intensity,
                light.range
            ));
        }
        out.push_str("]}");
        out
    }

    fn export_project_pak(
        &self,
        app_name: &str,
        package_id: &str,
        output_path: &str,
        script_source: &str,
    ) -> String {
        let scene_json = self.serialize_scene_json();
        self.export_project_pak_with_assets(
            app_name,
            package_id,
            output_path,
            &scene_json,
            script_source,
            &[],
        )
    }

    fn export_project_pak_with_assets(
        &self,
        app_name: &str,
        package_id: &str,
        output_path: &str,
        scene_json: &str,
        script_source: &str,
        extra_assets: &[ExtraPakAsset],
    ) -> String {
        self.export_project_pak_with_options(
            app_name,
            package_id,
            output_path,
            scene_json,
            script_source,
            extra_assets,
            &ExportManifestOptions::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn export_project_pak_with_options(
        &self,
        app_name: &str,
        package_id: &str,
        output_path: &str,
        scene_json: &str,
        script_source: &str,
        extra_assets: &[ExtraPakAsset],
        options: &ExportManifestOptions,
    ) -> String {
        let config = ExportConfig {
            app_name: app_name.to_string(),
            package_id: package_id.to_string(),
            version_name: "0.1.0".to_string(),
            target_abis: vec![
                "arm64-v8a".to_string(),
                "armeabi-v7a".to_string(),
                "x86_64".to_string(),
            ],
        };
        let result = export_project_bbpak_with_options(
            &config,
            scene_json,
            script_source,
            extra_assets,
            options,
        );
        match result {
            Ok((bytes, report)) => match std::fs::write(output_path, &bytes) {
                Ok(()) => format!(
                    "OK: {} bytes ({} assets, 16KB aligned: {})",
                    report.total_bytes, report.asset_count, report.page_aligned_16kb
                ),
                Err(io_err) => format!("Export write error: {}", io_err),
            },
            Err(err) => format!("Export error: {}", err),
        }
    }

    fn dynamic_object_count(&self) -> i32 {
        self.params.objects.iter().filter(|o| o.id != 0).count() as i32
    }

    fn active_light_count(&self) -> i32 {
        self.params.lights.len() as i32
    }
}

struct RenderThreadHost {
    tx: Sender<RenderCmd>,
    _handle: JoinHandle<()>,
}

static HOST: OnceLock<Mutex<RenderThreadHost>> = OnceLock::new();
static SCENE: OnceLock<Mutex<SharedEditorScene>> = OnceLock::new();

pub(crate) fn scene_state() -> &'static Mutex<SharedEditorScene> {
    SCENE.get_or_init(|| Mutex::new(SharedEditorScene::default()))
}

fn ensure_host() -> &'static Mutex<RenderThreadHost> {
    HOST.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<RenderCmd>();
        let handle = thread::Builder::new()
            .name("bbe-render".into())
            .spawn(move || render_thread_main(rx))
            .expect("failed to spawn render thread");
        Mutex::new(RenderThreadHost {
            tx,
            _handle: handle,
        })
    })
}

fn send_params_snapshot(params: LiveSceneParams) {
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::SyncParams(Box::new(params)));
    }
}

pub fn active_backend_label() -> &'static str {
    match ACTIVE_BACKEND.load(Ordering::Relaxed) {
        BACKEND_VULKAN => "Vulkan 1.1+",
        BACKEND_GLES3 => "GLES 3.0",
        _ => "None",
    }
}

fn sky_mode_from_jint(mode: jint) -> SkyMode {
    match mode {
        0 => SkyMode::Procedural,
        2 => SkyMode::CustomTexture,
        _ => SkyMode::AtmosphericRayleighMie,
    }
}

fn sky_mode_to_u32(mode: SkyMode) -> u32 {
    match mode {
        SkyMode::Procedural => 0,
        SkyMode::AtmosphericRayleighMie => 1,
        SkyMode::CustomTexture => 2,
    }
}

fn format_bb_value(val: Value, vm: &Vm) -> String {
    if val == Value::NIL {
        "nil".to_string()
    } else if val.is_bool() {
        val.as_bool_unchecked().to_string()
    } else if val.is_i32() {
        val.as_i32_unchecked().to_string()
    } else if val.is_f64() {
        format!("{}", val.as_f64_unchecked())
    } else if let Some(handle) = val.as_handle() {
        match vm.heap.get(handle) {
            Some(ObjKind::String(s)) => s.clone(),
            Some(ObjKind::List(items)) => {
                let parts: Vec<String> = items.iter().map(|&v| format_bb_value(v, vm)).collect();
                format!("[{}]", parts.join(", "))
            }
            Some(ObjKind::Map(entries)) => format!("map(len={})", entries.len()),
            Some(ObjKind::Struct { fields, .. }) => format!("shape(len={})", fields.len()),
            None => "<dangling>".to_string(),
        }
    } else {
        format!("{:?}", val)
    }
}

pub fn execute_bb_script(source: &str) -> String {
    match compile_source(source) {
        Ok(module) => {
            let mut vm = Vm::new(module);
            match vm.call("main", &[]) {
                Ok(val) => format!("OK: {}", format_bb_value(val, &vm)),
                Err(err) => format!("Runtime error: {:?}", err),
            }
        }
        Err(diags) => {
            let lines = LineIndex::new(source);
            let mut out = String::new();
            for (idx, d) in diags.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                let (line, col) = lines.line_col(d.span.start);
                out.push_str(&format!("{}:{}: {}", line, col, d.message));
            }
            if out.is_empty() {
                "Compile error".to_string()
            } else {
                out
            }
        }
    }
}

fn render_thread_main(rx: mpsc::Receiver<RenderCmd>) {
    #[cfg(target_os = "android")]
    let mut renderer: Option<LiveBackend> = None;
    #[cfg(target_os = "android")]
    let mut active_window: *mut ndk_sys::ANativeWindow = std::ptr::null_mut();
    let mut last_tick = Instant::now();
    let mut fps_window_start = Instant::now();
    let mut fps_frame_count: u32 = 0;

    loop {
        let mut pending_params: Option<LiveSceneParams> = None;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                RenderCmd::Create {
                    window,
                    width,
                    height,
                    params,
                } => {
                    #[cfg(target_os = "android")]
                    {
                        renderer = None;
                        ACTIVE_BACKEND.store(BACKEND_NONE, Ordering::Relaxed);
                        if !active_window.is_null() {
                            unsafe { ndk_sys::ANativeWindow_release(active_window) };
                        }
                        active_window = window as *mut ndk_sys::ANativeWindow;
                        if !active_window.is_null() {
                            let win_ptr = active_window as *mut std::ffi::c_void;
                            let vk_res = unsafe {
                                bbe_renderer::VulkanLiveRenderer::new_android(
                                    win_ptr,
                                    width,
                                    height,
                                    *params,
                                )
                            };
                            match vk_res {
                                Ok(vk_r) => {
                                    ACTIVE_BACKEND.store(BACKEND_VULKAN, Ordering::Relaxed);
                                    renderer = Some(LiveBackend::Vulkan(Box::new(vk_r)));
                                }
                                Err(_) => {
                                    if let Ok(shader) = bbe_renderer::compile_wgsl(
                                        bbe_renderer::shader::TRIANGLE_WGSL,
                                        "vs_main",
                                        "fs_main",
                                    ) {
                                        let gl_res = unsafe {
                                            bbe_renderer::gles::GlesFallbackRenderer::new_android(
                                                win_ptr,
                                                width,
                                                height,
                                                &shader.glsl_vs,
                                                &shader.glsl_fs,
                                            )
                                        };
                                        if let Ok(gl_r) = gl_res {
                                            ACTIVE_BACKEND.store(BACKEND_GLES3, Ordering::Relaxed);
                                            renderer = Some(LiveBackend::Gles(Box::new(gl_r)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let _ = (window, width, height, params);
                    }
                }
                RenderCmd::Resize { width, height } => {
                    #[cfg(target_os = "android")]
                    if let Some(r) = renderer.as_mut() {
                        r.resize(width, height);
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let _ = (width, height);
                    }
                }
                RenderCmd::SyncParams(params) => {
                    pending_params = Some(*params);
                }
                RenderCmd::Destroy => {
                    #[cfg(target_os = "android")]
                    {
                        renderer = None;
                        ACTIVE_BACKEND.store(BACKEND_NONE, Ordering::Relaxed);
                        if !active_window.is_null() {
                            unsafe { ndk_sys::ANativeWindow_release(active_window) };
                            active_window = std::ptr::null_mut();
                        }
                    }
                }
            }
        }

        if let Some(params) = pending_params {
            #[cfg(target_os = "android")]
            if let Some(r) = renderer.as_mut() {
                r.set_params(params);
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = params;
            }
        }

        let now = Instant::now();
        let dt = (now - last_tick).as_secs_f32().clamp(0.0, 0.1);
        last_tick = now;
        if let Ok(mut scene) = scene_state().try_lock() {
            if let Some(updated_params) = scene.step_playtest_if_active(dt) {
                #[cfg(target_os = "android")]
                if let Some(r) = renderer.as_mut() {
                    r.set_params(updated_params);
                }
                #[cfg(not(target_os = "android"))]
                {
                    let _ = updated_params;
                }
            }
        }

        #[cfg(target_os = "android")]
        if let Some(r) = renderer.as_mut() {
            r.render_frame();
            fps_frame_count = fps_frame_count.saturating_add(1);
            let elapsed = fps_window_start.elapsed().as_secs_f32();
            if elapsed >= 0.5 {
                let fps_x10 = ((fps_frame_count as f32 / elapsed) * 10.0).round().clamp(0.0, 2400.0) as u32;
                RENDER_FPS_X10.store(fps_x10, Ordering::Relaxed);
                fps_frame_count = 0;
                fps_window_start = Instant::now();
            }
            continue;
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (&mut fps_window_start, &mut fps_frame_count);
        }

        thread::sleep(std::time::Duration::from_millis(4));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_engineVersion<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("engineVersion", JString::default(), || {
        unowned_env
            .with_env(|env| env.new_string("0.1.0"))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_activeBackendName<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("activeBackendName", JString::default(), || {
        unowned_env
            .with_env(|env| env.new_string(active_backend_label()))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceCreated<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
    width: jint,
    height: jint,
) {
    crate::crash_guard::run_guarded("onSurfaceCreated", (), || {
        #[cfg(target_os = "android")]
        let window_addr = unsafe {
            let win = ndk_sys::ANativeWindow_fromSurface(
                unowned_env.as_raw() as *mut _,
                surface.as_raw() as _,
            );
            win as usize
        };
        #[cfg(not(target_os = "android"))]
        let window_addr = {
            let _ = (unowned_env, surface);
            0usize
        };

        let w = width.max(1) as u32;
        let h = height.max(1) as u32;
        let params = if let Ok(mut scene) = scene_state().lock() {
            scene.aspect = w as f32 / h as f32;
            scene.params.clone()
        } else {
            LiveSceneParams::default()
        };

        if let Ok(host) = ensure_host().lock() {
            let _ = host.tx.send(RenderCmd::Create {
                window: window_addr,
                width: w,
                height: h,
                params: Box::new(params),
            });
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceChanged<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    width: jint,
    height: jint,
) {
    crate::crash_guard::run_guarded("onSurfaceChanged", (), || {
        let w = width.max(1) as u32;
        let h = height.max(1) as u32;
        if let Ok(mut scene) = scene_state().lock() {
            scene.aspect = w as f32 / h as f32;
        }
        if let Ok(host) = ensure_host().lock() {
            let _ = host.tx.send(RenderCmd::Resize { width: w, height: h });
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceDestroyed<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("onSurfaceDestroyed", (), || {
        if let Ok(host) = ensure_host().lock() {
            let _ = host.tx.send(RenderCmd::Destroy);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_measuredRenderFps<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jfloat {
    crate::crash_guard::run_guarded("measuredRenderFps", 0.0, || {
        RENDER_FPS_X10.load(Ordering::Relaxed) as f32 * 0.1
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_getCameraOrientation<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JFloatArray<'local> {
    crate::crash_guard::run_guarded("getCameraOrientation", JFloatArray::default(), || {
        let vals = if let Ok(scene) = scene_state().lock() {
            [scene.params.camera_yaw, scene.params.camera_pitch]
        } else {
            [0.0, 0.14]
        };
        unowned_env
            .with_env(|env| {
                let arr = env.new_float_array(2)?;
                arr.set_region(env, 0, &vals)?;
                Ok::<_, jni::errors::Error>(arr)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_updateEnvironment<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    sky_mode: jint,
    time_of_day_hours: jfloat,
    turbidity: jfloat,
    _gi_intensity: jfloat,
    exposure: jfloat,
    sun_angle_deg: jfloat,
    atmosphere_density: jfloat,
) {
    crate::crash_guard::run_guarded("updateEnvironment", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.sky_mode = sky_mode_to_u32(sky_mode_from_jint(sky_mode));
            scene.params.time_of_day_hours = time_of_day_hours.rem_euclid(24.0);
            scene.params.turbidity = turbidity.clamp(1.0, 10.0);
                scene.params.exposure = exposure.clamp(0.05, 4.0);
            scene.params.sun_angle_deg = sun_angle_deg.rem_euclid(360.0);
            scene.params.atmosphere_density = atmosphere_density.clamp(0.0, 1.0);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_updatePostProcess<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    tonemap_mode: jint,
    pp_exposure: jfloat,
    contrast: jfloat,
    saturation: jfloat,
    vignette_intensity: jfloat,
    vignette_smoothness: jfloat,
    bloom_intensity: jfloat,
    bloom_threshold: jfloat,
    ao_intensity: jfloat,
    grain_intensity: jfloat,
    temperature: jfloat,
    tint: jfloat,
    chromatic_intensity: jfloat,
    sharpen_strength: jfloat,
) {
    crate::crash_guard::run_guarded("updatePostProcess", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.tonemap_mode = tonemap_mode.clamp(0, 4) as u32;
            scene.params.pp_exposure = pp_exposure.clamp(0.1, 3.0);
            scene.params.contrast = contrast.clamp(0.4, 2.0);
            scene.params.saturation = saturation.clamp(0.0, 2.5);
            scene.params.vignette_intensity = vignette_intensity.clamp(0.0, 1.0);
            scene.params.vignette_smoothness = vignette_smoothness.clamp(0.05, 1.0);
            scene.params.bloom_intensity = bloom_intensity.clamp(0.0, 2.5);
            scene.params.bloom_threshold = bloom_threshold.clamp(0.1, 3.0);
            scene.params.ao_intensity = ao_intensity.clamp(0.0, 2.0);
            scene.params.grain_intensity = grain_intensity.clamp(0.0, 1.0);
            scene.params.temperature = temperature.clamp(-1.0, 1.0);
            scene.params.tint = tint.clamp(-1.0, 1.0);
            scene.params.chromatic_intensity = chromatic_intensity.clamp(0.0, 1.0);
            scene.params.sharpen_strength = sharpen_strength.clamp(0.0, 1.0);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_updatePostProcessExtended<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    dof_focus_dist: jfloat,
    dof_aperture: jfloat,
    motion_blur_intensity: jfloat,
    motion_blur_shutter: jfloat,
) {
    crate::crash_guard::run_guarded("updatePostProcessExtended", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.dof_focus_dist = dof_focus_dist.clamp(0.5, 200.0);
            scene.params.dof_aperture = dof_aperture.clamp(0.0, 2.0);
            scene.params.motion_blur_intensity = motion_blur_intensity.clamp(0.0, 1.0);
            scene.params.motion_blur_shutter = motion_blur_shutter.clamp(0.05, 1.0);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_updateViewportOptions<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    is_ortho: jboolean,
    shading_mode: jint,
    snap_enabled: jboolean,
) {
    crate::crash_guard::run_guarded("updateViewportOptions", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.is_ortho = is_ortho;
            scene.params.shading_mode = shading_mode.clamp(0, 2) as u32;
            scene.params.snap_enabled = snap_enabled;
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_updateSunLight<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    enabled: jboolean,
    intensity: jfloat,
    cast_shadows: jboolean,
) {
    crate::crash_guard::run_guarded("updateSunLight", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.sun_enabled = enabled;
            scene.params.sun_intensity = intensity.clamp(0.0, 4.0);
            scene.params.cast_shadows = cast_shadows;
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_orbitCamera<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    delta_yaw: jfloat,
    delta_pitch: jfloat,
    delta_zoom: jfloat,
) {
    crate::crash_guard::run_guarded("orbitCamera", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.orbit(delta_yaw, delta_pitch, delta_zoom);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}


#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setNodeParent<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
    parent_id: jlong,
) {
    crate::crash_guard::run_guarded("setNodeParent", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            let parent = if parent_id > 0 { Some(parent_id as u64) } else { None };
            scene.set_node_parent(id.max(0) as u64, parent);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_focusCameraOn<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    x: jfloat,
    y: jfloat,
    z: jfloat,
    distance: jfloat,
) {
    crate::crash_guard::run_guarded("focusCameraOn", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.camera_target = [x, y, z];
            scene.params.camera_dist = distance.clamp(0.8, 120.0);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_panCamera<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    delta_right: jfloat,
    delta_up: jfloat,
) {
    crate::crash_guard::run_guarded("panCamera", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.pan_camera(delta_right, delta_up);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setGizmoMode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    mode: jint,
) {
    crate::crash_guard::run_guarded("setGizmoMode", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.gizmo_mode = (mode.clamp(0, 3)) as u32;
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setSelectedNode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
) {
    crate::crash_guard::run_guarded("setSelectedNode", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.params.selected_node_id = if node_id >= 0 {
                Some(node_id as u64)
            } else {
                None
            };
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportTap<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    norm_x: jfloat,
    norm_y: jfloat,
) -> jlong {
    crate::crash_guard::run_guarded("onViewportTap", -1, || {
        if let Ok(mut scene) = scene_state().lock() {
            if let Some(hit_id) = scene.pick_node(norm_x, norm_y) {
                scene.params.selected_node_id = Some(hit_id);
                let snapshot = scene.render_params();
                drop(scene);
                send_params_snapshot(snapshot);
                return hit_id as jlong;
            }
        }
        -1
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportDragStart<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    norm_x: jfloat,
    norm_y: jfloat,
) -> jint {
    crate::crash_guard::run_guarded("onViewportDragStart", 0, || {
        if let Ok(mut scene) = scene_state().lock() {
            let axis = scene.start_drag(norm_x, norm_y);
            if axis != 0 {
                let snapshot = scene.render_params();
                drop(scene);
                send_params_snapshot(snapshot);
            }
            return axis;
        }
        0
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportDragMove<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    norm_x: jfloat,
    norm_y: jfloat,
) -> JFloatArray<'local> {
    crate::crash_guard::run_guarded("onViewportDragMove", JFloatArray::default(), || {
        let updated = if let Ok(mut scene) = scene_state().lock() {
            let res = scene.move_drag(norm_x, norm_y);
            if res.is_some() {
                let snapshot = scene.render_params();
                drop(scene);
                send_params_snapshot(snapshot);
            }
            res
        } else {
            None
        };

        unowned_env
            .with_env(|env| match updated {
                Some(vals) => {
                    let arr = env.new_float_array(9)?;
                    arr.set_region(env, 0, &vals)?;
                    Ok(arr)
                }
                None => env.new_float_array(0),
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportDragEnd<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("onViewportDragEnd", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.end_drag();
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_upsertSceneNode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    kind: jint,
    px: jfloat,
    py: jfloat,
    pz: jfloat,
    rx: jfloat,
    ry: jfloat,
    rz: jfloat,
    sx: jfloat,
    sy: jfloat,
    sz: jfloat,
    r: jfloat,
    g: jfloat,
    b: jfloat,
    metallic: jfloat,
    roughness: jfloat,
    intensity: jfloat,
    range: jfloat,
    enabled: jboolean,
) {
    crate::crash_guard::run_guarded("upsertSceneNode", (), || {
        if node_id < 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.upsert_node(
                node_id as u64,
                kind,
                [px, py, pz],
                [rx, ry, rz],
                [sx, sy, sz],
                [r, g, b],
                metallic,
                roughness,
                intensity,
                range,
                enabled,
            );
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_removeSceneNode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
) {
    crate::crash_guard::run_guarded("removeSceneNode", (), || {
        if node_id < 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.remove_node(node_id as u64);
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_runBbScript<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    source: JString<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("runBbScript", JString::default(), || {
        unowned_env
            .with_env(|env| {
                let src = source.try_to_string(env)?;
                let output = execute_bb_script(&src);
                env.new_string(output)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setPlaytestMode<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    playing: jboolean,
    script_source: JString<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("setPlaytestMode", JString::default(), || {
        unowned_env
            .with_env(|env| {
                let src = script_source.try_to_string(env)?;
                let result = if let Ok(mut scene) = scene_state().lock() {
                    let msg = scene.set_playtest_mode(playing, &src);
                    let snapshot = scene.render_params();
                    drop(scene);
                    send_params_snapshot(snapshot);
                    msg
                } else {
                    "Playtest lock error".to_string()
                };
                env.new_string(result)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}


#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setNodePhysics<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    enabled: jboolean,
    is_static: jboolean,
    mass: jfloat,
    restitution: jfloat,
    gravity_scale: jfloat,
) {
    crate::crash_guard::run_guarded("setNodePhysics", (), || {
        if node_id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.set_node_physics(
                node_id as u64,
                enabled,
                is_static,
                mass,
                restitution,
                gravity_scale,
            );
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setPlaytestPaused<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    paused: jboolean,
) {
    crate::crash_guard::run_guarded("setPlaytestPaused", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.set_playtest_paused(paused);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_exportProjectPak<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    app_name: JString<'local>,
    package_id: JString<'local>,
    output_path: JString<'local>,
    script_source: JString<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("exportProjectPak", JString::default(), || {
        unowned_env
            .with_env(|env| {
                let name = app_name.try_to_string(env)?;
                let pkg = package_id.try_to_string(env)?;
                let path = output_path.try_to_string(env)?;
                let src = script_source.try_to_string(env)?;
                let result = if let Ok(scene) = scene_state().lock() {
                    scene.export_project_pak(&name, &pkg, &path, &src)
                } else {
                    "Export lock error".to_string()
                };
                env.new_string(result)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_getActiveLightCount<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jint {
    crate::crash_guard::run_guarded("getActiveLightCount", 0, || {
        if let Ok(scene) = scene_state().lock() {
            return scene.active_light_count();
        }
        0
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_getDynamicObjectCount<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jint {
    crate::crash_guard::run_guarded("getDynamicObjectCount", 0, || {
        if let Ok(scene) = scene_state().lock() {
            return scene.dynamic_object_count();
        }
        0
    })
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_upsertCameraNode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    px: jfloat,
    py: jfloat,
    pz: jfloat,
    rx: jfloat,
    ry: jfloat,
    rz: jfloat,
    fov_deg: jfloat,
    near_clip: jfloat,
    far_clip: jfloat,
    is_main: jboolean,
    enabled: jboolean,
) {
    crate::crash_guard::run_guarded("upsertCameraNode", (), || {
        if node_id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.upsert_camera_node(crate::CameraNodeConfig {
                node_id: node_id as u64,
                position: [px, py, pz],
                rotation_deg: [rx, ry, rz],
                fov_deg,
                near_clip,
                far_clip,
                cull_mask: bbe_renderer::vulkan_live::DEFAULT_CULL_MASK,
                orthographic: false,
                ortho_size: 5.0,
                clear_color: [0.08, 0.10, 0.14],
                priority: 0,
                is_main,
                enabled,
            });
            let snapshot = scene.render_params();
            drop(scene);
            send_params_snapshot(snapshot);
        }
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_upsertTriggerZone<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    px: jfloat,
    py: jfloat,
    pz: jfloat,
    sx: jfloat,
    sy: jfloat,
    sz: jfloat,
    one_shot: jboolean,
    enabled: jboolean,
) {
    crate::crash_guard::run_guarded("upsertTriggerZone", (), || {
        if node_id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.upsert_trigger_zone(crate::TriggerZoneConfig {
                node_id: node_id as u64,
                position: [px, py, pz],
                half_extents: [sx * 0.5, sy * 0.5, sz * 0.5],
                one_shot,
                enabled,
                ..crate::TriggerZoneConfig::default()
            });
        }
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_upsertAudioSource<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    volume: jfloat,
    pitch: jfloat,
    looping: jboolean,
    play_on_start: jboolean,
    enabled: jboolean,
) {
    crate::crash_guard::run_guarded("upsertAudioSource", (), || {
        if node_id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.upsert_audio_source(
                node_id as u64,
                crate::AudioSourceConfig {
                    volume: volume.clamp(0.0, 1.0),
                    pitch: pitch.clamp(0.25, 3.0),
                    looping,
                    play_on_start,
                    enabled,
                    ..crate::AudioSourceConfig::default()
                },
            );
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_drainPlaytestAudioCues<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JFloatArray<'local> {
    crate::crash_guard::run_guarded("drainPlaytestAudioCues", JFloatArray::default(), || {
        let packed: Vec<f32> = if let Ok(mut scene) = scene_state().lock() {
            let cues = scene.drain_audio_cues();
            let mut out = Vec::with_capacity(cues.len() * 4);
            for c in cues {
                out.push(c.sound_id as f32);
                out.push(c.volume);
                out.push(c.pitch);
                out.push(if c.looping { 1.0 } else { 0.0 });
            }
            out
        } else {
            Vec::new()
        };
        unowned_env
            .with_env(|env| {
                let arr = env.new_float_array(packed.len())?;
                if !packed.is_empty() {
                    arr.set_region(env, 0, &packed)?;
                }
                Ok::<_, jni::errors::Error>(arr)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setPlaytestInput<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    move_x: jfloat,
    move_y: jfloat,
    pressed_mask: jlong,
) {
    crate::crash_guard::run_guarded("setPlaytestInput", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            scene.input_x = if move_x.is_finite() { move_x.clamp(-1.0, 1.0) } else { 0.0 };
            scene.input_y = if move_y.is_finite() { move_y.clamp(-1.0, 1.0) } else { 0.0 };
            scene.input_pressed_mask = pressed_mask as u64;
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_drainPlaytestLogs<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("drainPlaytestLogs", JString::default(), || {
        let joined = if let Ok(mut scene) = scene_state().lock() {
            scene.drain_console_logs().join("\n")
        } else {
            String::new()
        };
        unowned_env
            .with_env(|env| env.new_string(&joined))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setNodeScript<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    enabled: jboolean,
    source: JString<'local>,
) {
    crate::crash_guard::run_guarded("setNodeScript", (), || {
        if node_id <= 0 {
            return;
        }
        let src_text = unowned_env
            .with_env(|env| source.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if let Ok(mut scene) = scene_state().lock() {
            scene.node_scripts.retain(|(nid, _)| *nid != node_id as u64);
            if enabled && !src_text.trim().is_empty() {
                scene.node_scripts.push((node_id as u64, src_text));
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_upsertNode2D<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    pos_x: jfloat,
    pos_y: jfloat,
    rot_deg: jfloat,
    enabled: jboolean,
) {
    crate::crash_guard::run_guarded("upsertNode2D", (), || {
        if node_id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.upsert_node_2d(node_id as u64, pos_x, pos_y, rot_deg, enabled, 48.0, 48.0);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_drainPlaytestUiUpdates<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JFloatArray<'local> {
    crate::crash_guard::run_guarded("drainPlaytestUiUpdates", JFloatArray::default(), || {
        let packed: Vec<f32> = if let Ok(mut scene) = scene_state().lock() {
            let updates = std::mem::take(&mut scene.pending_ui_updates);
            let mut out = Vec::with_capacity(updates.len() * 3);
            for u in updates {
                out.push(u.node_id as f32);
                out.push(if u.is_progress { 1.0 } else { 0.0 });
                out.push(u.value);
            }
            out
        } else {
            Vec::new()
        };
        unowned_env
            .with_env(|env| {
                let arr = env.new_float_array(packed.len())?;
                if !packed.is_empty() {
                    arr.set_region(env, 0, &packed)?;
                }
                Ok::<_, jni::errors::Error>(arr)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_drainPlaytest2DTransforms<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JFloatArray<'local> {
    crate::crash_guard::run_guarded("drainPlaytest2DTransforms", JFloatArray::default(), || {
        let packed: Vec<f32> = if let Ok(scene) = scene_state().lock() {
            let mut out = Vec::with_capacity(scene.nodes_2d.len() * 4);
            for (&nid, n2) in &scene.nodes_2d {
                if n2.enabled {
                    out.push(nid as f32);
                    out.push(n2.pos_x);
                    out.push(n2.pos_y);
                    out.push(n2.rot_deg);
                }
            }
            out
        } else {
            Vec::new()
        };
        unowned_env
            .with_env(|env| {
                let arr = env.new_float_array(packed.len())?;
                if !packed.is_empty() {
                    arr.set_region(env, 0, &packed)?;
                }
                Ok::<_, jni::errors::Error>(arr)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_stepPlaytest2D<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    dt: jfloat,
) {
    crate::crash_guard::run_guarded("stepPlaytest2D", (), || {
        if let Ok(mut scene) = scene_state().lock() {
            let _ = scene.step_playtest_if_active(dt.clamp(0.0, 0.05));
        }
    });
}

fn read_jint_array<'local>(
    unowned_env: &mut EnvUnowned<'local>,
    arr: &JIntArray<'local>,
) -> Vec<i32> {
    unowned_env
        .with_env(|env| {
            let len = arr.len(env)?;
            let mut buf = vec![0i32; len];
            if len > 0 {
                arr.get_region(env, 0, &mut buf)?;
            }
            Ok::<_, jni::errors::Error>(buf)
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_MainActivity_setNode2DPhysics<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jint,
    body_enabled: jboolean,
    is_static: jboolean,
    gravity_scale: jfloat,
    restitution: jfloat,
    is_trigger: jboolean,
) {
    crate::crash_guard::run_guarded("MainActivity_setNode2DPhysics", (), || {
        if id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.set_node_2d_physics(
                id as u64,
                body_enabled,
                is_static,
                gravity_scale,
                restitution,
                is_trigger,
            );
        }
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_MainActivity_upsertTilemap2D<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jint,
    origin_x: jfloat,
    origin_y: jfloat,
    tile_size: jfloat,
    collision_enabled: jboolean,
    flat_cells: JIntArray<'local>,
) {
    crate::crash_guard::run_guarded("MainActivity_upsertTilemap2D", (), || {
        if id <= 0 {
            return;
        }
        let cells = read_jint_array(&mut unowned_env, &flat_cells);
        if let Ok(mut scene) = scene_state().lock() {
            scene.upsert_tilemap_2d(
                id as u64,
                origin_x,
                origin_y,
                tile_size,
                collision_enabled,
                &cells,
            );
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_MainActivity_removeTilemap2D<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jint,
) {
    crate::crash_guard::run_guarded("MainActivity_removeTilemap2D", (), || {
        if id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.remove_tilemap_2d(id as u64);
        }
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setNode2DPhysics<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    body_enabled: jboolean,
    is_static: jboolean,
    gravity_scale: jfloat,
    restitution: jfloat,
    is_trigger: jboolean,
) {
    crate::crash_guard::run_guarded("setNode2DPhysics", (), || {
        if node_id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.set_node_2d_physics(
                node_id as u64,
                body_enabled,
                is_static,
                gravity_scale,
                restitution,
                is_trigger,
            );
        }
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_upsertTilemap2D<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    origin_x: jfloat,
    origin_y: jfloat,
    tile_size: jfloat,
    collision_enabled: jboolean,
    flat_cells: JIntArray<'local>,
) {
    crate::crash_guard::run_guarded("upsertTilemap2D", (), || {
        if node_id <= 0 {
            return;
        }
        let cells = read_jint_array(&mut unowned_env, &flat_cells);
        if let Ok(mut scene) = scene_state().lock() {
            scene.upsert_tilemap_2d(
                node_id as u64,
                origin_x,
                origin_y,
                tile_size,
                collision_enabled,
                &cells,
            );
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_removeTilemap2D<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
) {
    crate::crash_guard::run_guarded("removeTilemap2D", (), || {
        if node_id <= 0 {
            return;
        }
        if let Ok(mut scene) = scene_state().lock() {
            scene.remove_tilemap_2d(node_id as u64);
        }
    });
}

fn drain_playtest_particle_bursts_impl<'local>(
    mut unowned_env: EnvUnowned<'local>,
) -> JIntArray<'local> {
    let packed: Vec<i32> = if let Ok(mut scene) = scene_state().lock() {
        let bursts = scene.drain_particle_bursts();
        let mut out = Vec::with_capacity(bursts.len() * 2);
        for (node_id, count) in bursts {
            out.push(node_id as i32);
            out.push(count as i32);
        }
        out
    } else {
        Vec::new()
    };
    unowned_env
        .with_env(|env| {
            let arr = env.new_int_array(packed.len())?;
            if !packed.is_empty() {
                arr.set_region(env, 0, &packed)?;
            }
            Ok::<_, jni::errors::Error>(arr)
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_drainPlaytestParticleBursts<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JIntArray<'local> {
    crate::crash_guard::run_guarded("drainPlaytestParticleBursts", JIntArray::default(), || {
        drain_playtest_particle_bursts_impl(unowned_env)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_MainActivity_drainPlaytestParticleBursts<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JIntArray<'local> {
    crate::crash_guard::run_guarded("MainActivity_drainPlaytestParticleBursts", JIntArray::default(), || {
        drain_playtest_particle_bursts_impl(unowned_env)
    })
}

fn drain_playtest_scene_loads_impl<'local>(
    mut unowned_env: EnvUnowned<'local>,
) -> JIntArray<'local> {
    let packed: Vec<i32> = if let Ok(mut scene) = scene_state().lock() {
        scene
            .drain_scene_loads()
            .into_iter()
            .map(|idx| idx as i32)
            .collect()
    } else {
        Vec::new()
    };
    unowned_env
        .with_env(|env| {
            let arr = env.new_int_array(packed.len())?;
            if !packed.is_empty() {
                arr.set_region(env, 0, &packed)?;
            }
            Ok::<_, jni::errors::Error>(arr)
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_drainPlaytestSceneLoads<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JIntArray<'local> {
    crate::crash_guard::run_guarded("drainPlaytestSceneLoads", JIntArray::default(), || {
        drain_playtest_scene_loads_impl(unowned_env)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_MainActivity_drainPlaytestSceneLoads<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JIntArray<'local> {
    crate::crash_guard::run_guarded("MainActivity_drainPlaytestSceneLoads", JIntArray::default(), || {
        drain_playtest_scene_loads_impl(unowned_env)
    })
}

fn drain_playtest_visibility_updates_impl<'local>(
    mut unowned_env: EnvUnowned<'local>,
) -> JIntArray<'local> {
    let packed: Vec<i32> = if let Ok(mut scene) = scene_state().lock() {
        let updates = scene.drain_visibility_updates();
        let mut out = Vec::with_capacity(updates.len() * 2);
        for (node_id, visible) in updates {
            out.push(node_id as i32);
            out.push(if visible { 1 } else { 0 });
        }
        out
    } else {
        Vec::new()
    };
    unowned_env
        .with_env(|env| {
            let arr = env.new_int_array(packed.len())?;
            if !packed.is_empty() {
                arr.set_region(env, 0, &packed)?;
            }
            Ok::<_, jni::errors::Error>(arr)
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_drainPlaytestVisibilityUpdates<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JIntArray<'local> {
    crate::crash_guard::run_guarded("drainPlaytestVisibilityUpdates", JIntArray::default(), || {
        drain_playtest_visibility_updates_impl(unowned_env)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_MainActivity_drainPlaytestVisibilityUpdates<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JIntArray<'local> {
    crate::crash_guard::run_guarded("MainActivity_drainPlaytestVisibilityUpdates", JIntArray::default(), || {
        drain_playtest_visibility_updates_impl(unowned_env)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioSetConfigDir<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    crate::crash_guard::run_guarded("studioSetConfigDir", (), || {
        let dir = unowned_env
            .with_env(|env| path.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if dir.is_empty() {
            return;
        }
        studio_host::studio_set_config_dir(std::path::PathBuf::from(dir));
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioPollImportRequest<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioPollImportRequest", false, || {
        studio_host::studio_poll_import_request()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioDeliverImportedFile<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    filename: JString<'local>,
    bytes: JByteArray<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioDeliverImportedFile", false, || {
        let parsed = unowned_env
            .with_env(|env| -> jni::errors::Result<(String, Vec<u8>)> {
                let name = filename.try_to_string(env)?;
                let data = env.convert_byte_array(&bytes)?;
                Ok((name, data))
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if parsed.0.is_empty() {
            return false;
        }
        studio_host::studio_deliver_imported_file(&parsed.0, &parsed.1)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioReportImportProgress<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    phase: JString<'local>,
    filename: JString<'local>,
    progress: jfloat,
    detail: JString<'local>,
) {
    crate::crash_guard::run_guarded("studioReportImportProgress", (), || {
        let parsed = unowned_env
            .with_env(|env| -> jni::errors::Result<(String, String, String)> {
                let p = phase.try_to_string(env)?;
                let f = filename.try_to_string(env)?;
                let d = detail.try_to_string(env)?;
                Ok((p, f, d))
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        let clamped = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        update_import_progress_bridge(|state| {
            if !parsed.1.is_empty() && state.filename != parsed.1 {
                *state = bbe_editor_ui::ImportProgressState::default();
                state.filename = parsed.1.clone();
            }
            state.active = true;
            state.completed = false;
            state.error = None;
            state.finished_at = None;
            if !parsed.0.is_empty() {
                state.stage = parsed.0.clone();
            }
            state.progress = clamped;
            state.detail = parsed.2.clone();
        });
    });
}


#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_takePendingApkInstallPath<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("takePendingApkInstallPath", JString::default(), || {
        let path_opt = scene_state()
            .lock()
            .ok()
            .and_then(|mut s| s.pending_apk_install_path.take());
        match path_opt {
            Some(p) => unowned_env
                .with_env(|env| env.new_string(p))
                .resolve::<jni::errors::ThrowRuntimeExAndDefault>(),
            None => JString::default(),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setSigningKeyVaultDir<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    crate::crash_guard::run_guarded("setSigningKeyVaultDir", (), || {
        let dir_str = unowned_env
            .with_env(|env| path.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if !dir_str.trim().is_empty() {
            if let Ok(mut scene) = scene_state().lock() {
                scene.signing_key_vault_dir = Some(std::path::PathBuf::from(dir_str.trim()));
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setAndroidTemplateApkPath<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    crate::crash_guard::run_guarded("setAndroidTemplateApkPath", (), || {
        let dir_str = unowned_env
            .with_env(|env| path.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if !dir_str.trim().is_empty() {
            if let Ok(mut scene) = scene_state().lock() {
                scene.android_template_apk_path = Some(std::path::PathBuf::from(dir_str.trim()));
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setStandaloneGamePakPath<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    crate::crash_guard::run_guarded("setStandaloneGamePakPath", (), || {
        let pak_str = unowned_env
            .with_env(|env| path.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if !pak_str.trim().is_empty() {
            if let Ok(mut scene) = scene_state().lock() {
                scene.standalone_game_pak_path = Some(std::path::PathBuf::from(pak_str.trim()));
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_takePendingKeyMirrorPath<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("takePendingKeyMirrorPath", JString::default(), || {
        let path_opt = scene_state()
            .lock()
            .ok()
            .and_then(|mut s| s.pending_key_mirror_path.take());
        match path_opt {
            Some(p) => unowned_env
                .with_env(|env| env.new_string(p))
                .resolve::<jni::errors::ThrowRuntimeExAndDefault>(),
            None => JString::default(),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_takePendingClipboardText<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("takePendingClipboardText", JString::default(), || {
        let text_opt = scene_state()
            .lock()
            .ok()
            .and_then(|mut s| s.pending_clipboard_text.take());
        match text_opt {
            Some(t) => unowned_env
                .with_env(|env| env.new_string(t))
                .resolve::<jni::errors::ThrowRuntimeExAndDefault>(),
            None => JString::default(),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_mcpGetRelayConfigJson<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("mcpGetRelayConfigJson", JString::default(), || {
        let cfg = bbe_engine::mcp::active_relay_config_json();
        if cfg.is_empty() {
            JString::default()
        } else {
            unowned_env
                .with_env(|env| env.new_string(cfg))
                .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_mcpReportRelayStatus<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    connected: jboolean,
    quota_used: jlong,
    quota_limit: jlong,
) {
    crate::crash_guard::run_guarded("mcpReportRelayStatus", (), || {
        bbe_engine::mcp::report_external_relay_status(
            connected,
            quota_used.max(0) as u64,
            quota_limit.max(0) as u64,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::{SharedEditorScene, active_backend_label, execute_bb_script};

    #[test]
    fn execute_bb_script_runs_main_and_reports_errors() {
        let ok = execute_bb_script(
            "fn main() -> i32 {
    bite x: i32 = 40
    return x + 2
}
",
        );
        assert_eq!(ok, "OK: 42");

        let err = execute_bb_script(
            "fn main() -> i32 {
    return true
}
",
        );
        assert!(!err.starts_with("OK:"));
        assert!(err.contains("2:"));
    }

    #[test]
    fn active_backend_label_is_valid() {
        let label = active_backend_label();
        assert!(matches!(label, "None" | "Vulkan 1.1+" | "GLES 3.0"));
    }

    #[test]
    fn shared_scene_tap_pick_and_gizmo_drag_update_node() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(
            3,
            0,
            [0.0, 0.5, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.8, 0.2, 0.2],
            0.2,
            0.4,
            0.0,
            0.0,
            true,
        );
        let picked = scene.pick_node(0.5, 0.5);
        assert_eq!(picked, Some(3));

        scene.params.selected_node_id = picked;
        scene.params.gizmo_mode = 1;
        let vp = bbe_core::Mat4::from_cols_array_2d(&scene.params.view_proj_matrix(scene.aspect));
        let clip0 = vp * bbe_core::Vec4::new(0.0, 0.5, 0.0, 1.0);
        let clip = vp * bbe_core::Vec4::new(0.55, 0.5, 0.0, 1.0);
        let nx0 = (clip0.x / clip0.w) * 0.5 + 0.5;
        let ny0 = (1.0 - (clip0.y / clip0.w)) * 0.5;
        let nx = (clip.x / clip.w) * 0.5 + 0.5;
        let ny = (1.0 - (clip.y / clip.w)) * 0.5;
        let d_len = ((nx - nx0).hypot(ny - ny0)).max(1e-4);
        let step_x = 0.08 * (nx - nx0) / d_len;
        let step_y = 0.08 * (ny - ny0) / d_len;
        let axis = scene.start_drag(nx, ny);
        assert_eq!(axis, 1);
        let moved = scene.move_drag(nx + step_x, ny + step_y);
        let vals = moved.expect("gizmo drag should return updated TRS");
        assert!(vals[0] > 0.1);
        scene.end_drag();
        assert_eq!(scene.params.active_gizmo_axis, 0);
    }

    #[test]
    fn shared_scene_node_zero_toggles_grid_without_solid_plane() {
        let mut scene = SharedEditorScene::default();
        assert!(scene.params.show_grid);
        assert!(scene.params.objects.is_empty());
        scene.upsert_node(
            0,
            2,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [36.0, 1.0, 36.0],
            [0.2, 0.2, 0.2],
            0.0,
            0.88,
            0.0,
            0.0,
            false,
        );
        assert!(!scene.params.show_grid);
        assert!(scene.params.objects.is_empty());
        scene.upsert_node(
            0,
            2,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [36.0, 1.0, 36.0],
            [0.2, 0.2, 0.2],
            0.0,
            0.88,
            0.0,
            0.0,
            true,
        );
        assert!(scene.params.show_grid);
        assert!(scene.params.objects.is_empty());
    }

    #[test]
    fn shared_scene_upsert_and_remove_lights() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(
            10,
            3,
            [2.0, 1.5, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [1.0, 0.8, 0.5],
            0.0,
            0.0,
            4.5,
            8.0,
            true,
        );
        assert_eq!(scene.active_light_count(), 1);
        scene.remove_node(10);
        assert_eq!(scene.active_light_count(), 0);
    }

    #[test]
    fn playtest_steps_scene_and_restores_transforms_on_stop() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(
            3,
            0,
            [0.0, 0.5, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.75, 0.78, 0.82],
            0.0,
            0.45,
            0.0,
            0.0,
            true,
        );
        let script = "fn on_update(dt: f64) -> f64 {
    return 90.0 * dt
}
";
        let res = scene.set_playtest_mode(true, script);
        assert_eq!(res, "OK: Playing");
        assert!(scene.step_playtest_if_active(0.5).is_some());
        let rot_during = scene
            .params
            .objects
            .iter()
            .find(|o| o.id == 3)
            .expect("default cube")
            .rotation_deg[1];
        assert!(rot_during > 1.0);

        let stopped = scene.set_playtest_mode(false, script);
        assert_eq!(stopped, "OK: Stopped");
        let rot_after = scene
            .params
            .objects
            .iter()
            .find(|o| o.id == 3)
            .expect("default cube")
            .rotation_deg[1];
        assert!(rot_after.abs() < 1e-4);
    }

    #[test]
    fn playtest_simulates_rigid_body_gravity_and_restores_on_stop() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(
            5,
            0,
            [0.0, 4.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.7, 0.7, 0.7],
            0.1,
            0.5,
            0.0,
            0.0,
            true,
        );
        scene.set_node_physics(5, true, false, 1.0, 0.3, 1.0);
        assert_eq!(scene.set_playtest_mode(true, "fn on_update(dt: f64) -> f64 { return 0.0 }
"), "OK: Playing");
        for _ in 0..60 {
            let _ = scene.step_playtest_if_active(1.0 / 60.0);
        }
        let y_during = scene.params.objects.iter().find(|o| o.id == 5).unwrap().position[1];
        assert!(y_during < 2.0, "expected rigid body to fall, got y={y_during}");

        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        let y_after = scene.params.objects.iter().find(|o| o.id == 5).unwrap().position[1];
        assert!((y_after - 4.0).abs() < 1e-4, "expected restored y=4.0, got {y_after}");
    }

    #[test]
    fn export_project_pak_writes_verified_16kb_archive() {
        let scene = SharedEditorScene::default();
        let tmp_path = std::env::temp_dir().join("bbe_android_test_export.bbpak");
        let path_str = tmp_path.to_str().expect("utf8 path");
        let script = "fn main() -> i32 {
    bite score: i32 = 100
    return score
}
";
        let msg = scene.export_project_pak("TestGame", "com.bludosdev.testgame", path_str, script);
        assert!(msg.starts_with("OK:"), "unexpected export msg: {}", msg);
        assert!(msg.contains("16KB aligned: true"));
        let meta = std::fs::metadata(&tmp_path).expect("exported file exists");
        assert!(meta.len() >= 16384);
        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    fn parent_child_world_transform_and_on_once_on_repeat_commands_work() {
        let mut scene = SharedEditorScene::default();
        let initial_time = scene.params.time_of_day_hours;
        scene.upsert_node(1, 0, [2.0, 1.0, 0.0], [0.0, 45.0, 0.0], [2.0, 2.0, 2.0], [1.0, 1.0, 1.0], 0.0, 0.5, 1.0, 10.0, true);
        scene.upsert_node(2, 0, [1.0, 0.5, 0.0], [0.0, 15.0, 0.0], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 0.0, 0.5, 1.0, 10.0, true);
        scene.set_node_parent(2, Some(1));

        let composed = scene.render_params();
        let child = composed.objects.iter().find(|o| o.id == 2).unwrap();
        assert!((child.position[0] - 4.0).abs() < 1e-4);
        assert!((child.position[1] - 2.0).abs() < 1e-4);
        assert!((child.rotation_deg[1] - 60.0).abs() < 1e-4);
        assert!((child.scale[0] - 1.0).abs() < 1e-4);

        let script = r#"
on once {
    set_time(18.0)
}
on repeat(dt) {
    move(1, 4.0 * dt, 0.0, 0.0)
}
"#;
        assert_eq!(scene.set_playtest_mode(true, script), "OK: Playing");
        let after = scene.step_playtest_frame_for_test(0.5).unwrap();
        assert!((after.time_of_day_hours - 18.0).abs() < 1e-4);
        let parent_after = after.objects.iter().find(|o| o.id == 1).unwrap();
        let child_after = after.objects.iter().find(|o| o.id == 2).unwrap();
        assert!((parent_after.position[0] - 4.0).abs() < 1e-4);
        assert!((child_after.position[0] - 6.0).abs() < 1e-4);

        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        assert!((scene.params.time_of_day_hours - initial_time).abs() < 1e-4);
    }

    #[test]
    fn playtest_native_wav_clip_routes_to_audio_bridge_without_fallback_beep() {
        assert!(crate::audio_bridge::init_native_audio(48_000));
        // Build a tiny valid 48kHz 16-bit mono WAV with a 440Hz tone (2400 samples = 50ms)
        let num_samples: u32 = 2400;
        let data_bytes = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&(48_000u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let s = ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 16_000.0) as i16;
            wav.extend_from_slice(&s.to_le_bytes());
        }
        assert!(crate::audio_bridge::load_native_clip(99, &wav, false));

        let mut scene = SharedEditorScene::default();
        scene.upsert_audio_source(
            99,
            super::AudioSourceConfig {
                volume: 0.9,
                pitch: 1.0,
                looping: false,
                play_on_start: true,
                enabled: true,
                position: [0.0, 0.0, -1.0],
                spatial: true,
                min_distance: 1.0,
                max_distance: 25.0,
                rolloff_mode: 0,
                spatial_blend: 1.0,
                has_native_clip: true,
            },
        );
        let msg = scene.set_playtest_mode(true, "fn on_update(dt: f64) {}");
        assert!(msg.starts_with("OK:"), "unexpected playtest start: {msg}");
        // Must NOT emit a fallback synthetic AudioCueEvent when a real native clip is loaded
        assert!(scene.drain_audio_cues().is_empty());

        let mut pcm = vec![0i16; 512];
        crate::audio_bridge::render_native_pcm_i16(&mut pcm);
        let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        assert!(peak > 100, "native audio bridge should render non-silent WAV PCM, peak={peak}");

        // Stopping playtest must silence native audio
        let _ = scene.set_playtest_mode(false, "");
        pcm.fill(0);
        crate::audio_bridge::render_native_pcm_i16(&mut pcm);
        crate::audio_bridge::render_native_pcm_i16(&mut pcm);
        let after_stop_peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        assert!(after_stop_peak < 10, "native audio should be silenced after playtest stop, peak={after_stop_peak}");
    }

    #[test]
    fn playtest_camera_trigger_and_audio_cues_work_end_to_end() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(1, 0, [0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 0.0, 0.5, 1.0, 10.0, true);
        scene.upsert_camera_node(crate::CameraNodeConfig {
            node_id: 10,
            position: [0.0, 4.0, 8.0],
            rotation_deg: [-20.0, 0.0, 0.0],
            fov_deg: 65.0,
            near_clip: 0.1,
            far_clip: 200.0,
            cull_mask: bbe_renderer::vulkan_live::DEFAULT_CULL_MASK,
            orthographic: false,
            ortho_size: 5.0,
            clear_color: [0.08, 0.10, 0.14],
            priority: 0,
            is_main: true,
            enabled: true,
        });
        scene.upsert_trigger_zone(crate::TriggerZoneConfig {
            node_id: 20,
            position: [1.0, 1.0, 0.0],
            half_extents: [0.5, 0.5, 0.5],
            one_shot: true,
            enabled: true,
            ..crate::TriggerZoneConfig::default()
        });
        scene.upsert_audio_source(
            30,
            crate::AudioSourceConfig {
                volume: 0.75,
                pitch: 1.2,
                looping: false,
                play_on_start: true,
                enabled: true,
                ..crate::AudioSourceConfig::default()
            },
        );

        assert!(scene.render_params().active_camera_override.is_none());

        let script = r#"
on repeat(dt) {
    move(1, 2.0 * dt, 0.0, 0.0)
}
on trigger(other) {
    play_sound(30)
    log(other)
}
"#;
        assert_eq!(scene.set_playtest_mode(true, script), "OK: Playing");
        let start_cues = scene.drain_audio_cues();
        assert_eq!(start_cues.len(), 1);
        assert_eq!(start_cues[0].sound_id, 30);

        let play_params = scene.step_playtest_frame_for_test(0.4).unwrap();
        let cam = play_params.active_camera_override.expect("playtest camera active");
        assert_eq!(cam.position, [0.0, 4.0, 8.0]);
        assert_eq!(cam.fov_deg, 65.0);

        let trigger_cues = scene.drain_audio_cues();
        assert_eq!(trigger_cues.len(), 1);
        assert_eq!(trigger_cues[0].sound_id, 30);
        assert!((trigger_cues[0].pitch - 1.2).abs() < 1e-4);

        let logs = scene.drain_console_logs();
        assert!(logs.iter().any(|l| l.contains("[Trigger]")));
        assert!(logs.iter().any(|l| l.contains("[.bb] 1")));

        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        assert!(scene.render_params().active_camera_override.is_none());
    }

    #[test]
    fn playtest_ui_input_drives_bb_script() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(1, 0, [0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 0.0, 0.5, 1.0, 10.0, true);
        let script = r#"
on repeat(dt) {
    move(1, input_x() * 4.0 * dt, 0.0, input_y() * 4.0 * dt)
    if is_pressed(1) > 0.0 {
        play_sound(2)
    }
}
"#;
        assert_eq!(scene.set_playtest_mode(true, script), "OK: Playing");
        scene.input_x = 0.5;
        scene.input_y = -1.0;
        scene.input_pressed_mask = 1u64 << 1;

        let after = scene.step_playtest_frame_for_test(0.5).unwrap();
        let node = after.objects.iter().find(|o| o.id == 1).unwrap();
        assert!((node.position[0] - 1.0).abs() < 1e-4);
        assert!((node.position[2] + 2.0).abs() < 1e-4);
        let cues = scene.drain_audio_cues();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].sound_id, 2);
    }

    #[test]
    fn playtest_2d_node_scripts_and_ui_updates_work_and_restore() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node_2d(7, 10.0, 20.0, 0.0, true, 48.0, 48.0);
        scene.node_scripts.push((
            7,
            r#"
on repeat(dt) {
    move(0, 100.0 * dt, 50.0 * dt, 0.0)
    rotate(0, 0.0, 0.0, 90.0 * dt)
    set_ui_value(11, 250.0)
    set_ui_progress(12, 0.4)
}
"#.to_owned(),
        ));
        assert_eq!(scene.set_playtest_mode(true, "on once { }"), "OK: Playing");
        let _ = scene.step_playtest_frame_for_test(0.5).unwrap();
        let n2 = scene.nodes_2d.get(&7).unwrap();
        assert!((n2.pos_x - 60.0).abs() < 1e-3);
        assert!((n2.pos_y - 45.0).abs() < 1e-3);
        assert!((n2.rot_deg - 45.0).abs() < 1e-3);
        assert_eq!(scene.pending_ui_updates.len(), 2);

        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        let restored = scene.nodes_2d.get(&7).unwrap();
        assert!((restored.pos_x - 10.0).abs() < 1e-3);
        assert!((restored.pos_y - 20.0).abs() < 1e-3);
    }

    #[test]
    fn playtest_2d_gravity_tilemap_collision_impulse_trigger_and_restore() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node_2d(10, 16.0, 0.0, 0.0, true, 48.0, 48.0);
        scene.set_node_2d_physics(10, true, false, 1.0, 0.0, false);

        scene.upsert_tilemap_2d(20, 0.0, 128.0, 32.0, true, &[0, 0, 1, 0, -1, 0]);

        scene.upsert_node_2d(30, 16.0, 80.0, 0.0, true, 48.0, 48.0);
        scene.set_node_2d_physics(30, false, true, 0.0, 0.0, true);

        let script = r#"
on repeat(dt) {
    if is_pressed(1) > 0.0 {
        apply_impulse(10, 0.0, -400.0, 0.0)
    }
}
on trigger(other) {
    log(other)
}
"#;
        assert_eq!(scene.set_playtest_mode(true, script), "OK: Playing");

        for _ in 0..60 {
            let _ = scene.step_playtest_frame_for_test(1.0 / 60.0).unwrap();
        }
        let landed = *scene.nodes_2d.get(&10).unwrap();
        assert!(landed.grounded, "expected sprite grounded on tilemap floor");
        assert!(
            (landed.pos_y - 80.0).abs() < 1e-2,
            "expected sprite resting at y=80.0 (floor top 128 - half_h 48), got {}",
            landed.pos_y
        );
        let logs = scene.drain_console_logs();
        assert!(logs.iter().any(|l| l.contains("[Trigger] Node #10 entered zone #30")));
        assert!(logs.iter().any(|l| l.contains("[.bb] 10")));

        scene.input_pressed_mask = 1u64 << 1;
        let _ = scene.step_playtest_frame_for_test(1.0 / 60.0).unwrap();
        scene.input_pressed_mask = 0;
        let launched = *scene.nodes_2d.get(&10).unwrap();
        assert!(
            launched.vy < -300.0 && launched.pos_y < landed.pos_y,
            "expected upward launch from apply_impulse, got y={} vy={}",
            launched.pos_y,
            launched.vy
        );

        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        let restored = *scene.nodes_2d.get(&10).unwrap();
        assert!((restored.pos_x - 16.0).abs() < 1e-4);
        assert!(restored.pos_y.abs() < 1e-4);
        assert!(restored.vx.abs() < 1e-4);
        assert!(restored.vy.abs() < 1e-4);
        assert!(!restored.grounded);
    }

    #[test]
    fn playtest_per_node_emit_particles_retargets_queues_and_drains() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(
            42,
            0,
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            0.0,
            0.5,
            1.0,
            10.0,
            true,
        );
        scene.node_scripts.push((
            42,
            r#"
on once {
    emit_particles(0, 32)
}
"#
            .to_owned(),
        ));
        assert_eq!(scene.set_playtest_mode(true, "on once { }"), "OK: Playing");
        let _ = scene.step_playtest_frame_for_test(1.0 / 60.0).unwrap();
        let drained = scene.drain_particle_bursts();
        assert_eq!(drained, vec![(42, 32)]);
        assert!(scene.drain_particle_bursts().is_empty());

        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        assert!(scene.drain_particle_bursts().is_empty());
    }

    #[test]
    fn playtest_per_node_set_visible_load_scene_and_elapsed_work() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node_2d(55, 0.0, 0.0, 0.0, true, 48.0, 48.0);
        scene.node_scripts.push((
            55,
            r#"
on once {
    set_visible(0, 0)
    load_scene(1)
}
on repeat(dt) {
    set_ui_value(90, elapsed())
}
"#
            .to_owned(),
        ));
        assert_eq!(scene.set_playtest_mode(true, "on once { }"), "OK: Playing");

        let _ = scene.step_playtest_frame_for_test(0.25).unwrap();
        assert_eq!(scene.drain_visibility_updates(), vec![(55, false)]);
        assert!(scene.drain_visibility_updates().is_empty());
        assert_eq!(scene.drain_scene_loads(), vec![1]);
        assert!(scene.drain_scene_loads().is_empty());
        assert!(!scene.nodes_2d.get(&55).unwrap().enabled);
        assert_eq!(scene.pending_ui_updates.len(), 1);
        let t1 = scene.pending_ui_updates[0].value;
        assert!((t1 - 0.25).abs() < 1e-4, "expected elapsed ~0.25, got {t1}");
        scene.pending_ui_updates.clear();

        let _ = scene.step_playtest_frame_for_test(0.5).unwrap();
        assert_eq!(scene.pending_ui_updates.len(), 1);
        let t2 = scene.pending_ui_updates[0].value;
        assert!((t2 - 0.75).abs() < 1e-4, "expected elapsed ~0.75, got {t2}");
        assert!(t2 > t1);

        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        assert!(scene.nodes_2d.get(&55).unwrap().enabled);
        assert!(scene.drain_scene_loads().is_empty());
        assert!(scene.drain_visibility_updates().is_empty());
    }

    #[test]
    fn parent_child_world_space_picking_and_gizmo_drag() {
        let mut scene = SharedEditorScene::default();
        scene.params.objects.clear();
        scene.params.lights.clear();
        scene.aspect = 16.0 / 9.0;
        scene.params.camera_yaw = 0.0;
        scene.params.camera_pitch = 0.0;
        scene.params.camera_dist = 8.0;
        scene.params.camera_target = [3.0, 2.0, 0.0];

        scene.upsert_node(
            10,
            0,
            [3.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.8, 0.8, 0.8],
            0.0,
            0.5,
            1.0,
            10.0,
            true,
        );
        scene.upsert_node(
            11,
            0,
            [0.0, 2.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.2, 0.7, 0.9],
            0.0,
            0.5,
            1.0,
            10.0,
            true,
        );
        scene.set_node_parent(11, Some(10));

        assert_eq!(scene.pick_node(0.5, 0.5), Some(11));
        assert_eq!(scene.selected_world_origin(11), Some([3.0, 2.0, 0.0]));

        scene.params.selected_node_id = Some(11);
        scene.params.gizmo_mode = 1;
        scene.drag = Some(super::ActiveDrag {
            node_id: 11,
            axis: super::GizmoAxis::X,
            mode: super::GizmoMode::Translate,
            start_ray: scene.cast_ray(0.5, 0.5),
            start_origin: [3.0, 2.0, 0.0],
            start_pos: [0.0, 2.0, 0.0],
            start_rot: [0.0, 0.0, 0.0],
            start_scale: [1.0, 1.0, 1.0],
            gizmo_rot_deg: [0.0, 0.0, 0.0],
        });
        let trs = scene.move_drag(0.6, 0.5).expect("move_drag result");
        assert!(trs[0] > 0.05 && trs[0] < 2.5, "expected small local X delta, got {}", trs[0]);
        assert!((trs[1] - 2.0).abs() < 1e-4);
        assert!(trs[2].abs() < 1e-4);
    }

    #[test]
    fn cumulative_snap_preserves_untouched_axes_and_spotlight_rotation() {
        let mut scene = SharedEditorScene::default();
        scene.params.objects.clear();
        scene.params.lights.clear();
        scene.params.camera_yaw = 0.0;
        scene.params.camera_pitch = 0.0;
        scene.params.camera_dist = 8.0;
        scene.params.camera_target = [0.0, 0.0, 0.0];
        scene.params.snap_enabled = true;
        scene.params.gizmo_mode = 1;

        scene.upsert_node(
            20,
            0,
            [0.13, 0.37, -0.19],
            [7.5, 11.2, 3.3],
            [1.17, 1.33, 0.87],
            [0.8, 0.8, 0.8],
            0.0,
            0.5,
            0.0,
            0.0,
            true,
        );
        scene.params.selected_node_id = Some(20);
        scene.drag = Some(super::ActiveDrag {
            node_id: 20,
            axis: super::GizmoAxis::X,
            mode: super::GizmoMode::Translate,
            start_ray: scene.cast_ray(0.5, 0.5),
            start_origin: [0.13, 0.37, -0.19],
            start_pos: [0.13, 0.37, -0.19],
            start_rot: [7.5, 11.2, 3.3],
            start_scale: [1.17, 1.33, 0.87],
            gizmo_rot_deg: [0.0, 0.0, 0.0],
        });
        let _ = scene.move_drag(0.52, 0.5).expect("step 1");
        let trs = scene.move_drag(0.62, 0.5).expect("step 2");
        assert!(trs[0] > 0.24);
        assert!(((trs[0] * 4.0) - (trs[0] * 4.0).round()).abs() < 1e-5);
        assert!((trs[1] - 0.37).abs() < 1e-5);
        assert!((trs[2] + 0.19).abs() < 1e-5);
        assert!((trs[3] - 7.5).abs() < 1e-5);
        assert!((trs[4] - 11.2).abs() < 1e-5);
        assert!((trs[5] - 3.3).abs() < 1e-5);
        assert!((trs[6] - 1.17).abs() < 1e-5);

        scene.upsert_node(
            21,
            4,
            [0.0, 2.0, 0.0],
            [-45.0, 30.0, 12.0],
            [1.5, 1.5, 1.5],
            [1.0, 0.9, 0.7],
            0.0,
            0.0,
            5.0,
            12.0,
            true,
        );
        scene.params.selected_node_id = Some(21);
        scene.drag = Some(super::ActiveDrag {
            node_id: 21,
            axis: super::GizmoAxis::X,
            mode: super::GizmoMode::Translate,
            start_ray: scene.cast_ray(0.5, 0.5),
            start_origin: [0.0, 2.0, 0.0],
            start_pos: [0.0, 2.0, 0.0],
            start_rot: [-45.0, 30.0, 12.0],
            start_scale: [1.5, 1.5, 1.5],
            gizmo_rot_deg: [0.0, 0.0, 0.0],
        });
        let light_trs = scene.move_drag(0.6, 0.5).expect("light drag");
        assert!((light_trs[3] + 45.0).abs() < 1e-5);
        assert!((light_trs[4] - 30.0).abs() < 1e-5);
        assert!((light_trs[5] - 12.0).abs() < 1e-5);
        assert!((light_trs[6] - 1.5).abs() < 1e-5);
    }

    #[test]
    fn negative_gravity_scale_and_playtest_error_autostop_reset_input() {
        let mut scene = SharedEditorScene::default();
        scene.set_node_physics(1, true, false, 1.0, 0.2, -2.5);
        let cfg = scene.physics_configs.get(&1).expect("physics config");
        assert!((cfg.gravity_scale + 2.5).abs() < 1e-5);

        let mut cfg2 = super::PhysicsBodyConfig::default();
        cfg2.enabled = true;
        cfg2.gravity_scale = -8.0;
        scene.set_node_physics_config(2, cfg2);
        let stored = scene.physics_configs.get(&2).expect("physics config 2");
        assert!((stored.gravity_scale + 5.0).abs() < 1e-5);

        let res = scene.set_playtest_mode(true, "on repeat(dt) { let x = 1 / 0 }");
        assert_eq!(res, "OK: Playing");
        scene.input_x = 0.75;
        scene.input_y = -0.5;
        scene.input_pressed_mask = 0b101;
        let _ = scene.step_playtest_frame_for_test(0.016);
        assert!(scene.playtest.is_none());
        assert_eq!(scene.input_x, 0.0);
        assert_eq!(scene.input_y, 0.0);
        assert_eq!(scene.input_pressed_mask, 0);
    }

    #[test]
    fn wave2a_camera_priority_ortho_clear_color_and_multi_scripts() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_camera_node(crate::CameraNodeConfig {
            node_id: 1,
            position: [0.0, 2.0, 5.0],
            rotation_deg: [0.0, 0.0, 0.0],
            fov_deg: 60.0,
            near_clip: 0.1,
            far_clip: 200.0,
            cull_mask: bbe_renderer::vulkan_live::DEFAULT_CULL_MASK,
            orthographic: false,
            ortho_size: 5.0,
            clear_color: [0.08, 0.10, 0.14],
            priority: 1,
            is_main: true,
            enabled: true,
        });
        scene.upsert_camera_node(crate::CameraNodeConfig {
            node_id: 2,
            position: [1.0, 3.0, 6.0],
            rotation_deg: [0.0, 0.0, 0.0],
            fov_deg: 55.0,
            near_clip: 0.2,
            far_clip: 300.0,
            cull_mask: bbe_renderer::vulkan_live::DEFAULT_CULL_MASK,
            orthographic: true,
            ortho_size: 9.5,
            clear_color: [0.2, 0.3, 0.4],
            priority: 10,
            is_main: true,
            enabled: true,
        });
        scene.upsert_node_2d(77, 0.0, 0.0, 0.0, true, 32.0, 32.0);
        scene.node_scripts.push((
            77,
            "on once { set_ui_value(101, 1.0) }".to_owned(),
        ));
        scene.node_scripts.push((
            77,
            "on once { set_ui_value(102, 2.0) }".to_owned(),
        ));
        assert_eq!(scene.set_playtest_mode(true, ""), "OK: Playing");
        let rp = scene.render_params();
        let cam = rp.active_camera_override.expect("active camera override");
        assert!(cam.orthographic);
        assert!((cam.ortho_size - 9.5).abs() < 1e-5);
        assert_eq!(cam.clear_color, Some([0.2, 0.3, 0.4]));

        scene.camera_nodes.remove(&2);
        let rp2 = scene.render_params();
        let cam2 = rp2.active_camera_override.expect("fallback camera");
        assert!(!cam2.orthographic);
        assert_eq!(cam2.clear_color, None);

        let _ = scene.step_playtest_if_active(0.016);
        let ui_updates = scene.pending_ui_updates.clone();
        assert!(ui_updates.iter().any(|u| u.node_id == 101 && (u.value - 1.0).abs() < 1e-5));
        assert!(ui_updates.iter().any(|u| u.node_id == 102 && (u.value - 2.0).abs() < 1e-5));
        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
    }

    #[test]
    fn playtest_runtime_spawn_material_fog_postfx_shake_and_clean_stop_restore() {
        use super::{CameraNodeConfig, LiveSceneObject, PrimitiveShape};
        let mut scene = SharedEditorScene::default();
        scene.params.objects.push(LiveSceneObject {
            id: 1,
            shape: PrimitiveShape::Cube,
            position: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            base_color: [0.5, 0.5, 0.5],
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..LiveSceneObject::default()
        });
        scene.camera_nodes.insert(
            2,
            CameraNodeConfig {
                node_id: 2,
                position: [0.0, 2.0, 5.0],
                rotation_deg: [0.0, 0.0, 0.0],
                fov_deg: 60.0,
                is_main: true,
                enabled: true,
                priority: 0,
                near_clip: 0.1,
                far_clip: 100.0,
                cull_mask: u32::MAX,
                orthographic: false,
                ortho_size: 5.0,
                clear_color: [0.08, 0.10, 0.14],
            },
        );
        let orig_fog_enabled = scene.params.fog_enabled;
        let orig_exposure = scene.params.exposure;
        let orig_vignette = scene.params.vignette_intensity;

        let script = r#"
on once() {
    let sp: i32 = spawn_primitive("sphere", 3.0, 1.0, -2.0, 1.0, 1.0, 1.0)
    set_material_color(1, 0.9, 0.1, 0.1, 0.75)
    set_material_pbr(1, 0.85, 0.2)
    set_emissive(1, 1.0, 0.5, 0.0, 2.0)
    set_fog(1, 0.12, 0.04, 0.05, 0.06)
    set_postfx_param(3, 0.8)
    set_sky_exposure(0.45)
    camera_shake(0.5, 0.5)
    vibrate(150, 0.9)
}
on update(dt: f64) {}
"#;
        assert_eq!(scene.set_playtest_mode(true, script), "OK: Playing");
        let rp = scene
            .step_playtest_frame_for_test(0.05)
            .expect("step playtest");

        // Spawned sphere present
        assert!(rp.objects.iter().any(|o| o.id == 100_000 && o.shape == PrimitiveShape::Sphere));
        // Material & emissive updated on node 1
        let n1 = rp.objects.iter().find(|o| o.id == 1).expect("node 1");
        assert!((n1.base_color[0] - 0.9).abs() < 1e-4);
        assert!((n1.opacity - 0.75).abs() < 1e-4);
        assert!((n1.metallic - 0.85).abs() < 1e-4);
        assert!((n1.roughness - 0.2).abs() < 1e-4);
        assert!((n1.emissive[0] - 2.0).abs() < 1e-4);
        // Fog, post-FX, exposure updated
        assert!(rp.fog_enabled);
        assert!((rp.fog_density - 0.12).abs() < 1e-4);
        assert!((rp.vignette_intensity - 0.8).abs() < 1e-4);
        assert!((rp.exposure - 0.45).abs() < 1e-4);
        // Camera shake displaced active camera
        let cam = rp.active_camera_override.expect("active camera");
        let displaced = (cam.position[0] - 0.0).abs() > 1e-4
            || (cam.position[1] - 2.0).abs() > 1e-4
            || (cam.position[2] - 5.0).abs() > 1e-4;
        assert!(displaced, "camera_shake must displace active playtest camera");
        // Haptic queued
        assert_eq!(scene.pending_haptics, vec![(150, 0.9)]);

        // Stop playtest -> everything cleanly restored
        assert_eq!(scene.set_playtest_mode(false, ""), "OK: Stopped");
        assert!(!scene.params.objects.iter().any(|o| o.id == 100_000));
        let n1_restored = scene.params.objects.iter().find(|o| o.id == 1).unwrap();
        assert!((n1_restored.base_color[0] - 0.5).abs() < 1e-4);
        assert_eq!(scene.params.fog_enabled, orig_fog_enabled);
        assert!((scene.params.exposure - orig_exposure).abs() < 1e-4);
        assert!((scene.params.vignette_intensity - orig_vignette).abs() < 1e-4);
        assert!(scene.pending_haptics.is_empty());
    }
}
