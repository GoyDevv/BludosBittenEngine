use crate::bottom_dock::render_bottom_dock_card;
use crate::color_picker::{
    ActiveColorPicker, ColorPickerOutcome, ColorTarget, ColorWheelPickerState,
    render_color_wheel_modal,
};
use crate::explorer::{render_create_node_modal, render_explorer_card};
use crate::icons;
use crate::model::{
    GizmoMode, NodeKind, PlaytestWindowMode, PostProcessSettings, ProjectSettings, SceneDocument,
    StorageManager, UndoStack, WorkspaceMode,
};
use crate::playtest::{rect_to_px, render_fullscreen_playtest, render_windowed_playtest};
use crate::properties::render_properties_card;
use crate::theme::{DockMetrics, Palette, apply_studio_theme};
use crate::viewport::{render_2d_canvas, render_3d_viewport_overlay};
use bbe_bb::{LineIndex, compile_source};
use bbe_engine::PlaytestState;
use bbe_renderer::mesh::{LiveLight, LiveSceneObject};
use bbe_renderer::vulkan_live::{LiveSceneParams, PlaytestCameraOverride};
use egui::{
    Align, Align2, Area, Button, CentralPanel, Color32, ComboBox, CornerRadius, CursorIcon, FontId,
    Frame, Grid, Id, Key, Layout, Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TopBottomPanel, Vec2, Window, pos2, vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum StudioAction {
    OrbitCamera(f32, f32),
    PanCamera(f32, f32),
    ZoomCamera(f32),
    SnapCameraView(f32, f32),
    FocusNode(u32),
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DockSplitter {
    Left,
    Right,
    Bottom,
}

#[derive(Copy, Clone, Debug)]
pub struct PanelLayoutState {
    pub explorer_width: f32,
    pub properties_width: f32,
    pub bottom_dock_height: f32,
    pub active_splitter: Option<DockSplitter>,
}

impl Default for PanelLayoutState {
    fn default() -> Self {
        Self {
            explorer_width: DockMetrics::EXPLORER_DEFAULT_W,
            properties_width: DockMetrics::PROPERTIES_DEFAULT_W,
            bottom_dock_height: DockMetrics::BOTTOM_DEFAULT_H,
            active_splitter: None,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct DockRects {
    pub left_rect: Rect,
    pub right_rect: Rect,
    pub vp_rect: Rect,
    pub dock_rect: Option<Rect>,
}

pub fn compute_dock_rects(
    area: Rect,
    layout: &PanelLayoutState,
    explorer_minimized: bool,
    properties_minimized: bool,
    bottom_expanded: bool,
) -> DockRects {
    let gap = DockMetrics::GAP;
    let total_w = area.width().max(1.0);
    let total_h = area.height().max(1.0);

    let mut left_w = if explorer_minimized {
        DockMetrics::COLLAPSED_RAIL_W
    } else {
        layout
            .explorer_width
            .clamp(DockMetrics::EXPLORER_MIN_W, DockMetrics::EXPLORER_MAX_W)
    };
    let mut right_w = if properties_minimized {
        DockMetrics::COLLAPSED_RAIL_W
    } else {
        layout
            .properties_width
            .clamp(DockMetrics::PROPERTIES_MIN_W, DockMetrics::PROPERTIES_MAX_W)
    };

    let max_sides = (total_w - 2.0 * gap - DockMetrics::VIEWPORT_MIN_W).max(0.0);
    if left_w + right_w > max_sides {
        if !explorer_minimized && !properties_minimized {
            let sum = (left_w + right_w).max(1.0);
            let scale = max_sides / sum;
            left_w = (left_w * scale).max(DockMetrics::COLLAPSED_RAIL_W.min(max_sides * 0.5));
            right_w = (max_sides - left_w).max(0.0);
        } else if !explorer_minimized {
            left_w = (max_sides - right_w).max(0.0);
        } else if !properties_minimized {
            right_w = (max_sides - left_w).max(0.0);
        } else {
            let half = max_sides * 0.5;
            left_w = left_w.min(half);
            right_w = right_w.min(half);
        }
    }

    let left_rect = Rect::from_min_size(area.min, vec2(left_w, total_h));
    let right_rect = Rect::from_min_size(
        pos2(area.right() - right_w, area.top()),
        vec2(right_w, total_h),
    );
    let mid_x = left_rect.right() + gap;
    let mid_w = (right_rect.left() - gap - mid_x).max(1.0);

    let (vp_rect, dock_rect) = if bottom_expanded {
        let max_dock_h = (total_h * DockMetrics::BOTTOM_MAX_FRAC)
            .min((total_h - gap - DockMetrics::VIEWPORT_MIN_H).max(0.0));
        let min_dock_h = DockMetrics::BOTTOM_MIN_H.min(max_dock_h);
        let dock_h = layout.bottom_dock_height.clamp(min_dock_h, max_dock_h);
        let vp_h = (total_h - dock_h - gap).max(1.0);
        (
            Rect::from_min_size(pos2(mid_x, area.top()), vec2(mid_w, vp_h)),
            Some(Rect::from_min_size(
                pos2(mid_x, area.top() + vp_h + gap),
                vec2(mid_w, dock_h),
            )),
        )
    } else {
        (
            Rect::from_min_size(pos2(mid_x, area.top()), vec2(mid_w, total_h)),
            None,
        )
    };

    DockRects {
        left_rect,
        right_rect,
        vp_rect,
        dock_rect,
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    RenderingPostFx,
    Project,
    Export,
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
    pub panel_layout: PanelLayoutState,
    pub settings_tab: SettingsTab,
    pub explorer_search: String,
    pub explorer_search_visible: bool,
    pub properties_filter: String,
    pub project_search: String,
    pub project_menu_open: Option<String>,
    pub create_project_modal: bool,
    pub rename_project_modal: Option<String>,
    pub rename_project_buf: String,
    pub collapsed_nodes: HashSet<u32>,
    pub top_ribbon_tab: u8,
    pub color_picker: Option<ActiveColorPicker>,
    pub add_node_popup_open: bool,
    pub create_node_search: String,
    pub create_node_focus_search: bool,
    pub create_node_selected: NodeKind,
    pub renaming_node_id: Option<u32>,
    pub rename_node_buf: String,
    pub explorer_drag_node_id: Option<u32>,
    pub output_filter_info: bool,
    pub output_filter_warn: bool,
    pub output_filter_error: bool,
    pub output_search: String,
    pub output_auto_scroll: bool,
    pub cached_projects: Vec<String>,
    pub cached_project_meta: HashMap<String, (bool, usize, String)>,
    pub cached_scenes: Vec<String>,
    pub cached_prefabs: Vec<String>,
    pub scene_load_failed: bool,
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
        let mut scene = SceneDocument::default_3d();
        let env_id = scene.ensure_hierarchy_roots();
        let ui_overlay_enabled = scene.nodes.iter().any(|n| n.kind.is_ui_or_root());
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
            panel_layout: PanelLayoutState::default(),
            settings_tab: SettingsTab::General,
            explorer_search: String::new(),
            explorer_search_visible: true,
            properties_filter: String::new(),
            project_search: String::new(),
            project_menu_open: None,
            create_project_modal: false,
            rename_project_modal: None,
            rename_project_buf: String::new(),
            collapsed_nodes: HashSet::new(),
            top_ribbon_tab: 0,
            color_picker: None,
            add_node_popup_open: false,
            create_node_search: String::new(),
            create_node_focus_search: false,
            create_node_selected: NodeKind::Cube,
            renaming_node_id: None,
            rename_node_buf: String::new(),
            explorer_drag_node_id: None,
            output_filter_info: true,
            output_filter_warn: true,
            output_filter_error: true,
            output_search: String::new(),
            output_auto_scroll: true,
            cached_projects: Vec::new(),
            cached_project_meta: HashMap::new(),
            cached_scenes: Vec::new(),
            cached_prefabs: Vec::new(),
            scene_load_failed: false,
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
        studio.refresh_projects_cache();
        studio.refresh_syntax_check();
        studio
    }

    pub fn open_create_node_modal(&mut self) {
        self.add_node_popup_open = true;
        self.create_node_search.clear();
        self.create_node_focus_search = true;
    }

    pub fn any_modal_open(&self) -> bool {
        self.color_picker.is_some()
            || self.add_node_popup_open
            || self.settings_modal
            || self.create_project_modal
            || self.rename_project_modal.is_some()
            || self.new_scene_modal
            || self.save_prefab_modal
    }

    pub fn handle_back_pressed(
        &mut self,
        ctx: &egui::Context,
        actions: &mut Vec<StudioAction>,
    ) -> bool {
        if let Some(focused_id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(focused_id));
            return true;
        }
        if self.color_picker.is_some() {
            self.color_picker = None;
            return true;
        }
        if self.add_node_popup_open {
            self.add_node_popup_open = false;
            return true;
        }
        if self.save_prefab_modal {
            self.save_prefab_modal = false;
            return true;
        }
        if self.new_scene_modal {
            self.new_scene_modal = false;
            return true;
        }
        if self.rename_project_modal.is_some() {
            self.rename_project_modal = None;
            return true;
        }
        if self.create_project_modal {
            self.create_project_modal = false;
            return true;
        }
        if self.settings_modal {
            self.settings_modal = false;
            return true;
        }
        if self.project_menu_open.is_some() {
            self.project_menu_open = None;
            return true;
        }
        if self.renaming_node_id.is_some() {
            self.renaming_node_id = None;
            return true;
        }
        if self.playtest_running {
            self.stop_playtest(actions);
            return true;
        }
        if self.bottom_expanded {
            self.bottom_expanded = false;
            return true;
        }
        if self.active_project.is_some() {
            if self.dirty {
                self.save_active_scene();
            }
            self.active_project = None;
            self.refresh_projects_cache();
            return true;
        }
        false
    }

    pub fn refresh_projects_cache(&mut self) {
        let projects = self.storage.list_projects();
        let mut meta = HashMap::with_capacity(projects.len());
        for proj in &projects {
            let is_2d = self.storage.project_is_2d(proj);
            let scenes = self.storage.list_scenes(proj);
            let scene_count = scenes.len().max(1);
            let preferred = if scenes.iter().any(|s| s == "Main") {
                "Main".to_string()
            } else {
                scenes
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Main".to_string())
            };
            meta.insert(
                proj.clone(),
                (is_2d, scene_count, format!("{}.scene", preferred.to_ascii_lowercase())),
            );
        }
        self.cached_projects = projects;
        self.cached_project_meta = meta;
    }

    pub fn refresh_project_assets_cache(&mut self) {
        if let Some(proj) = self.active_project.as_deref() {
            self.cached_scenes = self.storage.list_scenes(proj);
            self.cached_prefabs = self.storage.list_prefabs(proj);
        } else {
            self.cached_scenes.clear();
            self.cached_prefabs.clear();
        }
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
        self.refresh_projects_cache();
        self.refresh_project_assets_cache();
    }

    pub fn open_project(&mut self, project: &str) {
        self.project_settings = self.storage.load_project_settings(project);
        let scenes = self.storage.list_scenes(project);
        let first_scene = if scenes.iter().any(|s| s == "Main") {
            "Main".to_string()
        } else {
            scenes
                .first()
                .cloned()
                .unwrap_or_else(|| "Main".to_string())
        };
        let scene_path = self.storage.scene_path(project, &first_scene);
        self.scene_load_failed = false;
        match self.storage.load_scene(project, &first_scene) {
            Ok(doc) => {
                self.scene = doc;
            }
            Err(err) => {
                if !scene_path.exists() {
                    self.scene = SceneDocument::from_template(&first_scene, "empty_3d");
                    let _ = self.storage.save_scene(project, &first_scene, &self.scene);
                } else {
                    self.scene = SceneDocument::from_template(&first_scene, "empty_3d");
                    self.scene_load_failed = true;
                    self.log_error(format!(
                        "Could not load '{first_scene}.json': {err} (original file kept untouched)"
                    ));
                }
            }
        }
        self.active_project = Some(project.to_string());
        self.active_scene_name = first_scene;
        self.selected_node_id = self
            .scene
            .nodes
            .iter()
            .find(|n| n.kind.is_3d_mesh() || n.kind.is_2d())
            .map(|n| n.id)
            .or_else(|| self.scene.environment_id());
        let has_2d = self.scene.nodes.iter().any(|n| n.kind.is_2d());
        let has_3d = self.scene.nodes.iter().any(|n| n.kind.is_3d_mesh());
        self.workspace_mode = if has_2d && !has_3d {
            WorkspaceMode::Mode2D
        } else {
            WorkspaceMode::Mode3D
        };
        self.project_menu_open = None;
        self.create_project_modal = false;
        self.rename_project_modal = None;
        self.color_picker = None;
        self.add_node_popup_open = false;
        self.renaming_node_id = None;
        self.explorer_drag_node_id = None;
        self.collapsed_nodes.clear();
        self.explorer_search.clear();
        self.playtest_running = false;
        self.playtest_paused = false;
        self.undo_stack.clear();
        self.dirty = false;
        self.sync_ui_overlay_default();
        self.active_script_tab = ScriptTab::Main;
        self.syntax_cache_src.clear();
        self.refresh_syntax_check();
        self.refresh_project_assets_cache();
        self.log_info(format!("Opened project '{project}'"));
    }

    pub fn switch_scene(&mut self, scene_name: &str) {
        let Some(proj) = self.active_project.clone() else {
            return;
        };
        if scene_name == self.active_scene_name && !self.scene_load_failed {
            return;
        }
        if self.dirty && !self.scene_load_failed {
            self.save_active_scene();
        }
        let scene_path = self.storage.scene_path(&proj, scene_name);
        self.scene_load_failed = false;
        match self.storage.load_scene(&proj, scene_name) {
            Ok(doc) => {
                self.scene = doc;
            }
            Err(err) => {
                if !scene_path.exists() {
                    self.scene = SceneDocument::from_template(scene_name, "empty_3d");
                    let _ = self.storage.save_scene(&proj, scene_name, &self.scene);
                } else {
                    self.scene = SceneDocument::from_template(scene_name, "empty_3d");
                    self.scene_load_failed = true;
                    self.log_error(format!(
                        "Could not load '{scene_name}.json': {err} (original file kept untouched)"
                    ));
                }
            }
        }
        self.active_scene_name = scene_name.to_string();
        self.selected_node_id = self
            .scene
            .nodes
            .iter()
            .find(|n| n.kind.is_3d_mesh() || n.kind.is_2d())
            .map(|n| n.id)
            .or_else(|| self.scene.environment_id());
        let has_2d = self.scene.nodes.iter().any(|n| n.kind.is_2d());
        let has_3d = self.scene.nodes.iter().any(|n| n.kind.is_3d_mesh());
        self.workspace_mode = if has_2d && !has_3d {
            WorkspaceMode::Mode2D
        } else {
            WorkspaceMode::Mode3D
        };
        self.collapsed_nodes.clear();
        self.explorer_search.clear();
        self.renaming_node_id = None;
        self.explorer_drag_node_id = None;
        self.undo_stack.clear();
        self.dirty = false;
        self.sync_ui_overlay_default();
        self.active_script_tab = ScriptTab::Main;
        self.syntax_cache_src.clear();
        self.refresh_syntax_check();
        self.log_info(format!("Switched to scene '{scene_name}'"));
    }

    pub fn sync_ui_overlay_default(&mut self) {
        if self.scene.nodes.iter().any(|n| n.kind.is_ui_or_root()) {
            self.ui_overlay_enabled = true;
        }
    }

    pub fn expand_ancestors(&mut self, node_id: u32) {
        let mut cursor = self.scene.node_by_id(node_id).and_then(|n| n.parent_id);
        let mut guard = 0usize;
        while let Some(pid) = cursor {
            guard += 1;
            if guard > self.scene.nodes.len() + 2 {
                break;
            }
            self.collapsed_nodes.remove(&pid);
            cursor = self.scene.node_by_id(pid).and_then(|n| n.parent_id);
        }
    }

    fn revalidate_selection_and_script(&mut self) {
        if let Some(sel) = self.selected_node_id {
            if self.scene.node_by_id(sel).is_none() {
                self.selected_node_id = self.scene.environment_id();
            }
        }
        if let ScriptTab::Node(nid) = self.active_script_tab {
            if self.scene.node_by_id(nid).is_none() {
                self.active_script_tab = ScriptTab::Main;
            }
        }
        if let Some(rid) = self.renaming_node_id {
            if self.scene.node_by_id(rid).is_none() {
                self.renaming_node_id = None;
            }
        }
        self.syntax_cache_src.clear();
        self.refresh_syntax_check();
    }

    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.scene.clone());
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.undo(self.scene.clone()) {
            self.scene = prev;
            self.scene.ensure_hierarchy_roots();
            self.dirty = true;
            self.revalidate_selection_and_script();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.undo_stack.redo(self.scene.clone()) {
            self.scene = next;
            self.scene.ensure_hierarchy_roots();
            self.dirty = true;
            self.revalidate_selection_and_script();
        }
    }

    pub fn add_node_and_select(&mut self, kind: NodeKind) -> u32 {
        self.push_undo();
        let id = self.scene.add_node(kind, self.selected_node_id);
        self.expand_ancestors(id);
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
            self.expand_ancestors(new_id);
            self.selected_node_id = Some(new_id);
            self.dirty = true;
            self.log_info(format!("Duplicated node #{id}"));
        }
    }

    pub fn delete_node_by_id(&mut self, id: u32) {
        self.push_undo();
        if self.scene.remove_node(id) {
            self.dirty = true;
            self.revalidate_selection_and_script();
            self.log_info(format!("Deleted node #{id}"));
        }
    }

    pub fn save_active_scene(&mut self) {
        if self.scene_load_failed {
            self.log_warn(
                "Refusing to overwrite original scene file because initial load failed.",
            );
            return;
        }
        let Some(proj) = self.active_project.clone() else {
            return;
        };
        let scene_name = self.active_scene_name.clone();
        self.scene.name = scene_name.clone();
        match self.storage.save_scene(&proj, &scene_name, &self.scene) {
            Ok(()) => {
                self.dirty = false;
                self.refresh_project_assets_cache();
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

    pub fn active_script_label(&self) -> String {
        match self.active_script_tab {
            ScriptTab::Main => "main.bb".to_string(),
            ScriptTab::Node(id) => self
                .scene
                .node_by_id(id)
                .map(|n| format!("{}.bb", n.name))
                .unwrap_or_else(|| "main.bb".to_string()),
        }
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
                let msg = format!("L{line}:{col} {}", d.message);
                self.syntax_diagnostics.push(msg);
            }
        }
    }

    pub fn log_info(&mut self, msg: impl Into<String>) {
        self.push_log(ConsoleLevel::Info, msg.into());
    }

    pub fn log_warn(&mut self, msg: impl Into<String>) {
        self.push_log(ConsoleLevel::Warn, msg.into());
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
        params.selected_origin = if self.playtest_running {
            None
        } else {
            self.selected_node_id
                .and_then(|id| self.scene.node_by_id(id))
                .filter(|n| {
                    !matches!(
                        n.kind,
                        NodeKind::Environment | NodeKind::Script | NodeKind::ScreenGui
                    ) && !n.kind.is_ui()
                        && !n.kind.is_2d()
                })
                .map(|n| n.transform.position)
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

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<StudioAction>) {
        if ctx.wants_keyboard_input() || self.any_modal_open() || self.playtest_running {
            return;
        }
        let (q, w, e, r, f, f2, undo, redo, save, dup, del) = ctx.input(|i| {
            let cmd = i.modifiers.command || i.modifiers.ctrl;
            let shift = i.modifiers.shift;
            (
                !cmd && i.key_pressed(Key::Q),
                !cmd && i.key_pressed(Key::W),
                !cmd && i.key_pressed(Key::E),
                !cmd && i.key_pressed(Key::R),
                !cmd && i.key_pressed(Key::F),
                !cmd && i.key_pressed(Key::F2),
                cmd && !shift && i.key_pressed(Key::Z),
                (cmd && shift && i.key_pressed(Key::Z)) || (cmd && i.key_pressed(Key::Y)),
                cmd && i.key_pressed(Key::S),
                cmd && i.key_pressed(Key::D),
                !cmd && (i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)),
            )
        });
        if q {
            self.gizmo_mode = GizmoMode::Select;
        } else if w {
            self.gizmo_mode = GizmoMode::Move;
        } else if e {
            self.gizmo_mode = GizmoMode::Rotate;
        } else if r {
            self.gizmo_mode = GizmoMode::Scale;
        }
        if f {
            if let Some(id) = self.selected_node_id {
                actions.push(StudioAction::FocusNode(id));
            }
        }
        if f2 {
            if let Some(id) = self.selected_node_id {
                if let Some(node) = self.scene.node_by_id(id) {
                    if node.kind != NodeKind::Environment {
                        self.renaming_node_id = Some(id);
                        self.rename_node_buf = node.name.clone();
                    }
                }
            }
        }
        if undo {
            self.undo();
        } else if redo {
            self.redo();
        }
        if save {
            self.save_active_scene();
        }
        if dup {
            if let Some(id) = self.selected_node_id {
                self.duplicate_selected_or(id);
            }
        }
        if del {
            if let Some(id) = self.selected_node_id {
                self.delete_node_by_id(id);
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
            self.render_modals(ctx, &mut actions);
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

        self.handle_keyboard_shortcuts(ctx, &mut actions);
        self.render_top_bar(ctx, fps, &mut actions);
        self.render_status_bar(ctx, backend_label);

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
                let initial_rects = compute_dock_rects(
                    area,
                    &self.panel_layout,
                    self.explorer_minimized,
                    self.properties_minimized,
                    self.bottom_expanded,
                );

                let modal_open = self.any_modal_open();
                let (left_hovered, right_hovered, bottom_hovered) = if !modal_open {
                    self.handle_dock_splitters(ui, area, initial_rects)
                } else {
                    self.panel_layout.active_splitter = None;
                    (false, false, false)
                };

                let rects = compute_dock_rects(
                    area,
                    &self.panel_layout,
                    self.explorer_minimized,
                    self.properties_minimized,
                    self.bottom_expanded,
                );
                let left_rect = rects.left_rect;
                let right_rect = rects.right_rect;
                let vp_rect = rects.vp_rect;
                let dock_rect = rects.dock_rect;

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

                self.paint_dock_splitter_handles(
                    ui,
                    rects,
                    left_hovered,
                    right_hovered,
                    bottom_hovered,
                );
            });

        let viewport_rect_px = if self.playtest_running
            && self.playtest_window_mode == PlaytestWindowMode::Windowed
        {
            render_windowed_playtest(self, ctx, screen_px, pixels_per_point, &mut actions)
        } else {
            center_vp_px
        };

        self.render_modals(ctx, &mut actions);

        StudioFrameOutput {
            viewport_rect_px,
            wants_keyboard: ctx.wants_keyboard_input(),
            actions,
        }
    }

    fn handle_dock_splitters(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        rects: DockRects,
    ) -> (bool, bool, bool) {
        let hit_t = DockMetrics::SPLITTER_HIT_THICKNESS;
        let gap = DockMetrics::GAP;

        let left_cx = rects.left_rect.right() + gap * 0.5;
        let left_hit = Rect::from_center_size(
            pos2(left_cx, area.center().y),
            vec2(hit_t, area.height()),
        );
        let left_resp = ui.interact(
            left_hit,
            Id::new("bbe_splitter_left"),
            Sense::click_and_drag(),
        );
        if left_resp.hovered() || left_resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if left_resp.double_clicked() {
            self.explorer_minimized = false;
            self.panel_layout.explorer_width = DockMetrics::EXPLORER_DEFAULT_W;
        }
        if left_resp.drag_started() || left_resp.dragged() {
            self.panel_layout.active_splitter = Some(DockSplitter::Left);
            if let Some(pos) = left_resp.interact_pointer_pos() {
                let target_w = (pos.x - area.left()).max(0.0);
                if target_w < DockMetrics::EXPLORER_COLLAPSE_THRESHOLD {
                    self.explorer_minimized = true;
                } else {
                    self.explorer_minimized = false;
                    self.panel_layout.explorer_width =
                        target_w.clamp(DockMetrics::EXPLORER_MIN_W, DockMetrics::EXPLORER_MAX_W);
                }
            }
        }

        let right_cx = rects.right_rect.left() - gap * 0.5;
        let right_hit = Rect::from_center_size(
            pos2(right_cx, area.center().y),
            vec2(hit_t, area.height()),
        );
        let right_resp = ui.interact(
            right_hit,
            Id::new("bbe_splitter_right"),
            Sense::click_and_drag(),
        );
        if right_resp.hovered() || right_resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if right_resp.double_clicked() {
            self.properties_minimized = false;
            self.panel_layout.properties_width = DockMetrics::PROPERTIES_DEFAULT_W;
        }
        if right_resp.drag_started() || right_resp.dragged() {
            self.panel_layout.active_splitter = Some(DockSplitter::Right);
            if let Some(pos) = right_resp.interact_pointer_pos() {
                let target_w = (area.right() - pos.x).max(0.0);
                if target_w < DockMetrics::PROPERTIES_COLLAPSE_THRESHOLD {
                    self.properties_minimized = true;
                } else {
                    self.properties_minimized = false;
                    self.panel_layout.properties_width = target_w
                        .clamp(DockMetrics::PROPERTIES_MIN_W, DockMetrics::PROPERTIES_MAX_W);
                }
            }
        }

        let mut bottom_hovered = false;
        if self.bottom_expanded && rects.dock_rect.is_some() {
            let bot_cy = rects.vp_rect.bottom() + gap * 0.5;
            let bot_hit = Rect::from_center_size(
                pos2(rects.vp_rect.center().x, bot_cy),
                vec2(rects.vp_rect.width(), hit_t),
            );
            let bot_resp = ui.interact(
                bot_hit,
                Id::new("bbe_splitter_bottom"),
                Sense::click_and_drag(),
            );
            bottom_hovered = bot_resp.hovered() || bot_resp.dragged();
            if bottom_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if bot_resp.double_clicked() {
                self.panel_layout.bottom_dock_height = DockMetrics::BOTTOM_DEFAULT_H;
            }
            if bot_resp.drag_started() || bot_resp.dragged() {
                self.panel_layout.active_splitter = Some(DockSplitter::Bottom);
                if let Some(pos) = bot_resp.interact_pointer_pos() {
                    let target_h = (area.bottom() - pos.y).max(0.0);
                    if target_h < DockMetrics::BOTTOM_COLLAPSE_THRESHOLD {
                        self.bottom_expanded = false;
                    } else {
                        let max_h = (area.height() * DockMetrics::BOTTOM_MAX_FRAC)
                            .max(DockMetrics::BOTTOM_MIN_H);
                        self.panel_layout.bottom_dock_height =
                            target_h.clamp(DockMetrics::BOTTOM_MIN_H, max_h);
                    }
                }
            }
        }

        if !ui.ctx().input(|i| i.pointer.any_down()) {
            self.panel_layout.active_splitter = None;
        }

        (
            left_resp.hovered() || left_resp.dragged(),
            right_resp.hovered() || right_resp.dragged(),
            bottom_hovered,
        )
    }

    fn paint_dock_splitter_handles(
        &self,
        ui: &mut egui::Ui,
        rects: DockRects,
        left_hovered: bool,
        right_hovered: bool,
        bottom_hovered: bool,
    ) {
        let p = ui.painter();
        let gap = DockMetrics::GAP;

        let left_col = if self.panel_layout.active_splitter == Some(DockSplitter::Left) {
            Palette::ACCENT
        } else if left_hovered {
            Palette::BORDER_BRIGHT
        } else {
            Palette::BORDER
        };
        let left_pill = Rect::from_center_size(
            pos2(rects.left_rect.right() + gap * 0.5, rects.left_rect.center().y),
            vec2(3.0, 32.0),
        );
        p.rect_filled(left_pill, CornerRadius::same(2), left_col);

        let right_col = if self.panel_layout.active_splitter == Some(DockSplitter::Right) {
            Palette::ACCENT
        } else if right_hovered {
            Palette::BORDER_BRIGHT
        } else {
            Palette::BORDER
        };
        let right_pill = Rect::from_center_size(
            pos2(rects.right_rect.left() - gap * 0.5, rects.right_rect.center().y),
            vec2(3.0, 32.0),
        );
        p.rect_filled(right_pill, CornerRadius::same(2), right_col);

        if self.bottom_expanded && rects.dock_rect.is_some() {
            let bot_col = if self.panel_layout.active_splitter == Some(DockSplitter::Bottom) {
                Palette::ACCENT
            } else if bottom_hovered {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            };
            let bot_pill = Rect::from_center_size(
                pos2(rects.vp_rect.center().x, rects.vp_rect.bottom() + gap * 0.5),
                vec2(36.0, 3.0),
            );
            p.rect_filled(bot_pill, CornerRadius::same(2), bot_col);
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
                            self.refresh_projects_cache();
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
                let projects: Vec<String> = self
                    .cached_projects
                    .iter()
                    .filter(|p| query.is_empty() || p.to_ascii_lowercase().contains(&query))
                    .cloned()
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
                            let (is_2d, scene_count, first_scene) = self
                                .cached_project_meta
                                .get(proj)
                                .cloned()
                                .unwrap_or_else(|| (false, 1, "main.scene".to_string()));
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
                                menu_anchor_y = row_frame
                                    .response
                                    .rect
                                    .top()
                                    .clamp(56.0, (screen.bottom() - 190.0).max(56.0));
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
                                            self.refresh_projects_cache();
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
                                            self.refresh_projects_cache();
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
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(106.0, 34.0), Sense::click());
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
                                    .size(11.0)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(0.0, 24.0)),
                        )
                        .on_hover_text("Return to Project Hub");
                    if hub_btn.clicked() {
                        if self.playtest_running {
                            self.stop_playtest(actions);
                        }
                        if self.dirty {
                            self.save_active_scene();
                        }
                        self.active_project = None;
                        self.refresh_projects_cache();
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
                        .on_hover_text("Undo (Ctrl+Z)")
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
                        .on_hover_text("Redo (Ctrl+Shift+Z)")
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
                            "Save Scene (Unsaved, Ctrl+S)"
                        } else {
                            "Save Scene (Ctrl+S)"
                        })
                        .clicked()
                    {
                        self.save_active_scene();
                    }

                    let center_pad = ((ui.available_width() - 340.0) * 0.42).max(10.0);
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
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(vec2(26.0, 24.0)),
                            )
                            .on_hover_text("Studio & Project Settings")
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

    fn render_status_bar(&mut self, ctx: &egui::Context, backend_label: &str) {
        let tool_name = match self.gizmo_mode {
            GizmoMode::Select => "Select tool",
            GizmoMode::Move => "Move tool",
            GizmoMode::Rotate => "Rotate tool",
            GizmoMode::Scale => "Scale tool",
        };
        let sel_count = usize::from(self.selected_node_id.is_some());
        let node_count = self.scene.nodes.len();
        let syntax_ok = self.syntax_diagnostics.is_empty();
        let script_label = self.active_script_label();
        let error_count = self.syntax_diagnostics.len()
            + self
                .console_logs
                .iter()
                .filter(|e| e.level == ConsoleLevel::Error)
                .count();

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
                        format!("{script_label} OK")
                    } else {
                        format!("{script_label} ({} err)", self.syntax_diagnostics.len())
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
                    let out_txt = if error_count > 0 {
                        format!("Output ({error_count})")
                    } else {
                        "Output".to_string()
                    };
                    let out_col = if error_count > 0 {
                        Palette::DANGER
                    } else if self.bottom_expanded && self.bottom_tab == BottomTab::Output {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    };
                    if ui
                        .add(
                            Button::new(RichText::new(out_txt).size(9.5).color(out_col))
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
                    let assets_col =
                        if self.bottom_expanded && self.bottom_tab == BottomTab::Assets {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        };
                    if ui
                        .add(
                            Button::new(RichText::new("Assets").size(9.5).color(assets_col))
                                .frame(false),
                        )
                        .clicked()
                    {
                        if self.bottom_expanded && self.bottom_tab == BottomTab::Assets {
                            self.bottom_expanded = false;
                        } else {
                            self.bottom_expanded = true;
                            self.bottom_tab = BottomTab::Assets;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(backend_label)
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

    fn render_modals(&mut self, ctx: &egui::Context, actions: &mut Vec<StudioAction>) {
        let screen = ctx.screen_rect();
        let esc_pressed = ctx.input(|i| i.key_pressed(Key::Escape));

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

        if self.add_node_popup_open {
            render_create_node_modal(self, ctx);
        }

        if self.create_project_modal {
            let mut close = esc_pressed;
            let mut create_now = false;
            if render_modal_scrim(ctx, "bbe_create_project_scrim", screen) {
                close = true;
            }
            let max_h = (screen.height() - 48.0).max(200.0);
            let mut open = true;
            Window::new("New Project")
                .id(Id::new("bbe_create_project_modal"))
                .open(&mut open)
                .order(Order::Foreground)
                .pivot(Align2::CENTER_CENTER)
                .default_pos(screen.center())
                .movable(true)
                .collapsible(false)
                .resizable(false)
                .constrain(true)
                .default_width(300.0)
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .max_height(max_h)
                        .show(ui, |ui| {
                            ui.set_width(280.0);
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
            if !open {
                close = true;
            }
            if create_now {
                let name = self.new_project_name.clone();
                let tpl = self.new_project_template.clone();
                match self.storage.create_project(&name, &tpl) {
                    Ok(settings) => {
                        let proj_name = settings.app_name;
                        self.refresh_projects_cache();
                        self.open_project(&proj_name);
                        self.workspace_mode = if tpl == "2d_platformer" {
                            WorkspaceMode::Mode2D
                        } else {
                            WorkspaceMode::Mode3D
                        };
                        self.create_project_modal = false;
                    }
                    Err(e) => {
                        self.log_error(format!("Could not create project: {e}"));
                    }
                }
            } else if close {
                self.create_project_modal = false;
            }
        }

        if let Some(old_name) = self.rename_project_modal.clone() {
            let mut close = esc_pressed;
            let mut apply_rename = false;
            if render_modal_scrim(ctx, "bbe_rename_project_scrim", screen) {
                close = true;
            }
            let max_h = (screen.height() - 48.0).max(160.0);
            let mut open = true;
            Window::new("Rename Project")
                .id(Id::new("bbe_rename_project_modal"))
                .open(&mut open)
                .order(Order::Foreground)
                .pivot(Align2::CENTER_CENTER)
                .default_pos(screen.center())
                .movable(true)
                .collapsible(false)
                .resizable(false)
                .constrain(true)
                .default_width(280.0)
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .max_height(max_h)
                        .show(ui, |ui| {
                            ui.set_width(260.0);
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
            if !open {
                close = true;
            }
            if apply_rename {
                let new_name = self.rename_project_buf.trim().to_string();
                if !new_name.is_empty() {
                    if let Err(e) = self.storage.rename_project(&old_name, &new_name) {
                        self.log_error(format!("Rename failed: {e}"));
                    } else {
                        self.refresh_projects_cache();
                    }
                }
                self.rename_project_modal = None;
            } else if close {
                self.rename_project_modal = None;
            }
        }

        if self.new_scene_modal {
            let mut open = !esc_pressed;
            if render_modal_scrim(ctx, "bbe_new_scene_scrim", screen) {
                open = false;
            }
            let max_h = (screen.height() - 48.0).max(160.0);
            Window::new("New Scene")
                .id(Id::new("bbe_new_scene_modal"))
                .open(&mut open)
                .order(Order::Foreground)
                .pivot(Align2::CENTER_CENTER)
                .default_pos(screen.center())
                .movable(true)
                .collapsible(false)
                .resizable(false)
                .constrain(true)
                .default_width(280.0)
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .max_height(max_h)
                        .show(ui, |ui| {
                            ui.set_width(260.0);
                            ui.label(
                                RichText::new("Scene Name")
                                    .size(10.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_scene_name)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Create")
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
                                        if let Some(proj) = self.active_project.clone() {
                                            let name = self.new_scene_name.trim().to_string();
                                            if !name.is_empty() {
                                                let doc =
                                                    SceneDocument::from_template(&name, "empty_3d");
                                                if self
                                                    .storage
                                                    .save_scene(&proj, &name, &doc)
                                                    .is_ok()
                                                {
                                                    self.scene = doc;
                                                    self.active_scene_name = name;
                                                    self.scene_load_failed = false;
                                                    self.selected_node_id =
                                                        self.scene.environment_id();
                                                    self.collapsed_nodes.clear();
                                                    self.explorer_search.clear();
                                                    self.undo_stack.clear();
                                                    self.dirty = false;
                                                    self.sync_ui_overlay_default();
                                                    self.active_script_tab = ScriptTab::Main;
                                                    self.syntax_cache_src.clear();
                                                    self.refresh_syntax_check();
                                                    self.refresh_project_assets_cache();
                                                    self.new_scene_modal = false;
                                                }
                                            }
                                        }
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
                                        self.new_scene_modal = false;
                                    }
                                });
                            });
                        });
                });
            if !open {
                self.new_scene_modal = false;
            }
        }

        if self.settings_modal {
            let mut open = !esc_pressed;
            if render_modal_scrim(ctx, "bbe_settings_scrim", screen) {
                open = false;
            }
            let max_h = (screen.height() - 64.0).clamp(220.0, 440.0);
            let modal_w = (screen.width() - 48.0).clamp(300.0, 420.0);
            Window::new("Studio & Project Settings")
                .id(Id::new("bbe_settings_modal"))
                .open(&mut open)
                .order(Order::Foreground)
                .pivot(Align2::CENTER_CENTER)
                .default_pos(screen.center())
                .movable(true)
                .collapsible(false)
                .resizable(false)
                .constrain(true)
                .default_width(modal_w)
                .show(ctx, |ui| {
                    ui.set_width(modal_w - 20.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        for (tab, label) in [
                            (SettingsTab::General, "General"),
                            (SettingsTab::RenderingPostFx, "Rendering"),
                            (SettingsTab::Project, "Project"),
                            (SettingsTab::Export, "Export"),
                        ] {
                            let active = self.settings_tab == tab;
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(label).size(10.5).color(if active {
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
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(68.0, 24.0)),
                                )
                                .clicked()
                            {
                                self.settings_tab = tab;
                            }
                        }
                    });
                    ui.add_space(8.0);

                    ScrollArea::vertical()
                        .id_salt("bbe_settings_scroll")
                        .max_height(max_h)
                        .show(ui, |ui| {
                            match self.settings_tab {
                                SettingsTab::General => {
                                    ui.checkbox(&mut self.show_grid, "Show Viewport Grid");
                                    ui.checkbox(&mut self.wireframe, "Wireframe Shading");
                                    ui.checkbox(&mut self.is_ortho, "Orthographic Camera");
                                    ui.checkbox(&mut self.show_stats, "Show Performance Stats");
                                    ui.checkbox(&mut self.snap_enabled, "Snap Gizmo Transforms");
                                    ui.checkbox(&mut self.ui_overlay_enabled, "Show UI Overlay");
                                    ui.add_space(8.0);
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Reset Panel Layout")
                                                    .size(10.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(5)),
                                        )
                                        .clicked()
                                    {
                                        self.panel_layout = PanelLayoutState::default();
                                        self.explorer_minimized = false;
                                        self.properties_minimized = false;
                                    }
                                }
                                SettingsTab::RenderingPostFx => {
                                    let pp = &mut self.scene.post_process;
                                    let tm_label = match pp.tonemap_mode {
                                        0 => "AgX",
                                        1 => "ACES",
                                        2 => "Reinhard",
                                        _ => "Neutral",
                                    };
                                    Grid::new("settings_pp_grid")
                                        .num_columns(2)
                                        .spacing([10.0, 6.0])
                                        .show(ui, |ui| {
                                            ui.label("Tone Mapper");
                                            ComboBox::from_id_salt("settings_tm")
                                                .selected_text(tm_label)
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(&mut pp.tonemap_mode, 0, "AgX");
                                                    ui.selectable_value(&mut pp.tonemap_mode, 1, "ACES");
                                                    ui.selectable_value(&mut pp.tonemap_mode, 2, "Reinhard");
                                                    ui.selectable_value(&mut pp.tonemap_mode, 3, "Neutral");
                                                });
                                            ui.end_row();
                                            ui.label("Exposure");
                                            ui.add(egui::Slider::new(&mut pp.exposure, 0.2..=3.0));
                                            ui.end_row();
                                            ui.label("Contrast");
                                            ui.add(egui::Slider::new(&mut pp.contrast, 0.5..=2.0));
                                            ui.end_row();
                                            ui.label("Saturation");
                                            ui.add(egui::Slider::new(&mut pp.saturation, 0.0..=2.0));
                                            ui.end_row();
                                        });
                                    ui.add_space(4.0);
                                    ui.checkbox(&mut pp.bloom_enabled, "Bloom");
                                    ui.checkbox(&mut pp.ao_enabled, "Ambient Occlusion (SSAO)");
                                    ui.checkbox(&mut pp.vignette_enabled, "Vignette");
                                    ui.checkbox(&mut pp.sharpen_enabled, "Sharpen");
                                    ui.checkbox(&mut pp.color_grading_enabled, "Color Grading");
                                    ui.checkbox(&mut pp.dof_enabled, "Depth of Field");
                                    ui.checkbox(&mut pp.chroma_enabled, "Chromatic Aberration");
                                    ui.checkbox(&mut pp.grain_enabled, "Film Grain");
                                    ui.checkbox(&mut pp.motion_blur_enabled, "Motion Blur");
                                    ui.add_space(6.0);
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Reset Filament Defaults")
                                                    .size(10.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(5)),
                                        )
                                        .clicked()
                                    {
                                        self.scene.post_process = PostProcessSettings::default();
                                        self.dirty = true;
                                    }
                                }
                                SettingsTab::Project => {
                                    Grid::new("proj_settings_grid")
                                        .num_columns(2)
                                        .spacing([8.0, 6.0])
                                        .show(ui, |ui| {
                                            ui.label("App Name");
                                            ui.text_edit_singleline(
                                                &mut self.project_settings.app_name,
                                            );
                                            ui.end_row();
                                            ui.label("Package ID");
                                            ui.text_edit_singleline(
                                                &mut self.project_settings.package_id,
                                            );
                                            ui.end_row();
                                            ui.label("Target FPS");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut self.project_settings.target_fps,
                                                )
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
                                                .selected_text(
                                                    &self.project_settings.renderer_preference,
                                                )
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(
                                                        &mut self
                                                            .project_settings
                                                            .renderer_preference,
                                                        "Vulkan".to_string(),
                                                        "Vulkan",
                                                    );
                                                    ui.selectable_value(
                                                        &mut self
                                                            .project_settings
                                                            .renderer_preference,
                                                        "Auto".to_string(),
                                                        "Auto",
                                                    );
                                                });
                                            ui.end_row();
                                        });
                                    ui.add_space(8.0);
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Save Project Settings")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(Palette::BG_DEEP),
                                            )
                                            .fill(Palette::ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .clicked()
                                    {
                                        if let Some(proj) = self.active_project.clone() {
                                            let _ = self
                                                .storage
                                                .save_project_settings(&proj, &self.project_settings);
                                            self.log_info("Saved project settings.");
                                        }
                                    }
                                }
                                SettingsTab::Export => {
                                    let proj_name = self
                                        .active_project
                                        .clone()
                                        .unwrap_or_else(|| self.project_settings.app_name.clone());
                                    let out_path = self
                                        .storage
                                        .project_dir(&proj_name)
                                        .join(format!("{}.bbpak", self.project_settings.app_name));
                                    ui.label(
                                        RichText::new(format!(
                                            "App: {}",
                                            self.project_settings.app_name
                                        ))
                                        .size(11.0)
                                        .color(Palette::TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "Package: {}",
                                            self.project_settings.package_id
                                        ))
                                        .size(10.5)
                                        .color(Palette::TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!("Output: {}", out_path.display()))
                                            .size(10.0)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    ui.add_space(10.0);
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(format!(
                                                    "{}  Export .bbpak",
                                                    icons::PACKAGE
                                                ))
                                                .size(11.0)
                                                .strong()
                                                .color(Palette::BG_DEEP),
                                            )
                                            .fill(Palette::ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(vec2(130.0, 28.0)),
                                        )
                                        .clicked()
                                    {
                                        actions.push(StudioAction::ExportBbpak {
                                            app_name: self.project_settings.app_name.clone(),
                                            package_id: self.project_settings.package_id.clone(),
                                            out_path,
                                        });
                                        self.settings_modal = false;
                                    }
                                }
                            }
                        });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("Close")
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
                                self.settings_modal = false;
                            }
                        });
                    });
                });
            if !open {
                self.settings_modal = false;
            }
        }

        if self.save_prefab_modal {
            let mut open = !esc_pressed;
            if render_modal_scrim(ctx, "bbe_save_prefab_scrim", screen) {
                open = false;
            }
            let max_h = (screen.height() - 48.0).max(160.0);
            Window::new("Save Prefab")
                .id(Id::new("bbe_save_prefab_modal"))
                .open(&mut open)
                .order(Order::Foreground)
                .pivot(Align2::CENTER_CENTER)
                .default_pos(screen.center())
                .movable(true)
                .collapsible(false)
                .resizable(false)
                .constrain(true)
                .default_width(280.0)
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .max_height(max_h)
                        .show(ui, |ui| {
                            ui.set_width(260.0);
                            ui.label(
                                RichText::new("Prefab Name")
                                    .size(10.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.prefab_name_buf)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Save")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(Palette::BG_DEEP),
                                            )
                                            .fill(Palette::ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(vec2(68.0, 26.0)),
                                        )
                                        .clicked()
                                    {
                                        if let (Some(proj), Some(sel_id)) =
                                            (self.active_project.clone(), self.selected_node_id)
                                        {
                                            if let Some(node) = self.scene.node_by_id(sel_id).cloned()
                                            {
                                                let name = self.prefab_name_buf.clone();
                                                match self.storage.save_prefab(&proj, &name, &node) {
                                                    Ok(()) => {
                                                        self.refresh_project_assets_cache();
                                                        self.log_info(format!(
                                                            "Saved prefab '{name}'"
                                                        ));
                                                    }
                                                    Err(e) => self.log_error(format!(
                                                        "Prefab save failed: {e}"
                                                    )),
                                                }
                                            }
                                        }
                                        self.save_prefab_modal = false;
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
                                        self.save_prefab_modal = false;
                                    }
                                });
                            });
                        });
                });
            if !open {
                self.save_prefab_modal = false;
            }
        }
    }
}

fn render_modal_scrim(ctx: &egui::Context, id: &str, screen: Rect) -> bool {
    let mut clicked = false;
    Area::new(Id::new(id))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(128));
            clicked = resp.clicked();
        });
    clicked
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
