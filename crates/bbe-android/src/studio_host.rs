use bbe_editor_ui::{
    BbeStudioUi, NodeKind, SceneDocument, StudioAction, StudioFrameOutput, WorkspaceMode,
};
use bbe_engine::playtest::TriggerZoneConfig;
use bbe_renderer::{LiveLight, LiveSceneObject, LiveSceneParams};
use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jfloat, jint};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[cfg(target_os = "android")]
use std::sync::atomic::Ordering;

#[cfg(target_os = "android")]
struct SendBackend(super::LiveBackend);

#[cfg(target_os = "android")]
unsafe impl Send for SendBackend {}

fn spot_direction_from_euler(rot_deg: [f32; 3]) -> [f32; 3] {
    let (sp, cp) = rot_deg[0].to_radians().sin_cos();
    let (sy, cy) = rot_deg[1].to_radians().sin_cos();
    let (sr, cr) = rot_deg[2].to_radians().sin_cos();
    let x1 = sr;
    let y1 = -cr;
    let y2 = y1 * cp;
    let z2 = y1 * sp;
    let x = x1 * cy + z2 * sy;
    let y = y2;
    let z = -x1 * sy + z2 * cy;
    let len = (x * x + y * y + z * z).sqrt();
    if len > 1e-6 {
        [x / len, y / len, z / len]
    } else {
        [0.0, -1.0, 0.0]
    }
}

fn ui_control_rect_logical(
    vp_rect: egui::Rect,
    width_pct: f32,
    height_pct: f32,
    offset_x_pct: f32,
    offset_y_pct: f32,
) -> egui::Rect {
    let w_pct = width_pct.clamp(4.0, 100.0);
    let h_pct = height_pct.clamp(3.0, 100.0);
    let x_pct = offset_x_pct.clamp(0.0, (100.0 - w_pct).max(0.0));
    let y_pct = offset_y_pct.clamp(0.0, (100.0 - h_pct).max(0.0));
    let w = (vp_rect.width() * (w_pct / 100.0)).max(16.0);
    let h = (vp_rect.height() * (h_pct / 100.0)).max(16.0);
    let x = (vp_rect.left() + vp_rect.width() * (x_pct / 100.0))
        .clamp(vp_rect.min.x, (vp_rect.max.x - w).max(vp_rect.min.x));
    let y = (vp_rect.top() + vp_rect.height() * (y_pct / 100.0))
        .clamp(vp_rect.min.y, (vp_rect.max.y - h).max(vp_rect.min.y));
    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
}

struct StudioHost {
    egui_ctx: egui::Context,
    ui: BbeStudioUi,
    pending_events: Vec<egui::Event>,
    screen_px: [u32; 2],
    pixels_per_point: f32,
    start_time: Instant,
    last_frame: Instant,
    smoothed_fps: f32,
    wants_keyboard: bool,
    gizmo_drag_tried: bool,
    saved_playtest_doc: Option<SceneDocument>,
    saved_playtest_scene_name: Option<String>,
    saved_playtest_dirty: bool,
    pending_storage_root: Option<PathBuf>,
    stop_audio_requested: bool,
    playtest_pointers: HashMap<i32, (f32, f32)>,
    last_viewport_rect_logical: [f32; 4],
    last_synced_revision: u64,
    last_synced_playtest: bool,
    #[cfg(target_os = "android")]
    renderer: Option<SendBackend>,
    #[cfg(target_os = "android")]
    active_window: usize,
}

impl StudioHost {
    fn new() -> Self {
        let now = Instant::now();
        let mut host = Self {
            egui_ctx: egui::Context::default(),
            ui: BbeStudioUi::new(std::env::temp_dir().join("BBE")),
            pending_events: Vec::with_capacity(32),
            screen_px: [1280, 720],
            pixels_per_point: 2.0,
            start_time: now,
            last_frame: now,
            smoothed_fps: 60.0,
            wants_keyboard: false,
            gizmo_drag_tried: false,
            saved_playtest_doc: None,
            saved_playtest_scene_name: None,
            saved_playtest_dirty: false,
            pending_storage_root: None,
            stop_audio_requested: false,
            playtest_pointers: HashMap::new(),
            last_viewport_rect_logical: [0.0, 0.0, 640.0, 360.0],
            last_synced_revision: 0,
            last_synced_playtest: false,
            #[cfg(target_os = "android")]
            renderer: None,
            #[cfg(target_os = "android")]
            active_window: 0,
        };
        host.reset_egui_context();
        host
    }

    fn update_density(&mut self, density: f32) {
        if density.is_finite() && density > 0.0 {
            self.pixels_per_point = (density * 0.85).clamp(1.25, 3.0);
        }
    }

    fn reset_egui_context(&mut self) {
        self.egui_ctx = egui::Context::default();
        bbe_editor_ui::apply_studio_theme(&self.egui_ctx);
    }

    fn revalidate_selected_node(&mut self) {
        if let Some(sel) = self.ui.selected_node_id {
            if self.ui.scene.node_by_id(sel).is_none() {
                self.ui.selected_node_id = self.ui.scene.environment_id();
            }
        }
    }

    fn apply_pending_storage_root_if_idle(&mut self) {
        if self.ui.active_project.is_none() {
            if let Some(root_path) = self.pending_storage_root.take() {
                let _ = std::fs::create_dir_all(root_path.join("projects"));
                self.ui.set_storage_root(root_path);
            }
        }
    }

    fn sync_playtest_live_edits(&self, scene: &mut super::SharedEditorScene) {
        let params = &mut scene.params;
        let env = &self.ui.scene.environment;
        params.sky_mode = env.sky_mode;
        params.time_of_day_hours = env.time_of_day;
        params.turbidity = env.turbidity;
        params.atmosphere_density = env.atmosphere;
        params.sun_angle_deg = env.sun_angle;
        params.gi_intensity = env.gi_intensity;
        params.exposure = env.exposure;
        params.fog_enabled = env.fog_enabled;
        params.fog_color = env.fog_color;
        params.fog_density = env.fog_density;

        if let Some(sun) = self
            .ui
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::SunLight)
        {
            params.sun_enabled = sun.visible && sun.light.enabled;
            params.sun_intensity = sun.light.intensity;
            params.sun_color = sun.light.color;
            params.cast_shadows = sun.light.cast_shadows;
        } else {
            params.sun_enabled = true;
            params.sun_intensity = 1.0;
            params.sun_color = [1.0, 0.96, 0.88];
            params.cast_shadows = true;
        }

