use bbe_editor_ui::{
    BbeStudioUi, NodeKind, SceneDocument, StudioAction, StudioFrameOutput, WorkspaceMode,
};
use bbe_engine::playtest::TriggerZoneConfig;
use bbe_renderer::{LiveLight, LiveSceneObject, LiveSceneParams};
use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jfloat, jint};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[cfg(target_os = "android")]
use std::sync::atomic::Ordering;

#[cfg(target_os = "android")]
struct SendBackend(super::LiveBackend);

#[cfg(target_os = "android")]
unsafe impl Send for SendBackend {}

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
    #[cfg(target_os = "android")]
    renderer: Option<SendBackend>,
    #[cfg(target_os = "android")]
    active_window: usize,
}

impl StudioHost {
    fn new() -> Self {
        let now = Instant::now();
        Self {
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
            #[cfg(target_os = "android")]
            renderer: None,
            #[cfg(target_os = "android")]
            active_window: 0,
        }
    }

    fn update_density(&mut self, density: f32) {
        if density.is_finite() && density > 0.0 {
            self.pixels_per_point = (density * 0.85).clamp(1.25, 3.0);
        }
    }

    fn revalidate_selected_node(&mut self) {
        if let Some(sel) = self.ui.selected_node_id {
            if self.ui.scene.node_by_id(sel).is_none() {
                self.ui.selected_node_id = self.ui.scene.environment_id();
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

        if let Some(sun) = self
            .ui
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::SunLight)
        {
            params.sun_enabled = sun.visible && sun.light.enabled;
            params.sun_intensity = sun.light.intensity;
            params.cast_shadows = sun.light.cast_shadows;
        } else {
            params.sun_enabled = true;
            params.sun_intensity = 1.0;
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
        params.ao_intensity = if pp.ao_enabled { pp.ao_intensity } else { 1.0 };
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
                params.lights.push(LiveLight {
                    id: node.id as u64,
                    position: node.transform.position,
                    color: node.light.color,
                    intensity: node.light.intensity,
                    range: node.light.range,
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
                self.pending_events.push(egui::Event::PointerMoved(offscreen));
                self.pending_events.push(egui::Event::PointerButton {
                    pos: offscreen,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                self.pending_events.push(egui::Event::PointerGone);
            }
            _ => {}
        }
    }

    fn push_key_event(&mut self, android_key_code: i32, pressed: bool) {
        let key = match android_key_code {
            67 => Some(egui::Key::Backspace),
            66 => Some(egui::Key::Enter),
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
                scene.node_scripts.insert(nid, node.script_source.clone());
            }
            if node.kind.is_3d_mesh() && node.physics.enabled {
                scene.set_node_physics(
                    nid,
                    true,
                    node.physics.is_static,
                    node.physics.mass,
                    node.physics.restitution,
                    node.physics.gravity_scale,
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
                StudioAction::TapPick3D(nx, ny) => {
                    let hit = scene.pick_node(nx, ny);
                    self.ui.selected_node_id = hit.map(|id| id as u32);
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
                    self.sync_scene_metadata_for_playtest(scene);
                    let script = self.ui.scene.main_script.clone();
                    let msg = scene.set_playtest_mode(true, &script);
                    if !msg.starts_with("OK:") {
                        self.ui.log_error(msg);
                        self.ui.playtest_running = false;
                        self.ui.playtest_paused = false;
                        if let Some(doc) = self.saved_playtest_doc.take() {
                            self.ui.scene = doc;
                        }
                        self.revalidate_selected_node();
                    }
                }
                StudioAction::PausePlaytest => {
                    scene.set_playtest_paused(self.ui.playtest_paused);
                }
                StudioAction::StopPlaytest => {
                    let _ = scene.set_playtest_mode(false, "");
                    if let Some(doc) = self.saved_playtest_doc.take() {
                        self.ui.scene = doc;
                    }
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
                    self.ui.sync_to_live_params(&mut scene.params);
                    let out_str = out_path.to_string_lossy().to_string();
                    let msg = scene.export_project_pak(
                        &app_name,
                        &package_id,
                        &out_str,
                        &self.ui.scene.main_script,
                    );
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
                        scene.params.objects.push(LiveSceneObject {
                            id: u64::from(nid),
                            shape,
                            position: node.transform.position,
                            rotation_deg: node.transform.rotation_deg,
                            scale: node.transform.scale,
                            base_color: node.material.base_color,
                            metallic: node.material.metallic,
                            roughness: node.material.roughness,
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
            if let Some([_, _, vw, vh]) = frame_out.viewport_rect_px {
                if vw > 1.0 && vh > 1.0 {
                    scene.aspect = vw / vh;
                }
            } else {
                scene.aspect = screen_w as f32 / screen_h as f32;
            }

            self.apply_studio_actions(&mut scene, frame_out.actions);

            if self.ui.playtest_running {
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
                    if let Some(doc) = self.saved_playtest_doc.take() {
                        self.ui.scene = doc;
                    }
                    self.revalidate_selected_node();
                    self.ui.sync_to_live_params(&mut scene.params);
                }
                scene.params.viewport_rect_px = frame_out.viewport_rect_px;
                let mut rp = scene.render_params();
                rp.viewport_rect_px = frame_out.viewport_rect_px;
                rp
            } else {
                self.ui.sync_to_live_params(&mut scene.params);
                scene.parent_map.clear();
                for node in &self.ui.scene.nodes {
                    if let Some(pid) = node.parent_id {
                        scene.set_node_parent(node.id as u64, Some(pid as u64));
                    }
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
                backend.0.render_frame_with_egui(
                    &render_params,
                    full_output.pixels_per_point,
                    &full_output.textures_delta,
                    &primitives,
                );
            }
            let fps_x10 = (self.smoothed_fps * 10.0).round().clamp(0.0, 2400.0) as u32;
            super::RENDER_FPS_X10.store(fps_x10, Ordering::Relaxed);
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (render_params, primitives, full_output.textures_delta);
        }

        self.wants_keyboard = frame_out.wants_keyboard;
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
        if host.ui.active_project.is_none() {
            let root_path = PathBuf::from(root);
            let _ = std::fs::create_dir_all(root_path.join("projects"));
            host.ui.set_storage_root(root_path);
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
) {
    let (should_update_3d, ppp) = if let Ok(mut host) = studio_host().lock() {
        if host.ui.active_project.is_none() || host.ui.playtest_running {
            return;
        }
        let ppp = host.pixels_per_point.clamp(1.0, 3.5);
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
            let dz = ((1.0 - scale_factor) * 4.0).clamp(-3.0, 3.0);
            if dz.abs() > 1e-4 {
                scene.params.orbit(0.0, 0.0, dz);
            }
        }
        if pan_dx_px.is_finite() && pan_dy_px.is_finite() {
            let dx = -(pan_dx_px / ppp) * 0.012;
            let dy = (pan_dy_px / ppp) * 0.012;
            if dx.abs() > 1e-5 || dy.abs() > 1e-5 {
                scene.params.pan_camera(dx, dy);
            }
        }
    }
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
        host.push_pointer_event(3, 100.0, 200.0);
        assert_eq!(host.pending_events.len(), 3);
        let expected = egui::pos2(-10_000.0, -10_000.0);
        assert_eq!(host.pending_events[0], egui::Event::PointerMoved(expected));
        assert_eq!(
            host.pending_events[1],
            egui::Event::PointerButton {
                pos: expected,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }
        );
        assert_eq!(host.pending_events[2], egui::Event::PointerGone);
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
}
