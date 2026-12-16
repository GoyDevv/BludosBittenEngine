use crate::bottom_dock::render_bottom_dock;
use crate::explorer::render_explorer_panel;
use crate::model::{
    GizmoMode, NodeKind, PlaytestWindowMode, ProjectSettings, SceneDocument, StorageManager,
    UndoStack, WorkspaceMode,
};
use crate::playtest::{rect_to_px, render_fullscreen_playtest, render_windowed_playtest};
use crate::properties::render_properties_panel;
use crate::theme::{Palette, apply_studio_theme};
use crate::viewport::{render_2d_canvas, render_3d_viewport_overlay};
use bbe_bb::{LineIndex, compile_source};
use bbe_engine::PlaytestState;
use bbe_renderer::mesh::{LiveLight, LiveSceneObject};
use bbe_renderer::vulkan_live::{LiveSceneParams, PlaytestCameraOverride};
use egui::{
    Align, Align2, Button, CentralPanel, Color32, ComboBox, CornerRadius, Frame, Grid, Layout,
    Margin, Pos2, Rect, RichText, ScrollArea, Stroke, TopBottomPanel, Vec2, Window, pos2, vec2,
};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum StudioAction {
    OrbitCamera(f32, f32),
    PanCamera(f32, f32),
    ZoomCamera(f32),
    SnapCameraView(f32, f32),
    StartPlaytest,
    PausePlaytest,
    StopPlaytest,
    ExportBbpak {
        app_name: String,
        package_id: String,
        out_path: PathBuf,
    },
    TapPick3D(f32, f32),
    DragGizmo3D {
        start_nx: f32,
        start_ny: f32,
        end_nx: f32,
        end_ny: f32,
    },
    UiInputAxis(f32, f32),
    UiButtonState(u32, bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioFrameOutput {
    pub viewport_rect_px: Option<[f32; 4]>,
    pub wants_keyboard: bool,
    pub actions: Vec<StudioAction>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BottomTab {
    Output,
    Assets,
    Script,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScriptTab {
    Main,
    Node(u32),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ConsoleLevel {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct ConsoleEntry {
    pub level: ConsoleLevel,
    pub message: String,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UiResizeCorner {
    TopLeft = 0,
    TopRight = 1,
    BottomLeft = 2,
    BottomRight = 3,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UiDragMode {
    Move,
    Resize(UiResizeCorner),
}

#[derive(Copy, Clone, Debug)]
pub struct UiDragState {
    pub node_id: u32,
    pub mode: UiDragMode,
    pub start_pointer: Pos2,
    pub start_offset_pct: [f32; 2],
    pub start_size_pct: [f32; 2],
}

pub struct BbeStudioUi {
    pub storage: StorageManager,
    pub active_project: Option<String>,
    pub active_scene_name: String,
    pub project_settings: ProjectSettings,
    pub scene: SceneDocument,
    pub dirty: bool,
    pub undo_stack: UndoStack,
    pub selected_node_id: Option<u32>,
    pub workspace_mode: WorkspaceMode,
    pub ui_overlay_enabled: bool,
    pub gizmo_mode: GizmoMode,
    pub snap_enabled: bool,
    pub show_grid: bool,
    pub wireframe: bool,
    pub is_ortho: bool,
    pub show_stats: bool,
    pub fps_history: VecDeque<f32>,
    pub explorer_minimized: bool,
    pub properties_minimized: bool,
    pub bottom_expanded: bool,
    pub bottom_tab: BottomTab,
    pub active_script_tab: ScriptTab,
    pub explorer_search: String,
    pub add_node_popup_open: bool,
    pub new_project_name: String,
    pub new_project_template: String,
    pub new_scene_name: String,
    pub new_scene_modal: bool,
    pub settings_modal: bool,
    pub save_prefab_modal: bool,
    pub prefab_name_buf: String,
    pub tilemap_erase_mode: bool,
    pub console_logs: Vec<ConsoleEntry>,
    pub playtest_running: bool,
    pub playtest_paused: bool,
    pub playtest_window_mode: PlaytestWindowMode,
    pub playtest_window_rect: Rect,
    pub playtest_2d_elapsed: f32,
    pub canvas_2d_pan: Vec2,
    pub canvas_2d_zoom: f32,
    pub ui_drag_state: Option<UiDragState>,
    pub gizmo_drag_start: Option<[f32; 2]>,
    pub particle_burst_timer: f32,
    pub syntax_diagnostics: Vec<String>,
    pub joystick_axis: [f32; 2],
    pub pressed_ui_buttons: HashSet<u32>,
    theme_applied: bool,
    syntax_cache_src: String,
}

impl BbeStudioUi {
    pub fn new(storage_root: PathBuf) -> Self {
        let mut scene = SceneDocument::default();
        let env_id = scene.ensure_hierarchy_roots();
        let ui_overlay_enabled = scene.screen_gui_id().is_some();
        let mut studio = Self {
            storage: StorageManager::new(storage_root),
            active_project: None,
            active_scene_name: "Main".to_string(),
            project_settings: ProjectSettings::default(),
            scene,
            dirty: false,
            undo_stack: UndoStack::default(),
            selected_node_id: Some(env_id),
            workspace_mode: WorkspaceMode::Mode3D,
            ui_overlay_enabled,
            gizmo_mode: GizmoMode::Move,
            snap_enabled: false,
            show_grid: true,
            wireframe: false,
            is_ortho: false,
            show_stats: false,
            fps_history: VecDeque::with_capacity(30),
            explorer_minimized: false,
            properties_minimized: false,
            bottom_expanded: false,
            bottom_tab: BottomTab::Output,
            active_script_tab: ScriptTab::Main,
            explorer_search: String::new(),
            add_node_popup_open: false,
            new_project_name: "MyGame".to_string(),
            new_project_template: "empty_3d".to_string(),
            new_scene_name: "Level2".to_string(),
            new_scene_modal: false,
            settings_modal: false,
            save_prefab_modal: false,
            prefab_name_buf: String::new(),
            tilemap_erase_mode: false,
            console_logs: vec![ConsoleEntry {
                level: ConsoleLevel::Info,
                message: "BludosBittenEngine Studio ready.".to_string(),
            }],
            playtest_running: false,
            playtest_paused: false,
            playtest_window_mode: PlaytestWindowMode::Fullscreen,
            playtest_window_rect: Rect::from_min_size(pos2(260.0, 72.0), vec2(560.0, 340.0)),
            playtest_2d_elapsed: 0.0,
            canvas_2d_pan: Vec2::ZERO,
            canvas_2d_zoom: 1.0,
            ui_drag_state: None,
            gizmo_drag_start: None,
            particle_burst_timer: 0.0,
            syntax_diagnostics: Vec::new(),
            joystick_axis: [0.0, 0.0],
            pressed_ui_buttons: HashSet::new(),
            theme_applied: false,
            syntax_cache_src: String::new(),
        };
        studio.refresh_syntax_check();
        studio
    }

    pub fn playtest_state(&self) -> PlaytestState {
        if !self.playtest_running {
            PlaytestState::Stopped
        } else if self.playtest_paused {
            PlaytestState::Paused
        } else {
            PlaytestState::Running
        }
    }

    pub fn set_storage_root(&mut self, root: PathBuf) {
        self.storage.set_root(root);
    }

    pub fn open_project(&mut self, project: &str) {
        self.project_settings = self.storage.load_project_settings(project);
        let scenes = self.storage.list_scenes(project);
        let first_scene = scenes
            .first()
            .cloned()
            .unwrap_or_else(|| "Main".to_string());
        match self.storage.load_scene(project, &first_scene) {
            Ok(doc) => {
                self.scene = doc;
            }
            Err(_) => {
                self.scene = SceneDocument::from_template(&first_scene, "empty_3d");
                let _ = self.storage.save_scene(project, &first_scene, &self.scene);
            }
        }
        self.active_project = Some(project.to_string());
        self.active_scene_name = first_scene;
        self.selected_node_id = self.scene.environment_id();
        self.playtest_running = false;
        self.playtest_paused = false;
        self.undo_stack.clear();
        self.dirty = false;
        self.sync_ui_overlay_default();
        self.active_script_tab = ScriptTab::Main;
        self.refresh_syntax_check();
        self.log_info(format!("Opened project '{project}'"));
    }

    pub fn sync_ui_overlay_default(&mut self) {
        if self.scene.screen_gui_id().is_some() {
            self.ui_overlay_enabled = true;
        }
    }

    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.scene.clone());
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.undo(self.scene.clone()) {
            self.scene = prev;
            self.scene.ensure_hierarchy_roots();
            self.dirty = true;
            if let Some(sel) = self.selected_node_id {
                if self.scene.node_by_id(sel).is_none() {
                    self.selected_node_id = self.scene.environment_id();
                }
            }
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.undo_stack.redo(self.scene.clone()) {
            self.scene = next;
            self.scene.ensure_hierarchy_roots();
            self.dirty = true;
        }
    }

    pub fn add_node_and_select(&mut self, kind: NodeKind) -> u32 {
        self.push_undo();
        let id = self.scene.add_node(kind, self.selected_node_id);
        self.selected_node_id = Some(id);
        if kind.is_ui_or_root() {
            self.ui_overlay_enabled = true;
        }
        if kind.is_2d() {
            self.workspace_mode = WorkspaceMode::Mode2D;
        }
        self.dirty = true;
        self.log_info(format!("Added {}", kind.display_name()));
        id
    }

    pub fn duplicate_selected_or(&mut self, id: u32) {
        self.push_undo();
        if let Some(new_id) = self.scene.duplicate_node(id) {
            self.selected_node_id = Some(new_id);
            self.dirty = true;
            self.log_info(format!("Duplicated node #{id}"));
        }
    }

    pub fn delete_node_by_id(&mut self, id: u32) {
        self.push_undo();
        if self.scene.remove_node(id) {
            if self.selected_node_id == Some(id) {
                self.selected_node_id = self.scene.environment_id();
            }
            if matches!(self.active_script_tab, ScriptTab::Node(nid) if nid == id) {
                self.active_script_tab = ScriptTab::Main;
            }
            self.dirty = true;
            self.log_info(format!("Deleted node #{id}"));
        }
    }

    pub fn save_active_scene(&mut self) {
        let Some(proj) = self.active_project.clone() else {
            return;
        };
        let scene_name = self.active_scene_name.clone();
        self.scene.name = scene_name.clone();
        match self.storage.save_scene(&proj, &scene_name, &self.scene) {
            Ok(()) => {
                self.dirty = false;
                self.log_info(format!("Saved scene '{scene_name}'"));
            }
            Err(e) => self.log_error(format!("Save failed: {e}")),
        }
    }

    pub fn start_playtest(&mut self, actions: &mut Vec<StudioAction>) {
        self.playtest_running = true;
        self.playtest_paused = false;
        self.playtest_window_mode = PlaytestWindowMode::Fullscreen;
        self.playtest_2d_elapsed = 0.0;
        self.joystick_axis = [0.0, 0.0];
        self.pressed_ui_buttons.clear();
        actions.push(StudioAction::StartPlaytest);
        self.log_info("Playtest started.");
    }

    pub fn toggle_pause_playtest(&mut self, actions: &mut Vec<StudioAction>) {
        if !self.playtest_running {
            return;
        }
        self.playtest_paused = !self.playtest_paused;
        actions.push(StudioAction::PausePlaytest);
    }

    pub fn stop_playtest(&mut self, actions: &mut Vec<StudioAction>) {
        self.playtest_running = false;
        self.playtest_paused = false;
        self.joystick_axis = [0.0, 0.0];
        actions.push(StudioAction::UiInputAxis(0.0, 0.0));
        let mut released: Vec<u32> = self.pressed_ui_buttons.drain().collect();
        released.sort_unstable();
        for id in released {
            actions.push(StudioAction::UiButtonState(id, false));
        }
        actions.push(StudioAction::StopPlaytest);
        self.log_info("Playtest stopped.");
    }

    pub fn active_script_str(&self) -> &str {
        match self.active_script_tab {
            ScriptTab::Main => &self.scene.main_script,
            ScriptTab::Node(id) => self
                .scene
                .node_by_id(id)
                .map(|n| n.script_source.as_str())
                .unwrap_or(&self.scene.main_script),
        }
    }

    pub fn active_script_mut(&mut self) -> &mut String {
        match self.active_script_tab {
            ScriptTab::Main => &mut self.scene.main_script,
            ScriptTab::Node(id) => {
                if self.scene.node_by_id(id).is_some() {
                    &mut self
                        .scene
                        .node_by_id_mut(id)
                        .expect("node verified above")
                        .script_source
                } else {
                    &mut self.scene.main_script
                }
            }
        }
    }

    pub fn refresh_syntax_check(&mut self) {
        let src = self.active_script_str().to_string();
        if src == self.syntax_cache_src {
            return;
        }
        self.syntax_cache_src = src.clone();
        self.syntax_diagnostics.clear();
        if src.trim().is_empty() {
            return;
        }
        if let Err(diags) = compile_source(&src) {
            let lines = LineIndex::new(&src);
            for d in diags {
                let (line, col) = lines.line_col(d.span.start);
                self.syntax_diagnostics
                    .push(format!("L{line}:{col} {}", d.message));
            }
        }
    }

    pub fn log_info(&mut self, msg: impl Into<String>) {
        self.push_log(ConsoleLevel::Info, msg.into());
    }

    pub fn log_error(&mut self, msg: impl Into<String>) {
        self.push_log(ConsoleLevel::Error, msg.into());
    }

    fn push_log(&mut self, level: ConsoleLevel, message: String) {
        self.console_logs.push(ConsoleEntry { level, message });
        if self.console_logs.len() > 200 {
            let excess = self.console_logs.len() - 200;
            self.console_logs.drain(0..excess);
        }
    }

    pub fn sync_to_live_params(&self, params: &mut LiveSceneParams) {
        let env = &self.scene.environment;
        params.sky_mode = env.sky_mode;
        params.time_of_day_hours = env.time_of_day;
        params.turbidity = env.turbidity;
        params.atmosphere_density = env.atmosphere;
        params.sun_angle_deg = env.sun_angle;
        params.gi_intensity = env.gi_intensity;
        params.exposure = env.exposure;
        params.fog_enabled = env.fog_enabled;
        params.fog_color = env.fog_color;
        params.fog_density = env.fog_density.max(0.0);

        if let Some(sun) = self
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::SunLight)
        {
            let sun_vis = self.scene.is_effectively_visible(sun.id) && sun.light.enabled;
            params.sun_enabled = sun_vis;
            params.sun_intensity = sun.light.intensity;
            params.sun_color = if sun_vis {
                sun.light.color
            } else {
                [1.0, 0.96, 0.90]
            };
            params.cast_shadows = sun.light.cast_shadows;
        } else {
            params.sun_enabled = true;
            params.sun_intensity = 1.0;
            params.sun_color = [1.0, 0.96, 0.90];
            params.cast_shadows = true;
        }

        let pp = &self.scene.post_process;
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

        params.show_grid = self.show_grid && !self.playtest_running;
        params.shading_mode = if self.wireframe { 1 } else { 0 };
        params.is_ortho = self.is_ortho;
        params.snap_enabled = self.snap_enabled;
        params.gizmo_mode = if self.playtest_running {
            0
        } else {
            self.gizmo_mode.as_u32()
        };
        params.selected_node_id = if self.playtest_running {
            None
        } else {
            self.selected_node_id.map(|id| id as u64)
        };

        params.active_camera_override = if self.playtest_running {
            self.scene
                .nodes
                .iter()
                .find(|n| self.scene.is_effectively_visible(n.id) && n.kind == NodeKind::Camera && n.camera.is_active)
                .map(|cam| PlaytestCameraOverride {
                    position: cam.transform.position,
                    rotation_deg: cam.transform.rotation_deg,
                    fov_deg: cam.camera.fov_deg,
                    near_clip: cam.camera.near_clip,
                    far_clip: cam.camera.far_clip,
                })
        } else {
            None
        };

        params.objects.clear();
        params.lights.clear();
        for node in &self.scene.nodes {
            if !self.scene.is_effectively_visible(node.id) {
                continue;
            }
            if let Some(shape) = node.kind.primitive_shape() {
                let em = node.material.emissive.max(0.0);
                let c = node.material.base_color;
                params.objects.push(LiveSceneObject {
                    id: node.id as u64,
                    shape,
                    position: node.transform.position,
                    rotation_deg: node.transform.rotation_deg,
                    scale: node.transform.scale,
                    base_color: c,
                    metallic: node.material.metallic,
                    roughness: node.material.roughness,
                    emissive: [c[0] * em, c[1] * em, c[2] * em],
                });
            } else if matches!(node.kind, NodeKind::PointLight | NodeKind::SpotLight)
                && node.light.enabled
            {
                let (direction, spot_angle_deg) = if node.kind == NodeKind::SpotLight {
                    (
                        spot_direction_from_euler_deg(node.transform.rotation_deg),
                        node.light.spot_angle_deg.clamp(5.0, 85.0),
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

    pub fn update_frame(
        &mut self,
        ctx: &egui::Context,
        screen_px: [u32; 2],
        pixels_per_point: f32,
        fps: f32,
        backend_label: &str,
        camera_yaw: f32,
        camera_pitch: f32,
    ) -> StudioFrameOutput {
        if !self.theme_applied {
            apply_studio_theme(ctx);
            self.theme_applied = true;
        }

        if fps.is_finite() && fps > 0.0 {
            if self.fps_history.len() >= 30 {
                self.fps_history.pop_front();
            }
            self.fps_history.push_back(fps);
        }

        if self.particle_burst_timer > 0.0 {
            self.particle_burst_timer =
                (self.particle_burst_timer - ctx.input(|i| i.stable_dt.clamp(0.0, 0.05))).max(0.0);
        }

        let mut actions = Vec::new();

        if self.active_project.is_none() {
            self.render_project_manager(ctx);
            return StudioFrameOutput {
                viewport_rect_px: Some([0.0, 0.0, 0.0, 0.0]),
                wants_keyboard: ctx.wants_keyboard_input(),
                actions,
            };
        }

        if self.playtest_running && self.playtest_window_mode == PlaytestWindowMode::Fullscreen {
            let vp = render_fullscreen_playtest(self, ctx, screen_px, &mut actions);
            return StudioFrameOutput {
                viewport_rect_px: vp,
                wants_keyboard: ctx.wants_keyboard_input(),
                actions,
            };
        }

        self.render_top_bar(ctx, &mut actions);
        render_bottom_dock(self, ctx);
        render_explorer_panel(self, ctx);
        render_properties_panel(self, ctx);

        let mut center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
        let central_frame = match self.workspace_mode {
            WorkspaceMode::Mode3D => Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(Margin::ZERO),
            WorkspaceMode::Mode2D => Frame::new()
                .fill(Palette::BG_DEEP)
                .inner_margin(Margin::ZERO),
        };

        CentralPanel::default()
            .frame(central_frame)
            .show(ctx, |ui| {
                let vp_rect = ui.available_rect_before_wrap();
                match self.workspace_mode {
                    WorkspaceMode::Mode3D => {
                        center_vp_px = Some(rect_to_px(vp_rect, screen_px, pixels_per_point));
                        if !self.playtest_running {
                            render_3d_viewport_overlay(
                                self,
                                ui,
                                vp_rect,
                                fps,
                                backend_label,
                                camera_yaw,
                                camera_pitch,
                                &mut actions,
                            );
                        }
                    }
                    WorkspaceMode::Mode2D => {
                        center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
                        if !self.playtest_running {
                            render_2d_canvas(self, ui, vp_rect, false, &mut actions);
                        }
                    }
                }
            });

        let viewport_rect_px = if self.playtest_running
            && self.playtest_window_mode == PlaytestWindowMode::Windowed
        {
            render_windowed_playtest(self, ctx, screen_px, pixels_per_point, &mut actions)
        } else {
            center_vp_px
        };

        self.render_modals(ctx);

        StudioFrameOutput {
            viewport_rect_px,
            wants_keyboard: ctx.wants_keyboard_input(),
            actions,
        }
    }

    fn render_project_manager(&mut self, ctx: &egui::Context) {
        CentralPanel::default()
            .frame(Frame::new().fill(Palette::BG_DEEP).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("BludosBittenEngine Studio")
                            .size(18.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Storage: {}", self.storage.root().display()))
                                .size(11.0)
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                });
                ui.add_space(10.0);

                ui.columns(2, |cols| {
                    Frame::new()
                        .fill(Palette::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(&mut cols[0], |ui| {
                            ui.label(
                                RichText::new("Projects")
                                    .size(13.0)
                                    .strong()
                                    .color(Palette::AMBER),
                            );
                            ui.add_space(6.0);
                            let projects = self.storage.list_projects();
                            let mut to_open: Option<String> = None;
                            let mut to_delete: Option<String> = None;
                            ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                                if projects.is_empty() {
                                    ui.label(
                                        RichText::new("No projects yet. Create one on the right.")
                                            .size(11.5)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                }
                                for proj in &projects {
                                    Frame::new()
                                        .fill(Palette::BG_SURFACE)
                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                        .corner_radius(CornerRadius::same(3))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(proj)
                                                        .size(12.5)
                                                        .strong()
                                                        .color(Palette::TEXT_PRIMARY),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new("Delete")
                                                                        .size(11.0)
                                                                        .color(Palette::DANGER),
                                                                )
                                                                .min_size(vec2(54.0, 24.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            to_delete = Some(proj.clone());
                                                        }
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new("Open")
                                                                        .size(11.0)
                                                                        .strong(),
                                                                )
                                                                .fill(Palette::ACCENT_SOFT)
                                                                .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                                                                .min_size(vec2(54.0, 24.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            to_open = Some(proj.clone());
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            });
                            if let Some(p) = to_delete {
                                let _ = self.storage.delete_project(&p);
                            }
                            if let Some(p) = to_open {
                                self.open_project(&p);
                            }
                        });

                    Frame::new()
                        .fill(Palette::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(&mut cols[1], |ui| {
                            ui.label(
                                RichText::new("New Project")
                                    .size(13.0)
                                    .strong()
                                    .color(Palette::ACCENT),
                            );
                            ui.add_space(6.0);
                            Grid::new("new_proj_grid")
                                .num_columns(2)
                                .spacing([8.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label(RichText::new("Name").color(Palette::TEXT_MUTED));
                                    ui.text_edit_singleline(&mut self.new_project_name);
                                    ui.end_row();

                                    ui.label(RichText::new("Template").color(Palette::TEXT_MUTED));
                                    ComboBox::from_id_salt("new_proj_tpl")
                                        .selected_text(template_display(&self.new_project_template))
                                        .show_ui(ui, |ui| {
                                            for (k, lbl) in [
                                                ("empty_3d", "Empty 3D"),
                                                ("3d_physics", "3D Physics"),
                                                ("2d_platformer", "2D Platformer"),
                                                ("day_night", "Day / Night"),
                                            ] {
                                                ui.selectable_value(
                                                    &mut self.new_project_template,
                                                    k.to_string(),
                                                    lbl,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                });
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    Button::new(RichText::new("Create & Open").strong())
                                        .fill(Palette::ACCENT_SOFT)
                                        .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                                        .min_size(vec2(120.0, 28.0)),
                                )
                                .clicked()
                            {
                                let name = self.new_project_name.clone();
                                let tpl = self.new_project_template.clone();
                                if let Ok(settings) = self.storage.create_project(&name, &tpl) {
                                    let proj_name = settings.app_name;
                                    self.open_project(&proj_name);
                                    if tpl == "2d_platformer" {
                                        self.workspace_mode = WorkspaceMode::Mode2D;
                                    } else {
                                        self.workspace_mode = WorkspaceMode::Mode3D;
                                    }
                                }
                            }
                        });
                });
            });
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, actions: &mut Vec<StudioAction>) {
        TopBottomPanel::top("bbe_top_menu_bar")
            .exact_height(34.0)
            .frame(
                Frame::new()
                    .fill(Palette::BG_DEEP)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(6, 4)),
            )
            .show(ctx, |ui| {
                ScrollArea::horizontal()
                    .id_salt("bbe_top_bar_scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(Button::new(RichText::new("Home").size(11.0)).min_size(vec2(46.0, 24.0)))
                        .clicked()
                    {
                        if self.playtest_running {
                            self.stop_playtest(actions);
                        }
                        self.active_project = None;
                        return;
                    }

                    let proj_label = self
                        .active_project
                        .clone()
                        .unwrap_or_else(|| "Project".to_string());
                    let scene_menu_title = format!("{proj_label} / {}", self.active_scene_name);
                    ui.menu_button(
                        RichText::new(scene_menu_title)
                            .size(11.5)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                        |ui| {
                            let scenes = self
                                .active_project
                                .as_deref()
                                .map(|p| self.storage.list_scenes(p))
                                .unwrap_or_default();
                            let mut switch_to: Option<String> = None;
                            let mut delete_scene: Option<String> = None;
                            for sc in &scenes {
                                ui.horizontal(|ui| {
                                    if ui
                                        .selectable_label(sc == &self.active_scene_name, sc)
                                        .clicked()
                                    {
                                        switch_to = Some(sc.clone());
                                        ui.close_menu();
                                    }
                                    if scenes.len() > 1
                                        && ui
                                            .small_button(RichText::new("×").color(Palette::DANGER))
                                            .clicked()
                                    {
                                        delete_scene = Some(sc.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                            ui.separator();
                            if ui.button("+ New Scene").clicked() {
                                self.new_scene_modal = true;
                                ui.close_menu();
                            }
                            if let Some(sc) = switch_to {
                                if let Some(proj) = self.active_project.clone() {
                                    if let Ok(doc) = self.storage.load_scene(&proj, &sc) {
                                        self.scene = doc;
                                        self.active_scene_name = sc;
                                        self.selected_node_id = self.scene.environment_id();
                                        self.undo_stack.clear();
                                        self.dirty = false;
                                        self.sync_ui_overlay_default();
                                        self.active_script_tab = ScriptTab::Main;
                                        self.refresh_syntax_check();
                                    }
                                }
                            }
                            if let Some(sc) = delete_scene {
                                if let Some(proj) = self.active_project.clone() {
                                    let _ = self.storage.delete_scene(&proj, &sc);
                                    if sc == self.active_scene_name {
                                        let remaining = self.storage.list_scenes(&proj);
                                        if let Some(first) = remaining.first() {
                                            if let Ok(doc) = self.storage.load_scene(&proj, first) {
                                                self.scene = doc;
                                                self.active_scene_name = first.clone();
                                                self.selected_node_id = self.scene.environment_id();
                                                self.dirty = false;
                                                self.sync_ui_overlay_default();
                                                self.active_script_tab = ScriptTab::Main;
                                                self.refresh_syntax_check();
                                            }
                                        }
                                    }
                                }
                            }
                        },
                    );

                    let save_lbl = if self.dirty { "Save*" } else { "Save" };
                    if ui
                        .add(
                            Button::new(RichText::new(save_lbl).size(11.0).color(if self.dirty {
                                Palette::AMBER
                            } else {
                                Palette::TEXT_PRIMARY
                            }))
                            .min_size(vec2(46.0, 24.0)),
                        )
                        .clicked()
                    {
                        self.save_active_scene();
                    }

                    if ui
                        .add_enabled(
                            self.undo_stack.can_undo(),
                            Button::new(RichText::new("↶").size(12.0)).min_size(vec2(26.0, 24.0)),
                        )
                        .on_hover_text("Undo")
                        .clicked()
                    {
                        self.undo();
                    }
                    if ui
                        .add_enabled(
                            self.undo_stack.can_redo(),
                            Button::new(RichText::new("↷").size(12.0)).min_size(vec2(26.0, 24.0)),
                        )
                        .on_hover_text("Redo")
                        .clicked()
                    {
                        self.redo();
                    }

                    ui.separator();

                    if !self.playtest_running {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("▶ Play")
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::SUCCESS),
                                )
                                .min_size(vec2(56.0, 24.0)),
                            )
                            .clicked()
                        {
                            self.start_playtest(actions);
                        }
                    } else {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(if self.playtest_paused {
                                        "▶ Resume"
                                    } else {
                                        "❚❚ Pause"
                                    })
                                    .size(11.0),
                                )
                                .min_size(vec2(62.0, 24.0)),
                            )
                            .clicked()
                        {
                            self.toggle_pause_playtest(actions);
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("■ Stop")
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::DANGER),
                                )
                                .min_size(vec2(52.0, 24.0)),
                            )
                            .clicked()
                        {
                            self.stop_playtest(actions);
                        }
                    }

                    let pt_mode_lbl = match self.playtest_window_mode {
                        PlaytestWindowMode::Fullscreen => "Full",
                        PlaytestWindowMode::Windowed => "Win",
                    };
                    if ui
                        .add(
                            Button::new(RichText::new(pt_mode_lbl).size(10.5))
                                .min_size(vec2(38.0, 24.0)),
                        )
                        .on_hover_text("Toggle Fullscreen / Windowed Playtest")
                        .clicked()
                    {
                        self.playtest_window_mode = match self.playtest_window_mode {
                            PlaytestWindowMode::Fullscreen => PlaytestWindowMode::Windowed,
                            PlaytestWindowMode::Windowed => PlaytestWindowMode::Fullscreen,
                        };
                    }

                    ui.separator();

                    for (mode, label) in [
                        (WorkspaceMode::Mode3D, "3D"),
                        (WorkspaceMode::Mode2D, "2D"),
                    ] {
                        let active = self.workspace_mode == mode;
                        if ui
                            .add(
                                Button::new(RichText::new(label).size(11.0).strong().color(
                                    if active {
                                        Palette::TEXT_PRIMARY
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ))
                                .fill(if active {
                                    Palette::ACCENT_SOFT
                                } else {
                                    Palette::BG_SURFACE
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if active {
                                        Palette::ACCENT
                                    } else {
                                        Palette::BORDER
                                    },
                                ))
                                .min_size(vec2(32.0, 24.0)),
                            )
                            .clicked()
                        {
                            self.workspace_mode = mode;
                        }
                    }

                    let ui_ov_active = self.ui_overlay_enabled;
                    if ui
                        .add(
                            Button::new(RichText::new("UI Overlay").size(11.0).strong().color(
                                if ui_ov_active {
                                    Palette::TEXT_PRIMARY
                                } else {
                                    Palette::TEXT_MUTED
                                },
                            ))
                            .fill(if ui_ov_active {
                                Palette::ACCENT_SOFT
                            } else {
                                Palette::BG_SURFACE
                            })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if ui_ov_active {
                                    Palette::ACCENT
                                } else {
                                    Palette::BORDER
                                },
                            ))
                            .min_size(vec2(72.0, 24.0)),
                        )
                        .clicked()
                    {
                        self.ui_overlay_enabled = !self.ui_overlay_enabled;
                    }

                    ui.separator();

                    if ui
                        .add(
                            Button::new(
                                RichText::new("Export .bbpak")
                                    .size(11.0)
                                    .strong()
                                    .color(Palette::AMBER),
                            )
                            .min_size(vec2(86.0, 24.0)),
                        )
                        .clicked()
                    {
                        let proj = self
                            .active_project
                            .clone()
                            .unwrap_or_else(|| self.project_settings.app_name.clone());
                        let out_path = self
                            .storage
                            .project_dir(&proj)
                            .join(format!("{}.bbpak", self.project_settings.app_name));
                        actions.push(StudioAction::ExportBbpak {
                            app_name: self.project_settings.app_name.clone(),
                            package_id: self.project_settings.package_id.clone(),
                            out_path,
                        });
                        self.log_info("Queued .bbpak export.");
                    }

                    if ui
                        .add(Button::new(RichText::new("Settings").size(11.0)).min_size(vec2(60.0, 24.0)))
                        .clicked()
                    {
                        self.settings_modal = true;
                    }
                });
                    });
            });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if self.new_scene_modal {
            let mut open = true;
            Window::new("New Scene")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_TOP, vec2(0.0, 44.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Scene Name");
                        ui.text_edit_singleline(&mut self.new_scene_name);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Create").clicked() {
                            if let Some(proj) = self.active_project.clone() {
                                let name = self.new_scene_name.trim().to_string();
                                if !name.is_empty() {
                                    let doc = SceneDocument::from_template(&name, "empty_3d");
                                    if self.storage.save_scene(&proj, &name, &doc).is_ok() {
                                        self.scene = doc;
                                        self.active_scene_name = name;
                                        self.selected_node_id = self.scene.environment_id();
                                        self.undo_stack.clear();
                                        self.dirty = false;
                                        self.sync_ui_overlay_default();
                                        self.active_script_tab = ScriptTab::Main;
                                        self.refresh_syntax_check();
                                        self.new_scene_modal = false;
                                    }
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.new_scene_modal = false;
                        }
                    });
                });
            if !open {
                self.new_scene_modal = false;
            }
        }

        if self.settings_modal {
            let mut open = true;
            Window::new("Project Settings")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_TOP, vec2(0.0, 44.0))
                .show(ctx, |ui| {
                    Grid::new("proj_settings_grid")
                        .num_columns(2)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("App Name");
                            ui.text_edit_singleline(&mut self.project_settings.app_name);
                            ui.end_row();
                            ui.label("Package ID");
                            ui.text_edit_singleline(&mut self.project_settings.package_id);
                            ui.end_row();
                            ui.label("Target FPS");
                            ui.add(egui::DragValue::new(&mut self.project_settings.target_fps).range(30..=144));
                            ui.end_row();
                            ui.label("Orientation");
                            ComboBox::from_id_salt("settings_orient")
                                .selected_text(&self.project_settings.orientation)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.project_settings.orientation,
                                        "Landscape".to_string(),
                                        "Landscape",
                                    );
                                    ui.selectable_value(
                                        &mut self.project_settings.orientation,
                                        "Portrait".to_string(),
                                        "Portrait",
                                    );
                                    ui.selectable_value(
                                        &mut self.project_settings.orientation,
                                        "Auto".to_string(),
                                        "Auto",
                                    );
                                });
                            ui.end_row();
                            ui.label("Renderer");
                            ComboBox::from_id_salt("settings_rend")
                                .selected_text(&self.project_settings.renderer_preference)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.project_settings.renderer_preference,
                                        "Vulkan".to_string(),
                                        "Vulkan",
                                    );
                                    ui.selectable_value(
                                        &mut self.project_settings.renderer_preference,
                                        "Auto".to_string(),
                                        "Auto",
                                    );
                                });
                            ui.end_row();
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Save Settings").clicked() {
                            if let Some(proj) = self.active_project.clone() {
                                let _ = self
                                    .storage
                                    .save_project_settings(&proj, &self.project_settings);
                                self.log_info("Saved project settings.");
                            }
                            self.settings_modal = false;
                        }
                        if ui.button("Close").clicked() {
                            self.settings_modal = false;
                        }
                    });
                });
            if !open {
                self.settings_modal = false;
            }
        }

        if self.save_prefab_modal {
            let mut open = true;
            Window::new("Save Prefab")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_TOP, vec2(0.0, 44.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Prefab Name");
                        ui.text_edit_singleline(&mut self.prefab_name_buf);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            if let (Some(proj), Some(sel_id)) =
                                (self.active_project.clone(), self.selected_node_id)
                            {
                                if let Some(node) = self.scene.node_by_id(sel_id).cloned() {
                                    let name = self.prefab_name_buf.clone();
                                    match self.storage.save_prefab(&proj, &name, &node) {
                                        Ok(()) => self.log_info(format!("Saved prefab '{name}'")),
                                        Err(e) => self.log_error(format!("Prefab save failed: {e}")),
                                    }
                                }
                            }
                            self.save_prefab_modal = false;
                        }
                        if ui.button("Cancel").clicked() {
                            self.save_prefab_modal = false;
                        }
                    });
                });
            if !open {
                self.save_prefab_modal = false;
            }
        }
    }
}

fn spot_direction_from_euler_deg(rotation_deg: [f32; 3]) -> [f32; 3] {
    let (sx, cx) = rotation_deg[0].to_radians().sin_cos();
    let (sy, cy) = rotation_deg[1].to_radians().sin_cos();
    let (sz, cz) = rotation_deg[2].to_radians().sin_cos();
    let x = sz * cy;
    let y = -cz * cx + sz * sy * sx;
    let z = -cz * sx - sz * sy * cx;
    let len = (x * x + y * y + z * z).sqrt();
    if len > 1e-6 {
        [x / len, y / len, z / len]
    } else {
        [0.0, -1.0, 0.0]
    }
}

fn template_display(key: &str) -> &'static str {
    match key {
        "3d_physics" => "3D Physics",
        "2d_platformer" => "2D Platformer",
        "day_night" => "Day / Night",
        _ => "Empty 3D",
    }
}