        let pp = &self.ui.scene.post_process;
        params.tonemap_mode = pp.tonemap_mode.min(3);
        params.pp_exposure = pp.exposure;
        params.contrast = pp.contrast;
        params.saturation = pp.saturation;
        params.bloom_intensity = if pp.bloom_enabled { pp.bloom_intensity } else { 0.0 };
        params.bloom_threshold = pp.bloom_threshold;
        params.vignette_intensity = if pp.vignette_enabled {
            pp.vignette_intensity
        } else {
            0.0
        };
        params.vignette_smoothness = pp.vignette_smoothness;
        params.ao_intensity = if pp.ao_enabled { pp.ao_intensity } else { 0.0 };
        params.chromatic_intensity = if pp.chroma_enabled {
            pp.chroma_intensity
        } else {
            0.0
        };
        params.grain_intensity = if pp.grain_enabled { pp.grain_intensity } else { 0.0 };
        params.dof_focus_dist = pp.dof_focus_dist;
        params.dof_aperture = if pp.dof_enabled { pp.dof_aperture } else { 0.0 };
        params.temperature = if pp.color_grading_enabled {
            pp.temperature
        } else {
            0.0
        };
        params.tint = if pp.color_grading_enabled { pp.tint } else { 0.0 };
        params.motion_blur_intensity = if pp.motion_blur_enabled {
            pp.motion_blur_intensity
        } else {
            0.0
        };
        params.motion_blur_shutter = pp.motion_blur_shutter;
        params.sharpen_strength = if pp.sharpen_enabled {
            pp.sharpen_strength
        } else {
            0.0
        };

