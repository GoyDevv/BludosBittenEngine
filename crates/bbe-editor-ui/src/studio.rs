use crate::bottom_dock::render_bottom_dock_card;
use crate::color_picker::{
    ActiveColorPicker, ColorPickerOutcome, ColorTarget, ColorWheelPickerState,
    render_color_wheel_modal,
};
use crate::explorer::render_explorer_card;
use crate::icons;
use crate::model::{
    GizmoMode, NodeKind, PlaytestWindowMode, ProjectSettings, SceneDocument, StorageManager,
    UndoStack, WorkspaceMode,
};
use crate::playtest::{rect_to_px, render_fullscreen_playtest, render_windowed_playtest};
use crate::properties::render_properties_card;
use crate::theme::{Palette, apply_studio_theme};
use crate::viewport::{render_2d_canvas, render_3d_viewport_overlay};
use bbe_bb::{LineIndex, compile_source};
use bbe_engine::PlaytestState;
use bbe_renderer::mesh::{LiveLight, LiveSceneObject};
use bbe_renderer::vulkan_live::{LiveSceneParams, PlaytestCameraOverride};
use egui::{
    Align, Align2, Area, Button, CentralPanel, Color32, ComboBox, CornerRadius, FontId, Frame,
    Grid, Id, Layout, Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TopBottomPanel, Vec2, Window, pos2, vec2,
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
    Icons,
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
    pub explorer_search_visible: bool,
    pub properties_filter: String,
    pub icon_search: String,
    pub project_search: String,
    pub project_menu_open: Option<String>,
    pub create_project_modal: bool,
    pub rename_project_modal: Option<String>,
    pub rename_project_buf: String,
    pub collapsed_nodes: HashSet<u32>,
    pub top_ribbon_tab: u8,
    pub color_picker: Option<ActiveColorPicker>,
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
            gizmo_mode: GizmoMode::Select,
            snap_enabled: false,
            show_grid: true,
            wireframe: false,
            is_ortho: false,
            show_stats: false,
            fps_history: VecDeque::with_capacity(30),
            explorer_minimized: false,
            properties_minimized: false,
            bottom_expanded: false,
            bottom_tab: BottomTab::Script,
            active_script_tab: ScriptTab::Main,
            explorer_search: String::new(),
            explorer_search_visible: true,
            properties_filter: String::new(),
            icon_search: String::new(),
            project_search: String::new(),
            project_menu_open: None,
            create_project_modal: false,
            rename_project_modal: None,
            rename_project_buf: String::new(),
            collapsed_nodes: HashSet::new(),
            top_ribbon_tab: 0,
            color_picker: None,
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

    pub fn open_color_picker(
        &mut self,
        title: impl Into<String>,
        target: ColorTarget,
        rgb: [f32; 3],
    ) {
        self.color_picker = Some(ActiveColorPicker {
            title: title.into(),
            target,
            state: ColorWheelPickerState::from_rgb(rgb),
        });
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
        self.selected_node_id = self
            .scene
            .nodes
            .iter()
            .find(|n| n.kind.is_3d_mesh())
            .map(|n| n.id)
            .or_else(|| self.scene.environment_id());
        self.project_menu_open = None;
        self.create_project_modal = false;
        self.rename_project_modal = None;
        self.color_picker = None;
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
        params.bloom_intensity = if pp.bloom_enabled {
            pp.bloom_intensity
        } else {
            0.0
        };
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
        params.grain_intensity = if pp.grain_enabled {
            pp.grain_intensity
        } else {
            0.0
        };
        params.dof_focus_dist = pp.dof_focus_dist;
        params.dof_aperture = if pp.dof_enabled { pp.dof_aperture } else { 0.0 };
        params.temperature = if pp.color_grading_enabled {
            pp.temperature
        } else {
            0.0
        };
        params.tint = if pp.color_grading_enabled {
            pp.tint
        } else {
            0.0
        };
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
                .find(|n| {
                    self.scene.is_effectively_visible(n.id)
                        && n.kind == NodeKind::Camera
                        && n.camera.is_active
                })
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
            self.render_project_manager(ctx, &mut actions);
            self.render_modals(ctx);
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

        self.render_top_bar(ctx, fps, &mut actions);
        self.render_status_bar(ctx, fps, backend_label);

        let mut center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
        let central_frame = match self.workspace_mode {
            WorkspaceMode::Mode3D => Frame::NONE.inner_margin(Margin::same(6)),
            WorkspaceMode::Mode2D => Frame::new()
                .fill(Palette::BG_DEEP)
                .inner_margin(Margin::same(6)),
        };

        CentralPanel::default()
            .frame(central_frame)
            .show(ctx, |ui| {
                let outer = ui.clip_rect();
                let area = ui.max_rect();
                let gap = 6.0;
                let left_w = if self.explorer_minimized { 34.0 } else { 176.0 };
                let right_w = if self.properties_minimized { 34.0 } else { 208.0 };

                let left_rect = Rect::from_min_size(area.min, vec2(left_w, area.height()));
                let right_rect = Rect::from_min_size(
                    pos2(area.right() - right_w, area.top()),
                    vec2(right_w, area.height()),
                );
                let mid_x = left_rect.right() + gap;
                let mid_w = (right_rect.left() - gap - mid_x).max(80.0);

                let (vp_rect, dock_rect) = if self.bottom_expanded {
                    let dock_h = (area.height() * 0.40).clamp(112.0, 210.0);
                    let vp_h = (area.height() - dock_h - gap).max(80.0);
                    (
                        Rect::from_min_size(pos2(mid_x, area.top()), vec2(mid_w, vp_h)),
                        Some(Rect::from_min_size(
                            pos2(mid_x, area.top() + vp_h + gap),
                            vec2(mid_w, dock_h),
                        )),
                    )
                } else {
                    (
                        Rect::from_min_size(pos2(mid_x, area.top()), vec2(mid_w, area.height())),
                        None,
                    )
                };

                if self.workspace_mode == WorkspaceMode::Mode3D {
                    let p = ui.painter();
                    p.rect_filled(
                        Rect::from_min_max(outer.min, pos2(outer.max.x, vp_rect.top())),
                        CornerRadius::ZERO,
                        Palette::BG_DEEP,
                    );
                    p.rect_filled(
                        Rect::from_min_max(pos2(outer.min.x, vp_rect.bottom()), outer.max),
                        CornerRadius::ZERO,
                        Palette::BG_DEEP,
                    );
                    p.rect_filled(
                        Rect::from_min_max(
                            pos2(outer.min.x, vp_rect.top()),
                            pos2(vp_rect.left(), vp_rect.bottom()),
                        ),
                        CornerRadius::ZERO,
                        Palette::BG_DEEP,
                    );
                    p.rect_filled(
                        Rect::from_min_max(
                            pos2(vp_rect.right(), vp_rect.top()),
                            pos2(outer.max.x, vp_rect.bottom()),
                        ),
                        CornerRadius::ZERO,
                        Palette::BG_DEEP,
                    );
                }

                render_explorer_card(self, ui, left_rect);
                render_properties_card(self, ui, right_rect);

                if let Some(dr) = dock_rect {
                    render_bottom_dock_card(self, ui, dr);
                }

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

    fn render_project_manager(&mut self, ctx: &egui::Context, actions: &mut Vec<StudioAction>) {
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Palette::BG_DEEP)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(icons::BOXES)
                            .size(16.0)
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("BludosBitten")
                            .size(15.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Projects")
                            .size(15.0)
                            .color(Palette::TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::SETTINGS)
                                        .size(13.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .fill(Palette::BG_PANEL)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(7))
                                .min_size(vec2(28.0, 28.0)),
                            )
                            .on_hover_text("Studio Settings")
                            .clicked()
                        {
                            self.settings_modal = true;
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::FOLDER_OPEN)
                                        .size(13.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .fill(Palette::BG_PANEL)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(7))
                                .min_size(vec2(28.0, 28.0)),
                            )
                            .on_hover_text(format!("Projects: {}", self.storage.root().display()))
                            .clicked()
                        {
                            self.log_info(format!(
                                "Projects folder: {}",
                                self.storage.root().display()
                            ));
                        }
                        Frame::new()
                            .fill(Palette::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(9, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(icons::SEARCH)
                                            .size(11.5)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.project_search)
                                            .frame(false)
                                            .font(FontId::proportional(11.0))
                                            .hint_text("Search projects...")
                                            .desired_width(132.0),
                                    );
                                    if !self.project_search.is_empty()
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
                                        self.project_search.clear();
                                    }
                                });
                            });
                    });
                });

                ui.add_space(12.0);
                let query = self.project_search.trim().to_ascii_lowercase();
                let all_projects = self.storage.list_projects();
                let projects: Vec<String> = all_projects
                    .into_iter()
                    .filter(|p| query.is_empty() || p.to_ascii_lowercase().contains(&query))
                    .collect();

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} PROJECTS  •  TAP TO OPEN, HOLD OR MENU FOR OPTIONS",
                            projects.len()
                        ))
                        .size(9.5)
                        .color(Palette::TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Modified ↓")
                                .size(10.0)
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                });
                ui.add_space(6.0);

                let mut to_open: Option<String> = None;
                let mut to_toggle_menu: Option<String> = None;
                let mut menu_anchor_y: f32 = 96.0;

                ScrollArea::vertical()
                    .id_salt("bbe_hub_projects_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if projects.is_empty() {
                            Frame::new()
                                .fill(Palette::BG_PANEL)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::same(24))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(icons::BOXES)
                                                .size(22.0)
                                                .color(Palette::TEXT_MUTED),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(
                                                "No projects found. Click + Create to start a new game.",
                                            )
                                            .size(11.0)
                                            .color(Palette::TEXT_MUTED),
                                        );
                                    });
                                });
                        }

                        for proj in &projects {
                            let is_menu_target = self.project_menu_open.as_deref() == Some(proj);
                            let is_2d = self.storage.project_is_2d(proj);
                            let scenes = self.storage.list_scenes(proj);
                            let scene_count = scenes.len().max(1);
                            let first_scene = scenes
                                .first()
                                .map(|s| format!("{}.scene", s.to_ascii_lowercase()))
                                .unwrap_or_else(|| "main.scene".to_string());
                            let meta = if scene_count == 1 {
                                format!("{} • {}", if is_2d { "2D" } else { "3D" }, first_scene)
                            } else {
                                format!(
                                    "{} • {} scenes • {}",
                                    if is_2d { "2D" } else { "3D" },
                                    scene_count,
                                    first_scene
                                )
                            };

                            let row_frame = Frame::new()
                                .fill(if is_menu_target {
                                    Palette::BG_ELEVATED
                                } else {
                                    Palette::BG_PANEL
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if is_menu_target {
                                        Palette::BORDER_BRIGHT
                                    } else {
                                        Palette::BORDER
                                    },
                                ))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        Frame::new()
                                            .fill(Palette::BG_INPUT)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::ZERO)
                                            .show(ui, |ui| {
                                                let (badge_r, _) = ui.allocate_exact_size(
                                                    vec2(42.0, 30.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().text(
                                                    badge_r.center(),
                                                    Align2::CENTER_CENTER,
                                                    if is_2d { icons::LAYERS } else { icons::BOX },
                                                    FontId::proportional(15.0),
                                                    Palette::TEXT_PRIMARY,
                                                );
                                            });
                                        ui.add_space(6.0);
                                        let body_resp = ui
                                            .vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                let title_btn = ui.add(
                                                    Button::new(
                                                        RichText::new(proj)
                                                            .size(12.5)
                                                            .strong()
                                                            .color(Palette::TEXT_PRIMARY),
                                                    )
                                                    .frame(false),
                                                );
                                                if title_btn.clicked() {
                                                    to_open = Some(proj.clone());
                                                }
                                                if title_btn.secondary_clicked() {
                                                    to_toggle_menu = Some(proj.clone());
                                                }
                                                ui.label(
                                                    RichText::new(&meta)
                                                        .size(10.0)
                                                        .color(Palette::TEXT_MUTED),
                                                );
                                            })
                                            .response;
                                        if body_resp.secondary_clicked() {
                                            to_toggle_menu = Some(proj.clone());
                                        }

                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .add_sized(
                                                    vec2(28.0, 26.0),
                                                    Button::new(
                                                        RichText::new(icons::SLIDERS_HORIZONTAL)
                                                            .size(13.0)
                                                            .color(if is_menu_target {
                                                                Palette::TEXT_PRIMARY
                                                            } else {
                                                                Palette::TEXT_MUTED
                                                            }),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text("Project Options")
                                                .clicked()
                                            {
                                                to_toggle_menu = Some(proj.clone());
                                            }
                                        });
                                    });
                                });

                            if is_menu_target {
                                menu_anchor_y = row_frame.response.rect.top().clamp(56.0, (screen.bottom() - 190.0).max(56.0));
                            }
                            let row_interact = ui.interact(
                                row_frame.response.rect.shrink2(vec2(36.0, 0.0)),
                                Id::new(("bbe_proj_row", proj)),
                                Sense::click(),
                            );
                            if row_interact.secondary_clicked() {
                                to_toggle_menu = Some(proj.clone());
                            } else if row_interact.clicked() && self.project_menu_open.is_none() {
                                to_open = Some(proj.clone());
                            }
                            ui.add_space(5.0);
                        }
                        ui.add_space(48.0);
                    });

                if let Some(p) = to_toggle_menu {
                    if self.project_menu_open.as_deref() == Some(p.as_str()) {
                        self.project_menu_open = None;
                    } else {
                        self.project_menu_open = Some(p);
                    }
                }

                if let Some(menu_proj) = self.project_menu_open.clone() {
                    let menu_pos = pos2((screen.right() - 196.0).max(20.0), menu_anchor_y);
                    Area::new(Id::new("bbe_hub_context_menu"))
                        .order(Order::Foreground)
                        .fixed_pos(menu_pos)
                        .show(ctx, |ui| {
                            Frame::new()
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                                .corner_radius(CornerRadius::same(9))
                                .shadow(egui::Shadow {
                                    offset: [0, 8],
                                    blur: 20,
                                    spread: 0,
                                    color: Color32::from_black_alpha(180),
                                })
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    ui.set_width(148.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        if hub_menu_item(
                                            ui,
                                            icons::PLAY,
                                            "Open Studio",
                                            Palette::TEXT_PRIMARY,
                                        ) {
                                            to_open = Some(menu_proj.clone());
                                            self.project_menu_open = None;
                                        }
                                        if hub_menu_item(
                                            ui,
                                            icons::PEN_TOOL,
                                            "Rename",
                                            Palette::TEXT_PRIMARY,
                                        ) {
                                            self.rename_project_modal = Some(menu_proj.clone());
                                            self.rename_project_buf = menu_proj.clone();
                                            self.project_menu_open = None;
                                        }
                                        if hub_menu_item(
                                            ui,
                                            icons::COPY,
                                            "Duplicate",
                                            Palette::TEXT_PRIMARY,
                                        ) {
                                            let _ = self.storage.duplicate_project(&menu_proj);
                                            self.project_menu_open = None;
                                        }
                                        if hub_menu_item(
                                            ui,
                                            icons::PACKAGE,
                                            "Export .bbpak",
                                            Palette::TEXT_PRIMARY,
                                        ) {
                                            let settings =
                                                self.storage.load_project_settings(&menu_proj);
                                            let out_path = self
                                                .storage
                                                .project_dir(&menu_proj)
                                                .join(format!("{}.bbpak", settings.app_name));
                                            actions.push(StudioAction::ExportBbpak {
                                                app_name: settings.app_name,
                                                package_id: settings.package_id,
                                                out_path,
                                            });
                                            self.project_menu_open = None;
                                        }
                                        if hub_menu_item(
                                            ui,
                                            icons::TRASH_2,
                                            "Delete",
                                            Palette::DANGER,
                                        ) {
                                            let _ = self.storage.delete_project(&menu_proj);
                                            self.project_menu_open = None;
                                        }
                                    });
                                });
                        });
                }

                let fab_pos = pos2(screen.right() - 122.0, screen.bottom() - 44.0);
                Area::new(Id::new("bbe_hub_create_fab"))
                    .order(Order::Foreground)
                    .fixed_pos(fab_pos)
                    .show(ctx, |ui| {
                        let (rect, resp) = ui.allocate_exact_size(vec2(106.0, 34.0), Sense::click());
                        let fill = if resp.hovered() {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(0xF3, 0xF4, 0xF7)
                        };
                        ui.painter().rect_filled(rect, CornerRadius::same(17), fill);
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            format!("{}  Create", icons::PLUS),
                            FontId::proportional(12.0),
                            Palette::BG_DEEP,
                        );
                        if resp.clicked() {
                            self.project_menu_open = None;
                            self.create_project_modal = true;
                        }
                    });

                if let Some(p) = to_open {
                    self.open_project(&p);
                }
            });
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, fps: f32, actions: &mut Vec<StudioAction>) {
        TopBottomPanel::top("bbe_top_menu_bar")
            .exact_height(34.0)
            .frame(
                Frame::new()
                    .fill(Palette::BG_BAR)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(10, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let proj_label = self
                        .active_project
                        .clone()
                        .unwrap_or_else(|| "Project".to_string());
                    let hub_btn = ui
                        .add(
                            Button::new(
                                RichText::new(format!("{}  {proj_label}", icons::BOXES))
                                    .size(11.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Return to Project Hub");
                    if hub_btn.clicked() {
                        if self.playtest_running {
                            self.stop_playtest(actions);
                        }
                        self.active_project = None;
                        return;
                    }

                    ui.add_space(4.0);
                    let undo_col = if self.undo_stack.can_undo() {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    };
                    if ui
                        .add_enabled(
                            self.undo_stack.can_undo(),
                            Button::new(RichText::new(icons::UNDO_2).size(12.0).color(undo_col))
                                .frame(false),
                        )
                        .on_hover_text("Undo")
                        .clicked()
                    {
                        self.undo();
                    }
                    let redo_col = if self.undo_stack.can_redo() {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    };
                    if ui
                        .add_enabled(
                            self.undo_stack.can_redo(),
                            Button::new(RichText::new(icons::REDO_2).size(12.0).color(redo_col))
                                .frame(false),
                        )
                        .on_hover_text("Redo")
                        .clicked()
                    {
                        self.redo();
                    }
                    if ui
                        .add(
                            Button::new(
                                RichText::new(icons::SAVE).size(12.0).color(if self.dirty {
                                    Palette::WARNING
                                } else {
                                    Palette::TEXT_PRIMARY
                                }),
                            )
                            .frame(false),
                        )
                        .on_hover_text(if self.dirty {
                            "Save Scene (Unsaved)"
                        } else {
                            "Save Scene"
                        })
                        .clicked()
                    {
                        self.save_active_scene();
                    }

                    let center_pad = ((ui.available_width() - 330.0) * 0.42).max(10.0);
                    ui.add_space(center_pad);

                    Frame::new()
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(3, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let script_active = self.bottom_expanded
                                    && self.bottom_tab == BottomTab::Script;
                                let ui_active = self.workspace_mode == WorkspaceMode::Mode2D
                                    || (self.top_ribbon_tab == 2 && !script_active);
                                let model_active =
                                    self.top_ribbon_tab == 1 && !ui_active && !script_active;
                                let home_active = !model_active && !ui_active && !script_active;

                                for (idx, lbl, active) in [
                                    (0u8, "Home", home_active),
                                    (1, "Model", model_active),
                                    (2, "UI", ui_active),
                                    (3, "Script", script_active),
                                ] {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(lbl).size(10.5).color(if active {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_MUTED
                                                }),
                                            )
                                            .fill(if active {
                                                Palette::BG_ACTIVE
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(4))
                                            .min_size(vec2(42.0, 20.0)),
                                        )
                                        .clicked()
                                    {
                                        match idx {
                                            0 | 1 => {
                                                self.top_ribbon_tab = idx;
                                                self.workspace_mode = WorkspaceMode::Mode3D;
                                            }
                                            2 => {
                                                self.top_ribbon_tab = 2;
                                                self.ui_overlay_enabled = !self.ui_overlay_enabled;
                                            }
                                            3 => {
                                                if self.bottom_expanded
                                                    && self.bottom_tab == BottomTab::Script
                                                {
                                                    self.bottom_expanded = false;
                                                } else {
                                                    self.bottom_expanded = true;
                                                    self.bottom_tab = BottomTab::Script;
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            });
                        });

                    ui.separator();

                    let play_col = if self.playtest_running && !self.playtest_paused {
                        Palette::SUCCESS
                    } else {
                        Palette::TEXT_PRIMARY
                    };
                    if ui
                        .add(
                            Button::new(RichText::new(icons::PLAY).size(13.0).color(play_col))
                                .frame(false),
                        )
                        .on_hover_text("Play")
                        .clicked()
                    {
                        if !self.playtest_running {
                            self.start_playtest(actions);
                        } else if self.playtest_paused {
                            self.toggle_pause_playtest(actions);
                        }
                    }
                    if ui
                        .add(
                            Button::new(
                                RichText::new(icons::SQUARE).size(11.5).color(
                                    if self.playtest_running {
                                        Palette::DANGER
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Stop")
                        .clicked()
                    {
                        if self.playtest_running {
                            self.stop_playtest(actions);
                        }
                    }
                    if ui
                        .add(
                            Button::new(
                                RichText::new(icons::PAUSE).size(12.0).color(
                                    if self.playtest_paused {
                                        Palette::WARNING
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Pause")
                        .clicked()
                    {
                        self.toggle_pause_playtest(actions);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::SETTINGS)
                                        .size(12.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Project Settings")
                            .clicked()
                        {
                            self.settings_modal = true;
                        }
                        ui.label(
                            RichText::new(format!("{fps:.0} fps"))
                                .size(10.0)
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                });
            });
    }

    fn render_status_bar(&mut self, ctx: &egui::Context, fps: f32, backend_label: &str) {
        let tool_name = match self.gizmo_mode {
            GizmoMode::Select => "Select tool",
            GizmoMode::Move => "Move tool",
            GizmoMode::Rotate => "Rotate tool",
            GizmoMode::Scale => "Scale tool",
        };
        let sel_count = usize::from(self.selected_node_id.is_some());
        let node_count = self.scene.nodes.len();
        let syntax_ok = self.syntax_diagnostics.is_empty();

        TopBottomPanel::bottom("bbe_status_bar")
            .exact_height(22.0)
            .frame(
                Frame::new()
                    .fill(Palette::BG_BAR)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(10, 2)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(format!(
                            "{tool_name}  |  {sel_count} selected  |  {node_count} nodes  |"
                        ))
                        .size(9.5)
                        .color(Palette::TEXT_MUTED),
                    );

                    let script_txt = if syntax_ok {
                        "main.bb OK".to_string()
                    } else {
                        format!("main.bb ({} err)", self.syntax_diagnostics.len())
                    };
                    let script_col = if !syntax_ok {
                        Palette::DANGER
                    } else if self.bottom_expanded && self.bottom_tab == BottomTab::Script {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    };
                    if ui
                        .add(
                            Button::new(RichText::new(script_txt).size(9.5).color(script_col))
                                .frame(false),
                        )
                        .clicked()
                    {
                        if self.bottom_expanded && self.bottom_tab == BottomTab::Script {
                            self.bottom_expanded = false;
                        } else {
                            self.bottom_expanded = true;
                            self.bottom_tab = BottomTab::Script;
                        }
                    }

                    ui.label(RichText::new("|").size(9.5).color(Palette::BORDER_BRIGHT));
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Output").size(9.5).color(
                                    if self.bottom_expanded && self.bottom_tab == BottomTab::Output
                                    {
                                        Palette::TEXT_PRIMARY
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        if self.bottom_expanded && self.bottom_tab == BottomTab::Output {
                            self.bottom_expanded = false;
                        } else {
                            self.bottom_expanded = true;
                            self.bottom_tab = BottomTab::Output;
                        }
                    }

                    ui.label(RichText::new("|").size(9.5).color(Palette::BORDER_BRIGHT));
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Icons (620+)").size(9.5).color(
                                    if self.bottom_expanded && self.bottom_tab == BottomTab::Icons {
                                        Palette::TEXT_PRIMARY
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        if self.bottom_expanded && self.bottom_tab == BottomTab::Icons {
                            self.bottom_expanded = false;
                        } else {
                            self.bottom_expanded = true;
                            self.bottom_tab = BottomTab::Icons;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{backend_label}  |  {fps:.0} fps"))
                                .size(9.5)
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                });
            });
    }

    fn apply_color_target(&mut self, target: &ColorTarget, rgb: [f32; 3]) {
        self.push_undo();
        match *target {
            ColorTarget::NodeBaseColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.material.base_color = rgb;
                }
            }
            ColorTarget::NodeLightColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.light.color = rgb;
                }
            }
            ColorTarget::EnvFogColor => {
                self.scene.environment.fog_color = rgb;
            }
            ColorTarget::NodeUiColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.ui.color[0] = rgb[0];
                    node.ui.color[1] = rgb[1];
                    node.ui.color[2] = rgb[2];
                }
            }
            ColorTarget::NodeSprite2DColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.node_2d.color[0] = rgb[0];
                    node.node_2d.color[1] = rgb[1];
                    node.node_2d.color[2] = rgb[2];
                }
            }
            ColorTarget::NodeTilemap2DColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.tilemap_2d.color[0] = rgb[0];
                    node.tilemap_2d.color[1] = rgb[1];
                    node.tilemap_2d.color[2] = rgb[2];
                }
            }
            ColorTarget::NodeParticleColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.particles.color[0] = rgb[0];
                    node.particles.color[1] = rgb[1];
                    node.particles.color[2] = rgb[2];
                }
            }
        }
        self.dirty = true;
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if let Some(mut picker) = self.color_picker.take() {
            match render_color_wheel_modal(ctx, &mut picker) {
                ColorPickerOutcome::Open => {
                    self.color_picker = Some(picker);
                }
                ColorPickerOutcome::Applied(rgb) => {
                    self.apply_color_target(&picker.target, rgb);
                }
                ColorPickerOutcome::Cancelled => {}
            }
        }

        if self.create_project_modal {
            let mut close = false;
            let mut create_now = false;
            Area::new(Id::new("bbe_create_project_modal"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Palette::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                        .corner_radius(CornerRadius::same(10))
                        .shadow(egui::Shadow {
                            offset: [0, 10],
                            blur: 24,
                            spread: 0,
                            color: Color32::from_black_alpha(190),
                        })
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(280.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("New Project")
                                        .size(13.0)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(icons::X)
                                                    .size(12.0)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        close = true;
                                    }
                                });
                            });
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Project Name")
                                    .size(10.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_project_name)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Enter project name..."),
                            );
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Dimension")
                                    .size(10.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            ui.add_space(4.0);
                            let is_2d = self.new_project_template == "2d_platformer";
                            ui.horizontal(|ui| {
                                for (tpl, icon, label, active) in [
                                    ("empty_3d", icons::BOX, "3D", !is_2d),
                                    ("2d_platformer", icons::LAYERS, "2D", is_2d),
                                ] {
                                    if ui
                                        .add_sized(
                                            vec2(134.0, 30.0),
                                            Button::new(
                                                RichText::new(format!("{icon}  {label}"))
                                                    .size(11.5)
                                                    .strong()
                                                    .color(if active {
                                                        Palette::TEXT_PRIMARY
                                                    } else {
                                                        Palette::TEXT_MUTED
                                                    }),
                                            )
                                            .fill(if active {
                                                Palette::BG_ACTIVE
                                            } else {
                                                Palette::BG_SURFACE
                                            })
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if active {
                                                    Palette::BORDER_BRIGHT
                                                } else {
                                                    Palette::BORDER
                                                },
                                            ))
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .clicked()
                                    {
                                        self.new_project_template = tpl.to_string();
                                    }
                                }
                            });
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Create & Open")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(Palette::BG_DEEP),
                                            )
                                            .fill(Palette::ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(vec2(104.0, 28.0)),
                                        )
                                        .clicked()
                                    {
                                        create_now = true;
                                    }
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Cancel")
                                                    .size(11.0)
                                                    .color(Palette::TEXT_SECONDARY),
                                            )
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(vec2(68.0, 28.0)),
                                        )
                                        .clicked()
                                    {
                                        close = true;
                                    }
                                });
                            });
                        });
                });
            if create_now {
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
                self.create_project_modal = false;
            } else if close {
                self.create_project_modal = false;
            }
        }

        if let Some(old_name) = self.rename_project_modal.clone() {
            let mut close = false;
            let mut apply_rename = false;
            Area::new(Id::new("bbe_rename_project_modal"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Palette::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(260.0);
                            ui.label(
                                RichText::new("Rename Project")
                                    .size(13.0)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.add_space(8.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.rename_project_buf)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Rename")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(Palette::BG_DEEP),
                                            )
                                            .fill(Palette::ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(vec2(72.0, 26.0)),
                                        )
                                        .clicked()
                                    {
                                        apply_rename = true;
                                    }
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Cancel")
                                                    .size(11.0)
                                                    .color(Palette::TEXT_SECONDARY),
                                            )
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(vec2(64.0, 26.0)),
                                        )
                                        .clicked()
                                    {
                                        close = true;
                                    }
                                });
                            });
                        });
                });
            if apply_rename {
                let new_name = self.rename_project_buf.trim().to_string();
                if !new_name.is_empty() {
                    let _ = self.storage.rename_project(&old_name, &new_name);
                }
                self.rename_project_modal = None;
            } else if close {
                self.rename_project_modal = None;
            }
        }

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
                            ui.add(
                                egui::DragValue::new(&mut self.project_settings.target_fps)
                                    .range(30..=144),
                            );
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

fn hub_menu_item(ui: &mut egui::Ui, icon: &str, label: &str, color: Color32) -> bool {
    ui.add(
        Button::new(
            RichText::new(format!("{icon}  {label}"))
                .size(11.0)
                .color(color),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(5))
        .min_size(vec2(142.0, 24.0)),
    )
    .clicked()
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