        params.lights.clear();
        for node in &self.ui.scene.nodes {
            if !node.visible {
                continue;
            }
            if matches!(node.kind, NodeKind::PointLight | NodeKind::SpotLight)
                && node.light.enabled
            {
                let (direction, spot_angle_deg) = if node.kind == NodeKind::SpotLight {
                    (
                        spot_direction_from_euler(node.transform.rotation_deg),
                        node.light.spot_angle_deg,
                    )
                } else {
                    ([0.0, -1.0, 0.0], 0.0)
                };
                params.lights.push(LiveLight {
                    id: node.id as u64,
                    position: node.transform.position,
                    color: node.light.color,
                    intensity: node.light.intensity,
                    range: node.light.range,
                    direction,
                    spot_angle_deg,
                });
            }
        }
    }

    fn push_pointer_event(&mut self, action: i32, x_px: f32, y_px: f32) {
        if !x_px.is_finite() || !y_px.is_finite() {
            return;
        }
        let ppp = self.pixels_per_point.clamp(1.0, 3.5);
        let pos = egui::pos2(x_px / ppp, y_px / ppp);
        match action {
            0 => {
                self.pending_events.push(egui::Event::PointerMoved(pos));
                self.pending_events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            2 => {
                self.pending_events.push(egui::Event::PointerMoved(pos));
            }
            1 => {
                self.pending_events.push(egui::Event::PointerMoved(pos));
                self.pending_events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                self.pending_events.push(egui::Event::PointerGone);
            }
            3 => {
                let offscreen = egui::pos2(-10_000.0, -10_000.0);
                self.pending_events.push(egui::Event::PointerGone);
                self.pending_events.push(egui::Event::PointerButton {
                    pos: offscreen,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                self.ui.gizmo_drag_start = None;
                self.ui.ui_drag_state = None;
                self.ui.panel_layout.active_splitter = None;
            }
            _ => {}
        }
    }

    fn push_key_event(&mut self, android_key_code: i32, pressed: bool) {
        let key = match android_key_code {
            67 => Some(egui::Key::Backspace),
            66 | 160 => Some(egui::Key::Enter),
            112 => Some(egui::Key::Delete),
            61 => Some(egui::Key::Tab),
            111 => Some(egui::Key::Escape),
            19 => Some(egui::Key::ArrowUp),
            20 => Some(egui::Key::ArrowDown),
            21 => Some(egui::Key::ArrowLeft),
            22 => Some(egui::Key::ArrowRight),
            _ => None,
        };
        if let Some(key) = key {
            self.pending_events.push(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    fn sync_scene_metadata_for_playtest(&self, scene: &mut super::SharedEditorScene) {
        self.ui.sync_to_live_params(&mut scene.params);
        scene.physics_configs.clear();
        scene.parent_map.clear();
        scene.camera_nodes.clear();
        scene.trigger_zones.clear();
        scene.audio_sources.clear();
        scene.node_scripts.clear();
        scene.nodes_2d.clear();
        scene.tilemaps_2d.clear();

        for node in &self.ui.scene.nodes {
            let nid = node.id as u64;
            if let Some(pid) = node.parent_id {
                scene.set_node_parent(nid, Some(pid as u64));
            }
            if !node.script_source.trim().is_empty() {
                if node.kind == NodeKind::Script {
                    if self.ui.scene.is_effectively_visible(node.id) {
                        let target_id = node.parent_id.map(u64::from).unwrap_or(nid);
                        scene.node_scripts.insert(target_id, node.script_source.clone());
                    }
                } else {
                    scene.node_scripts.insert(nid, node.script_source.clone());
                }
            }
            if node.kind.is_3d_mesh() && (node.physics.enabled || node.collider.enabled) {
                let is_static = if node.physics.enabled {
                    node.physics.is_static || node.physics.body_type == bbe_editor_ui::BodyType3D::Static
                } else {
                    true
                };
                let collider_shape = match node.collider.shape {
                    bbe_editor_ui::ColliderShapeKind::Box => 1,
                    bbe_editor_ui::ColliderShapeKind::Sphere => 2,
                    bbe_editor_ui::ColliderShapeKind::Capsule => 3,
                    bbe_editor_ui::ColliderShapeKind::Cylinder => 4,
                    _ => 0,
                };
                scene.set_node_physics_config(
                    nid,
                    bbe_engine::playtest::PhysicsBodyConfig {
                        shape_kind: 0,
                        enabled: true,
                        is_static,
                        mass: node.physics.mass,
                        restitution: node.physics.restitution,
                        gravity_scale: node.physics.gravity_scale,
                        friction: node.collider.friction,
                        linear_damping: node.physics.linear_damping,
                        angular_damping: node.physics.angular_damping,
                        ccd_enabled: node.physics.ccd_enabled,
                        lock_rotation: node.physics.lock_rotation,
                        collider_enabled: node.collider.enabled,
                        collider_shape,
                        is_sensor: node.collider.is_trigger,
                    },
                );
            }
            match node.kind {
                NodeKind::Camera => {
                    scene.upsert_camera_node(super::CameraNodeConfig {
                        node_id: nid,
                        position: node.transform.position,
                        rotation_deg: node.transform.rotation_deg,
                        fov_deg: node.camera.fov_deg,
                        near_clip: node.camera.near_clip,
                        far_clip: node.camera.far_clip,
                        is_main: node.camera.is_active,
                        enabled: node.visible,
                    });
                }
                NodeKind::TriggerZone => {
                    scene.upsert_trigger_zone(TriggerZoneConfig {
                        node_id: nid,
                        position: node.transform.position,
                        half_extents: node.trigger.half_extents,
                        one_shot: node.trigger.one_shot,
                        enabled: node.visible && node.trigger.enabled,
                    });
                }
                NodeKind::AudioSource => {
                    scene.upsert_audio_source(
                        nid,
                        super::AudioSourceConfig {
                            volume: node.audio.volume,
                            pitch: node.audio.pitch,
                            looping: node.audio.looping,
                            play_on_start: false,
                            enabled: node.visible,
                        },
                    );
                }
                NodeKind::Sprite2D | NodeKind::Camera2D => {
                    scene.upsert_node_2d(
                        nid,
                        node.node_2d.position[0],
                        node.node_2d.position[1],
                        node.node_2d.rotation_deg,
                        node.visible,
                        node.node_2d.size[0] * 0.5,
                        node.node_2d.size[1] * 0.5,
                    );
                    scene.set_node_2d_physics(
                        nid,
                        node.node_2d.physics_enabled,
                        node.node_2d.is_static,
                        node.node_2d.gravity_scale,
                        0.2,
                        false,
                    );
                }
                NodeKind::Tilemap2D => {
                    let mut flat = Vec::with_capacity(node.tilemap_2d.cells.len() * 2);
                    for &(c, r) in &node.tilemap_2d.cells {
                        flat.push(c);
                        flat.push(r);
                    }
                    scene.upsert_tilemap_2d(
                        nid,
                        node.tilemap_2d.origin[0],
                        node.tilemap_2d.origin[1],
                        node.tilemap_2d.tile_size,
                        node.tilemap_2d.collision_enabled,
                        &flat,
                    );
                }
                _ => {}
            }
        }
    }

    fn apply_studio_actions(
        &mut self,
        scene: &mut super::SharedEditorScene,
        actions: Vec<StudioAction>,
    ) {
        if self.ui.gizmo_drag_start.is_none() {
            self.gizmo_drag_tried = false;
            if scene.drag.is_some() {
                scene.end_drag();
            }
        }

        for action in actions {
            match action {
                StudioAction::OrbitCamera(dx, dy) => {
                    scene.params.orbit(dx, dy, 0.0);
                }
                StudioAction::PanCamera(dx, dy) => {
                    scene.params.pan_camera(dx, dy);
                }
                StudioAction::ZoomCamera(dz) => {
                    scene.params.orbit(0.0, 0.0, dz);
                }
                StudioAction::SnapCameraView(yaw, pitch) => {
                    scene.params.camera_yaw = yaw;
                    scene.params.camera_pitch = pitch.clamp(-1.553, 1.553);
                }
                StudioAction::FocusNode(node_id) => {
                    if let Some(node) = self.ui.scene.node_by_id(node_id) {
                        scene.params.camera_target = node.transform.position;
                        let max_scale = node.transform.scale[0]
                            .abs()
                            .max(node.transform.scale[1].abs())
                            .max(node.transform.scale[2].abs());
                        scene.params.camera_dist = (max_scale * 3.5).clamp(2.5, 25.0);
                    }
                }
                StudioAction::TapPick3D(nx, ny) => {
                    let hit = scene.pick_node(nx, ny);
                    let new_sel = hit.map(|id| id as u32);
                    if self.ui.selected_node_id != new_sel {
                        self.ui.selected_node_id = new_sel;
                        self.ui.bump_scene_revision();
                    }
                    scene.params.selected_node_id = hit;
                }
                StudioAction::DragGizmo3D {
                    start_nx,
                    start_ny,
                    end_nx,
                    end_ny,
                } => {
                    if scene.drag.is_none() && !self.gizmo_drag_tried {
                        self.gizmo_drag_tried = true;
                        if scene.start_drag(start_nx, start_ny) != 0 {
                            if let (Some(sel_id), Some(drag)) =
                                (self.ui.selected_node_id, scene.drag.as_mut())
                            {
                                if let Some(node) = self.ui.scene.node_by_id(sel_id) {
                                    drag.start_pos = node.transform.position;
                                    drag.start_rot = node.transform.rotation_deg;
                                    drag.start_scale = node.transform.scale;
                                }
                            }
                            self.ui.push_undo();
                        }
                    }
                    if let Some(trs) = scene.move_drag(end_nx, end_ny) {
                        if let Some(sel_id) = self.ui.selected_node_id {
                            if let Some(node) = self.ui.scene.node_by_id_mut(sel_id) {
                                node.transform.position = [trs[0], trs[1], trs[2]];
                                node.transform.rotation_deg = [trs[3], trs[4], trs[5]];
                                node.transform.scale = [trs[6], trs[7], trs[8]];
                                self.ui.dirty = true;
                                self.ui.bump_scene_revision();
                            }
                        }
                    } else {
                        let dx = -(end_nx - start_nx) * 3.0;
                        let dy = -(end_ny - start_ny) * 2.2;
                        scene.params.orbit(dx, dy, 0.0);
                    }
                }
                StudioAction::StartPlaytest => {
                    self.saved_playtest_doc = Some(self.ui.scene.clone());
                    self.saved_playtest_scene_name = Some(self.ui.active_scene_name.clone());
                    self.saved_playtest_dirty = self.ui.dirty;
                    self.sync_scene_metadata_for_playtest(scene);
                    let script = self.ui.scene.main_script.clone();
                    let msg = scene.set_playtest_mode(true, &script);
                    if !msg.starts_with("OK:") {
                        self.ui.log_error(msg);
                        self.ui.playtest_running = false;
                        self.ui.playtest_paused = false;
                        self.stop_audio_requested = true;
                        self.playtest_pointers.clear();
                        if let Some(doc) = self.saved_playtest_doc.take() {
                            self.ui.scene = doc;
                        }
                        if let Some(name) = self.saved_playtest_scene_name.take() {
                            self.ui.active_scene_name = name;
                        }
                        self.ui.dirty = self.saved_playtest_dirty;
                        self.saved_playtest_dirty = false;
                        self.revalidate_selected_node();
                    }
                }
                StudioAction::PausePlaytest => {
                    scene.set_playtest_paused(self.ui.playtest_paused);
                }
                StudioAction::StopPlaytest => {
                    let _ = scene.set_playtest_mode(false, "");
                    self.stop_audio_requested = true;
                    self.playtest_pointers.clear();
                    if let Some(doc) = self.saved_playtest_doc.take() {
                        self.ui.scene = doc;
                    }
                    if let Some(name) = self.saved_playtest_scene_name.take() {
                        self.ui.active_scene_name = name;
                    }
                    self.ui.dirty = self.saved_playtest_dirty;
                    self.saved_playtest_dirty = false;
                    self.revalidate_selected_node();
                }
                StudioAction::UiInputAxis(ax, ay) => {
                    scene.input_x = if ax.is_finite() {
                        ax.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    };
                    scene.input_y = if ay.is_finite() {
                        ay.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    };
                }
                StudioAction::UiButtonState(node_id, pressed) => {
                    let bit = 1u64 << node_id.min(63);
                    if pressed {
                        scene.input_pressed_mask |= bit;
                    } else {
                        scene.input_pressed_mask &= !bit;
                    }
                }
                StudioAction::ExportBbpak {
                    app_name,
                    package_id,
                    out_path,
                } => {
                    if let Some(parent) = out_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let saved_scene = if self.ui.active_project.is_none() {
                        let proj_name = out_path
                            .parent()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str());
                        proj_name.and_then(|proj| {
                            let scenes = self.ui.storage.list_scenes(proj);
                            let first_scene = scenes
                                .first()
                                .cloned()
                                .unwrap_or_else(|| "MainScene".to_owned());
                            self.ui
                                .storage
                                .load_scene(proj, &first_scene)
                                .ok()
                                .map(|doc| std::mem::replace(&mut self.ui.scene, doc))
                        })
                    } else {
                        None
                    };
                    self.ui.sync_to_live_params(&mut scene.params);
                    let out_str = out_path.to_string_lossy().to_string();
                    let msg = scene.export_project_pak(
                        &app_name,
                        &package_id,
                        &out_str,
                        &self.ui.scene.main_script,
                    );
                    if let Some(orig_scene) = saved_scene {
                        self.ui.scene = orig_scene;
                    }
                    if msg.starts_with("OK:") {
                        self.ui.log_info(format!("Exported {out_str}: {msg}"));
                    } else {
                        self.ui.log_error(msg);
                    }
                }
            }
        }
    }

    fn apply_playtest_outputs(&mut self, scene: &mut super::SharedEditorScene) {
        for log in scene.drain_console_logs() {
            self.ui.log_info(log);
        }
        let ui_updates = std::mem::take(&mut scene.pending_ui_updates);
        for u in ui_updates {
            if let Some(node) = self.ui.scene.node_by_id_mut(u.node_id as u32) {
                if u.is_progress {
                    node.ui.value = u.value.clamp(0.0, 1.0);
                } else if (u.value - u.value.round()).abs() < 1e-4 {
                    node.ui.text = format!("{}", u.value.round() as i64);
                } else {
                    node.ui.text = format!("{:.2}", u.value);
                }
            }
        }
        let bursts = scene.drain_particle_bursts();
        if !bursts.is_empty() {
            self.ui.particle_burst_timer = 0.6;
        }
        for (nid, visible) in scene.drain_visibility_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid) {
                node.visible = visible;
            }
            if !visible {
                scene.params.objects.retain(|o| o.id != u64::from(nid));
            } else if !scene.params.objects.iter().any(|o| o.id == u64::from(nid)) {
                if let Some(node) = self.ui.scene.node_by_id(nid) {
                    if let Some(shape) = node.kind.primitive_shape() {
                        let emissive_scale = node.material.emissive.max(0.0);
                        scene.params.objects.push(LiveSceneObject {
                            id: u64::from(nid),
                            shape,
                            position: node.transform.position,
                            rotation_deg: node.transform.rotation_deg,
                            scale: node.transform.scale,
                            base_color: node.material.base_color,
                            metallic: node.material.metallic,
                            roughness: node.material.roughness,
                            emissive: [
                                node.material.base_color[0] * emissive_scale,
                                node.material.base_color[1] * emissive_scale,
                                node.material.base_color[2] * emissive_scale,
                            ],
                        });
                    }
                }
            }
        }
        for scene_idx in scene.drain_scene_loads() {
            if let Some(proj) = self.ui.active_project.clone() {
                let scenes = self.ui.storage.list_scenes(&proj);
                if let Some(name) = scenes.get(scene_idx as usize) {
                    if let Ok(doc) = self.ui.storage.load_scene(&proj, name) {
                        self.ui.scene = doc;
                        self.ui.active_scene_name = name.clone();
                        self.revalidate_selected_node();
                        self.ui.log_info(format!("Loaded scene '{name}'"));
                        let _ = scene.set_playtest_mode(false, "");
                        self.sync_scene_metadata_for_playtest(scene);
                        let script = self.ui.scene.main_script.clone();
                        let msg = scene.set_playtest_mode(true, &script);
                        if !msg.starts_with("OK:") {
                            self.ui.log_error(msg);
                        }
                        return;
                    }
                }
            }
        }
        for (&nid, n2) in &scene.nodes_2d {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.node_2d.position = [n2.pos_x, n2.pos_y];
                node.node_2d.rotation_deg = n2.rot_deg;
                node.visible = n2.enabled;
            }
        }
        for obj in &scene.params.objects {
            if let Some(node) = self.ui.scene.node_by_id_mut(obj.id as u32) {
                node.transform.position = obj.position;
                node.transform.rotation_deg = obj.rotation_deg;
                node.transform.scale = obj.scale;
            }
        }
        self.ui.scene.environment.time_of_day = scene.params.time_of_day_hours;
    }

    fn consume_stop_audio_requested(&mut self) -> bool {
        let requested = self.stop_audio_requested;
        self.stop_audio_requested = false;
        requested
    }

    fn evaluate_playtest_pointers(&mut self, scene: &mut super::SharedEditorScene) {
        let [vx, vy, vw, vh] = self.last_viewport_rect_logical;
        if vw <= 1.0 || vh <= 1.0 {
            return;
        }
        let vp_rect = egui::Rect::from_min_size(egui::pos2(vx, vy), egui::vec2(vw, vh));
        let mut joy_axis = [0.0_f32, 0.0_f32];
        let mut joy_active = false;
        let mut new_pressed_mask = 0u64;
        self.ui.pressed_ui_buttons.clear();

        for node in &self.ui.scene.nodes {
            if !self.ui.scene.is_effectively_visible(node.id) {
                continue;
            }
            if !matches!(node.kind, NodeKind::UiJoystick | NodeKind::UiButton) {
                continue;
            }
            let rect = ui_control_rect_logical(
                vp_rect,
                node.ui.width_pct,
                node.ui.height_pct,
                node.ui.offset_x_pct,
                node.ui.offset_y_pct,
            );
            match node.kind {
                NodeKind::UiJoystick => {
                    let radius = (rect.width().min(rect.height()) * 0.45).max(16.0);
                    let padded = rect.expand(radius * 0.5);
                    let center = rect.center();
                    let mut best: Option<(f32, egui::Pos2)> = None;
                    for &(px, py) in self.playtest_pointers.values() {
                        let p = egui::pos2(px, py);
                        if padded.contains(p) {
                            let dist = (p - center).length_sq();
                            if best.map_or(true, |(b, _)| dist < b) {
                                best = Some((dist, p));
                            }
                        }
                    }
                    if let Some((_, p)) = best {
                        let d = p - center;
                        let len = d.length().max(1e-4);
                        let clamped = if len > radius { d * (radius / len) } else { d };
                        joy_axis = [
                            (clamped.x / radius).clamp(-1.0, 1.0),
                            (clamped.y / radius).clamp(-1.0, 1.0),
                        ];
                        joy_active = true;
                    }
                }
                NodeKind::UiButton => {
                    let hit = self
                        .playtest_pointers
                        .values()
                        .any(|&(px, py)| rect.contains(egui::pos2(px, py)));
                    if hit {
                        let bit = 1u64 << node.id.min(63);
                        new_pressed_mask |= bit;
                        self.ui.pressed_ui_buttons.insert(node.id);
                    }
                }
                _ => {}
            }
        }

        scene.input_x = if joy_active { joy_axis[0] } else { 0.0 };
        scene.input_y = if joy_active { joy_axis[1] } else { 0.0 };
        self.ui.joystick_axis = [scene.input_x, scene.input_y];
        scene.input_pressed_mask = new_pressed_mask;
    }

    fn handle_multi_touch(
        &mut self,
        scene: &mut super::SharedEditorScene,
        pointer_id: i32,
        action: i32,
        x_px: f32,
        y_px: f32,
    ) {
        let ppp = self.pixels_per_point.clamp(1.0, 3.5);
        match action {
            0 | 2 => {
                if x_px.is_finite() && y_px.is_finite() {
                    self.playtest_pointers
                        .insert(pointer_id, (x_px / ppp, y_px / ppp));
                }
            }
            1 | 3 => {
                self.playtest_pointers.remove(&pointer_id);
            }
            _ => return,
        }
        if !self.ui.playtest_running || self.ui.playtest_paused {
            return;
        }
        self.evaluate_playtest_pointers(scene);
    }

    fn render_frame(&mut self) -> bool {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.1);
        self.last_frame = now;
        let inst_fps = (1.0 / dt).clamp(1.0, 240.0);
        self.smoothed_fps = self.smoothed_fps * 0.9 + inst_fps * 0.1;

        let ppp = self.pixels_per_point.clamp(1.0, 3.5);
        let screen_w = self.screen_px[0].max(1);
        let screen_h = self.screen_px[1].max(1);
        let logical_size = egui::vec2(screen_w as f32 / ppp, screen_h as f32 / ppp);

        let mut raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, logical_size)),
            time: Some((now - self.start_time).as_secs_f64()),
            predicted_dt: dt,
            max_texture_side: Some(2048),
            events: std::mem::take(&mut self.pending_events),
            ..Default::default()
        };
        raw_input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);

        let (yaw, pitch) = if let Ok(scene) = super::scene_state().lock() {
            (scene.params.camera_yaw, scene.params.camera_pitch)
        } else {
            (0.0, 0.14)
        };
        let backend_label = super::active_backend_label();

        let mut frame_out = StudioFrameOutput {
            viewport_rect_px: None,
            wants_keyboard: false,
            actions: Vec::new(),
        };
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            frame_out = self.ui.update_frame(
                ctx,
                [screen_w, screen_h],
                ppp,
                self.smoothed_fps,
                backend_label,
                yaw,
                pitch,
            );
        });

        let render_params: LiveSceneParams = if let Ok(mut scene) = super::scene_state().lock() {
            if let Some([vx, vy, vw, vh]) = frame_out.viewport_rect_px {
                if vw > 1.0 && vh > 1.0 {
                    self.last_viewport_rect_logical = [vx / ppp, vy / ppp, vw / ppp, vh / ppp];
                    scene.aspect = vw / vh;
                }
            } else {
                self.last_viewport_rect_logical =
                    [0.0, 0.0, screen_w as f32 / ppp, screen_h as f32 / ppp];
                scene.aspect = screen_w as f32 / screen_h as f32;
            }

            scene.params.gizmo_mode = if self.ui.playtest_running {
                0
            } else {
                self.ui.gizmo_mode.as_u32()
            };
            scene.params.snap_enabled = self.ui.snap_enabled;
            scene.params.selected_node_id = if self.ui.playtest_running {
                None
            } else {
                self.ui.selected_node_id.map(|id| id as u64)
            };
            scene.params.selected_origin = if self.ui.playtest_running {
                None
            } else {
                self.ui
                    .selected_node_id
                    .and_then(|id| self.ui.scene.node_by_id(id))
                    .filter(|n| {
                        !matches!(
                            n.kind,
                            NodeKind::Environment | NodeKind::Script | NodeKind::ScreenGui
                        ) && !n.kind.is_ui()
                            && !n.kind.is_2d()
                    })
                    .map(|n| n.transform.position)
            };

            self.apply_studio_actions(&mut scene, frame_out.actions);
            self.apply_pending_storage_root_if_idle();

            if self.ui.playtest_running {
                self.last_synced_playtest = true;
                if !self.ui.playtest_paused && !self.playtest_pointers.is_empty() {
                    self.evaluate_playtest_pointers(&mut scene);
                }
                if self.ui.dirty {
                    self.sync_playtest_live_edits(&mut scene);
                }
                if !self.ui.playtest_paused {
                    let _ = scene.step_playtest_if_active(dt);
                    self.apply_playtest_outputs(&mut scene);
                }
                if scene.playtest.is_none() {
                    self.ui.playtest_running = false;
                    self.ui.playtest_paused = false;
                    self.stop_audio_requested = true;
                    self.playtest_pointers.clear();
                    if let Some(doc) = self.saved_playtest_doc.take() {
                        self.ui.scene = doc;
                    }
                    if let Some(name) = self.saved_playtest_scene_name.take() {
                        self.ui.active_scene_name = name;
                    }
                    self.ui.dirty = self.saved_playtest_dirty;
                    self.saved_playtest_dirty = false;
                    self.revalidate_selected_node();
                    self.ui.bump_scene_revision();
                    self.ui.sync_to_live_params(&mut scene.params);
                    self.last_synced_revision = self.ui.scene_revision;
                    self.last_synced_playtest = false;
                }
                scene.params.viewport_rect_px = frame_out.viewport_rect_px;
                let mut rp = scene.render_params();
                rp.viewport_rect_px = frame_out.viewport_rect_px;
                rp
            } else {
                if self.last_synced_revision != self.ui.scene_revision || self.last_synced_playtest {
                    self.ui.sync_to_live_params(&mut scene.params);
                    scene.parent_map.clear();
                    for node in &self.ui.scene.nodes {
                        if let Some(pid) = node.parent_id {
                            scene.set_node_parent(node.id as u64, Some(pid as u64));
                        }
                    }
                    self.last_synced_revision = self.ui.scene_revision;
                    self.last_synced_playtest = false;
                }
                scene.params.viewport_rect_px = frame_out.viewport_rect_px;
                let mut rp = scene.render_params();
                rp.viewport_rect_px = frame_out.viewport_rect_px;
                rp
            }
        } else {
            LiveSceneParams::default()
        };

        let primitives = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        #[cfg(target_os = "android")]
        {
            if let Some(backend) = self.renderer.as_mut() {
                match &mut backend.0 {
                    super::LiveBackend::Vulkan(v) => {
                        if let Err(err) = v.render_frame_with_egui(
                            &render_params,
                            full_output.pixels_per_point,
                            &full_output.textures_delta,
                            &primitives,
                        ) {
                            self.ui.log_error(format!("Vulkan render error: {err}"));
                        }
                    }
                    super::LiveBackend::Gles(_) => {
                        backend.0.render_frame_with_egui(
                            &render_params,
                            full_output.pixels_per_point,
                            &full_output.textures_delta,
                            &primitives,
                        );
                    }
                }
            }
            let fps_x10 = (self.smoothed_fps * 10.0).round().clamp(0.0, 2400.0) as u32;
            super::RENDER_FPS_X10.store(fps_x10, Ordering::Relaxed);
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (render_params, primitives, full_output.textures_delta);
        }

        self.wants_keyboard = full_output.platform_output.ime.is_some();
        self.wants_keyboard
    }
}

static STUDIO_HOST: OnceLock<Mutex<StudioHost>> = OnceLock::new();

fn studio_host() -> &'static Mutex<StudioHost> {
    STUDIO_HOST.get_or_init(|| Mutex::new(StudioHost::new()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioSetStorageRoot<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    let root = unowned_env
        .with_env(|env| path.try_to_string(env))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    if root.is_empty() {
        return;
    }
    if let Ok(mut host) = studio_host().lock() {
        let root_path = PathBuf::from(root);
        if host.ui.active_project.is_none() {
            let _ = std::fs::create_dir_all(root_path.join("projects"));
            host.ui.set_storage_root(root_path);
            host.pending_storage_root = None;
        } else {
            host.pending_storage_root = Some(root_path);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnSurfaceCreated<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
    width: jint,
    height: jint,
    density: jfloat,
) {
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
    let initial_params = if let Ok(mut scene) = super::scene_state().lock() {
        scene.aspect = w as f32 / h as f32;
        scene.params.clone()
    } else {
        LiveSceneParams::default()
    };

    if let Ok(mut host) = studio_host().lock() {
        host.screen_px = [w, h];
        host.update_density(density);

        #[cfg(target_os = "android")]
        {
            host.renderer = None;
            super::ACTIVE_BACKEND.store(super::BACKEND_NONE, Ordering::Relaxed);
            if host.active_window != 0 {
                unsafe {
                    ndk_sys::ANativeWindow_release(host.active_window as *mut ndk_sys::ANativeWindow);
                }
            }
            host.active_window = window_addr;
            if host.active_window != 0 {
                let win_ptr = host.active_window as *mut std::ffi::c_void;
                let vk_res = unsafe {
                    bbe_renderer::VulkanLiveRenderer::new_android(win_ptr, w, h, initial_params)
                };
                match vk_res {
                    Ok(vk_r) => {
                        super::ACTIVE_BACKEND.store(super::BACKEND_VULKAN, Ordering::Relaxed);
                        host.renderer = Some(SendBackend(super::LiveBackend::Vulkan(Box::new(vk_r))));
                        host.reset_egui_context();
                    }
                    Err(vk_err) => {
                        host.ui
                            .log_error(format!("Vulkan init failed, falling back to GLES3: {vk_err:?}"));
                        if let Ok(shader) = bbe_renderer::compile_wgsl(
                            bbe_renderer::shader::TRIANGLE_WGSL,
                            "vs_main",
                            "fs_main",
                        ) {
                            let gl_res = unsafe {
                                bbe_renderer::gles::GlesFallbackRenderer::new_android(
                                    win_ptr,
                                    w,
                                    h,
                                    &shader.glsl_vs,
                                    &shader.glsl_fs,
                                )
                            };
                            if let Ok(gl_r) = gl_res {
                                super::ACTIVE_BACKEND
                                    .store(super::BACKEND_GLES3, Ordering::Relaxed);
                                host.renderer =
                                    Some(SendBackend(super::LiveBackend::Gles(Box::new(gl_r))));
                                host.reset_egui_context();
                            }
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (window_addr, initial_params);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnSurfaceChanged<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    width: jint,
    height: jint,
    density: jfloat,
) {
    let w = width.max(1) as u32;
    let h = height.max(1) as u32;
    if let Ok(mut scene) = super::scene_state().lock() {
        scene.aspect = w as f32 / h as f32;
    }
    if let Ok(mut host) = studio_host().lock() {
        host.screen_px = [w, h];
        host.update_density(density);
        #[cfg(target_os = "android")]
        if let Some(backend) = host.renderer.as_mut() {
            backend.0.resize(w, h);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnSurfaceDestroyed<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    #[cfg(target_os = "android")]
    if let Ok(mut host) = studio_host().lock() {
        host.renderer = None;
        super::ACTIVE_BACKEND.store(super::BACKEND_NONE, Ordering::Relaxed);
        if host.active_window != 0 {
            unsafe {
                ndk_sys::ANativeWindow_release(host.active_window as *mut ndk_sys::ANativeWindow);
            }
            host.active_window = 0;
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnPointerEvent<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    action: jint,
    x_px: jfloat,
    y_px: jfloat,
    _pointer_id: jint,
) {
    if let Ok(mut host) = studio_host().lock() {
        host.push_pointer_event(action, x_px, y_px);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnPinchZoom<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    scale_factor: jfloat,
    pan_dx_px: jfloat,
    pan_dy_px: jfloat,
    focus_x_px: jfloat,
    focus_y_px: jfloat,
) {
    if !focus_x_px.is_finite() || !focus_y_px.is_finite() {
        return;
    }
    let (should_update_3d, ppp) = if let Ok(mut host) = studio_host().lock() {
        if host.ui.active_project.is_none()
            || host.ui.playtest_running
            || host.ui.any_modal_open()
        {
            return;
        }
        let ppp = host.pixels_per_point.clamp(1.0, 3.5);
        let [vx, vy, vw, vh] = host.last_viewport_rect_logical;
        if vw <= 1.0 || vh <= 1.0 {
            return;
        }
        let vp_rect = egui::Rect::from_min_size(egui::pos2(vx, vy), egui::vec2(vw, vh));
        let pos = egui::pos2(focus_x_px / ppp, focus_y_px / ppp);
        if !vp_rect.contains(pos) {
            return;
        }
        if host.ui.workspace_mode == WorkspaceMode::Mode2D {
            if scale_factor.is_finite() && scale_factor > 0.0 {
                host.ui.canvas_2d_zoom = (host.ui.canvas_2d_zoom * scale_factor).clamp(0.25, 4.0);
            }
            if pan_dx_px.is_finite() && pan_dy_px.is_finite() {
                host.ui.canvas_2d_pan += egui::vec2(pan_dx_px / ppp, pan_dy_px / ppp);
            }
            (false, ppp)
        } else {
            (true, ppp)
        }
    } else {
        return;
    };
    if !should_update_3d {
        return;
    }
    if let Ok(mut scene) = super::scene_state().lock() {
        if scale_factor.is_finite() && scale_factor > 0.0 {
            let sf = scale_factor.clamp(0.5, 2.0);
            if (sf - 1.0).abs() > 1e-4 {
                scene.params.camera_dist = (scene.params.camera_dist / sf).clamp(0.8, 120.0);
            }
        }
        if pan_dx_px.is_finite() && pan_dy_px.is_finite() {
            let pan_scale = (scene.params.camera_dist * 0.0018).clamp(0.002, 0.25);
            let dx = -(pan_dx_px / ppp) * pan_scale;
            let dy = (pan_dy_px / ppp) * pan_scale;
            if dx.abs() > 1e-5 || dy.abs() > 1e-5 {
                scene.params.pan_camera(dx, dy);
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnBackPressed<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    if let Ok(mut host) = studio_host().lock() {
        let mut actions = Vec::new();
        let ctx = host.egui_ctx.clone();
        let consumed = host.ui.handle_back_pressed(&ctx, &mut actions);
        if !actions.is_empty() {
            if let Ok(mut scene) = super::scene_state().lock() {
                host.apply_studio_actions(&mut scene, actions);
            }
        }
        host.apply_pending_storage_root_if_idle();
        return consumed;
    }
    false
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnTextInput<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) {
    let s = unowned_env
        .with_env(|env| text.try_to_string(env))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    if s.is_empty() {
        return;
    }
    if let Ok(mut host) = studio_host().lock() {
        host.pending_events.push(egui::Event::Text(s));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnKeyEvent<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    android_key_code: jint,
    pressed: jboolean,
) {
    if let Ok(mut host) = studio_host().lock() {
        host.push_key_event(android_key_code, pressed);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioAutoSave<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    if let Ok(mut host) = studio_host().lock() {
        if host.ui.scene_load_failed {
            return;
        }
        if host.ui.playtest_running {
            if host.saved_playtest_dirty || host.ui.dirty {
                if let (Some(proj), Some(mut doc)) = (
                    host.ui.active_project.clone(),
                    host.saved_playtest_doc.clone(),
                ) {
                    let scene_name = host
                        .saved_playtest_scene_name
                        .clone()
                        .unwrap_or_else(|| host.ui.active_scene_name.clone());
                    doc.name = scene_name.clone();
                    if host.ui.storage.save_scene(&proj, &scene_name, &doc).is_ok() {
                        host.saved_playtest_dirty = false;
                        host.ui.dirty = false;
                    }
                }
            }
        } else if host.ui.dirty {
            host.ui.save_active_scene();
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioIsPlaytestRunning<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    if let Ok(host) = studio_host().lock() {
        return host.ui.playtest_running;
    }
    false
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioShouldStopAudio<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    if let Ok(mut host) = studio_host().lock() {
        return host.consume_stop_audio_requested();
    }
    false
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnMultiTouch<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer_id: jint,
    action: jint,
    x_px: jfloat,
    y_px: jfloat,
) {
    if let Ok(mut host) = studio_host().lock() {
        if let Ok(mut scene) = super::scene_state().lock() {
            host.handle_multi_touch(&mut scene, pointer_id, action, x_px, y_px);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioRenderFrame<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    if let Ok(mut host) = studio_host().lock() {
        return host.render_frame();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::StudioHost;
    use crate::SharedEditorScene;
    use bbe_editor_ui::{NodeKind, StudioAction};

    #[test]
    fn studio_host_handles_events_and_renders_frame() {
        let mut host = StudioHost::new();
        host.screen_px = [1920, 1080];
        host.update_density(2.5);
        assert!(host.pixels_per_point >= 1.25 && host.pixels_per_point <= 3.0);

        host.push_pointer_event(0, 100.0, 200.0);
        host.push_pointer_event(2, 120.0, 210.0);
        host.push_pointer_event(1, 120.0, 210.0);
        host.push_key_event(67, true);
        host.push_key_event(66, false);
        assert_eq!(host.pending_events.len(), 8);

        let _wants_kb = host.render_frame();
        assert!(host.pending_events.is_empty());
    }

    #[test]
    fn action_cancel_releases_offscreen() {
        let mut host = StudioHost::new();
        host.ui.gizmo_drag_start = Some([0.5, 0.5]);
        host.push_pointer_event(3, 100.0, 200.0);
        assert_eq!(host.pending_events.len(), 2);
        let expected = egui::pos2(-10_000.0, -10_000.0);
        assert_eq!(host.pending_events[0], egui::Event::PointerGone);
        assert_eq!(
            host.pending_events[1],
            egui::Event::PointerButton {
                pos: expected,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }
        );
        assert!(host.ui.gizmo_drag_start.is_none());
        assert!(host.ui.ui_drag_state.is_none());
        assert!(host.ui.panel_layout.active_splitter.is_none());
    }

    #[test]
    fn ui_button_bitmask_clamps_to_63() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        host.apply_studio_actions(&mut scene, vec![StudioAction::UiButtonState(70, true)]);
        assert_eq!(scene.input_pressed_mask, 1u64 << 63);
        host.apply_studio_actions(&mut scene, vec![StudioAction::UiButtonState(70, false)]);
        assert_eq!(scene.input_pressed_mask, 0);
    }

    #[test]
    fn visibility_toggle_reconstructs_3d_object() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        host.sync_scene_metadata_for_playtest(&mut scene);
        assert!(scene.params.objects.iter().any(|o| o.id == u64::from(cube_id)));

        scene.pending_visibility_updates.push((cube_id, false));
        host.apply_playtest_outputs(&mut scene);
        assert!(!scene.params.objects.iter().any(|o| o.id == u64::from(cube_id)));

        scene.pending_visibility_updates.push((cube_id, true));
        host.apply_playtest_outputs(&mut scene);
        assert!(scene.params.objects.iter().any(|o| o.id == u64::from(cube_id)));
    }

    #[test]
    fn sync_metadata_uses_actual_sprite_half_extents() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let sprite_id = host.ui.scene.add_node(NodeKind::Sprite2D, None);
        if let Some(node) = host.ui.scene.node_by_id_mut(sprite_id) {
            node.node_2d.size = [120.0, 60.0];
        }
        host.sync_scene_metadata_for_playtest(&mut scene);
        let n2 = scene.nodes_2d.get(&u64::from(sprite_id)).expect("sprite2d");
        assert!((n2.half_w - 60.0).abs() < 1e-4);
        assert!((n2.half_h - 30.0).abs() < 1e-4);
    }

    #[test]
    fn tap_pick_empty_sky_clears_selection() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        host.ui.selected_node_id = Some(cube_id);
        scene.params.selected_node_id = Some(u64::from(cube_id));
        scene.params.objects.clear();

        host.apply_studio_actions(&mut scene, vec![StudioAction::TapPick3D(0.0, 0.0)]);
        assert_eq!(host.ui.selected_node_id, None);
        assert_eq!(scene.params.selected_node_id, None);
    }

    #[test]
    fn simultaneous_multi_touch_joystick_and_button_in_playtest() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        host.pixels_per_point = 2.0;
        host.last_viewport_rect_logical = [0.0, 0.0, 600.0, 400.0];
        host.ui.playtest_running = true;
        host.ui.playtest_paused = false;

        let joy_id = host.ui.scene.add_node(NodeKind::UiJoystick, None);
        if let Some(j) = host.ui.scene.node_by_id_mut(joy_id) {
            j.ui.offset_x_pct = 5.0;
            j.ui.offset_y_pct = 55.0;
            j.ui.width_pct = 20.0;
            j.ui.height_pct = 35.0;
        }
        let btn_id = host.ui.scene.add_node(NodeKind::UiButton, None);
        if let Some(b) = host.ui.scene.node_by_id_mut(btn_id) {
            b.ui.offset_x_pct = 75.0;
            b.ui.offset_y_pct = 65.0;
            b.ui.width_pct = 18.0;
            b.ui.height_pct = 20.0;
        }

        let joy_center_x_px = (30.0 + 60.0) * 2.0;
        let joy_center_y_px = (220.0 + 70.0) * 2.0;
        let btn_center_x_px = (450.0 + 54.0) * 2.0;
        let btn_center_y_px = (260.0 + 40.0) * 2.0;

        host.handle_multi_touch(&mut scene, 0, 0, joy_center_x_px + 60.0, joy_center_y_px);
        host.handle_multi_touch(&mut scene, 1, 0, btn_center_x_px, btn_center_y_px);

        assert!(scene.input_x > 0.4, "expected positive joystick X, got {}", scene.input_x);
        assert!(host.ui.joystick_axis[0] > 0.4);
        assert_eq!(scene.input_pressed_mask, 1u64 << btn_id.min(63));
        assert!(host.ui.pressed_ui_buttons.contains(&btn_id));

        host.handle_multi_touch(&mut scene, 1, 1, btn_center_x_px, btn_center_y_px);
        assert_eq!(scene.input_pressed_mask, 0);
        assert!(host.ui.pressed_ui_buttons.is_empty());
        assert!(scene.input_x > 0.4);

        host.handle_multi_touch(&mut scene, 0, 1, joy_center_x_px + 60.0, joy_center_y_px);
        assert_eq!(scene.input_x, 0.0);
        assert_eq!(scene.input_y, 0.0);
        assert_eq!(host.ui.joystick_axis, [0.0, 0.0]);
    }

    #[test]
    fn stop_audio_requested_set_on_stop_and_consumed_once() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        assert!(!host.consume_stop_audio_requested());

        host.playtest_pointers.insert(0, (50.0, 50.0));
        host.apply_studio_actions(&mut scene, vec![StudioAction::StopPlaytest]);
        assert!(host.playtest_pointers.is_empty());
        assert!(host.consume_stop_audio_requested());
        assert!(!host.consume_stop_audio_requested());
    }

    #[test]
    fn reset_egui_context_reemits_font_atlas_on_next_frame() {
        let mut host = StudioHost::new();
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 360.0),
            )),
            max_texture_side: Some(2048),
            ..Default::default()
        };
        let first = host.egui_ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("first");
            });
        });
        assert!(
            first
                .textures_delta
                .set
                .iter()
                .any(|(id, delta)| *id == egui::TextureId::Managed(0) && delta.pos.is_none())
        );

        let second = host.egui_ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("first");
            });
        });
        assert!(
            !second
                .textures_delta
                .set
                .iter()
                .any(|(id, delta)| *id == egui::TextureId::Managed(0) && delta.pos.is_none())
        );

        host.reset_egui_context();
        raw.time = Some(1.0);
        let after_reset = host.egui_ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("after reset");
            });
        });
        assert!(
            after_reset
                .textures_delta
                .set
                .iter()
                .any(|(id, delta)| *id == egui::TextureId::Managed(0) && delta.pos.is_none())
        );
    }

    #[test]
    fn wants_keyboard_only_true_for_focused_text_edit() {
        let mut host = StudioHost::new();
        host.screen_px = [1280, 720];
        host.update_density(2.0);
        assert!(!host.render_frame());

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 360.0),
            )),
            max_texture_side: Some(2048),
            ..Default::default()
        };

        let mut slider_val = 0.5_f32;
        let btn_output = host.egui_ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let btn = ui.button("Click");
                btn.request_focus();
                ui.add(egui::Slider::new(&mut slider_val, 0.0..=1.0));
            });
        });
        assert!(btn_output.platform_output.ime.is_none());

        let mut text = String::from("hello");
        let text_output = host.egui_ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let resp = ui.text_edit_singleline(&mut text);
                resp.request_focus();
            });
        });
        assert!(text_output.platform_output.ime.is_some());
    }

    #[test]
    fn focus_node_and_child_script_binding_work() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(cube_id) {
            n.transform.position = [4.0, 2.0, -3.0];
            n.transform.scale = [2.0, 4.0, 1.0];
        }
        let script_id = host.ui.scene.add_node(NodeKind::Script, Some(cube_id));
        if let Some(s) = host.ui.scene.node_by_id_mut(script_id) {
            s.script_source = "on once { log(1) }".to_owned();
        }
        let hidden_script_id = host.ui.scene.add_node(NodeKind::Script, None);
        if let Some(s) = host.ui.scene.node_by_id_mut(hidden_script_id) {
            s.visible = false;
            s.script_source = "on once { log(2) }".to_owned();
        }

        host.apply_studio_actions(&mut scene, vec![StudioAction::FocusNode(cube_id)]);
        assert_eq!(scene.params.camera_target, [4.0, 2.0, -3.0]);
        assert!((scene.params.camera_dist - 14.0).abs() < 1e-4);

        host.sync_scene_metadata_for_playtest(&mut scene);
        assert!(scene.node_scripts.contains_key(&u64::from(cube_id)));
        assert!(!scene.node_scripts.contains_key(&u64::from(script_id)));
        assert!(!scene.node_scripts.contains_key(&u64::from(hidden_script_id)));
    }
}
