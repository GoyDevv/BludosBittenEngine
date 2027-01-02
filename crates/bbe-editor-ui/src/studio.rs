use crate::bottom_dock::{render_bottom_dock_card, render_center_script_editor};
use crate::color_picker::{
    ActiveColorPicker, ColorPickerOutcome, ColorTarget, ColorWheelPickerState,
    render_color_wheel_modal_with_preview,
};
use crate::dock::{self, DockLayout, DockPanelId, DockZone, DockZoneRects};
use crate::explorer::{
    self, ExplorerContextAction, ExplorerInteractionState, render_create_node_modal,
};
use crate::file_browser::{self, FileBrowserAction, FileBrowserState};
use crate::icons;
use crate::modal::show_draggable_modal;
use crate::model::{
    ColliderShapeKind, CullMode, GizmoMode, ImportProgressState, NodeKind, PlaytestWindowMode,
    PrefabSubtree, ProjectEntry, ProjectSettings, ProjectSortMode, SceneDocument, StorageManager,
    UndoStack, WorkspaceMode, now_unix_secs,
};
use crate::playtest::{rect_to_px, render_fullscreen_playtest, render_docked_playtest_overlay};
use crate::properties::render_properties_card_with_all_assets;
use crate::settings::{self, SettingsCategory, StudioSettings};
use crate::theme::{DockMetrics, Palette, apply_input_visuals, apply_studio_theme};
use crate::viewport::{
    bottom_action_pill_rect, camera_focus_lock_enabled, render_2d_canvas,
    render_3d_viewport_overlay, set_camera_focus_lock,
};
use bbe_bb::{LineIndex, Severity, Span, compile_source};
use bbe_engine::PlaytestState;
use bbe_engine::gizmo::{Mat4, Vec3};
use bbe_renderer::mesh::{LiveDecal, LiveFogVolume, LiveLight, LiveReflectionProbe, LiveSceneObject, LiveVolumetricCloudVolume};
use bbe_renderer::vulkan_live::{CustomPostFxPassSpec, DebugWireframeCollider, LiveSceneParams, PlaytestCameraOverride};
use egui::{
    Align, Align2, Area, Button, CentralPanel, Color32, CornerRadius, CursorIcon, FontId, Frame,
    Id, Key, Layout, Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TopBottomPanel, UiBuilder, Vec2, pos2, vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportGameTarget {
    AndroidApk,
    WindowsExe,
    LinuxTarGz,
    BbpakArchive,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StudioAction {
    OrbitCamera(f32, f32),
    PanCamera(f32, f32),
    ZoomCamera(f32),
    SnapCameraView(f32, f32),
    FocusNode(u32),
    FrameAll,
    ElevateCamera(f32),
    StartPlaytest,
    PausePlaytest,
    StepPlaytestFrame,
    StopPlaytest,
    ExportBbpak {
        app_name: String,
        package_id: String,
        out_path: PathBuf,
    },
    ExportGame {
        target: ExportGameTarget,
        app_name: String,
        package_id: String,
        version_code: u32,
        version_name: String,
        permissions: Vec<String>,
        use_gradle: bool,
        template_path: PathBuf,
        out_path: PathBuf,
    },
    InstallExportedApk {
        apk_path: PathBuf,
    },
    RotateSigningKey {
        package_id: String,
        app_name: String,
    },
    McpSetEnabled(bool),
    McpSavePublicUrl(String),
    McpSaveRelayUrl(String),
    McpRotateToken,
    TapPick3D(f32, f32),
    DragGizmo3D {
        start_nx: f32,
        start_ny: f32,
        end_nx: f32,
        end_ny: f32,
    },
    SurfaceDrag3D {
        nx: f32,
        ny: f32,
        dx: f32,
        dy: f32,
        phase: u8,
    },
    UiJoystick {
        node_id: u32,
        x: f32,
        y: f32,
    },
    UiButton {
        node_id: u32,
        pressed: bool,
        clicked: bool,
    },
    UiSliderChanged {
        node_id: u32,
        value: f32,
    },
    UiToggleChanged {
        node_id: u32,
        checked: bool,
    },
    UiTouch {
        node_id: u32,
        phase: u8,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    DismissImportProgress,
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
    Animator,
    Assets,
    Script,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ScriptTab {
    Main,
    Node(u32),
    File,
    None,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptDiagnostic {
    pub span: Span,
    pub line: u32,
    pub col: u32,
    pub message: String,
    pub help: Option<String>,
    pub is_warning: bool,
}

impl ScriptDiagnostic {
    pub fn formatted(&self) -> String {
        format!("L{}:{} {}", self.line, self.col, self.message)
    }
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ImportRequestKind {
    #[default]
    AnyAsset,
    Model3D,
    AssetPack,
}

pub type SettingsTab = SettingsCategory;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum HubTab {
    #[default]
    Home,
    Recent,
    AllProjects,
    Favorites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectLoadStage {
    ReadingScene,
    LoadingModels,
    ExtractingTextures,
    CompilingShaders,
}

impl ProjectLoadStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::ReadingScene => "Reading scene...",
            Self::LoadingModels => "Loading models...",
            Self::ExtractingTextures => "Extracting textures...",
            Self::CompilingShaders => "Compiling shaders...",
        }
    }

    pub fn progress(self) -> f32 {
        match self {
            Self::ReadingScene => 0.18,
            Self::LoadingModels => 0.42,
            Self::ExtractingTextures => 0.65,
            Self::CompilingShaders => 0.96,
        }
    }
}

pub struct ProjectLoadPayload {
    pub project: String,
    pub settings: ProjectSettings,
    pub scene_name: String,
    pub scene: SceneDocument,
    pub model_count: usize,
    pub texture_count: usize,
}

pub struct ProjectLoadShared {
    pub stage: ProjectLoadStage,
    pub progress: f32,
    pub detail: String,
    pub result: Option<Result<ProjectLoadPayload, String>>,
}

pub struct ProjectLoadState {
    pub project_name: String,
    pub shared: std::sync::Arc<std::sync::Mutex<ProjectLoadShared>>,
    pub awaiting_first_frame: bool,
    pub stage_override: Option<ProjectLoadStage>,
    pub detail_override: Option<String>,
}

pub struct BbeStudioUi {
    pub storage: StorageManager,
    pub active_project: Option<String>,
    pub project_name: String,
    pub active_scene_name: String,
    pub project_settings: ProjectSettings,
    pub scene: SceneDocument,
    pub dirty: bool,
    pub undo_stack: UndoStack,
    pub selected_node_id: Option<u32>,
    pub workspace_mode: WorkspaceMode,
    pub script_mode_active: bool,
    pub shader_mode_active: bool,
    pub shader_studio: crate::shader_studio::ShaderStudioState,
    pub ui_mode_active: bool,
    pub game_mode_active: bool,
    pub ui_anim_preview_active: bool,
    pub ui_anim_preview_time: f32,
    pub project_root_dir: Option<std::path::PathBuf>,
    pub ui_gizmo_mode: crate::ui_mode::UiGizmoMode,
    pub ui_snap_grid: bool,
    pub ui_device_preset_idx: usize,
    pub ui_device_orientation: crate::ui_mode::DeviceOrientation,
    pub ui_device_zoom: f32,
    pub ui_device_fit: bool,
    pub ui_show_safe_area: bool,
    pub ui_show_device_frame: bool,
    pub runtime_joystick_axes: HashMap<u32, [f32; 2]>,
    pub runtime_button_states: HashMap<u32, bool>,
    pub playtest_touches: HashMap<i32, [f32; 2]>,
    pub playtest_touch_events: Vec<(i32, u8, [f32; 2])>,
    pub playtest_touch_captures: HashMap<i32, u32>,
    pub using_multitouch_backend: bool,
    pub playtest_touch_prev_pos: HashMap<i32, [f32; 2]>,
    pub script_editor_focused: bool,
    pub shader_editor_focused: bool,
    pub ime_inset_px: f32,
    pub gizmo_mode: GizmoMode,
    pub gizmo_space_local: bool,
    pub wind_scale_editing: bool,
    pub smoke_replay_form_id: Option<u32>,
    pub snap_enabled: bool,
    pub editor_joystick_active: bool,
    pub editor_joystick_origin_logical: [f32; 2],
    pub editor_joystick_axis: [f32; 2],
    pub snap_popover_open: bool,
    pub camera_dist: f32,
    pub viewport_camera_target: [f32; 3],
    pub viewport_camera_is_ortho: bool,
    pub viewport_camera_fov_deg: f32,
    pub show_grid: bool,
    pub wireframe: bool,
    pub is_ortho: bool,
    pub show_stats: bool,
    pub frame_timings: bbe_renderer::FrameTimings,
    pub fps_history: VecDeque<f32>,
    pub explorer_minimized: bool,
    pub properties_minimized: bool,
    pub bottom_expanded: bool,
    pub bottom_tab: BottomTab,
    pub animator: crate::animator::AnimatorState,
    pub animator_split_mode: bool,
    pub animator_fullscreen: bool,
    pub active_script_tab: ScriptTab,
    pub active_script_file_path: Option<String>,
    pub active_script_file_buf: String,
    pub project_scripts: Vec<String>,
    pub script_undo_stack: Vec<String>,
    pub script_redo_stack: Vec<String>,
    pub script_find_open: bool,
    pub script_find_case_sensitive: bool,
    pub script_find_match_idx: usize,
    pub script_rename_target: Option<String>,
    pub script_rename_buf: String,
    pub script_find_query: String,
    pub script_replace_query: String,
    pub script_new_name: String,
    pub panel_layout: PanelLayoutState,
    pub dock: DockLayout,
    pub water_time_secs: f32,
    pub file_browser: FileBrowserState,
    pub settings: StudioSettings,
    pub settings_tab: SettingsCategory,
    pub settings_dirty: bool,
    pub project_settings_open: bool,
    pub project_settings_tab: SettingsCategory,
    pub hamburger_menu_open: bool,
    pub explorer_state: ExplorerInteractionState,
    pub available_textures: Vec<String>,
    pub available_meshes: Vec<String>,
    pub available_audio: Vec<String>,
    pub custom_postfx: Vec<CustomPostFxPassSpec>,
    pub storage_access_granted: bool,
    pub pending_storage_access_request: bool,
    pub pending_file_actions: Vec<FileBrowserAction>,
    pub pending_import_request: bool,
    pub pending_import_kind: Option<ImportRequestKind>,
    pub import_progress: Option<ImportProgressState>,
    pub camera_locked_to_selection: bool,
    pub node_clipboard: Option<(PrefabSubtree, bool, Option<u32>)>,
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
    pub cached_project_entries: Vec<ProjectEntry>,
    pub hub_tab: HubTab,
    pub project_sort_mode: ProjectSortMode,
    pub project_grid_view: bool,
    pub pending_project_import_request: bool,
    pub hub_status_toast: Option<(String, bool, f64)>,
    pub cached_scenes: Vec<String>,
    pub cached_prefabs: Vec<String>,
    pub scene_load_failed: bool,
    pub new_project_name: String,
    pub new_project_dir: String,
    pub new_project_target_desktop: bool,
    pub new_project_target_android: bool,
    pub new_project_template: String,
    pub new_scene_name: String,
    pub new_scene_modal: bool,
    pub new_scene_error: Option<String>,
    pub rename_scene_modal: Option<String>,
    pub rename_scene_buf: String,
    pub settings_modal: bool,
    pub export_modal_open: bool,
    pub export_selected_target: ExportGameTarget,
    pub export_last_status: Option<Result<String, String>>,
    pub export_last_apk_path: Option<PathBuf>,
    pub export_output_path: String,
    pub export_in_progress: bool,
    pub signing_key_vault_dir: Option<PathBuf>,
    pub android_template_apk_path: Option<PathBuf>,
    pub standalone_game_mode: bool,
    pub signing_key_info: Option<bbe_engine::signing::SigningKeyInfo>,
    pub signing_key_checked_pkg: String,
    pub mcp_modal_open: bool,
    pub mcp_modal_tab: u8,
    pub mcp_token_visible: bool,
    pub mcp_confirm_rotate: bool,
    pub mcp_identity: Option<bbe_engine::mcp::McpDeviceIdentity>,
    pub mcp_stats: bbe_engine::mcp::McpServerStats,
    pub mcp_public_url_buf: String,
    pub mcp_relay_url_buf: String,
    pub mcp_status_notice: Option<String>,
    pub save_prefab_modal: bool,
    pub confirm_quit_open: bool,
    pub missing_camera_modal: bool,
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
    pub surface_drag_active: bool,
    pub surface_hold_start_time: Option<f64>,
    pub surface_hold_origin: Option<[f32; 2]>,
    pub surface_hold_aborted: bool,
    pub particle_burst_timer: f32,
    pub syntax_diagnostics: Vec<ScriptDiagnostic>,
    pub joystick_axis: [f32; 2],
    pub pressed_ui_buttons: HashSet<u32>,
    pub scene_revision: u64,
    pub project_load_state: Option<ProjectLoadState>,
    pub project_load_error: Option<(String, String)>,
    theme_applied: bool,
    syntax_cache_src: String,
    error_log_count: usize,
    fps_text_cache: String,
    fps_last_update_time: f64,
    cached_top_proj_key: Option<String>,
    cached_top_proj_label: String,
    cached_status_left_key: (GizmoMode, usize, usize),
    cached_status_left: String,
    cached_status_script_key: (ScriptTab, String, usize),
    cached_status_script: String,
    cached_status_output_key: usize,
    cached_status_output: String,
    hamburger_btn_rect: Option<Rect>,
    hamburger_opened_this_frame: bool,
    autosave_elapsed: f32,
    color_picker_snapshot: Option<SceneDocument>,
    color_picker_prev_dirty: bool,
    pending_clear_camera_lock: bool,
}

impl BbeStudioUi {
    pub fn new(storage_root: PathBuf) -> Self {
        let mut scene = SceneDocument::default_3d();
        let env_id = scene.ensure_hierarchy_roots();
        let default_settings = StudioSettings::default();
        let mut studio = Self {
            storage: StorageManager::new(storage_root),
            active_project: None,
            project_name: String::new(),
            active_scene_name: "Main".to_string(),
            project_settings: ProjectSettings::default(),
            scene,
            dirty: false,
            undo_stack: UndoStack::default(),
            selected_node_id: Some(env_id),
            workspace_mode: WorkspaceMode::Mode3D,
            script_mode_active: false,
            shader_mode_active: false,
            shader_studio: crate::shader_studio::ShaderStudioState::default(),
            ui_mode_active: false,
            game_mode_active: false,
            ui_anim_preview_active: false,
            ui_anim_preview_time: 0.0,
            project_root_dir: None,
            ui_gizmo_mode: crate::ui_mode::UiGizmoMode::Move,
            ui_snap_grid: false,
            ui_device_preset_idx: 0,
            ui_device_orientation: crate::ui_mode::DeviceOrientation::Landscape,
            ui_device_zoom: 1.0,
            ui_device_fit: true,
            ui_show_safe_area: true,
            ui_show_device_frame: true,
            runtime_joystick_axes: HashMap::new(),
            runtime_button_states: HashMap::new(),
            playtest_touches: HashMap::new(),
            playtest_touch_events: Vec::new(),
            playtest_touch_captures: HashMap::new(),
            using_multitouch_backend: false,
            playtest_touch_prev_pos: HashMap::new(),
            script_editor_focused: false,
            shader_editor_focused: false,
            ime_inset_px: 0.0,
            gizmo_mode: GizmoMode::Select,
            gizmo_space_local: false,
            wind_scale_editing: false,
            smoke_replay_form_id: None,
            snap_enabled: false,
            editor_joystick_active: false,
            editor_joystick_origin_logical: [0.0, 0.0],
            editor_joystick_axis: [0.0, 0.0],
            snap_popover_open: false,
            camera_dist: 4.6,
            viewport_camera_target: [0.0, 0.5, 0.0],
            viewport_camera_is_ortho: false,
            viewport_camera_fov_deg: 55.0,
            show_grid: default_settings.show_grid,
            wireframe: default_settings.wireframe_shading,
            is_ortho: default_settings.orthographic,
            show_stats: default_settings.show_fps_overlay,
            frame_timings: bbe_renderer::FrameTimings::default(),
            fps_history: VecDeque::with_capacity(30),
            explorer_minimized: false,
            properties_minimized: false,
            bottom_expanded: false,
            bottom_tab: BottomTab::Script,
            animator: crate::animator::AnimatorState::default(),
            animator_split_mode: false,
            animator_fullscreen: false,
            active_script_tab: ScriptTab::None,
            active_script_file_path: None,
            active_script_file_buf: String::new(),
            project_scripts: Vec::new(),
            script_undo_stack: Vec::new(),
            script_redo_stack: Vec::new(),
            script_find_open: false,
            script_find_case_sensitive: false,
            script_find_match_idx: 0,
            script_rename_target: None,
            script_rename_buf: String::new(),
            script_find_query: String::new(),
            script_replace_query: String::new(),
            script_new_name: String::new(),
            panel_layout: PanelLayoutState::default(),
            dock: DockLayout::default(),
            water_time_secs: 0.0,
            file_browser: FileBrowserState::default(),
            settings: default_settings,
            settings_tab: SettingsCategory::General,
            settings_dirty: false,
            project_settings_open: false,
            project_settings_tab: SettingsCategory::Project,
            hamburger_menu_open: false,
            explorer_state: ExplorerInteractionState::default(),
            available_textures: Vec::new(),
            available_meshes: Vec::new(),
            available_audio: Vec::new(),
            custom_postfx: Vec::new(),
            storage_access_granted: true,
            pending_storage_access_request: false,
            pending_file_actions: Vec::new(),
            pending_import_request: false,
            pending_import_kind: None,
            import_progress: None,
            camera_locked_to_selection: false,
            node_clipboard: None,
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
            cached_project_entries: Vec::new(),
            hub_tab: HubTab::Home,
            project_sort_mode: ProjectSortMode::LastModified,
            project_grid_view: true,
            pending_project_import_request: false,
            hub_status_toast: None,
            cached_scenes: Vec::new(),
            cached_prefabs: Vec::new(),
            scene_load_failed: false,
            new_project_name: "MyGame".to_string(),
            new_project_dir: String::new(),
            new_project_target_desktop: true,
            new_project_target_android: true,
            new_project_template: "empty_3d".to_string(),
            new_scene_name: "Level2".to_string(),
            new_scene_modal: false,
            new_scene_error: None,
            rename_scene_modal: None,
            rename_scene_buf: String::new(),
            settings_modal: false,
            export_modal_open: false,
            export_selected_target: ExportGameTarget::AndroidApk,
            export_last_status: None,
            export_last_apk_path: None,
            export_output_path: String::new(),
            export_in_progress: false,
            signing_key_vault_dir: None,
            android_template_apk_path: None,
            standalone_game_mode: false,
            signing_key_info: None,
            signing_key_checked_pkg: String::new(),
            mcp_modal_open: false,
            mcp_modal_tab: 0,
            mcp_token_visible: false,
            mcp_confirm_rotate: false,
            mcp_identity: None,
            mcp_stats: bbe_engine::mcp::McpServerStats::default(),
            mcp_public_url_buf: String::new(),
            mcp_relay_url_buf: String::new(),
            mcp_status_notice: None,
            save_prefab_modal: false,
            confirm_quit_open: false,
            missing_camera_modal: false,
            prefab_name_buf: String::new(),
            tilemap_erase_mode: false,
            console_logs: vec![ConsoleEntry {
                level: ConsoleLevel::Info,
                message: "BludosBittenEngine Studio ready.".to_string(),
            }],
            playtest_running: false,
            playtest_paused: false,
            playtest_window_mode: PlaytestWindowMode::Windowed,
            playtest_window_rect: Rect::from_min_size(pos2(260.0, 72.0), vec2(560.0, 340.0)),
            playtest_2d_elapsed: 0.0,
            canvas_2d_pan: Vec2::ZERO,
            canvas_2d_zoom: 1.0,
            ui_drag_state: None,
            gizmo_drag_start: None,
            surface_drag_active: false,
            surface_hold_start_time: None,
            surface_hold_origin: None,
            surface_hold_aborted: false,
            particle_burst_timer: 0.0,
            syntax_diagnostics: Vec::new(),
            joystick_axis: [0.0, 0.0],
            pressed_ui_buttons: HashSet::new(),
            scene_revision: 1,
            project_load_state: None,
            project_load_error: None,
            theme_applied: false,
            syntax_cache_src: String::new(),
            error_log_count: 0,
            fps_text_cache: "60 fps".to_string(),
            fps_last_update_time: -1.0,
            cached_top_proj_key: None,
            cached_top_proj_label: format!("{}  Project", icons::ARROW_LEFT),
            cached_status_left_key: (GizmoMode::Select, usize::MAX, usize::MAX),
            cached_status_left: String::new(),
            cached_status_script_key: (ScriptTab::Main, String::new(), usize::MAX),
            cached_status_script: String::new(),
            cached_status_output_key: usize::MAX,
            cached_status_output: "Output".to_string(),
            hamburger_btn_rect: None,
            hamburger_opened_this_frame: false,
            autosave_elapsed: 0.0,
            color_picker_snapshot: None,
            color_picker_prev_dirty: false,
            pending_clear_camera_lock: false,
        };
        studio.refresh_projects_cache();
        studio.refresh_syntax_check();
        studio
    }

    pub fn bump_scene_revision(&mut self) {
        self.scene_revision = self.scene_revision.wrapping_add(1).max(1);
    }

    fn reset_camera_focus_lock(&mut self) {
        self.camera_locked_to_selection = false;
        self.pending_clear_camera_lock = true;
    }

    fn collect_descendant_ids(&self, root_id: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut stack = vec![root_id];
        let mut visited = HashSet::new();
        visited.insert(root_id);
        while let Some(cur) = stack.pop() {
            for child in &self.scene.nodes {
                if child.parent_id == Some(cur) && visited.insert(child.id) {
                    out.push(child.id);
                    stack.push(child.id);
                }
            }
        }
        out
    }

    fn include_aabb_point(bounds: &mut Option<(Vec3, Vec3)>, p: Vec3) {
        if !p.is_finite() {
            return;
        }
        match bounds {
            Some((bmin, bmax)) => {
                *bmin = bmin.min(p);
                *bmax = bmax.max(p);
            }
            None => {
                *bounds = Some((p, p));
            }
        }
    }

    fn include_local_aabb(bounds: &mut Option<(Vec3, Vec3)>, mat: Mat4, local_min: Vec3, local_max: Vec3) {
        for mask in 0u8..8u8 {
            let corner = Vec3::new(
                if mask & 1 == 0 { local_min.x } else { local_max.x },
                if mask & 2 == 0 { local_min.y } else { local_max.y },
                if mask & 4 == 0 { local_min.z } else { local_max.z },
            );
            Self::include_aabb_point(bounds, mat.transform_point3(corner));
        }
    }

    fn include_origin_radius(bounds: &mut Option<(Vec3, Vec3)>, origin: Vec3, radius: f32) {
        let half = radius / 3.0_f32.sqrt();
        let ext = Vec3::splat(half);
        Self::include_aabb_point(bounds, origin - ext);
        Self::include_aabb_point(bounds, origin + ext);
    }

    fn accumulate_leaf_node_bounds(
        &self,
        node_id: u32,
        custom_mesh_bounds: &HashMap<String, ([f32; 3], [f32; 3])>,
        bounds: &mut Option<(Vec3, Vec3)>,
    ) -> bool {
        let Some(node) = self.scene.node_by_id(node_id) else {
            return false;
        };
        if node.kind == NodeKind::Environment {
            return false;
        }
        if let Some(mesh_path) = node.mesh.mesh_path.as_deref() {
            if let Some(&(bmin, bmax)) = custom_mesh_bounds.get(mesh_path) {
                let mat = node
                    .mesh
                    .skeleton_id
                    .map(|sid| self.scene.world_matrix(sid))
                    .unwrap_or_else(|| self.scene.world_matrix(node.id));
                Self::include_local_aabb(bounds, mat, Vec3::from_array(bmin), Vec3::from_array(bmax));
                return true;
            }
        }
        if node.kind == NodeKind::Bone3D {
            let mat = self.scene.world_matrix(node.id);
            let origin = mat.transform_point3(Vec3::ZERO);
            let tip = mat.transform_point3(Vec3::new(0.0, node.bone.length.max(0.1), 0.0));
            Self::include_aabb_point(bounds, origin);
            Self::include_aabb_point(bounds, tip);
            return true;
        }
        if node.kind.is_2d() {
            if node.kind == NodeKind::Tilemap2D {
                let ts = node.tilemap_2d.tile_size.abs().max(0.5);
                let ox = node.tilemap_2d.origin[0];
                let oy = node.tilemap_2d.origin[1];
                if node.tilemap_2d.cells.is_empty() {
                    let half = ts * 0.5;
                    Self::include_aabb_point(bounds, Vec3::new(ox - half, oy - half, 0.0));
                    Self::include_aabb_point(bounds, Vec3::new(ox + half, oy + half, 0.0));
                } else {
                    for &(cx, cy) in &node.tilemap_2d.cells {
                        let x0 = ox + (cx as f32) * ts;
                        let y0 = oy + (cy as f32) * ts;
                        Self::include_aabb_point(bounds, Vec3::new(x0, y0, 0.0));
                        Self::include_aabb_point(bounds, Vec3::new(x0 + ts, y0 + ts, 0.0));
                    }
                }
            } else {
                let px = node.node_2d.position[0];
                let py = node.node_2d.position[1];
                let hx = (node.node_2d.size[0].abs() * 0.5).max(0.25);
                let hy = (node.node_2d.size[1].abs() * 0.5).max(0.25);
                Self::include_aabb_point(bounds, Vec3::new(px - hx, py - hy, 0.0));
                Self::include_aabb_point(bounds, Vec3::new(px + hx, py + hy, 0.0));
            }
            return true;
        }
        if node.kind.is_light() || node.kind == NodeKind::Camera {
            let mat = self.scene.world_matrix(node.id);
            let origin = mat.transform_point3(Vec3::ZERO);
            Self::include_origin_radius(bounds, origin, 0.5);
            return true;
        }
        let mat = self.scene.world_matrix(node.id);
        Self::include_local_aabb(bounds, mat, Vec3::splat(-0.5), Vec3::splat(0.5));
        true
    }

    pub fn compute_focus_bounds(
        &self,
        primary_id: Option<u32>,
        custom_mesh_bounds: &HashMap<String, ([f32; 3], [f32; 3])>,
    ) -> Option<([f32; 3], f32)> {
        let selected = self.scene.effective_selected_ids();
        let target_ids: Vec<u32> = if selected.len() > 1 {
            selected
        } else {
            primary_id.or(self.selected_node_id).into_iter().collect()
        };
        if target_ids.is_empty() {
            return None;
        }

        let mut bounds: Option<(Vec3, Vec3)> = None;
        for id in target_ids {
            let Some(node) = self.scene.node_by_id(id) else {
                continue;
            };
            if node.kind == NodeKind::Environment {
                continue;
            }
            match node.kind {
                NodeKind::Skeleton3D => {
                    let descendants = self.collect_descendant_ids(node.id);
                    let mut added = false;
                    for did in descendants {
                        if let Some(desc) = self.scene.node_by_id(did) {
                            let has_custom = desc
                                .mesh
                                .mesh_path
                                .as_deref()
                                .is_some_and(|p| custom_mesh_bounds.contains_key(p));
                            if desc.kind == NodeKind::Bone3D || desc.kind.is_3d_mesh() || has_custom {
                                if self.accumulate_leaf_node_bounds(did, custom_mesh_bounds, &mut bounds) {
                                    added = true;
                                }
                            }
                        }
                    }
                    if !added {
                        let origin = self.scene.world_matrix(node.id).transform_point3(Vec3::ZERO);
                        Self::include_origin_radius(&mut bounds, origin, 0.5);
                    }
                }
                NodeKind::Node3D => {
                    let descendants = self.collect_descendant_ids(node.id);
                    let mut added = false;
                    for did in descendants {
                        if let Some(desc) = self.scene.node_by_id(did) {
                            if !matches!(
                                desc.kind,
                                NodeKind::Environment | NodeKind::Node3D | NodeKind::Skeleton3D
                            ) {
                                if self.accumulate_leaf_node_bounds(did, custom_mesh_bounds, &mut bounds) {
                                    added = true;
                                }
                            }
                        }
                    }
                    if !added {
                        let mat = self.scene.world_matrix(node.id);
                        Self::include_local_aabb(&mut bounds, mat, Vec3::splat(-0.5), Vec3::splat(0.5));
                    }
                }
                _ => {
                    self.accumulate_leaf_node_bounds(node.id, custom_mesh_bounds, &mut bounds);
                }
            }
        }

        bounds.map(|(min_p, max_p)| {
            let center = (min_p + max_p) * 0.5;
            let radius = ((max_p - min_p) * 0.5).length().max(0.25);
            (center.to_array(), radius)
        })
    }

    pub fn open_create_node_modal(&mut self) {
        self.add_node_popup_open = true;
        self.create_node_search.clear();
        self.create_node_focus_search = false;
    }

    pub fn wants_multiline_ime(&self) -> bool {
        self.script_editor_focused || self.shader_editor_focused
    }

    pub fn set_bottom_expanded(&mut self, expanded: bool) {
        self.bottom_expanded = expanded;
        self.dock.bottom_expanded = expanded;
    }

    pub fn take_storage_access_request(&mut self) -> bool {
        std::mem::take(&mut self.pending_storage_access_request)
    }

    pub fn take_project_import_request(&mut self) -> bool {
        std::mem::take(&mut self.pending_project_import_request)
    }

    pub fn any_modal_open(&self) -> bool {
        self.color_picker.is_some()
            || self.add_node_popup_open
            || self.settings_modal
            || self.project_settings_open
            || self.create_project_modal
            || self.rename_project_modal.is_some()
            || self.new_scene_modal
            || self.rename_scene_modal.is_some()
            || self.save_prefab_modal
            || self.confirm_quit_open
            || self.missing_camera_modal
            || self.mcp_modal_open
            || self.export_modal_open
    }

    pub fn handle_back_pressed(
        &mut self,
        ctx: &egui::Context,
        actions: &mut Vec<StudioAction>,
    ) -> bool {
        if ctx.wants_keyboard_input() {
            if let Some(focused_id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(focused_id));
                return true;
            }
        }
        if self.missing_camera_modal {
            self.missing_camera_modal = false;
            return true;
        }
        if self.confirm_quit_open {
            self.confirm_quit_open = false;
            return true;
        }
        if let Some(picker) = self.color_picker.take() {
            let orig = picker.state.original_rgb;
            let orig_a = picker.state.original_alpha;
            self.apply_color_target_rgba_no_undo(
                &picker.target,
                [orig[0], orig[1], orig[2], orig_a],
            );
            if self.color_picker_snapshot.take().is_some() {
                self.dirty = self.color_picker_prev_dirty;
            }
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
            self.new_scene_error = None;
            self.new_scene_modal = false;
            return true;
        }
        if self.rename_scene_modal.is_some() {
            self.rename_scene_modal = None;
            return true;
        }

        if self.hamburger_menu_open {
            self.hamburger_menu_open = false;
            return true;
        }
        if self.project_settings_open {
            self.project_settings_open = false;
            return true;
        }
        if self.mcp_modal_open {
            self.mcp_modal_open = false;
            self.mcp_confirm_rotate = false;
            return true;
        }
        if self.export_modal_open {
            self.export_modal_open = false;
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
        if self.animator_fullscreen || self.animator_split_mode {
            self.close_animator();
            return true;
        }
        if self.script_mode_active || self.shader_mode_active {
            self.script_mode_active = false;
            self.shader_mode_active = false;
            return true;
        }
        if self.bottom_expanded {
            self.set_bottom_expanded(false);
            return true;
        }
        if self.active_project.is_some() {
            if self.settings.confirm_before_quit || self.dirty {
                self.confirm_quit_open = true;
            } else {
                self.active_project = None;
                self.project_name.clear();
                self.reset_camera_focus_lock();
                self.refresh_projects_cache();
            }
            return true;
        }
        false
    }

    pub fn refresh_projects_cache(&mut self) {
        let entries = self.storage.list_project_entries();
        let mut projects = Vec::with_capacity(entries.len());
        let mut meta = HashMap::with_capacity(entries.len());
        for entry in &entries {
            let is_2d = entry.manifest.dimension.eq_ignore_ascii_case("2D");
            projects.push(entry.dir_name.clone());
            meta.insert(
                entry.dir_name.clone(),
                (is_2d, entry.scene_count, entry.primary_scene.clone()),
            );
        }
        self.cached_project_entries = entries;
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
        self.color_picker_snapshot = None;
        self.color_picker_prev_dirty = self.dirty;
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
        self.project_name = project.to_string();
        self.active_scene_name = first_scene;
        self.script_mode_active = false;
        self.shader_mode_active = false;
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
        self.hamburger_menu_open = false;
        self.project_settings_open = false;
        self.create_project_modal = false;
        self.rename_project_modal = None;
        self.color_picker = None;
        self.color_picker_snapshot = None;
        self.color_picker_prev_dirty = false;
        self.add_node_popup_open = false;
        self.renaming_node_id = None;
        self.explorer_drag_node_id = None;
        self.collapsed_nodes.clear();
        self.explorer_search.clear();
        self.explorer_state = ExplorerInteractionState::default();
        self.node_clipboard = None;
        self.reset_camera_focus_lock();
        self.playtest_running = false;
        self.playtest_paused = false;
        self.playtest_window_mode = PlaytestWindowMode::Windowed;
        self.undo_stack.clear();
        self.undo_stack.set_max_steps(self.settings.undo_history_limit.clamp(10, 500) as usize);
        self.undo_stack.mark_saved();
        self.dirty = false;
        self.autosave_elapsed = 0.0;
        self.sync_ui_overlay_default();
        self.active_script_tab = ScriptTab::Main;
        self.syntax_cache_src.clear();
        self.refresh_syntax_check();
        self.refresh_project_assets_cache();
        self.bump_scene_revision();
        self.log_info(format!("Opened project '{project}'"));
    }

    pub fn open_project_async(&mut self, project: &str) {
        if self.project_load_state.is_some() {
            return;
        }
        self.reset_camera_focus_lock();
        self.project_load_error = None;
        self.project_menu_open = None;
        let project_name = project.to_string();
        let storage = self.storage.clone();
        let shared = std::sync::Arc::new(std::sync::Mutex::new(ProjectLoadShared {
            stage: ProjectLoadStage::ReadingScene,
            progress: ProjectLoadStage::ReadingScene.progress(),
            detail: format!("Opening {project_name}"),
            result: None,
        }));
        let worker_shared = std::sync::Arc::clone(&shared);
        let worker_project = project_name.clone();
        std::thread::spawn(move || {
            let update_stage = |stage: ProjectLoadStage, detail: String| {
                if let Ok(mut guard) = worker_shared.lock() {
                    guard.stage = stage;
                    guard.progress = stage.progress();
                    guard.detail = detail;
                }
            };

            update_stage(
                ProjectLoadStage::ReadingScene,
                format!("Reading settings and scene for {worker_project}"),
            );
            let proj_dir = storage.project_dir(&worker_project);
            if !proj_dir.exists() {
                if let Ok(mut guard) = worker_shared.lock() {
                    guard.result = Some(Err(format!(
                        "Project directory '{}' was not found",
                        worker_project
                    )));
                }
                return;
            }
            let settings = storage.load_project_settings(&worker_project);
            let scenes = storage.list_scenes(&worker_project);
            let first_scene = if scenes.iter().any(|s| s == "Main") {
                "Main".to_string()
            } else {
                scenes
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Main".to_string())
            };
            let scene_path = storage.scene_path(&worker_project, &first_scene);
            let scene = match storage.load_scene(&worker_project, &first_scene) {
                Ok(doc) => doc,
                Err(err) => {
                    if !scene_path.exists() {
                        let fresh = SceneDocument::from_template(&first_scene, "empty_3d");
                        let _ = storage.save_scene(&worker_project, &first_scene, &fresh);
                        fresh
                    } else {
                        if let Ok(mut guard) = worker_shared.lock() {
                            guard.result = Some(Err(format!(
                                "Could not load '{first_scene}.json': {err}"
                            )));
                        }
                        return;
                    }
                }
            };

            let mut model_paths: Vec<String> = Vec::new();
            let mut texture_paths: Vec<String> = Vec::new();
            for node in &scene.nodes {
                if let Some(mp) = &node.mesh.mesh_path {
                    if !mp.is_empty() && !model_paths.iter().any(|x| x == mp) {
                        model_paths.push(mp.clone());
                    }
                }
                for tex_opt in [
                    &node.material.albedo_texture,
                    &node.material.normal_texture,
                    &node.material.orm_texture,
                    &node.material.emission_texture,
                ] {
                    if let Some(tp) = tex_opt {
                        if !tp.is_empty() && !texture_paths.iter().any(|x| x == tp) {
                            texture_paths.push(tp.clone());
                        }
                    }
                }
            }

            update_stage(
                ProjectLoadStage::LoadingModels,
                format!("Loading {} model asset(s)", model_paths.len()),
            );
            for mp in &model_paths {
                let full = proj_dir.join(mp);
                if full.exists() {
                    let _ = std::fs::read(&full);
                }
            }

            update_stage(
                ProjectLoadStage::ExtractingTextures,
                format!("Extracting {} texture asset(s)", texture_paths.len()),
            );
            for tp in &texture_paths {
                let full = proj_dir.join(tp);
                if full.exists() {
                    let _ = std::fs::read(&full);
                }
            }


            let payload = ProjectLoadPayload {
                project: worker_project,
                settings,
                scene_name: first_scene,
                scene,
                model_count: model_paths.len(),
                texture_count: texture_paths.len(),
            };
            if let Ok(mut guard) = worker_shared.lock() {
                guard.stage = ProjectLoadStage::CompilingShaders;
                guard.progress = ProjectLoadStage::CompilingShaders.progress();
                guard.detail = "Compiling shaders and rendering first frame".to_string();
                guard.result = Some(Ok(payload));
            }
        });

        self.project_load_state = Some(ProjectLoadState {
            project_name,
            shared,
            awaiting_first_frame: false,
            stage_override: None,
            detail_override: None,
        });
    }

    pub fn set_project_load_stage(&mut self, stage: ProjectLoadStage, detail: impl Into<String>) {
        if let Some(state) = self.project_load_state.as_mut() {
            state.stage_override = Some(stage);
            state.detail_override = Some(detail.into());
        }
    }

    pub fn notify_first_frame_rendered(&mut self) {
        if let Some(state) = self.project_load_state.as_ref() {
            if state.awaiting_first_frame {
                self.project_load_state = None;
            }
        }
    }

    pub fn is_project_loading(&self) -> bool {
        self.project_load_state.is_some()
    }

    pub fn poll_project_load(&mut self) {
        let finished = if let Some(state) = self.project_load_state.as_ref() {
            if state.awaiting_first_frame {
                None
            } else {
                state.shared.lock().ok().and_then(|mut g| g.result.take())
            }
        } else {
            None
        };

        if let Some(res) = finished {
            match res {
                Ok(payload) => {
                    self.apply_loaded_project(payload);
                    if let Some(state) = self.project_load_state.as_mut() {
                        state.awaiting_first_frame = true;
                        state.stage_override = Some(ProjectLoadStage::CompilingShaders);
                        state.detail_override =
                            Some("Compiling shaders and rendering first frame".to_string());
                    }
                }
                Err(err) => {
                    let proj = self
                        .project_load_state
                        .as_ref()
                        .map(|s| s.project_name.clone())
                        .unwrap_or_default();
                    self.project_load_state = None;
                    self.project_load_error = Some((proj.clone(), err.clone()));
                    self.log_error(format!("Failed to open project '{proj}': {err}"));
                }
            }
        }
    }

    fn apply_loaded_project(&mut self, payload: ProjectLoadPayload) {
        self.project_settings = payload.settings;
        self.scene = payload.scene;
        self.scene_load_failed = false;
        self.active_project = Some(payload.project.clone());
        self.project_name = payload.project.clone();
        self.active_scene_name = payload.scene_name;
        self.script_mode_active = false;
        self.shader_mode_active = false;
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
        self.hamburger_menu_open = false;
        self.project_settings_open = false;
        self.create_project_modal = false;
        self.rename_project_modal = None;
        self.color_picker = None;
        self.color_picker_snapshot = None;
        self.color_picker_prev_dirty = false;
        self.add_node_popup_open = false;
        self.renaming_node_id = None;
        self.explorer_drag_node_id = None;
        self.collapsed_nodes.clear();
        self.explorer_search.clear();
        self.explorer_state = ExplorerInteractionState::default();
        self.node_clipboard = None;
        self.reset_camera_focus_lock();
        self.playtest_running = false;
        self.playtest_paused = false;
        self.undo_stack.clear();
        self.undo_stack
            .set_max_steps(self.settings.undo_history_limit.clamp(10, 500) as usize);
        self.undo_stack.mark_saved();
        self.dirty = false;
        self.autosave_elapsed = 0.0;
        self.sync_ui_overlay_default();
        self.active_script_tab = ScriptTab::Main;
        self.syntax_cache_src.clear();
        self.refresh_syntax_check();
        self.refresh_project_assets_cache();
        self.bump_scene_revision();
        self.log_info(format!(
            "Opened project '{}' ({} models, {} textures)",
            payload.project, payload.model_count, payload.texture_count
        ));
    }

    fn render_project_load_modals(&mut self, ctx: &egui::Context) {
        if let Some(state) = self.project_load_state.as_ref() {
            ctx.request_repaint();
            let (stage, progress, detail) = if let Some(st) = state.stage_override {
                (
                    st,
                    st.progress(),
                    state
                        .detail_override
                        .clone()
                        .unwrap_or_else(|| st.label().to_string()),
                )
            } else if let Ok(guard) = state.shared.lock() {
                (guard.stage, guard.progress, guard.detail.clone())
            } else {
                (
                    ProjectLoadStage::ReadingScene,
                    0.18,
                    "Reading scene...".to_string(),
                )
            };
            let proj_name = state.project_name.clone();
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("bbe_project_loading_backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                    ui.painter()
                        .rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(5, 6, 10, 220));
                });
            let clamped_progress = progress.clamp(0.0, 1.0);
            let pct_int = (clamped_progress * 100.0).round() as u32;
            egui::Window::new("Opening Project")
                .id(egui::Id::new("bbe_project_loading_modal"))
                .collapsible(false)
                .resizable(false)
                .title_bar(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(380.0, 176.0))
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(Color32::from_rgb(0x0D, 0x10, 0x17))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x26, 0x32, 0x4A)))
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(Margin::symmetric(24, 22)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (ring_rect, _) =
                            ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                        ui.painter().circle_filled(
                            ring_rect.center(),
                            19.0,
                            Color32::from_rgb(0x12, 0x18, 0x26),
                        );
                        ui.painter().circle_stroke(
                            ring_rect.center(),
                            19.0,
                            Stroke::new(1.25_f32, Color32::from_rgba_unmultiplied(96, 165, 250, 110)),
                        );
                        paint_bbe_logo(ui.painter(), ring_rect.shrink(6.0));
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("BLUDOSBITTEN ENGINE")
                                    .size(9.5)
                                    .strong()
                                    .color(Color32::from_rgb(0x60, 0xA5, 0xFA)),
                            );
                            ui.label(
                                RichText::new(proj_name)
                                    .size(16.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                        });
                    });
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(stage.label())
                                .size(12.0)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{pct_int}%"))
                                    .size(11.5)
                                    .strong()
                                    .color(Palette::ACCENT),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(detail)
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    );
                    ui.add_space(12.0);
                    let (track_rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                    ui.painter().rect_filled(
                        track_rect,
                        CornerRadius::same(3),
                        Color32::from_rgb(0x18, 0x20, 0x30),
                    );
                    let fill_w = (track_rect.width() * clamped_progress).max(6.0);
                    let fill_rect =
                        Rect::from_min_size(track_rect.min, vec2(fill_w, track_rect.height()));
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(3), Palette::ACCENT);
                    let shimmer_t = (ctx.input(|i| i.time) as f32 * 0.9).fract();
                    let glow_x = fill_rect.left() + fill_rect.width() * shimmer_t;
                    let glow_rect = Rect::from_center_size(
                        pos2(glow_x, fill_rect.center().y),
                        vec2(28.0_f32.min(fill_rect.width()), fill_rect.height()),
                    )
                    .intersect(fill_rect);
                    ui.painter().rect_filled(
                        glow_rect,
                        CornerRadius::same(3),
                        Color32::from_rgba_unmultiplied(191, 219, 254, 120),
                    );
                    ctx.request_repaint();
                });
        }

        if let Some((proj, err)) = self.project_load_error.clone() {
            let mut dismiss = false;
            egui::Window::new("Project Load Failed")
                .id(egui::Id::new("bbe_project_load_error_modal"))
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(380.0, 150.0))
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(Palette::BG_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, Palette::DANGER))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(18)),
                )
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!("Could not open '{proj}'"))
                            .size(14.5)
                            .strong()
                            .color(Palette::DANGER),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(12.0).color(Palette::TEXT_SECONDARY));
                    ui.add_space(14.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            dismiss = true;
                        }
                    });
                });
            if dismiss {
                self.project_load_error = None;
            }
        }
    }

    pub fn open_created_project(&mut self, settings: ProjectSettings, template: &str) {
        let project = settings.app_name.clone();
        let is_2d = template == "2d_platformer";
        self.project_settings = settings;
        self.scene = SceneDocument::from_template("Main", template);
        self.scene_load_failed = false;
        self.active_project = Some(project.clone());
        self.project_name = project.clone();
        self.active_scene_name = "Main".to_string();
        self.script_mode_active = false;
        self.shader_mode_active = false;
        self.selected_node_id = self
            .scene
            .nodes
            .iter()
            .find(|n| n.kind.is_3d_mesh() || n.kind.is_2d())
            .map(|n| n.id)
            .or_else(|| self.scene.environment_id());
        self.workspace_mode = if is_2d {
            WorkspaceMode::Mode2D
        } else {
            WorkspaceMode::Mode3D
        };
        if !self.cached_projects.iter().any(|p| p == &project) {
            self.cached_projects.push(project.clone());
            self.cached_projects.sort();
        }
        self.cached_project_meta
            .insert(project.clone(), (is_2d, 1, "main.scene".to_string()));
        self.cached_scenes = vec!["Main".to_string()];
        self.cached_prefabs.clear();
        self.project_menu_open = None;
        self.hamburger_menu_open = false;
        self.project_settings_open = false;
        self.create_project_modal = false;
        self.rename_project_modal = None;
        self.color_picker = None;
        self.color_picker_snapshot = None;
        self.color_picker_prev_dirty = false;
        self.add_node_popup_open = false;
        self.renaming_node_id = None;
        self.explorer_drag_node_id = None;
        self.collapsed_nodes.clear();
        self.explorer_search.clear();
        self.explorer_state = ExplorerInteractionState::default();
        self.node_clipboard = None;
        self.reset_camera_focus_lock();
        self.playtest_running = false;
        self.playtest_paused = false;
        self.undo_stack.clear();
        self.undo_stack.set_max_steps(self.settings.undo_history_limit.clamp(10, 500) as usize);
        self.undo_stack.mark_saved();
        self.dirty = false;
        self.autosave_elapsed = 0.0;
        self.sync_ui_overlay_default();
        self.active_script_tab = ScriptTab::Main;
        self.syntax_cache_src.clear();
        self.refresh_syntax_check();
        self.bump_scene_revision();
        self.log_info(format!("Created project '{project}'"));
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
        self.explorer_state = ExplorerInteractionState::default();
        self.node_clipboard = None;
        self.reset_camera_focus_lock();
        self.renaming_node_id = None;
        self.explorer_drag_node_id = None;
        self.undo_stack.clear();
        self.undo_stack.set_max_steps(self.settings.undo_history_limit.clamp(10, 500) as usize);
        self.undo_stack.mark_saved();
        self.dirty = false;
        self.autosave_elapsed = 0.0;
        self.sync_ui_overlay_default();
        self.active_script_tab = ScriptTab::Main;
        self.syntax_cache_src.clear();
        self.refresh_syntax_check();
        self.bump_scene_revision();
        self.log_info(format!("Switched to scene '{scene_name}'"));
    }

    pub fn rename_scene(&mut self, old_name: &str, new_name: &str) -> Result<(), String> {
        let Some(proj) = self.active_project.clone() else {
            return Err("No active project".to_string());
        };
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("Scene name cannot be empty".to_string());
        }
        if trimmed == old_name {
            return Ok(());
        }
        if self.cached_scenes.iter().any(|s| s.eq_ignore_ascii_case(trimmed)) {
            return Err(format!("Scene '{trimmed}' already exists"));
        }
        let mut doc = if old_name == self.active_scene_name {
            self.scene.clone()
        } else {
            self.storage.load_scene(&proj, old_name)?
        };
        doc.name = trimmed.to_string();
        self.storage.save_scene(&proj, trimmed, &doc)?;
        let _ = self.storage.delete_scene(&proj, old_name);
        if old_name == self.active_scene_name {
            self.active_scene_name = trimmed.to_string();
            self.scene.name = trimmed.to_string();
            self.dirty = false;
            self.undo_stack.mark_saved();
        }
        self.refresh_project_assets_cache();
        self.log_info(format!("Renamed scene '{old_name}' to '{trimmed}'"));
        Ok(())
    }

    pub fn duplicate_scene(&mut self, scene_name: &str) {
        let Some(proj) = self.active_project.clone() else {
            return;
        };
        let mut doc = if scene_name == self.active_scene_name {
            self.scene.clone()
        } else {
            match self.storage.load_scene(&proj, scene_name) {
                Ok(d) => d,
                Err(e) => {
                    self.log_error(format!("Duplicate scene failed: {e}"));
                    return;
                }
            }
        };
        let mut idx = 2usize;
        let new_name = loop {
            let candidate = format!("{scene_name}_{idx}");
            if !self.cached_scenes.iter().any(|s| s.eq_ignore_ascii_case(&candidate)) {
                break candidate;
            }
            idx += 1;
        };
        doc.name = new_name.clone();
        match self.storage.save_scene(&proj, &new_name, &doc) {
            Ok(()) => {
                self.refresh_project_assets_cache();
                self.log_info(format!("Duplicated scene '{scene_name}' as '{new_name}'"));
            }
            Err(e) => self.log_error(format!("Duplicate scene failed: {e}")),
        }
    }

    pub fn delete_scene(&mut self, scene_name: &str) {
        let Some(proj) = self.active_project.clone() else {
            return;
        };
        if self.cached_scenes.len() <= 1 {
            self.log_warn("Cannot delete the only scene in the project.");
            return;
        }
        match self.storage.delete_scene(&proj, scene_name) {
            Ok(()) => {
                self.refresh_project_assets_cache();
                if self.active_scene_name == scene_name {
                    if let Some(next_scene) = self.cached_scenes.first().cloned() {
                        self.dirty = false;
                        self.switch_scene(&next_scene);
                    }
                }
                self.log_info(format!("Deleted scene '{scene_name}'"));
            }
            Err(e) => self.log_error(format!("Delete scene failed: {e}")),
        }
    }

    pub fn sync_ui_overlay_default(&mut self) {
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
        self.selected_node_id = self
            .scene
            .selected_id
            .filter(|id| self.scene.node_by_id(*id).is_some())
            .or_else(|| self.scene.environment_id());
        let valid_selected: Vec<u32> = self
            .scene
            .selected_ids
            .iter()
            .copied()
            .filter(|id| self.scene.node_by_id(*id).is_some())
            .collect();
        self.scene.selected_ids = valid_selected;
        self.explorer_state.multi_selected_ids =
            self.scene.selected_ids.iter().copied().collect();
        self.explorer_state.multi_select_mode = self.explorer_state.multi_selected_ids.len() > 1;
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
            self.dirty = self.undo_stack.is_dirty();
            self.revalidate_selection_and_script();
            self.bump_scene_revision();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.undo_stack.redo(self.scene.clone()) {
            self.scene = next;
            self.scene.ensure_hierarchy_roots();
            self.dirty = self.undo_stack.is_dirty();
            self.revalidate_selection_and_script();
            self.bump_scene_revision();
        }
    }

    pub fn select_single_node(&mut self, id: u32) {
        self.selected_node_id = Some(id);
        self.scene.select_node(Some(id));
        self.explorer_state.multi_selected_ids.clear();
        self.explorer_state.multi_selected_ids.insert(id);
        if !self.game_mode_active
            && !self.playtest_running
            && self.scene.node_by_id(id).is_some_and(|n| n.kind.is_ui_node())
        {
            self.ui_mode_active = true;
            self.script_mode_active = false;
            self.shader_mode_active = false;
            self.top_ribbon_tab = 1;
        }
        self.bump_scene_revision();
    }

    pub fn ensure_gui_root(&mut self) -> u32 {
        if let Some(existing) = self.scene.nodes.iter().find(|n| n.kind == NodeKind::Gui) {
            return existing.id;
        }
        let gui_id = self.scene.add_node_with_defaults(
            NodeKind::Gui,
            None,
            false,
            false,
        );
        if let Some(n) = self.scene.node_by_id_mut(gui_id) {
            n.name = "GUI".to_string();
        }
        gui_id
    }

    pub fn add_ui_element_auto_parent(&mut self, kind: NodeKind) -> u32 {
        self.push_undo();
        if kind == NodeKind::Gui {
            let gui_id = self.ensure_gui_root();
            self.expand_ancestors(gui_id);
            self.select_single_node(gui_id);
            self.dirty = true;
            self.log_info("Added GUI root".to_string());
            return gui_id;
        }
        let parent_id = if let Some(sel) = self.selected_node_id {
            if let Some(sel_node) = self.scene.node_by_id(sel) {
                if sel_node.kind == NodeKind::Gui || sel_node.kind == NodeKind::UiFrame {
                    sel
                } else if sel_node.kind.is_ui_element() {
                    sel_node.parent_id.unwrap_or_else(|| self.ensure_gui_root())
                } else {
                    self.ensure_gui_root()
                }
            } else {
                self.ensure_gui_root()
            }
        } else {
            self.ensure_gui_root()
        };
        let id = self.scene.add_node_with_defaults(kind, Some(parent_id), false, false);
        self.expand_ancestors(id);
        self.select_single_node(id);
        self.dirty = true;
        self.log_info(format!("Added {}", kind.display_name()));
        id
    }

    pub fn add_node_and_select(&mut self, kind: NodeKind) -> u32 {
        if kind.is_ui_node() {
            return self.add_ui_element_auto_parent(kind);
        }
        self.push_undo();
        let id = self.scene.add_node_with_defaults(
            kind,
            self.selected_node_id,
            self.project_settings.default_colliders_on_primitives,
            self.project_settings.ccd_default,
        );
        self.expand_ancestors(id);
        self.selected_node_id = Some(id);
        self.scene.select_node(Some(id));
        if kind.is_2d() {
            self.workspace_mode = WorkspaceMode::Mode2D;
        }
        self.dirty = true;
        self.bump_scene_revision();
        self.log_info(format!("Added {}", kind.display_name()));
        id
    }

    pub fn duplicate_selected_or(&mut self, id: u32) {
        if self
            .scene
            .node_by_id(id)
            .is_none_or(|n| n.kind == NodeKind::Environment)
        {
            return;
        }
        let snapshot = self.scene.clone();
        if let Some(new_id) = self.scene.duplicate_node(id) {
            self.undo_stack.push(snapshot);
            self.expand_ancestors(new_id);
            self.selected_node_id = Some(new_id);
            self.scene.select_node(Some(new_id));
            self.dirty = true;
            self.bump_scene_revision();
            self.log_info(format!("Duplicated node #{id}"));
        }
    }

    pub fn apply_settings(&mut self) {
        self.show_grid = self.settings.show_grid;
        self.wireframe = self.settings.wireframe_shading;
        self.is_ortho = self.settings.orthographic;
        self.snap_enabled = self.settings.snap_transforms;
        self.show_stats = self.settings.show_fps_overlay;
        self.undo_stack
            .set_max_steps(self.settings.undo_history_limit.clamp(10, 500) as usize);
        self.bump_scene_revision();
    }

    pub fn drain_file_actions(&mut self) -> Vec<FileBrowserAction> {
        std::mem::take(&mut self.pending_file_actions)
    }

    pub fn take_import_request(&mut self) -> bool {
        std::mem::take(&mut self.pending_import_request)
    }

    pub fn take_import_request_kind(&mut self) -> Option<ImportRequestKind> {
        if std::mem::take(&mut self.pending_import_request) {
            Some(
                self.pending_import_kind
                    .take()
                    .unwrap_or(ImportRequestKind::AnyAsset),
            )
        } else {
            self.pending_import_kind.take()
        }
    }

    pub fn is_panel_open(&self, id: DockPanelId) -> bool {
        match self.dock.find_panel_zone(id) {
            Some(DockZone::Bottom) => self.bottom_expanded,
            Some(DockZone::LeftTop | DockZone::LeftBottom) => !self.explorer_minimized,
            Some(DockZone::RightTop | DockZone::RightBottom) => !self.properties_minimized,
            None => false,
        }
    }

    pub fn is_panel_active(&self, id: DockPanelId) -> bool {
        if !self.is_panel_open(id) {
            return false;
        }
        self.dock
            .find_panel_zone(id)
            .and_then(|z| self.dock.group(z))
            .is_some_and(|g| g.active == id)
    }

    pub fn is_animator_active(&self) -> bool {
        self.animator_split_mode
            || self.animator_fullscreen
            || (self.bottom_tab == BottomTab::Animator
                && (self.bottom_expanded || self.is_panel_open(DockPanelId::Output)))
    }

    pub fn restore_panel(&mut self, id: DockPanelId) {
        self.dock.restore_panel(id);
        match self.dock.find_panel_zone(id) {
            Some(DockZone::Bottom) => {
                self.set_bottom_expanded(true);
                if id == DockPanelId::Output {
                    self.bottom_tab = BottomTab::Output;
                }
            }
            Some(DockZone::LeftTop | DockZone::LeftBottom) => {
                self.explorer_minimized = false;
            }
            Some(DockZone::RightTop | DockZone::RightBottom) => {
                self.properties_minimized = false;
            }
            None => {}
        }
    }

    pub fn toggle_panel(&mut self, id: DockPanelId) {
        if self.is_panel_open(id) {
            self.dock.remove_panel(id);
            if !self.dock.has_bottom() {
                self.set_bottom_expanded(false);
            }
        } else {
            self.restore_panel(id);
        }
    }

    pub fn reset_panel_layout(&mut self) {
        self.dock = dock::DockLayout::default();
        self.explorer_minimized = false;
        self.properties_minimized = false;
        self.set_bottom_expanded(false);
    }

    pub fn sync_selection_with_explorer(&mut self) {
        self.scene.selected_id = self.selected_node_id;
        if self.explorer_state.multi_select_mode {
            let mut ids: Vec<u32> = self
                .explorer_state
                .multi_selected_ids
                .iter()
                .copied()
                .filter(|id| self.scene.node_by_id(*id).is_some())
                .collect();
            ids.sort_unstable();
            self.scene.selected_ids = ids;
        } else {
            self.scene.selected_ids.clear();
        }
        self.explorer_state.clipboard_has_node = self.node_clipboard.is_some();
    }

    pub fn handle_explorer_context_action(
        &mut self,
        action: ExplorerContextAction,
        actions: &mut Vec<StudioAction>,
    ) {
        match action {
            ExplorerContextAction::AddChildNode(id) => {
                self.selected_node_id = Some(id);
                self.scene.select_node(Some(id));
                self.open_create_node_modal();
            }
            ExplorerContextAction::Duplicate(id) => {
                self.duplicate_selected_or(id);
            }
            ExplorerContextAction::Rename(id) => {
                if let Some(node) = self.scene.node_by_id(id) {
                    if node.kind != NodeKind::Environment && !self.scene.is_effectively_locked(id) {
                        self.renaming_node_id = Some(id);
                        self.rename_node_buf = node.name.clone();
                    }
                }
            }
            ExplorerContextAction::CopyNode(id) => {
                if self
                    .scene
                    .node_by_id(id)
                    .is_some_and(|n| n.kind != NodeKind::Environment)
                {
                    if let Some(subtree) = self.scene.extract_prefab_subtree(id) {
                        self.node_clipboard = Some((subtree, false, Some(id)));
                        self.explorer_state.clipboard_has_node = true;
                        self.log_info(format!("Copied node #{id}"));
                    }
                }
            }
            ExplorerContextAction::CutNode(id) => {
                if self
                    .scene
                    .node_by_id(id)
                    .is_some_and(|n| n.kind != NodeKind::Environment)
                    && !self.scene.is_effectively_locked(id)
                {
                    if let Some(subtree) = self.scene.extract_prefab_subtree(id) {
                        self.node_clipboard = Some((subtree, true, Some(id)));
                        self.explorer_state.clipboard_has_node = true;
                        self.log_info(format!("Cut node #{id}"));
                    }
                }
            }
            ExplorerContextAction::PasteNode(target_parent_id) => {
                if let Some((subtree, is_cut, src_id_opt)) = self.node_clipboard.clone() {
                    if self.scene.node_by_id(target_parent_id).is_some() {
                        if is_cut {
                            if let Some(src_id) = src_id_opt {
                                let locked = self.scene.is_effectively_locked(src_id);
                                if !locked && self.scene.node_by_id(src_id).is_some() {
                                    let snapshot = self.scene.clone();
                                    if self.scene.reparent_node(src_id, target_parent_id) {
                                        self.undo_stack.push(snapshot);
                                        self.node_clipboard = None;
                                        self.explorer_state.clipboard_has_node = false;
                                        self.selected_node_id = Some(src_id);
                                        self.scene.select_node(Some(src_id));
                                        self.expand_ancestors(src_id);
                                        self.dirty = true;
                                        self.bump_scene_revision();
                                        self.log_info(format!("Moved node #{src_id}"));
                                    }
                                    return;
                                }
                            }
                            self.node_clipboard = None;
                            self.explorer_state.clipboard_has_node = false;
                        } else {
                            let snapshot = self.scene.clone();
                            if let Some(new_id) = self.scene.insert_prefab_subtree(
                                subtree.clone(),
                                Some(target_parent_id),
                                None,
                            ) {
                                self.undo_stack.push(snapshot);
                                self.selected_node_id = Some(new_id);
                                self.scene.select_node(Some(new_id));
                                self.expand_ancestors(new_id);
                                self.dirty = true;
                                self.bump_scene_revision();
                                self.log_info(format!("Pasted node #{new_id}"));
                            }
                        }
                    }
                }
            }
            ExplorerContextAction::FocusCamera(id) => {
                self.selected_node_id = Some(id);
                self.scene.select_node(Some(id));
                if self
                    .scene
                    .node_by_id(id)
                    .is_some_and(|n| n.kind == NodeKind::Environment)
                {
                    actions.push(StudioAction::FrameAll);
                } else {
                    actions.push(StudioAction::FocusNode(id));
                }
            }
            ExplorerContextAction::ToggleVisibility(id) => {
                if self.scene.node_by_id(id).is_some() {
                    self.push_undo();
                    if let Some(node) = self.scene.node_by_id_mut(id) {
                        node.visible = !node.visible;
                        self.dirty = true;
                        self.bump_scene_revision();
                    }
                }
            }
            ExplorerContextAction::ToggleLock(id) => {
                if self
                    .scene
                    .node_by_id(id)
                    .is_some_and(|n| n.kind != NodeKind::Environment)
                {
                    self.push_undo();
                    if let Some(node) = self.scene.node_by_id_mut(id) {
                        node.locked = !node.locked;
                        self.dirty = true;
                        self.bump_scene_revision();
                    }
                }
            }
            ExplorerContextAction::UnparentToRoot(id) => {
                if self.scene.is_effectively_locked(id) {
                    self.log_warn("Cannot unparent a locked node.");
                    return;
                }
                if let Some(env_id) = self.scene.environment_id() {
                    let snapshot = self.scene.clone();
                    if self.scene.reparent_node(id, env_id) {
                        self.undo_stack.push(snapshot);
                        self.expand_ancestors(id);
                        self.dirty = true;
                        self.bump_scene_revision();
                        self.log_info(format!("Unparented node #{id} to Environment"));
                    }
                }
            }
            ExplorerContextAction::GroupSelected => {
                self.sync_selection_with_explorer();
                let target_ids: Vec<u32> = if !self.scene.selected_ids.is_empty() {
                    self.scene.selected_ids.clone()
                } else {
                    self.selected_node_id.into_iter().collect::<Vec<_>>()
                }
                .into_iter()
                .filter(|&id| !self.scene.is_effectively_locked(id))
                .collect();
                if target_ids.is_empty() {
                    return;
                }
                let snapshot = self.scene.clone();
                if let Some(group_id) = self.scene.group_nodes(&target_ids) {
                    self.undo_stack.push(snapshot);
                    self.selected_node_id = Some(group_id);
                    self.explorer_state.multi_select_mode = false;
                    self.explorer_state.multi_selected_ids.clear();
                    self.expand_ancestors(group_id);
                    self.dirty = true;
                    self.bump_scene_revision();
                    self.log_info(format!("Grouped {} node(s)", target_ids.len()));
                }
            }
            ExplorerContextAction::Ungroup(id) => {
                if self.scene.is_effectively_locked(id) {
                    self.log_warn("Cannot ungroup a locked node.");
                    return;
                }
                let snapshot = self.scene.clone();
                if self.scene.ungroup_node(id) {
                    self.undo_stack.push(snapshot);
                    self.selected_node_id = self.scene.selected_id;
                    if self.scene.selected_ids.len() > 1 {
                        self.explorer_state.multi_select_mode = true;
                        self.explorer_state.multi_selected_ids =
                            self.scene.selected_ids.iter().copied().collect();
                    } else {
                        self.explorer_state.multi_select_mode = false;
                        self.explorer_state.multi_selected_ids.clear();
                    }
                    self.dirty = true;
                    self.bump_scene_revision();
                    self.log_info(format!("Ungrouped node #{id}"));
                }
            }
            ExplorerContextAction::Delete(id) => {
                self.delete_node_by_id(id);
            }
            ExplorerContextAction::DeleteSelected => {
                self.sync_selection_with_explorer();
                let ids: Vec<u32> = self
                    .scene
                    .effective_selected_ids()
                    .into_iter()
                    .filter(|id| {
                        self.scene
                            .node_by_id(*id)
                            .is_some_and(|n| n.kind != NodeKind::Environment)
                            && !self.scene.is_effectively_locked(*id)
                    })
                    .collect();
                if !ids.is_empty() {
                    let snapshot = self.scene.clone();
                    let mut removed = 0usize;
                    for id in ids {
                        if self.scene.remove_node(id) {
                            removed += 1;
                        }
                    }
                    if removed > 0 {
                        self.undo_stack.push(snapshot);
                        self.explorer_state.multi_selected_ids.clear();
                        self.explorer_state.multi_select_mode = false;
                        self.dirty = true;
                        self.revalidate_selection_and_script();
                        self.bump_scene_revision();
                        self.log_info(format!("Deleted {removed} node(s)"));
                    }
                }
            }
            ExplorerContextAction::DuplicateSelected => {
                self.sync_selection_with_explorer();
                let raw_ids: Vec<u32> = self
                    .scene
                    .effective_selected_ids()
                    .into_iter()
                    .filter(|id| {
                        self.scene
                            .node_by_id(*id)
                            .is_some_and(|n| n.kind != NodeKind::Environment)
                    })
                    .collect();
                let selected_set: HashSet<u32> = raw_ids.iter().copied().collect();
                let mut seen = HashSet::new();
                let ids: Vec<u32> = raw_ids
                    .into_iter()
                    .filter(|&id| {
                        if !seen.insert(id) {
                            return false;
                        }
                        let mut cur = self.scene.node_by_id(id).and_then(|n| n.parent_id);
                        let mut steps = 0usize;
                        while let Some(pid) = cur {
                            if steps > self.scene.nodes.len() {
                                break;
                            }
                            steps += 1;
                            if selected_set.contains(&pid) {
                                return false;
                            }
                            cur = self.scene.node_by_id(pid).and_then(|n| n.parent_id);
                        }
                        true
                    })
                    .collect();
                if !ids.is_empty() {
                    let snapshot = self.scene.clone();
                    let mut new_ids = Vec::new();
                    for id in ids {
                        if let Some(nid) = self.scene.duplicate_node(id) {
                            self.expand_ancestors(nid);
                            new_ids.push(nid);
                        }
                    }
                    if let Some(&last) = new_ids.last() {
                        self.undo_stack.push(snapshot);
                        self.selected_node_id = Some(last);
                        self.explorer_state.multi_selected_ids = new_ids.iter().copied().collect();
                        self.explorer_state.multi_select_mode = new_ids.len() > 1;
                        self.dirty = true;
                        self.bump_scene_revision();
                        self.log_info(format!("Duplicated {} node(s)", new_ids.len()));
                    }
                }
            }
            ExplorerContextAction::ToggleVisibilitySelected => {
                self.sync_selection_with_explorer();
                let ids = self.scene.effective_selected_ids();
                if !ids.is_empty() {
                    let any_visible = ids.iter().any(|id| {
                        self.scene.node_by_id(*id).is_some_and(|n| n.visible)
                    });
                    self.push_undo();
                    for id in ids {
                        if let Some(node) = self.scene.node_by_id_mut(id) {
                            node.visible = !any_visible;
                        }
                    }
                    self.dirty = true;
                    self.bump_scene_revision();
                }
            }
            ExplorerContextAction::ToggleLockSelected => {
                self.sync_selection_with_explorer();
                let ids: Vec<u32> = self
                    .scene
                    .effective_selected_ids()
                    .into_iter()
                    .filter(|id| {
                        self.scene
                            .node_by_id(*id)
                            .is_some_and(|n| n.kind != NodeKind::Environment)
                    })
                    .collect();
                if !ids.is_empty() {
                    let any_unlocked = ids.iter().any(|id| {
                        self.scene.node_by_id(*id).is_some_and(|n| !n.locked)
                    });
                    self.push_undo();
                    for id in ids {
                        if let Some(node) = self.scene.node_by_id_mut(id) {
                            node.locked = any_unlocked;
                        }
                    }
                    self.dirty = true;
                    self.bump_scene_revision();
                }
            }
            ExplorerContextAction::UnparentSelected => {
                self.sync_selection_with_explorer();
                if let Some(env_id) = self.scene.environment_id() {
                    let ids: Vec<u32> = self
                        .scene
                        .effective_selected_ids()
                        .into_iter()
                        .filter(|id| {
                            self.scene
                                .node_by_id(*id)
                                .is_some_and(|n| n.kind != NodeKind::Environment)
                                && !self.scene.is_effectively_locked(*id)
                        })
                        .collect();
                    if !ids.is_empty() {
                        let snapshot = self.scene.clone();
                        let mut moved = 0usize;
                        for id in ids {
                            if self.scene.reparent_node(id, env_id) {
                                self.expand_ancestors(id);
                                moved += 1;
                            }
                        }
                        if moved > 0 {
                            self.undo_stack.push(snapshot);
                            self.dirty = true;
                            self.bump_scene_revision();
                            self.log_info(format!("Unparented {moved} node(s)"));
                        }
                    }
                }
            }
            ExplorerContextAction::SaveBranchAsPrefab(id) => {
                if let Some(node) = self.scene.node_by_id(id) {
                    if node.kind != NodeKind::Environment {
                        self.selected_node_id = Some(id);
                        self.prefab_name_buf = node.name.clone();
                        self.save_prefab_modal = true;
                    }
                }
            }
        }
    }

    fn build_csg_mesh_for_node(
        &self,
        node_id: u32,
        ref_inv_translation: glam::Mat4,
        project_dir: Option<&std::path::Path>,
    ) -> Option<bbe_engine::csg::CsgMesh> {
        let node = self.scene.node_by_id(node_id)?;
        if !node.kind.is_3d_mesh() {
            return None;
        }
        let world_tf = self.scene.world_transform(node_id);
        let q = bbe_engine::gizmo::euler_yxz_deg_to_quat(world_tf.rotation_deg);
        let world_mat = glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::from_array(world_tf.scale),
            q,
            glam::Vec3::from_array(world_tf.position),
        );
        let local_mat = ref_inv_translation * world_mat;

        if let Some(rel) = node.mesh.mesh_path.as_deref() {
            let base = rel.split('#').next().unwrap_or(rel);
            let abs = if std::path::Path::new(base).is_absolute() {
                std::path::PathBuf::from(base)
            } else if let Some(dir) = project_dir {
                dir.join(base)
            } else {
                std::path::PathBuf::from(base)
            };
            if let Ok(text) = std::fs::read_to_string(&abs) {
                let mesh = bbe_engine::csg::CsgMesh::from_obj_str(&text, local_mat);
                if !mesh.is_empty() {
                    return Some(mesh);
                }
            }
        }

        let mesh = match node.kind {
            NodeKind::Cube | NodeKind::Mesh3D => bbe_engine::csg::CsgMesh::cube(local_mat),
            NodeKind::Sphere => bbe_engine::csg::CsgMesh::sphere(local_mat, 16, 12),
            NodeKind::Cylinder => bbe_engine::csg::CsgMesh::cylinder(local_mat, 20),
            NodeKind::Capsule => bbe_engine::csg::CsgMesh::capsule(local_mat, 16, 6),
            NodeKind::Plane => bbe_engine::csg::CsgMesh::plane(local_mat),
            _ => return None,
        };
        Some(mesh)
    }

    /// Evaluates CSG boolean operations (`Union`, `Subtract`, `Intersect`) on `primary_id`
    /// with either its CSG child meshes (Godot workflow) or other multi-selected meshes
    /// (Roblox Union workflow), bakes the result to a standalone `.obj` file under
    /// `<project>/assets/models/`, assigns it to `primary_id`, and removes the consumed
    /// operand nodes so the baked object is completely independent (undoable).
    pub fn apply_csg_and_bake(
        &mut self,
        primary_id: u32,
        forced_op: Option<crate::model::CsgOperation>,
    ) -> Result<String, String> {
        use crate::model::{ColliderShapeKind, CsgOperation};

        let Some(primary_node) = self.scene.node_by_id(primary_id).cloned() else {
            return Err("Target mesh node not found.".to_string());
        };
        if !primary_node.kind.is_3d_mesh() {
            return Err("CSG requires a 3D mesh node.".to_string());
        }
        if self.scene.is_effectively_locked(primary_id) {
            return Err("Cannot apply CSG to a locked node.".to_string());
        }

        // Collect (operand_id, operation) pairs:
        // 1. If multi-selected 3D meshes exist (2+), use the other selected 3D meshes.
        // 2. Otherwise use direct 3D mesh children (filtering by csg_op != None when forced_op is None).
        let mut operands: Vec<(u32, CsgOperation)> = Vec::new();
        let multi_meshes: Vec<u32> = self
            .scene
            .selected_ids
            .iter()
            .copied()
            .filter(|&id| {
                id != primary_id
                    && !self.scene.is_effectively_locked(id)
                    && self
                        .scene
                        .node_by_id(id)
                        .is_some_and(|n| n.kind.is_3d_mesh())
            })
            .collect();

        if !multi_meshes.is_empty() {
            for id in multi_meshes {
                let op = forced_op.unwrap_or_else(|| {
                    let node_op = self
                        .scene
                        .node_by_id(id)
                        .map(|n| n.mesh.csg_op)
                        .unwrap_or(CsgOperation::None);
                    if node_op == CsgOperation::None {
                        CsgOperation::Union
                    } else {
                        node_op
                    }
                });
                operands.push((id, op));
            }
        } else {
            let child_meshes: Vec<(u32, CsgOperation)> = self
                .scene
                .nodes
                .iter()
                .filter(|n| {
                    n.parent_id == Some(primary_id)
                        && n.kind.is_3d_mesh()
                        && !self.scene.is_effectively_locked(n.id)
                })
                .filter_map(|n| {
                    let op = forced_op.unwrap_or(n.mesh.csg_op);
                    if op == CsgOperation::None {
                        None
                    } else {
                        Some((n.id, op))
                    }
                })
                .collect();
            operands.extend(child_meshes);
        }

        if operands.is_empty() {
            return Err(
                "Select 2+ meshes or set CSG Operation (Union/Subtract/Intersect) on child meshes first."
                    .to_string(),
            );
        }

        let project_dir = self
            .active_project
            .as_deref()
            .map(|p| self.storage.project_dir(p))
            .unwrap_or_else(|| self.storage.root().to_path_buf());

        let primary_world = self.scene.world_transform(primary_id);
        let ref_origin = glam::Vec3::from_array(primary_world.position);
        let ref_inv_translation = glam::Mat4::from_translation(-ref_origin);

        let mut acc = self
            .build_csg_mesh_for_node(primary_id, ref_inv_translation, Some(&project_dir))
            .ok_or_else(|| "Failed to build base mesh for CSG.".to_string())?;

        for &(op_id, op) in &operands {
            let Some(rhs) =
                self.build_csg_mesh_for_node(op_id, ref_inv_translation, Some(&project_dir))
            else {
                continue;
            };
            acc = acc.apply_op(op, &rhs);
        }

        let tri_count = acc.triangle_count();
        if tri_count == 0 {
            return Err("CSG result is empty (volumes did not overlap or fully subtracted).".to_string());
        }

        let models_dir = project_dir.join("assets").join("models");
        std::fs::create_dir_all(&models_dir)
            .map_err(|e| format!("Failed to create assets/models directory: {e}"))?;

        let slug: String = primary_node
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let slug = if slug.is_empty() {
            "csg_mesh".to_string()
        } else {
            slug
        };
        let stamp = self.scene_revision.wrapping_add(1);
        let file_name = format!("csg_{slug}_{primary_id}_{stamp}.obj");
        let rel_path = format!("assets/models/{file_name}");
        let abs_path = models_dir.join(&file_name);
        let obj_text = acc.to_obj_string(&slug);
        std::fs::write(&abs_path, obj_text.as_bytes())
            .map_err(|e| format!("Failed to write baked CSG OBJ: {e}"))?;

        let snapshot = self.scene.clone();
        self.undo_stack.push(snapshot);

        // Compute parent-local position so node remains at `ref_origin` with identity rot & scale.
        let local_pos = if let Some(pid) = primary_node.parent_id {
            let p_tf = self.scene.world_transform(pid);
            let pq = bbe_engine::gizmo::euler_yxz_deg_to_quat(p_tf.rotation_deg);
            let p_mat = glam::Mat4::from_scale_rotation_translation(
                glam::Vec3::from_array(p_tf.scale),
                pq,
                glam::Vec3::from_array(p_tf.position),
            );
            p_mat.inverse().transform_point3(ref_origin).to_array()
        } else {
            ref_origin.to_array()
        };

        if let Some(node) = self.scene.node_by_id_mut(primary_id) {
            node.kind = NodeKind::Mesh3D;
            node.mesh.mesh_path = Some(rel_path.clone());
            node.mesh.csg_op = CsgOperation::None;
            node.collider.shape = ColliderShapeKind::Model;
            node.transform.position = local_pos;
            node.transform.rotation_deg = [0.0, 0.0, 0.0];
            node.transform.scale = [1.0, 1.0, 1.0];
        }

        // Remove all consumed operand nodes so the baked mesh is 100% standalone.
        for &(op_id, _) in &operands {
            self.scene.delete_node(op_id);
        }

        self.scene.clear_multi_select();
        self.explorer_state.multi_selected_ids.clear();
        self.explorer_state.multi_select_mode = false;
        self.selected_node_id = Some(primary_id);
        self.scene.selected_id = Some(primary_id);
        self.dirty = true;
        self.bump_scene_revision();
        self.log_info(format!(
            "Baked standalone CSG mesh ({tri_count} tris, {} operand(s) merged) -> {rel_path}",
            operands.len()
        ));
        Ok(rel_path)
    }

    pub fn delete_node_by_id(&mut self, id: u32) {
        if self
            .scene
            .node_by_id(id)
            .is_some_and(|n| n.kind == NodeKind::Environment)
            || self.scene.is_effectively_locked(id)
        {
            self.log_warn("Cannot delete locked or root node.");
            return;
        }
        if self.scene.node_by_id(id).is_none() {
            return;
        }
        let snapshot = self.scene.clone();
        if self.scene.remove_node(id) {
            self.undo_stack.push(snapshot);
            self.dirty = true;
            self.revalidate_selection_and_script();
            self.bump_scene_revision();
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
        self.sync_active_script_to_disk_and_nodes();
        let Some(proj) = self.active_project.clone() else {
            return;
        };
        let scene_name = self.active_scene_name.clone();
        self.scene.name = scene_name.clone();
        match self.storage.save_scene(&proj, &scene_name, &self.scene) {
            Ok(()) => {
                self.dirty = false;
                self.undo_stack.mark_saved();
                self.autosave_elapsed = 0.0;
                self.refresh_project_assets_cache();
                self.log_info(format!("Saved scene '{scene_name}'"));
            }
            Err(e) => self.log_error(format!("Save failed: {e}")),
        }
    }

    pub fn is_playtest_foreground(&self) -> bool {
        false
    }

    pub fn start_playtest(&mut self, actions: &mut Vec<StudioAction>) {
        if !self.scene.ui_only && self.workspace_mode == WorkspaceMode::Mode3D && self.active_camera_3d().is_none() {
            self.missing_camera_modal = true;
            self.log_warn("Playtest requires a Camera3D node in the scene.");
            return;
        }
        self.sync_active_script_to_disk_and_nodes();
        self.using_multitouch_backend = false;
        self.playtest_running = true;
        self.playtest_paused = false;
        self.game_mode_active = true;
        self.ui_mode_active = false;
        self.shader_mode_active = false;
        self.script_mode_active = false;
        self.playtest_window_mode = PlaytestWindowMode::Windowed;
        self.playtest_2d_elapsed = 0.0;
        self.joystick_axis = [0.0, 0.0];
        self.pressed_ui_buttons.clear();
        self.runtime_joystick_axes.clear();
        self.runtime_button_states.clear();
        self.playtest_touches.clear();
        self.playtest_touch_events.clear();
        self.playtest_touch_captures.clear();
        self.playtest_touch_prev_pos.clear();
        self.bump_scene_revision();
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
        self.runtime_joystick_axes.clear();
        self.runtime_button_states.clear();
        self.playtest_touches.clear();
        self.playtest_touch_events.clear();
        self.playtest_touch_captures.clear();
        self.playtest_touch_prev_pos.clear();
        let mut released: Vec<u32> = self.pressed_ui_buttons.drain().collect();
        released.sort_unstable();
        let _ = released;
        self.bump_scene_revision();
        actions.push(StudioAction::StopPlaytest);
        self.log_info("Playtest stopped.");
    }

    pub fn active_script_label(&self) -> String {
        match self.active_script_tab {
            ScriptTab::Main => "main.bb".to_string(),
            ScriptTab::Node(id) => self
                .scene
                .node_by_id(id)
                .map(|n| {
                    n.script_path
                        .clone()
                        .unwrap_or_else(|| format!("{}.bb", n.name))
                })
                .unwrap_or_else(|| "No Script".to_string()),
            ScriptTab::File => self
                .active_script_file_path
                .clone()
                .unwrap_or_else(|| "No Script".to_string()),
            ScriptTab::None => "No Script".to_string(),
        }
    }

    pub fn active_script_str(&self) -> &str {
        match self.active_script_tab {
            ScriptTab::Main => &self.scene.main_script,
            ScriptTab::Node(id) => self
                .scene
                .node_by_id(id)
                .map(|n| n.script_source.as_str())
                .unwrap_or(""),
            ScriptTab::File => &self.active_script_file_buf,
            ScriptTab::None => &self.scene.main_script,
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
                    &mut self.active_script_file_buf
                }
            }
            ScriptTab::File | ScriptTab::None => &mut self.active_script_file_buf,
        }
    }

    pub fn refresh_project_scripts_cache(&mut self) {
        if let Some(proj) = self.active_project.clone() {
            self.project_scripts = self.storage.list_project_scripts(&proj);
        } else {
            self.project_scripts.clear();
        }
    }

    pub fn push_script_undo(&mut self) {
        let cur = self.active_script_str().to_string();
        if self.script_undo_stack.last().map(|s| s.as_str()) != Some(cur.as_str()) {
            if self.script_undo_stack.len() >= 100 {
                self.script_undo_stack.remove(0);
            }
            self.script_undo_stack.push(cur);
            self.script_redo_stack.clear();
        }
    }

    pub fn script_undo(&mut self) {
        if let Some(prev) = self.script_undo_stack.pop() {
            let cur = self.active_script_str().to_string();
            self.script_redo_stack.push(cur);
            *self.active_script_mut() = prev;
            self.sync_active_script_to_disk_and_nodes();
            self.refresh_syntax_check();
        }
    }

    pub fn script_redo(&mut self) {
        if let Some(next) = self.script_redo_stack.pop() {
            let cur = self.active_script_str().to_string();
            self.script_undo_stack.push(cur);
            *self.active_script_mut() = next;
            self.sync_active_script_to_disk_and_nodes();
            self.refresh_syntax_check();
        }
    }

    pub fn open_script_file(&mut self, rel_path: &str) {
        if !matches!(self.active_script_tab, ScriptTab::None)
            && !(self.active_script_tab == ScriptTab::File
                && self.active_script_file_path.as_deref() == Some(rel_path))
        {
            self.sync_active_script_to_disk_and_nodes();
        }
        let content = self
            .active_project
            .as_deref()
            .and_then(|p| self.storage.read_project_script(p, rel_path))
            .unwrap_or_default();
        self.active_script_file_path = Some(rel_path.to_string());
        self.active_script_file_buf = content;
        self.active_script_tab = ScriptTab::File;
        self.script_undo_stack.clear();
        self.script_redo_stack.clear();
        self.refresh_syntax_check();
    }

    pub fn rename_script_file(&mut self, old_rel: &str, raw_new_name: &str) -> Option<String> {
        let trimmed = raw_new_name.trim();
        let stripped = if trimmed.to_ascii_lowercase().ends_with(".bb") && trimmed.len() > 3 {
            &trimmed[..trimmed.len() - 3]
        } else {
            trimmed
        };
        let cleaned: String = stripped
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        if cleaned.is_empty() {
            return None;
        }
        let new_rel = format!("Scripts/{cleaned}.bb");
        if new_rel == old_rel {
            return Some(new_rel);
        }
        if self.active_script_tab == ScriptTab::File
            && self.active_script_file_path.as_deref() == Some(old_rel)
        {
            self.sync_active_script_to_disk_and_nodes();
        }
        if let Some(proj) = self.active_project.clone() {
            if let Err(err) = self.storage.rename_project_script(&proj, old_rel, &new_rel) {
                self.log_error(err);
                return None;
            }
        }
        for n in &mut self.scene.nodes {
            if n.script_path.as_deref() == Some(old_rel) {
                n.script_path = Some(new_rel.clone());
            }
        }
        if self.active_script_file_path.as_deref() == Some(old_rel) {
            self.active_script_file_path = Some(new_rel.clone());
        }
        self.dirty = true;
        self.bump_scene_revision();
        self.refresh_project_scripts_cache();
        self.log_info(format!("Renamed '{old_rel}' to '{new_rel}'"));
        Some(new_rel)
    }

    pub fn sync_active_script_to_disk_and_nodes(&mut self) {
        let proj_opt = self.active_project.clone();
        match self.active_script_tab {
            ScriptTab::File => {
                if let Some(rel) = self.active_script_file_path.clone() {
                    let content = self.active_script_file_buf.clone();
                    if let Some(proj) = proj_opt {
                        if let Err(err) = self.storage.write_project_script(&proj, &rel, &content) {
                            self.log_error(err);
                        }
                    }
                    for node in &mut self.scene.nodes {
                        if node.script_path.as_deref() == Some(rel.as_str()) {
                            node.script_source = content.clone();
                        }
                    }
                    self.dirty = true;
                }
            }
            ScriptTab::Node(id) => {
                let (rel_opt, content) = self
                    .scene
                    .node_by_id(id)
                    .map(|n| (n.script_path.clone(), n.script_source.clone()))
                    .unwrap_or((None, String::new()));
                if let Some(rel) = rel_opt {
                    if let Some(proj) = proj_opt {
                        if let Err(err) = self.storage.write_project_script(&proj, &rel, &content) {
                            self.log_error(err);
                        }
                    }
                    for node in &mut self.scene.nodes {
                        if node.id != id && node.script_path.as_deref() == Some(rel.as_str()) {
                            node.script_source = content.clone();
                        }
                    }
                }
                self.dirty = true;
            }
            ScriptTab::Main => {
                self.dirty = true;
            }
            ScriptTab::None => {}
        }
    }

    pub fn create_new_script_file(&mut self, raw_name: &str) -> Option<String> {
        let trimmed = raw_name.trim();
        let stripped = if trimmed.to_ascii_lowercase().ends_with(".bb") && trimmed.len() > 3 {
            &trimmed[..trimmed.len() - 3]
        } else {
            trimmed
        };
        let cleaned: String = stripped
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let base = if cleaned.is_empty() { "NewScript".to_string() } else { cleaned };
        self.refresh_project_scripts_cache();
        let mut candidate = format!("Scripts/{base}.bb");
        let mut idx = 2usize;
        while self.project_scripts.iter().any(|p| p.eq_ignore_ascii_case(&candidate)) {
            candidate = format!("Scripts/{base}_{idx}.bb");
            idx += 1;
        }
        let starter = "on update(dt: num) {
}
";
        if let Some(proj) = self.active_project.clone() {
            if let Err(err) = self.storage.write_project_script(&proj, &candidate, starter) {
                self.log_error(err);
                return None;
            }
        }
        self.refresh_project_scripts_cache();
        self.active_script_file_path = Some(candidate.clone());
        self.active_script_file_buf = starter.to_string();
        self.active_script_tab = ScriptTab::File;
        self.script_undo_stack.clear();
        self.script_redo_stack.clear();
        self.refresh_syntax_check();
        self.log_info(format!("Created script '{candidate}'"));
        Some(candidate)
    }

    pub fn create_and_attach_script_for_node(&mut self, node_id: u32) {
        let node_name = self
            .scene
            .node_by_id(node_id)
            .map(|n| n.name.clone())
            .unwrap_or_else(|| format!("Node_{node_id}"));
        if let Some(rel_path) = self.create_new_script_file(&node_name) {
            let content = self.active_script_file_buf.clone();
            self.push_undo();
            if let Some(n) = self.scene.node_by_id_mut(node_id) {
                n.script_path = Some(rel_path.clone());
                n.script_source = content;
            }
            self.dirty = true;
            self.bump_scene_revision();
            self.script_mode_active = true;
            self.shader_mode_active = false;
            self.top_ribbon_tab = 3;
            self.log_info(format!("Attached '{rel_path}' to '{node_name}'"));
        }
    }

    pub fn refresh_syntax_check(&mut self) {
        if self.active_script_str() == self.syntax_cache_src {
            return;
        }
        let src = self.active_script_str().to_string();
        self.syntax_cache_src = src.clone();
        self.syntax_diagnostics.clear();
        if src.trim().is_empty() {
            return;
        }
        if let Err(diags) = compile_source(&src) {
            let lines = LineIndex::new(&src);
            for d in diags {
                let (line, col) = lines.line_col(d.span.start);
                self.syntax_diagnostics.push(ScriptDiagnostic {
                    span: d.span,
                    line,
                    col,
                    message: d.message,
                    help: d.help,
                    is_warning: d.severity == Severity::Warning,
                });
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
        if level == ConsoleLevel::Error {
            self.error_log_count += 1;
        }
        self.console_logs.push(ConsoleEntry { level, message });
        if self.console_logs.len() > 200 {
            let excess = self.console_logs.len() - 200;
            for removed in self.console_logs.drain(0..excess) {
                if removed.level == ConsoleLevel::Error {
                    self.error_log_count = self.error_log_count.saturating_sub(1);
                }
            }
        }
    }

    pub fn active_camera_3d(&self) -> Option<&crate::model::SceneNode> {
        self.scene
            .nodes
            .iter()
            .filter(|n| self.scene.is_effectively_visible(n.id) && n.kind == NodeKind::Camera)
            .min_by_key(|n| (!n.camera.is_active, std::cmp::Reverse(n.camera.priority), n.id))
    }

    pub fn sync_to_live_params(&self, params: &mut LiveSceneParams) {
        let env = &self.scene.environment;
        params.sky_mode = env.sky_mode;
        params.time_of_day_hours = env.time_of_day;
        params.turbidity = env.turbidity;
        params.atmosphere_density = env.atmosphere;
        params.sun_angle_deg = env.sun_angle;
        params.exposure = env.exposure;
        params.fog_enabled = env.fog_enabled;
        params.fog_color = env.fog_color;
        params.fog_density = env.fog_density.max(0.0);
        params.volumetric_fog = bbe_renderer::LiveVolumetricFogParams {
            enabled: env.volumetric_fog.enabled,
            preset: env.volumetric_fog.preset,
            density: env.volumetric_fog.density.clamp(0.0, 0.5),
            anisotropy: env.volumetric_fog.anisotropy.clamp(-0.85, 0.92),
            shaft_intensity: env.volumetric_fog.shaft_intensity.clamp(0.0, 5.0),
            max_distance: env.volumetric_fog.max_distance.clamp(4.0, 200.0),
            height_falloff: env.volumetric_fog.height_falloff.clamp(0.0, 2.0),
            color: env.volumetric_fog.color,
            cloud_god_rays: env.volumetric_fog.cloud_god_rays,
            cloud_god_ray_strength: env.volumetric_fog.cloud_god_ray_strength.clamp(0.0, 2.5),
        };
        let mut cloud_wind_dir = [0.96_f32, 0.28_f32];
        let mut cloud_wind_boost = 0.0_f32;
        let mut cloud_wind_vertical_speed = [0.0_f32, 0.0_f32];
        if let Some(wz) = self.scene.nodes.iter().find(|n| {
            n.kind == NodeKind::WindZone3D
                && self.scene.is_effectively_visible(n.id)
                && n.wind_zone.strength.abs() > 1e-4
        }) {
            let wt = self.scene.world_transform(wz.id);
            let local_d = [
                wz.wind_zone.direction[0],
                wz.wind_zone.direction[1],
                wz.wind_zone.direction[2],
            ];
            let wd = crate::model::rotate_vec_by_euler_deg(wt.rotation_deg, local_d);
            let len3 = (wd[0] * wd[0] + wd[1] * wd[1] + wd[2] * wd[2]).sqrt();
            let sign = if wz.wind_zone.strength < 0.0 { -1.0 } else { 1.0 };
            if len3 > 1e-4 {
                let nx = wd[0] / len3 * sign;
                let ny = wd[1] / len3 * sign;
                let nz = wd[2] / len3 * sign;
                let hlen = (nx * nx + nz * nz).sqrt();
                if hlen > 1e-4 {
                    cloud_wind_dir = [nx / hlen, nz / hlen];
                } else {
                    cloud_wind_dir = [0.0, 0.0];
                }
                cloud_wind_vertical_speed = [ny, (wz.wind_zone.strength.abs() * 0.35).min(20.0)];
            }
            cloud_wind_boost = (wz.wind_zone.strength.abs() * 0.25).min(12.0);
        }
        params.cloud_wind_dir = cloud_wind_dir;
        params.cloud_wind_vertical_speed = cloud_wind_vertical_speed;
        params.volumetric_clouds = bbe_renderer::LiveVolumetricCloudsParams {
            enabled: env.volumetric_clouds.enabled,
            preset: env.volumetric_clouds.preset,
            coverage: env.volumetric_clouds.coverage.clamp(0.05, 0.98),
            density: env.volumetric_clouds.density.clamp(0.0, 3.0),
            base_altitude: env.volumetric_clouds.base_altitude.clamp(-20.0, 120.0),
            thickness: env.volumetric_clouds.thickness.clamp(2.0, 80.0),
            scale: env.volumetric_clouds.scale.clamp(0.01, 0.25),
            wind_speed: (env.volumetric_clouds.wind_speed + cloud_wind_boost).clamp(0.0, 20.0),
            object_interaction: env.volumetric_clouds.object_interaction.clamp(0.0, 2.0),
            silver_lining: env.volumetric_clouds.silver_lining.clamp(0.0, 1.5),
            color: env.volumetric_clouds.color,
        };

        if let Some(sun) = self
            .scene
            .nodes
            .iter()
            .find(|n| {
                matches!(n.kind, NodeKind::SunLight | NodeKind::DirectionalLight)
                    && self.scene.is_effectively_visible(n.id)
                    && n.light.enabled
            })
            .or_else(|| {
                self.scene
                    .nodes
                    .iter()
                    .find(|n| matches!(n.kind, NodeKind::SunLight | NodeKind::DirectionalLight))
            })
        {
            let sun_vis = self.scene.is_effectively_visible(sun.id) && sun.light.enabled;
            params.sun_enabled = sun_vis;
            params.sun_intensity = sun.light.intensity;
            params.sun_color = if sun_vis {
                sun.light.color
            } else {
                [1.0, 0.96, 0.90]
            };
            if sun_vis && sun.kind == NodeKind::DirectionalLight {
                let wt = self.scene.world_transform(sun.id);
                let ray = spot_direction_from_euler_deg(wt.rotation_deg);
                let to_sun = [-ray[0], -ray[1], -ray[2]];
                let az_deg = to_sun[2].atan2(to_sun[0]).to_degrees().rem_euclid(360.0);
                let elev = to_sun[1].clamp(-1.0, 1.0).asin();
                let tod = ((elev / std::f32::consts::TAU + 0.25) * 24.0).rem_euclid(24.0);
                params.sun_angle_deg = az_deg;
                params.time_of_day_hours = tod;
            }
            params.cast_shadows = sun.light.cast_shadows
                && self.settings.shadow_enabled
                && self.project_settings.shadows_enabled;
            params.shadow_bias = sun.light.shadow_bias.clamp(0.00005, 0.05);
            params.shadow_distance = sun.light.shadow_distance.clamp(4.0, 500.0);
        } else {
            params.sun_enabled = true;
            params.sun_intensity = 1.0;
            params.sun_color = [1.0, 0.96, 0.90];
            params.cast_shadows = self.settings.shadow_enabled && self.project_settings.shadows_enabled;
            params.shadow_bias = self.project_settings.shadow_bias.clamp(0.0001, 0.02);
            params.shadow_distance = self.project_settings.shadow_distance.clamp(12.0, 120.0);
        }

        let pp = &self.scene.post_process;
        params.tonemap_mode = pp.tonemap_mode.min(4);
        params.pp_exposure = pp.exposure;
        params.contrast = pp.contrast;
        params.saturation = pp.saturation;
        params.bloom_intensity = if pp.bloom_enabled {
            pp.bloom_intensity
        } else {
            0.0
        };
        params.bloom_threshold = pp.bloom_threshold;
        params.bloom_quality = pp.bloom_quality.min(2);
        params.bloom_radius = pp.bloom_radius.clamp(0.5, 2.5);
        params.auto_exposure_enabled = pp.auto_exposure_enabled;
        params.auto_exposure_min_ev = pp.auto_exposure_min_ev.clamp(-4.0, 0.0);
        params.auto_exposure_max_ev = pp.auto_exposure_max_ev.clamp(params.auto_exposure_min_ev, 4.0);
        params.auto_exposure_speed = pp.auto_exposure_speed.clamp(0.2, 8.0);
        params.vignette_intensity = if pp.vignette_enabled {
            pp.vignette_intensity
        } else {
            0.0
        };
        params.vignette_smoothness = pp.vignette_smoothness;
        params.ao_intensity = if pp.ao_enabled { pp.ao_intensity } else { 0.0 };
        params.ao_radius = pp.ao_radius.clamp(0.1, 3.0);
        params.ao_bias = pp.ao_bias.clamp(0.0, 0.25);
        params.ao_power = pp.ao_power.clamp(0.25, 4.0);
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
        params.gi_intensity = 0.0;
        params.gi_specular_intensity = 0.0;
        let egi = &self.scene.environment.global_illumination;
        params.env_gi = bbe_renderer::LiveGlobalIlluminationParams {
            enabled: egi.enabled,
            intensity: egi.intensity.clamp(0.0, 3.0),
            bounce_strength: egi.bounce_strength.clamp(0.0, 2.0),
            multi_bounce: egi.multi_bounce,
            sky_strength: egi.sky_strength.clamp(0.0, 2.5),
            sun_bounce: egi.sun_bounce.clamp(0.0, 2.5),
            ground_factor: egi.ground_factor.clamp(0.0, 1.5),
            bounce_albedo: egi.bounce_albedo.clamp(0.0, 1.0),
            ambient: egi.ambient.clamp(0.0, 1.5),
            ambient_color: egi.ambient_color,
            probe_range: egi.probe_range.clamp(6.0, 64.0),
        };
        params.lens_distortion = if pp.lens_distortion_enabled {
            pp.lens_distortion.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.chroma_start_offset = pp.chroma_start_offset.clamp(0.0, 0.95);
        params.vignette_roundness = pp.vignette_roundness.clamp(0.05, 2.0);
        params.vignette_color = pp.vignette_color;
        params.grain_size = pp.grain_size.clamp(0.5, 4.0);
        params.dof_max_blur = pp.dof_max_blur.clamp(0.1, 3.0);
        params.flare_intensity = if pp.flare_enabled {
            pp.flare_intensity.clamp(0.0, 4.0)
        } else {
            0.0
        };
        params.flare_threshold = pp.flare_threshold.clamp(0.1, 8.0);
        params.vibrance = if pp.color_grading_enabled {
            pp.vibrance.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.grade_gamma = if pp.color_grading_enabled {
            pp.grade_gamma
        } else {
            [1.0, 1.0, 1.0]
        };
        params.grade_gain = if pp.color_grading_enabled {
            pp.grade_gain
        } else {
            [1.0, 1.0, 1.0]
        };
        params.grade_offset = if pp.color_grading_enabled {
            pp.grade_offset
        } else {
            [0.0, 0.0, 0.0]
        };
        params.grade_shadows = if pp.color_grading_enabled {
            pp.grade_shadows.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.grade_midtones = if pp.color_grading_enabled {
            pp.grade_midtones.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.grade_highlights = if pp.color_grading_enabled {
            pp.grade_highlights.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.aces_slope = pp.aces_slope.clamp(0.2, 2.0);
        params.aces_toe = pp.aces_toe.clamp(0.05, 1.5);
        params.aces_shoulder = pp.aces_shoulder.clamp(0.05, 1.5);
        params.aces_black_clip = pp.aces_black_clip.clamp(0.0, 0.5);
        params.aces_white_clip = pp.aces_white_clip.clamp(0.0, 0.5);

        params.render_scale = self.settings.render_scale.clamp(0.5, 1.5);
        params.focus_lerp_speed = self.settings.focus_lerp_speed.clamp(1.0, 30.0);
        params.camera_locked_to_selection = self.camera_locked_to_selection;
        params.show_grid = self.show_grid && !self.playtest_running && !self.game_mode_active;
        params.shading_mode = if self.wireframe { 1 } else { 0 };
        params.is_ortho = self.is_ortho;
        params.snap_enabled = self.snap_enabled;
        params.shadow_resolution = self.project_settings.shadow_resolution.clamp(256, 4096);
        params.soft_shadows = self.project_settings.soft_shadows;
        params.show_collider_wireframes =
            self.settings.show_collider_wireframes && !self.playtest_running && !self.game_mode_active;
        let mut synced_custom = self.custom_postfx.clone();
        for pass in &self.scene.post_process.custom_passes {
            let wgsl = if !pass.wgsl_code.trim().is_empty() {
                pass.wgsl_code.clone()
            } else if !pass.shader_path.trim().is_empty() {
                std::fs::read_to_string(&pass.shader_path).unwrap_or_default()
            } else {
                String::new()
            };
            synced_custom.push(CustomPostFxPassSpec {
                name: pass.name.clone(),
                wgsl,
                enabled: pass.enabled,
                params: pass.params,
            });
        }
        params.custom_postfx = synced_custom;
        params.texture_cache_budget_mb = self.project_settings.texture_cache_budget_mb.clamp(32, 2048);
        params.max_lights = self.project_settings.max_lights.clamp(4, 64);
        params.max_draw_distance = self.project_settings.max_draw_distance.max(0.0);
        params.global_lod_bias = self.project_settings.global_lod_bias.clamp(-2.0, 4.0);
        params.vsync_mailbox = self.settings.vsync_mailbox;

        let selected_is_env = self
            .selected_node_id
            .and_then(|id| self.scene.node_by_id(id))
            .is_some_and(|n| n.kind == NodeKind::Environment);

        params.gizmo_mode = if self.playtest_running || selected_is_env {
            0
        } else {
            self.gizmo_mode.as_u32()
        };
        params.selected_node_id = if self.playtest_running || selected_is_env {
            None
        } else {
            self.selected_node_id.map(|id| id as u64)
        };
        params.selected_origin = if self.playtest_running || selected_is_env {
            None
        } else {
            self.selected_node_id
                .and_then(|id| self.scene.node_by_id(id))
                .filter(|n| {
                    !matches!(
                        n.kind,
                        NodeKind::Environment | NodeKind::Script
                    )
                        && !n.kind.is_2d()
                })
                .map(|n| self.scene.world_transform(n.id).position)
        };
        params.gizmo_rotation_deg = if !self.playtest_running
            && self.gizmo_space_local
            && !selected_is_env
        {
            self.selected_node_id
                .and_then(|id| self.scene.node_by_id(id))
                .map(|n| self.scene.world_transform(n.id).rotation_deg)
                .unwrap_or([0.0, 0.0, 0.0])
        } else {
            [0.0, 0.0, 0.0]
        };
        params.selected_ids.clear();
        if !self.playtest_running && !selected_is_env {
            for id in self.scene.effective_selected_ids() {
                if self
                    .scene
                    .node_by_id(id)
                    .is_some_and(|n| n.kind != NodeKind::Environment)
                {
                    params.selected_ids.push(id as u64);
                }
            }
        }
        params.highlight_selected = self.settings.highlight_selected_outline
            && !self.playtest_running
            && !selected_is_env
            && !self.is_animator_active();
        params.selected_has_collider = self
            .selected_node_id
            .and_then(|id| self.scene.node_by_id(id))
            .is_some_and(|n| n.collider.enabled || n.is_character_body());

        params.playtest_foreground = self.is_playtest_foreground();
        params.scene_revision = self.scene_revision;
        params.active_camera_override = if self.playtest_running {
            self.active_camera_3d().map(|cam| {
                let wt = self.scene.world_transform(cam.id);
                let clear_color = if cam.camera.clear_color != [0.08, 0.10, 0.14] {
                    Some(cam.camera.clear_color)
                } else {
                    None
                };
                PlaytestCameraOverride {
                    position: wt.position,
                    rotation_deg: wt.rotation_deg,
                    fov_deg: cam.camera.fov_deg,
                    near_clip: cam.camera.near_clip,
                    far_clip: cam.camera.far_clip,
                    cull_mask: cam.camera.cull_mask,
                    orthographic: cam.camera.orthographic,
                    ortho_size: cam.camera.ortho_size,
                    clear_color,
                }
            })
        } else {
            None
        };

        params.objects.clear();
        params.lights.clear();
        params.reflection_probes.clear();
        params.fog_volumes.clear();
        params.volumetric_cloud_volumes.clear();
        params.decals.clear();
        params.collider_wireframes.clear();
        for node in &self.scene.nodes {
            if !self.scene.is_effectively_visible(node.id) {
                continue;
            }
            if node.kind == NodeKind::WaterVolume3D {
                let wt = self.scene.world_transform(node.id);
                let mesh_key = crate::water::water_mesh_key(node.id, &node.water_volume);
                let opacity = (1.0 - node.water_volume.clarity.clamp(0.0, 1.0) * 0.65).clamp(0.22, 0.95);
                params.objects.push(LiveSceneObject {
                    id: node.id as u64,
                    shape: bbe_renderer::PrimitiveShape::Cube,
                    position: wt.position,
                    rotation_deg: wt.rotation_deg,
                    scale: wt.scale,
                    world_matrix: Some(self.scene.world_matrix(node.id).to_cols_array_2d()),
                    base_color: [1.0, 1.0, 1.0],
                    metallic: 0.05,
                    roughness: 0.06,
                    emissive: [0.0, 0.0, 0.0],
                    mesh_path: Some(mesh_key),
                    opacity,
                    alpha_mode: 2,
                    alpha_cutoff: 0.5,
                    cull_mode: bbe_renderer::MaterialCullMode::Disabled,
                    double_sided: true,
                    cast_shadows: false,
                    receive_shadows: true,
                    transparency: 1.0 - opacity,
                    visibility_range_begin: node.geometry.visibility_range_begin.max(0.0),
                    visibility_range_end: node.geometry.visibility_range_end.max(0.0),
                    lod_bias: node.geometry.lod_bias.clamp(0.001, 128.0),
                    extra_cull_margin: node.geometry.extra_cull_margin.max(0.0),
                    render_layers: node.geometry.render_layers,
                    skeleton_id: None,
                    water_wave_height: node.water_volume.wave_height.clamp(0.0, 3.0).max(0.005),
                    water_phase: self.water_time_secs * node.water_volume.wave_speed.clamp(0.0, 10.0),
                    ..LiveSceneObject::default()
                });
            } else if node.kind == NodeKind::Spline3D {
                let wt = self.scene.world_transform(node.id);
                let mesh_key = crate::spline::spline_mesh_key(node.id, &node.spline);
                let is_ribbon = node.spline.profile == crate::model::SplineProfile::Ribbon;
                params.objects.push(LiveSceneObject {
                    id: node.id as u64,
                    shape: bbe_renderer::PrimitiveShape::Cube,
                    position: wt.position,
                    rotation_deg: wt.rotation_deg,
                    scale: wt.scale,
                    world_matrix: Some(self.scene.world_matrix(node.id).to_cols_array_2d()),
                    base_color: [1.0, 1.0, 1.0],
                    metallic: if node.spline.profile == crate::model::SplineProfile::Rail {
                        0.65
                    } else {
                        0.05
                    },
                    roughness: if node.spline.profile == crate::model::SplineProfile::Rail {
                        0.32
                    } else {
                        0.78
                    },
                    emissive: [0.0, 0.0, 0.0],
                    mesh_path: Some(mesh_key),
                    opacity: 1.0,
                    alpha_mode: 0,
                    alpha_cutoff: 0.5,
                    cull_mode: if is_ribbon {
                        bbe_renderer::MaterialCullMode::Disabled
                    } else {
                        bbe_renderer::MaterialCullMode::Back
                    },
                    double_sided: is_ribbon,
                    cast_shadows: node.spline.cast_shadows,
                    receive_shadows: true,
                    transparency: 0.0,
                    visibility_range_begin: node.geometry.visibility_range_begin.max(0.0),
                    visibility_range_end: node.geometry.visibility_range_end.max(0.0),
                    lod_bias: node.geometry.lod_bias.clamp(0.001, 128.0),
                    extra_cull_margin: node.geometry.extra_cull_margin.max(0.0),
                    render_layers: node.geometry.render_layers,
                    skeleton_id: None,
                    ..LiveSceneObject::default()
                });
            } else if let Some(shape) = node.kind.primitive_shape() {
                let wt = self.scene.world_transform(node.id);
                let eff_mat = node
                    .geometry
                    .material_override
                    .as_ref()
                    .unwrap_or(&node.material);
                let em = eff_mat.emissive.max(0.0);
                let c = eff_mat.base_color;
                let es = eff_mat.emission_strength.max(0.0);
                let ec = eff_mat.emission_color;
                let emissive = [
                    c[0] * em + ec[0] * es,
                    c[1] * em + ec[1] * es,
                    c[2] * em + ec[2] * es,
                ];
                let transparency = node.geometry.transparency.clamp(0.0, 1.0);
                let (eff_opacity, eff_alpha_mode) =
                    bbe_renderer::vulkan_live::effective_alpha_and_opacity(
                        eff_mat.opacity,
                        eff_mat.alpha_mode as u32,
                        transparency,
                    );
                params.objects.push(LiveSceneObject {
                    id: node.id as u64,
                    shape,
                    position: wt.position,
                    rotation_deg: wt.rotation_deg,
                    scale: wt.scale,
                    world_matrix: Some(
                        match node.mesh.skeleton_id {
                            Some(sid) => self.scene.world_matrix(sid),
                            None => self.scene.world_matrix(node.id),
                        }
                        .to_cols_array_2d(),
                    ),
                    base_color: c,
                    metallic: eff_mat.metallic,
                    roughness: eff_mat.roughness,
                    emissive,
                    mesh_path: node.mesh.mesh_path.clone(),
                    opacity: eff_opacity,
                    alpha_mode: eff_alpha_mode,
                    alpha_cutoff: eff_mat.alpha_cutoff.clamp(0.0, 1.0),
                    cull_mode: match eff_mat.cull_mode {
                        CullMode::Back if node.mesh.double_sided => {
                            bbe_renderer::MaterialCullMode::Disabled
                        }
                        CullMode::Back => bbe_renderer::MaterialCullMode::Back,
                        CullMode::Front => bbe_renderer::MaterialCullMode::Front,
                        CullMode::Disabled => bbe_renderer::MaterialCullMode::Disabled,
                    },
                    double_sided: eff_mat.cull_mode == CullMode::Disabled
                        || node.mesh.double_sided,
                    cast_shadows: node.mesh.cast_shadow,
                    receive_shadows: node.mesh.receive_shadows,
                    transparency,
                    visibility_range_begin: node.geometry.visibility_range_begin.max(0.0),
                    visibility_range_end: node.geometry.visibility_range_end.max(0.0),
                    lod_bias: node.geometry.lod_bias.clamp(0.001, 128.0),
                    extra_cull_margin: node.geometry.extra_cull_margin.max(0.0),
                    render_layers: node.geometry.render_layers,
                    skeleton_id: node.mesh.skeleton_id,
                    ..LiveSceneObject::default()
                });
            } else if matches!(
                node.kind,
                NodeKind::PointLight
                    | NodeKind::SpotLight
                    | NodeKind::PointLightLite
                    | NodeKind::SpotLightLite
            ) && node.light.enabled
            {
                let wt = self.scene.world_transform(node.id);
                let (direction, spot_angle_deg, inner_cone_cos) = if node.kind.is_spot_light() {
                    let outer_deg = node.light.spot_angle_deg.clamp(5.0, 85.0);
                    let inner_cos = (outer_deg * 0.75).to_radians().cos();
                    (spot_direction_from_euler_deg(wt.rotation_deg), outer_deg, inner_cos)
                } else {
                    ([0.0, -1.0, 0.0], 0.0, 0.0)
                };
                params.lights.push(LiveLight {
                    id: node.id as u64,
                    position: wt.position,
                    color: node.light.color,
                    intensity: node.light.intensity,
                    range: node.light.range,
                    direction,
                    spot_angle_deg,
                    inner_cone_cos,
                    is_lite: node.light.is_lite || node.kind.is_lite_light(),
                    cast_shadows: node.light.cast_shadows
                        && self.settings.shadow_enabled
                        && self.project_settings.shadows_enabled,
                    shadow_bias: node.light.shadow_bias,
                    shadow_range: node.light.shadow_distance.min(node.light.range),
                    shadow_resolution: node.light.shadow_resolution,
                    ..LiveLight::default()
                });
            } else if node.kind == NodeKind::AreaLight && node.light.enabled {
                let wt = self.scene.world_transform(node.id);
                let direction = spot_direction_from_euler_deg(wt.rotation_deg);
                let area_right = crate::model::rotate_vec_by_euler_deg(wt.rotation_deg, [1.0, 0.0, 0.0]);
                let area_shape: u8 = match node.area_light.shape {
                    crate::model::AreaLightShape::Rectangle => 1,
                    crate::model::AreaLightShape::Disk => 2,
                    crate::model::AreaLightShape::Tube => 3,
                };
                let area_w = (node.area_light.width.abs() * wt.scale[0].abs()).max(0.1);
                let area_h = (node.area_light.height.abs() * wt.scale[2].abs()).max(0.05);
                params.lights.push(LiveLight {
                    id: node.id as u64,
                    position: wt.position,
                    color: node.light.color,
                    intensity: node.light.intensity.max(0.0),
                    range: node.light.range.max(0.5),
                    direction,
                    spot_angle_deg: 0.0,
                    inner_cone_cos: 0.0,
                    is_lite: false,
                    cast_shadows: node.light.cast_shadows
                        && self.settings.shadow_enabled
                        && self.project_settings.shadows_enabled,
                    shadow_bias: node.light.shadow_bias,
                    shadow_range: node.light.shadow_distance.min(node.light.range),
                    shadow_resolution: node.light.shadow_resolution,
                    area_shape,
                    area_width: area_w,
                    area_height: area_h,
                    area_two_sided: node.area_light.two_sided,
                    area_specular_scale: node.area_light.specular_scale.clamp(0.0, 3.98),
                    area_right,
                });
                if node.visible && node.area_light.show_fixture {
                    let glow = node.light.intensity.clamp(0.4, 4.0) * 1.4;
                    let (shape, scale, rot) = match node.area_light.shape {
                        crate::model::AreaLightShape::Rectangle => (
                            bbe_renderer::PrimitiveShape::Cube,
                            [area_w, 0.06, area_h],
                            wt.rotation_deg,
                        ),
                        crate::model::AreaLightShape::Disk => (
                            bbe_renderer::PrimitiveShape::Cylinder,
                            [area_w, 0.06, area_w],
                            wt.rotation_deg,
                        ),
                        crate::model::AreaLightShape::Tube => (
                            bbe_renderer::PrimitiveShape::Capsule,
                            [area_h.clamp(0.08, 0.6), area_w.max(0.25), area_h.clamp(0.08, 0.6)],
                            [wt.rotation_deg[0], wt.rotation_deg[1], wt.rotation_deg[2] + 90.0],
                        ),
                    };
                    params.objects.push(LiveSceneObject {
                        id: node.id as u64,
                        shape,
                        position: wt.position,
                        rotation_deg: rot,
                        scale,
                        base_color: node.light.color,
                        metallic: 0.0,
                        roughness: 0.2,
                        emissive: [
                            node.light.color[0] * glow,
                            node.light.color[1] * glow,
                            node.light.color[2] * glow,
                        ],
                        cast_shadows: false,
                        receive_shadows: false,
                        ..LiveSceneObject::default()
                    });
                }
            } else if node.kind == NodeKind::ReflectionProbe && node.visible {
                let wt = self.scene.world_transform(node.id);
                let bs = [
                    (node.reflection_probe.box_size[0].abs() * wt.scale[0].abs()).max(0.5),
                    (node.reflection_probe.box_size[1].abs() * wt.scale[1].abs()).max(0.5),
                    (node.reflection_probe.box_size[2].abs() * wt.scale[2].abs()).max(0.5),
                ];
                params.reflection_probes.push(LiveReflectionProbe {
                    id: node.id as u64,
                    position: wt.position,
                    box_size: bs,
                    intensity: node.reflection_probe.intensity.clamp(0.0, 8.0),
                    box_projection: node.reflection_probe.box_projection,
                    interior: node.reflection_probe.interior,
                    blend_distance: node.reflection_probe.blend_distance.max(0.05),
                    sky_color: node.reflection_probe.sky_tint,
                    ground_color: node.reflection_probe.ground_tint,
                });
                if !self.playtest_running && node.reflection_probe.show_preview {
                    params.objects.push(LiveSceneObject {
                        id: node.id as u64,
                        shape: bbe_renderer::PrimitiveShape::Sphere,
                        position: wt.position,
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: [0.65, 0.65, 0.65],
                        base_color: [0.96, 0.96, 0.98],
                        metallic: 1.0,
                        roughness: 0.03,
                        cast_shadows: false,
                        receive_shadows: false,
                        ..LiveSceneObject::default()
                    });
                }
                let probe_selected = self.selected_node_id == Some(node.id)
                    || self.scene.selected_ids.contains(&node.id);
                if !self.playtest_running && !self.game_mode_active && (params.show_collider_wireframes || probe_selected) {
                    params.collider_wireframes.push(DebugWireframeCollider {
                        position: wt.position,
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: bs,
                        shape: 0,
                        color: [0.35, 0.85, 1.0, 0.85],
                        custom_edges: None,
                    });
                }
            } else if node.kind == NodeKind::NavigationRegion3D && node.visible {
                let wt = self.scene.world_transform(node.id);
                if !self.playtest_running && node.navigation_region.show_overlay {
                    let mesh_key = crate::navmesh_ui::navmesh_overlay_key(
                        node.id,
                        &node.navigation_region,
                        wt.position,
                    );
                    params.objects.push(LiveSceneObject {
                        id: node.id as u64,
                        shape: bbe_renderer::PrimitiveShape::Cube,
                        position: wt.position,
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: [1.0, 1.0, 1.0],
                        world_matrix: Some(
                            glam::Mat4::from_translation(glam::Vec3::from_array(wt.position))
                                .to_cols_array_2d(),
                        ),
                        base_color: [0.18, 0.86, 0.96],
                        metallic: 0.0,
                        roughness: 0.9,
                        emissive: [0.06, 0.28, 0.34],
                        mesh_path: Some(mesh_key),
                        opacity: 0.34,
                        alpha_mode: 2,
                        alpha_cutoff: 0.5,
                        cull_mode: bbe_renderer::MaterialCullMode::Disabled,
                        double_sided: true,
                        cast_shadows: false,
                        receive_shadows: false,
                        transparency: 0.66,
                        render_layers: node.geometry.render_layers,
                        skeleton_id: None,
                        ..LiveSceneObject::default()
                    });
                }
                let nav_selected = self.selected_node_id == Some(node.id)
                    || self.scene.selected_ids.contains(&node.id);
                if !self.playtest_running && !self.game_mode_active && (params.show_collider_wireframes || nav_selected) {
                    let b = node.navigation_region.bounds_size;
                    params.collider_wireframes.push(DebugWireframeCollider {
                        position: wt.position,
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: [b[0].abs().max(1.0), b[1].abs().max(1.0), b[2].abs().max(1.0)],
                        shape: 0,
                        color: [0.22, 0.90, 0.96, 0.82],
                        custom_edges: None,
                    });
                }
            } else if node.kind == NodeKind::FogVolume3D && node.visible {
                let wt = self.scene.world_transform(node.id);
                let ex = [
                    (node.fog_volume.extents[0].abs() * wt.scale[0].abs()).max(0.25),
                    (node.fog_volume.extents[1].abs() * wt.scale[1].abs()).max(0.25),
                    (node.fog_volume.extents[2].abs() * wt.scale[2].abs()).max(0.25),
                ];
                params.fog_volumes.push(LiveFogVolume {
                    id: node.id as u64,
                    position: wt.position,
                    extents: ex,
                    density: node.fog_volume.density.clamp(0.0, 5.0),
                    albedo: node.fog_volume.albedo,
                    emission: node.fog_volume.emission,
                    edge_fade: node.fog_volume.edge_fade.clamp(0.02, 1.0),
                });
                let fv_selected = self.selected_node_id == Some(node.id)
                    || self.scene.selected_ids.contains(&node.id);
                if !self.playtest_running && !self.game_mode_active && (params.show_collider_wireframes || fv_selected) {
                    params.collider_wireframes.push(DebugWireframeCollider {
                        position: wt.position,
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: [ex[0] * 2.0, ex[1] * 2.0, ex[2] * 2.0],
                        shape: 0,
                        color: [0.75, 0.90, 1.0, 0.75],
                        custom_edges: None,
                    });
                }
            } else if node.kind == NodeKind::VolumetricCloud3D && node.visible {
                let wt = self.scene.world_transform(node.id);
                let ex = [
                    (node.volumetric_cloud.extents[0].abs() * wt.scale[0].abs()).max(0.25),
                    (node.volumetric_cloud.extents[1].abs() * wt.scale[1].abs()).max(0.25),
                    (node.volumetric_cloud.extents[2].abs() * wt.scale[2].abs()).max(0.25),
                ];
                params.volumetric_cloud_volumes.push(LiveVolumetricCloudVolume {
                    id: node.id as u64,
                    position: wt.position,
                    extents: ex,
                    shape: node.volumetric_cloud.shape,
                    density: node.volumetric_cloud.density.clamp(0.0, 6.0),
                    coverage: node.volumetric_cloud.coverage.clamp(0.05, 0.98),
                    scale: node.volumetric_cloud.scale.clamp(0.02, 2.0),
                    edge_softness: node.volumetric_cloud.edge_softness.clamp(0.05, 0.95),
                    swirl_speed: node.volumetric_cloud.swirl_speed.clamp(0.0, 10.0),
                    swirl_phase: 0.0,
                    form_progress: 1.0,
                    object_interaction: node.volumetric_cloud.object_interaction.clamp(0.0, 2.0),
                    color: node.volumetric_cloud.color,
                });
                let vc_selected = self.selected_node_id == Some(node.id)
                    || self.scene.selected_ids.contains(&node.id);
                if !self.playtest_running && !self.game_mode_active && (params.show_collider_wireframes || vc_selected) {
                    params.collider_wireframes.push(DebugWireframeCollider {
                        position: wt.position,
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: [ex[0] * 2.0, ex[1] * 2.0, ex[2] * 2.0],
                        shape: if node.volumetric_cloud.shape == 0 { 1 } else { 0 },
                        color: [0.82, 0.90, 1.0, 0.65],
                        custom_edges: None,
                    });
                }
            } else if node.kind == NodeKind::Decal && node.visible {
                let wt = self.scene.world_transform(node.id);
                let sz = [
                    (node.decal.size[0].abs() * wt.scale[0].abs()).max(0.1),
                    (node.decal.size[1].abs() * wt.scale[1].abs()).max(0.1),
                    (node.decal.size[2].abs() * wt.scale[2].abs()).max(0.1),
                ];
                let right = crate::model::rotate_vec_by_euler_deg(wt.rotation_deg, [1.0, 0.0, 0.0]);
                let up = crate::model::rotate_vec_by_euler_deg(wt.rotation_deg, [0.0, 1.0, 0.0]);
                let forward = crate::model::rotate_vec_by_euler_deg(wt.rotation_deg, [0.0, 0.0, 1.0]);
                params.decals.push(LiveDecal {
                    id: node.id as u64,
                    position: wt.position,
                    right,
                    up,
                    forward,
                    size: sz,
                    color: node.decal.color,
                    opacity: node.decal.opacity.clamp(0.0, 1.0),
                    fade_angle_deg: node.decal.fade_angle_deg.clamp(1.0, 89.0),
                    pattern: node.decal.pattern.code(),
                });
                let dc_selected = self.selected_node_id == Some(node.id)
                    || self.scene.selected_ids.contains(&node.id);
                if !self.playtest_running && !self.game_mode_active && (params.show_collider_wireframes || dc_selected) {
                    params.collider_wireframes.push(DebugWireframeCollider {
                        position: wt.position,
                        rotation_deg: wt.rotation_deg,
                        scale: sz,
                        shape: 0,
                        color: [1.0, 0.78, 0.25, 0.85],
                        custom_edges: None,
                    });
                }
            } else if node.kind == NodeKind::Camera && !self.playtest_running && !self.game_mode_active && self.scene.is_effectively_visible(node.id) {
                let wt = self.scene.world_transform(node.id);
                let cam_selected = self.selected_node_id == Some(node.id)
                    || self.scene.selected_ids.contains(&node.id);
                let aspect = 16.0_f32 / 9.0_f32;
                let zn = -(0.07 + node.camera.near_clip.clamp(0.01, 2.0) * 0.08);
                let far_log = (node.camera.far_clip.clamp(5.0, 1000.0).log10() - 0.7).clamp(0.0, 2.3) / 2.3;
                let zf = -(0.48 + far_log * 0.58) * if cam_selected { 1.08 } else { 0.92 };
                let (nhw, nhh, fhw, fhh) = if node.camera.orthographic {
                    let h = (node.camera.ortho_size.clamp(0.5, 50.0) * 0.055).clamp(0.10, 1.10);
                    let w = h * aspect;
                    (w, h, w, h)
                } else {
                    let half_tan = (node.camera.fov_deg.clamp(15.0, 140.0).to_radians() * 0.5).tan();
                    let nhh = (-zn) * half_tan;
                    let nhw = nhh * aspect;
                    let fhh = (-zf) * half_tan;
                    let fhw = fhh * aspect;
                    (nhw, nhh, fhw, fhh)
                };
                let n0 = [-nhw, -nhh, zn];
                let n1 = [nhw, -nhh, zn];
                let n2 = [nhw, nhh, zn];
                let n3 = [-nhw, nhh, zn];
                let f0 = [-fhw, -fhh, zf];
                let f1 = [fhw, -fhh, zf];
                let f2 = [fhw, fhh, zf];
                let f3 = [-fhw, fhh, zf];
                let up_gap = (fhh * 0.08).clamp(0.02, 0.06);
                let up_h = (fhh * 0.28).clamp(0.05, 0.18);
                let up_l = [-fhw * 0.32, fhh + up_gap, zf];
                let up_r = [fhw * 0.32, fhh + up_gap, zf];
                let up_t = [0.0, fhh + up_gap + up_h, zf];
                let arrow_z = zf - 0.28;
                let arrow_base = zf - 0.12;
                let arrow_w = 0.055;
                let edges = std::sync::Arc::new(vec![
                    ([0.0, 0.0, 0.0], n0),
                    ([0.0, 0.0, 0.0], n1),
                    ([0.0, 0.0, 0.0], n2),
                    ([0.0, 0.0, 0.0], n3),
                    (n0, n1),
                    (n1, n2),
                    (n2, n3),
                    (n3, n0),
                    (f0, f1),
                    (f1, f2),
                    (f2, f3),
                    (f3, f0),
                    (n0, f0),
                    (n1, f1),
                    (n2, f2),
                    (n3, f3),
                    (up_l, up_r),
                    (up_r, up_t),
                    (up_t, up_l),
                    ([0.0, 0.0, 0.0], [0.0, 0.0, arrow_z]),
                    ([0.0, 0.0, arrow_z], [arrow_w, 0.0, arrow_base]),
                    ([0.0, 0.0, arrow_z], [-arrow_w, 0.0, arrow_base]),
                    ([0.0, 0.0, arrow_z], [0.0, arrow_w, arrow_base]),
                    ([0.0, 0.0, arrow_z], [0.0, -arrow_w, arrow_base]),
                ]);
                let col = if cam_selected {
                    [0.35, 0.92, 1.0, 0.98]
                } else if node.camera.is_active {
                    [0.25, 0.78, 0.92, 0.75]
                } else {
                    [0.55, 0.65, 0.78, 0.48]
                };
                params.collider_wireframes.push(DebugWireframeCollider {
                    position: wt.position,
                    rotation_deg: wt.rotation_deg,
                    scale: [1.0, 1.0, 1.0],
                    shape: 5,
                    color: col,
                    custom_edges: Some(edges),
                });
            }

            if !self.playtest_running {
                let is_sel = self.selected_node_id == Some(node.id)
                    || self.scene.selected_ids.contains(&node.id);
                let alpha = if is_sel { 0.96 } else { 0.62 };
                let icon_spec: Option<([f32; 4], std::sync::Arc<Vec<([f32; 3], [f32; 3])>>)> = match node.kind {
                    NodeKind::SunLight | NodeKind::DirectionalLight => {
                        static SUN_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = SUN_ICON.get_or_init(|| {
                            let mut v = Vec::new();
                            let r = 0.24_f32;
                            for i in 0..8 {
                                let a0 = (i as f32) * std::f32::consts::TAU / 8.0;
                                let a1 = ((i + 1) as f32) * std::f32::consts::TAU / 8.0;
                                v.push(([a0.cos() * r, a0.sin() * r, 0.0], [a1.cos() * r, a1.sin() * r, 0.0]));
                                v.push(([a0.cos() * (r + 0.08), a0.sin() * (r + 0.08), 0.0], [a0.cos() * (r + 0.20), a0.sin() * (r + 0.20), 0.0]));
                            }
                            v.push(([0.0, 0.0, 0.0], [0.0, -0.75, 0.0]));
                            v.push(([0.0, -0.75, 0.0], [0.08, -0.60, 0.0]));
                            v.push(([0.0, -0.75, 0.0], [-0.08, -0.60, 0.0]));
                            std::sync::Arc::new(v)
                        });
                        Some(([1.0, 0.86, 0.35, alpha], std::sync::Arc::clone(e)))
                    }
                    NodeKind::PointLight | NodeKind::PointLightLite => {
                        static POINT_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = POINT_ICON.get_or_init(|| {
                            let r = 0.22_f32;
                            let top = [0.0, r, 0.0];
                            let bot = [0.0, -r, 0.0];
                            let p0 = [r, 0.0, 0.0];
                            let p1 = [0.0, 0.0, r];
                            let p2 = [-r, 0.0, 0.0];
                            let p3 = [0.0, 0.0, -r];
                            std::sync::Arc::new(vec![
                                (top, p0), (top, p1), (top, p2), (top, p3),
                                (bot, p0), (bot, p1), (bot, p2), (bot, p3),
                                (p0, p1), (p1, p2), (p2, p3), (p3, p0),
                            ])
                        });
                        Some(([1.0, 0.88, 0.45, alpha], std::sync::Arc::clone(e)))
                    }
                    NodeKind::SpotLight | NodeKind::SpotLightLite => {
                        let half_rad = (node.light.spot_angle_deg.clamp(1.0, 170.0) * 0.5).to_radians();
                        let tan_half = half_rad.tan();
                        let mut v = Vec::with_capacity(if is_sel || params.show_collider_wireframes { 72 } else { 16 });
                        // Compact emitter icon always reflects actual spot_angle_deg.
                        let icon_len = 0.62_f32;
                        let icon_r = (icon_len * tan_half).clamp(0.05, 1.25);
                        for i in 0..8 {
                            let a0 = (i as f32) * std::f32::consts::TAU / 8.0;
                            let a1 = ((i + 1) as f32) * std::f32::consts::TAU / 8.0;
                            let q0 = [a0.cos() * icon_r, -icon_len, a0.sin() * icon_r];
                            let q1 = [a1.cos() * icon_r, -icon_len, a1.sin() * icon_r];
                            v.push((q0, q1));
                            if i % 2 == 0 {
                                v.push(([0.0, 0.0, 0.0], q0));
                            }
                        }
                        if is_sel || params.show_collider_wireframes {
                            let range = node.light.range.clamp(0.25, 250.0);
                            let far_r = (range * tan_half).min(range * 6.0);
                            let mid_y = -range * 0.5;
                            let mid_r = far_r * 0.5;
                            let segs = 16usize;
                            for i in 0..segs {
                                let a0 = (i as f32) * std::f32::consts::TAU / (segs as f32);
                                let a1 = ((i + 1) as f32) * std::f32::consts::TAU / (segs as f32);
                                let f0 = [a0.cos() * far_r, -range, a0.sin() * far_r];
                                let f1 = [a1.cos() * far_r, -range, a1.sin() * far_r];
                                v.push((f0, f1));
                                let m0 = [a0.cos() * mid_r, mid_y, a0.sin() * mid_r];
                                let m1 = [a1.cos() * mid_r, mid_y, a1.sin() * mid_r];
                                v.push((m0, m1));
                                if i % 2 == 0 {
                                    v.push(([0.0, 0.0, 0.0], f0));
                                }
                            }
                        }
                        Some(([1.0, 0.80, 0.35, alpha], std::sync::Arc::new(v)))
                    }
                    NodeKind::AreaLight => {
                        let wt_a = self.scene.world_transform(node.id);
                        let hw = ((node.area_light.width.abs() * wt_a.scale[0].abs()).max(0.1)) * 0.5;
                        let hh = ((node.area_light.height.abs() * wt_a.scale[2].abs()).max(0.1)) * 0.5;
                        let mut v = Vec::with_capacity(48);
                        match node.area_light.shape {
                            crate::model::AreaLightShape::Disk => {
                                let segs = 16usize;
                                for i in 0..segs {
                                    let a0 = (i as f32) * std::f32::consts::TAU / (segs as f32);
                                    let a1 = ((i + 1) as f32) * std::f32::consts::TAU / (segs as f32);
                                    v.push(([a0.cos() * hw, 0.0, a0.sin() * hh], [a1.cos() * hw, 0.0, a1.sin() * hh]));
                                }
                            }
                            crate::model::AreaLightShape::Tube => {
                                let rad = hh.min(hw).max(0.05);
                                let half_len = (hw - rad).max(0.0);
                                v.push(([-half_len, 0.0, -rad], [half_len, 0.0, -rad]));
                                v.push(([-half_len, 0.0, rad], [half_len, 0.0, rad]));
                                let segs = 8usize;
                                for i in 0..segs {
                                    let a0 = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / (segs as f32);
                                    let a1 = -std::f32::consts::FRAC_PI_2 + ((i + 1) as f32) * std::f32::consts::PI / (segs as f32);
                                    v.push(([half_len + a0.cos() * rad, 0.0, a0.sin() * rad], [half_len + a1.cos() * rad, 0.0, a1.sin() * rad]));
                                    v.push(([-half_len - a0.cos() * rad, 0.0, a0.sin() * rad], [-half_len - a1.cos() * rad, 0.0, a1.sin() * rad]));
                                }
                            }
                            crate::model::AreaLightShape::Rectangle => {
                                v.push(([-hw, 0.0, -hh], [hw, 0.0, -hh]));
                                v.push(([hw, 0.0, -hh], [hw, 0.0, hh]));
                                v.push(([hw, 0.0, hh], [-hw, 0.0, hh]));
                                v.push(([-hw, 0.0, hh], [-hw, 0.0, -hh]));
                            }
                        }
                        let arrow_len = (hw.max(hh) * 0.65).clamp(0.45, 1.5);
                        v.push(([0.0, 0.0, 0.0], [0.0, -arrow_len, 0.0]));
                        v.push(([0.0, -arrow_len, 0.0], [arrow_len * 0.14, -arrow_len * 0.78, 0.0]));
                        v.push(([0.0, -arrow_len, 0.0], [-arrow_len * 0.14, -arrow_len * 0.78, 0.0]));
                        if is_sel || params.show_collider_wireframes {
                            let range = node.light.range.clamp(0.25, 250.0);
                            let y_far = -range;
                            v.push(([-hw, y_far, -hh], [hw, y_far, -hh]));
                            v.push(([hw, y_far, -hh], [hw, y_far, hh]));
                            v.push(([hw, y_far, hh], [-hw, y_far, hh]));
                            v.push(([-hw, y_far, hh], [-hw, y_far, -hh]));
                            v.push(([-hw, 0.0, -hh], [-hw, y_far, -hh]));
                            v.push(([hw, 0.0, -hh], [hw, y_far, -hh]));
                            v.push(([hw, 0.0, hh], [hw, y_far, hh]));
                            v.push(([-hw, 0.0, hh], [-hw, y_far, hh]));
                        }
                        Some(([1.0, 0.90, 0.55, alpha], std::sync::Arc::new(v)))
                    }
                    NodeKind::WindZone3D => {
                        static WIND_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = WIND_ICON.get_or_init(|| {
                            let mut v = Vec::new();
                            for &y in &[-0.18_f32, 0.0, 0.18] {
                                v.push(([-0.36, y, 0.0], [0.36, y, 0.0]));
                                v.push(([0.36, y, 0.0], [0.22, y + 0.07, 0.0]));
                                v.push(([0.36, y, 0.0], [0.22, y - 0.07, 0.0]));
                            }
                            std::sync::Arc::new(v)
                        });
                        Some(([0.45, 0.88, 1.0, alpha], std::sync::Arc::clone(e)))
                    }
                    NodeKind::AudioSource | NodeKind::AudioListener3D => {
                        static AUDIO_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = AUDIO_ICON.get_or_init(|| {
                            std::sync::Arc::new(vec![
                                ([-0.18, -0.10, 0.0], [-0.04, -0.10, 0.0]),
                                ([-0.04, -0.10, 0.0], [0.12, -0.22, 0.0]),
                                ([0.12, -0.22, 0.0], [0.12, 0.22, 0.0]),
                                ([0.12, 0.22, 0.0], [-0.04, 0.10, 0.0]),
                                ([-0.04, 0.10, 0.0], [-0.18, 0.10, 0.0]),
                                ([-0.18, 0.10, 0.0], [-0.18, -0.10, 0.0]),
                                ([0.22, -0.12, 0.0], [0.28, 0.0, 0.0]),
                                ([0.28, 0.0, 0.0], [0.22, 0.12, 0.0]),
                            ])
                        });
                        Some(([0.55, 0.92, 0.65, alpha], std::sync::Arc::clone(e)))
                    }
                    NodeKind::ParticleEmitter => {
                        static PARTICLE_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = PARTICLE_ICON.get_or_init(|| {
                            let r = 0.20_f32;
                            std::sync::Arc::new(vec![
                                ([-r, 0.0, 0.0], [0.0, r, 0.0]),
                                ([0.0, r, 0.0], [r, 0.0, 0.0]),
                                ([r, 0.0, 0.0], [0.0, -r, 0.0]),
                                ([0.0, -r, 0.0], [-r, 0.0, 0.0]),
                                ([0.0, r + 0.06, 0.0], [0.0, r + 0.22, 0.0]),
                                ([0.12, r + 0.04, 0.0], [0.22, r + 0.16, 0.0]),
                                ([-0.12, r + 0.04, 0.0], [-0.22, r + 0.16, 0.0]),
                            ])
                        });
                        Some(([1.0, 0.65, 0.35, alpha], std::sync::Arc::clone(e)))
                    }
                    NodeKind::VolumetricCloud3D => {
                        static CLOUD_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = CLOUD_ICON.get_or_init(|| {
                            let mut v = Vec::new();
                            let r = 0.24_f32;
                            for i in 0..8 {
                                let a0 = (i as f32) * std::f32::consts::TAU / 8.0;
                                let a1 = ((i + 1) as f32) * std::f32::consts::TAU / 8.0;
                                v.push(([a0.cos() * r, a0.sin() * r * 0.65, 0.0], [a1.cos() * r, a1.sin() * r * 0.65, 0.0]));
                                v.push(([0.0, a0.sin() * r * 0.65, a0.cos() * r], [0.0, a1.sin() * r * 0.65, a1.cos() * r]));
                            }
                            std::sync::Arc::new(v)
                        });
                        Some(([0.78, 0.86, 0.96, alpha * 0.8], std::sync::Arc::clone(e)))
                    }
                    NodeKind::SpawnPoint => {
                        static SPAWN_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = SPAWN_ICON.get_or_init(|| {
                            std::sync::Arc::new(vec![
                                ([0.0, 0.0, 0.0], [0.0, 0.72, 0.0]),
                                ([0.0, 0.72, 0.0], [0.0, 0.50, -0.34]),
                                ([0.0, 0.50, -0.34], [0.0, 0.36, 0.0]),
                                ([-0.22, 0.0, 0.0], [0.22, 0.0, 0.0]),
                                ([0.0, 0.0, -0.22], [0.0, 0.0, 0.22]),
                            ])
                        });
                        Some(([0.35, 0.95, 0.55, alpha], std::sync::Arc::clone(e)))
                    }
                    NodeKind::TriggerZone => {
                        static TRIG_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = TRIG_ICON.get_or_init(|| {
                            let r = 0.22_f32;
                            std::sync::Arc::new(vec![
                                ([-r, 0.0, 0.0], [0.0, r, 0.0]),
                                ([0.0, r, 0.0], [r, 0.0, 0.0]),
                                ([r, 0.0, 0.0], [0.0, -r, 0.0]),
                                ([0.0, -r, 0.0], [-r, 0.0, 0.0]),
                                ([0.0, 0.0, -r], [0.0, r, 0.0]),
                                ([0.0, r, 0.0], [0.0, 0.0, r]),
                                ([0.0, 0.0, r], [0.0, -r, 0.0]),
                                ([0.0, -r, 0.0], [0.0, 0.0, -r]),
                            ])
                        });
                        Some(([0.98, 0.55, 0.28, alpha], std::sync::Arc::clone(e)))
                    }
                    NodeKind::ReflectionProbe if !node.reflection_probe.show_preview => {
                        static PROBE_ICON: std::sync::OnceLock<std::sync::Arc<Vec<([f32; 3], [f32; 3])>>> = std::sync::OnceLock::new();
                        let e = PROBE_ICON.get_or_init(|| {
                            let mut v = Vec::new();
                            let r = 0.22_f32;
                            for i in 0..8 {
                                let a0 = (i as f32) * std::f32::consts::TAU / 8.0;
                                let a1 = ((i + 1) as f32) * std::f32::consts::TAU / 8.0;
                                v.push(([a0.cos() * r, 0.0, a0.sin() * r], [a1.cos() * r, 0.0, a1.sin() * r]));
                                v.push(([a0.cos() * r, a0.sin() * r, 0.0], [a1.cos() * r, a1.sin() * r, 0.0]));
                            }
                            std::sync::Arc::new(v)
                        });
                        Some(([0.62, 0.82, 1.0, alpha], std::sync::Arc::clone(e)))
                    }
                    _ => None,
                };
                if let Some((col, edges)) = icon_spec {
                    let wt = self.scene.world_transform(node.id);
                    params.collider_wireframes.push(DebugWireframeCollider {
                        position: wt.position,
                        rotation_deg: wt.rotation_deg,
                        scale: [1.0, 1.0, 1.0],
                        shape: 5,
                        color: col,
                        custom_edges: Some(edges),
                    });
                    if is_sel || params.show_collider_wireframes {
                        match node.kind {
                            NodeKind::PointLight | NodeKind::PointLightLite => {
                                let range = node.light.range.clamp(0.25, 250.0);
                                let d = range * 2.0;
                                params.collider_wireframes.push(DebugWireframeCollider {
                                    position: wt.position,
                                    rotation_deg: [0.0, 0.0, 0.0],
                                    scale: [d, d, d],
                                    shape: 1,
                                    color: [1.0, 0.88, 0.45, if is_sel { 0.55 } else { 0.25 }],
                                    custom_edges: None,
                                });
                                if node.light.cast_shadows {
                                    let sh_d = node.light.shadow_distance.clamp(0.25, range);
                                    if sh_d < range - 0.05 {
                                        let sd = sh_d * 2.0;
                                        params.collider_wireframes.push(DebugWireframeCollider {
                                            position: wt.position,
                                            rotation_deg: [0.0, 0.0, 0.0],
                                            scale: [sd, sd, sd],
                                            shape: 1,
                                            color: [1.0, 0.58, 0.24, if is_sel { 0.48 } else { 0.22 }],
                                            custom_edges: None,
                                        });
                                    }
                                }
                            }
                            NodeKind::SpotLight | NodeKind::SpotLightLite => {
                                if node.light.cast_shadows {
                                    let range = node.light.range.clamp(0.25, 250.0);
                                    let sh_d = node.light.shadow_distance.clamp(0.25, range);
                                    if sh_d < range - 0.05 {
                                        let half_rad = (node.light.spot_angle_deg.clamp(1.0, 170.0) * 0.5).to_radians();
                                        let sh_r = (sh_d * half_rad.tan()).min(sh_d * 6.0);
                                        let mut sv = Vec::with_capacity(16);
                                        for i in 0..16 {
                                            let a0 = (i as f32) * std::f32::consts::TAU / 16.0;
                                            let a1 = ((i + 1) as f32) * std::f32::consts::TAU / 16.0;
                                            sv.push(([a0.cos() * sh_r, -sh_d, a0.sin() * sh_r], [a1.cos() * sh_r, -sh_d, a1.sin() * sh_r]));
                                        }
                                        params.collider_wireframes.push(DebugWireframeCollider {
                                            position: wt.position,
                                            rotation_deg: wt.rotation_deg,
                                            scale: [1.0, 1.0, 1.0],
                                            shape: 5,
                                            color: [1.0, 0.55, 0.22, if is_sel { 0.72 } else { 0.35 }],
                                            custom_edges: Some(std::sync::Arc::new(sv)),
                                        });
                                    }
                                }
                            }
                            NodeKind::AudioSource if node.audio.spatial => {
                                let max_d = node.audio.max_distance.clamp(0.25, 500.0);
                                let d_max = max_d * 2.0;
                                params.collider_wireframes.push(DebugWireframeCollider {
                                    position: wt.position,
                                    rotation_deg: [0.0, 0.0, 0.0],
                                    scale: [d_max, d_max, d_max],
                                    shape: 1,
                                    color: [0.45, 0.90, 0.58, if is_sel { 0.48 } else { 0.22 }],
                                    custom_edges: None,
                                });
                                let min_d = node.audio.min_distance.clamp(0.1, max_d);
                                if min_d < max_d - 0.05 {
                                    let d_min = min_d * 2.0;
                                    params.collider_wireframes.push(DebugWireframeCollider {
                                        position: wt.position,
                                        rotation_deg: [0.0, 0.0, 0.0],
                                        scale: [d_min, d_min, d_min],
                                        shape: 1,
                                        color: [0.65, 1.0, 0.72, if is_sel { 0.72 } else { 0.35 }],
                                        custom_edges: None,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }

            let cb_selected = self.selected_node_id == Some(node.id)
                || self.scene.selected_ids.contains(&node.id);
            if !self.playtest_running
                && node.is_character_body()
                && (params.show_collider_wireframes || cb_selected)
            {
                let wt = self.scene.world_transform(node.id);
                let (shape_code, scale) = match node.character_body.collider_shape {
                    crate::model::CharacterColliderShape::Sphere => {
                        let d = (node.character_body.capsule_radius * 2.0).max(0.05);
                        (1u32, [wt.scale[0] * d, wt.scale[1] * d, wt.scale[2] * d])
                    }
                    crate::model::CharacterColliderShape::Capsule => {
                        let d = (node.character_body.capsule_radius * 2.0).max(0.05);
                        let h = node.character_body.capsule_height.max(0.05);
                        (2u32, [wt.scale[0] * d, wt.scale[1] * h, wt.scale[2] * d])
                    }
                    crate::model::CharacterColliderShape::Cylinder => {
                        let d = (node.character_body.capsule_radius * 2.0).max(0.05);
                        let h = node.character_body.capsule_height.max(0.05);
                        (3u32, [wt.scale[0] * d, wt.scale[1] * h, wt.scale[2] * d])
                    }
                };
                let rot_offset = crate::model::rotate_vec_by_euler_deg(
                    wt.rotation_deg,
                    node.character_body.collider_offset,
                );
                let pos = [
                    wt.position[0] + rot_offset[0],
                    wt.position[1] + rot_offset[1],
                    wt.position[2] + rot_offset[2],
                ];
                params.collider_wireframes.push(DebugWireframeCollider {
                    position: pos,
                    rotation_deg: wt.rotation_deg,
                    scale,
                    shape: shape_code,
                    color: [1.0, 0.88, 0.14, 0.96],
                    custom_edges: None,
                });
            } else if params.show_collider_wireframes
                && ((node.collider.enabled && node.collider.shape != ColliderShapeKind::None)
                    || node.kind == NodeKind::TriggerZone)
            {
                let wt = self.scene.world_transform(node.id);
                let shape_code = if node.kind == NodeKind::TriggerZone {
                    0
                } else {
                    match node.collider.shape {
                        ColliderShapeKind::Sphere => 1,
                        ColliderShapeKind::Capsule => 2,
                        ColliderShapeKind::Cylinder => 3,
                        ColliderShapeKind::Model => 4,
                        _ => 0,
                    }
                };
                let scale = if node.kind == NodeKind::TriggerZone {
                    [
                        wt.scale[0] * (node.trigger.half_extents[0] * 2.0).max(0.05),
                        wt.scale[1] * (node.trigger.half_extents[1] * 2.0).max(0.05),
                        wt.scale[2] * (node.trigger.half_extents[2] * 2.0).max(0.05),
                    ]
                } else {
                    match node.collider.shape {
                        ColliderShapeKind::Sphere => {
                            let d = (node.collider.radius * 2.0).max(0.05);
                            [wt.scale[0] * d, wt.scale[1] * d, wt.scale[2] * d]
                        }
                        ColliderShapeKind::Capsule | ColliderShapeKind::Cylinder => {
                            let d = (node.collider.radius * 2.0).max(0.05);
                            let h = node.collider.height.max(0.05);
                            [wt.scale[0] * d, wt.scale[1] * h, wt.scale[2] * d]
                        }
                        ColliderShapeKind::Plane => [
                            wt.scale[0] * node.collider.size[0].max(0.05),
                            0.08,
                            wt.scale[2] * node.collider.size[2].max(0.05),
                        ],
                        _ => [
                            wt.scale[0] * node.collider.size[0].max(0.05),
                            wt.scale[1] * node.collider.size[1].max(0.05),
                            wt.scale[2] * node.collider.size[2].max(0.05),
                        ],
                    }
                };
                let rot_offset =
                    crate::model::rotate_vec_by_euler_deg(wt.rotation_deg, node.collider.offset);
                let pos = [
                    wt.position[0] + rot_offset[0],
                    wt.position[1] + rot_offset[1],
                    wt.position[2] + rot_offset[2],
                ];
                let is_trigger = node.collider.is_trigger || node.kind == NodeKind::TriggerZone;
                let color = if is_trigger {
                    [0.96, 0.72, 0.18, 0.9]
                } else {
                    [0.20, 0.95, 0.45, 0.9]
                };
                params.collider_wireframes.push(DebugWireframeCollider {
                    position: pos,
                    rotation_deg: wt.rotation_deg,
                    scale,
                    shape: shape_code,
                    color,
                    custom_edges: None,
                });
            }
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<StudioAction>) {
        if ctx.wants_keyboard_input() || self.any_modal_open() || self.playtest_running {
            return;
        }
        let (q, w, e, r, f, f2, undo, redo, save, copy, cut, paste, dup, del) = ctx.input(|i| {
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
                (cmd && !shift && i.key_pressed(Key::C))
                    || i.events.iter().any(|ev| matches!(ev, egui::Event::Copy)),
                (cmd && !shift && i.key_pressed(Key::X))
                    || i.events.iter().any(|ev| matches!(ev, egui::Event::Cut)),
                (cmd && !shift && i.key_pressed(Key::V))
                    || i.events.iter().any(|ev| matches!(ev, egui::Event::Paste(_))),
                cmd && i.key_pressed(Key::D),
                !cmd && (i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)),
            )
        });
        if q {
            self.gizmo_mode = GizmoMode::Select;
            self.bump_scene_revision();
        } else if w {
            self.gizmo_mode = GizmoMode::Move;
            self.bump_scene_revision();
        } else if e {
            self.gizmo_mode = GizmoMode::Rotate;
            self.bump_scene_revision();
        } else if r {
            self.gizmo_mode = GizmoMode::Scale;
            self.bump_scene_revision();
        }
        if f {
            let target = self
                .selected_node_id
                .filter(|id| {
                    self.scene
                        .node_by_id(*id)
                        .is_some_and(|n| n.kind != NodeKind::Environment)
                })
                .or_else(|| {
                    self.scene
                        .effective_selected_ids()
                        .into_iter()
                        .find(|id| {
                            self.scene
                                .node_by_id(*id)
                                .is_some_and(|n| n.kind != NodeKind::Environment)
                        })
                });
            if let Some(id) = target {
                actions.push(StudioAction::FocusNode(id));
            } else {
                actions.push(StudioAction::FrameAll);
            }
        }
        if f2 {
            if let Some(id) = self.selected_node_id {
                if let Some(node) = self.scene.node_by_id(id) {
                    if node.kind != NodeKind::Environment && !self.scene.is_effectively_locked(id) {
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
        if copy {
            if let Some(id) = self.selected_node_id {
                self.handle_explorer_context_action(ExplorerContextAction::CopyNode(id), actions);
            }
        } else if cut {
            if let Some(id) = self.selected_node_id {
                self.handle_explorer_context_action(ExplorerContextAction::CutNode(id), actions);
            }
        } else if paste {
            if let Some(target_id) = self.selected_node_id.or_else(|| self.scene.environment_id()) {
                self.handle_explorer_context_action(
                    ExplorerContextAction::PasteNode(target_id),
                    actions,
                );
            }
        }
        if dup {
            if self.explorer_state.multi_selected_ids.len() > 1 {
                self.explorer_state.multi_select_mode = true;
                self.handle_explorer_context_action(
                    ExplorerContextAction::DuplicateSelected,
                    actions,
                );
            } else if let Some(id) = self.selected_node_id {
                self.duplicate_selected_or(id);
            }
        }
        if del {
            if self.explorer_state.multi_selected_ids.len() > 1 {
                self.explorer_state.multi_select_mode = true;
                self.handle_explorer_context_action(
                    ExplorerContextAction::DeleteSelected,
                    actions,
                );
            } else if let Some(id) = self.selected_node_id {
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
        self.script_editor_focused = false;
        self.shader_editor_focused = false;

        let frame_dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
        if self.settings.autosave_enabled
            && self.dirty
            && !self.playtest_running
            && !self.scene_load_failed
            && self.active_project.is_some()
        {
            self.autosave_elapsed += frame_dt;
            let interval = (self.settings.autosave_interval_secs.max(15)) as f32;
            if self.autosave_elapsed >= interval {
                self.save_active_scene();
            }
        } else {
            self.autosave_elapsed = 0.0;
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

        self.poll_project_load();
        if self.pending_clear_camera_lock {
            self.camera_locked_to_selection = false;
            set_camera_focus_lock(ctx, false);
            self.pending_clear_camera_lock = false;
        }
        if self.active_project.is_none() {
            self.render_project_manager(ctx, &mut actions);
            self.render_modals(ctx, &mut actions);
            return StudioFrameOutput {
                viewport_rect_px: Some([0.0, 0.0, 0.0, 0.0]),
                wants_keyboard: ctx.wants_keyboard_input(),
                actions,
            };
        }

        if (self.playtest_running || self.game_mode_active) && self.playtest_window_mode == PlaytestWindowMode::Fullscreen {
            let vp = render_fullscreen_playtest(self, ctx, screen_px, &mut actions);
            return StudioFrameOutput {
                viewport_rect_px: vp,
                wants_keyboard: ctx.wants_keyboard_input(),
                actions,
            };
        }

        if self.scene.environment.volumetric_clouds.enabled
            || self.scene.nodes.iter().any(|n| n.kind == NodeKind::VolumetricCloud3D && n.visible)
        {
            ctx.request_repaint();
        }
        self.handle_keyboard_shortcuts(ctx, &mut actions);
        self.render_top_bar(ctx, fps, &mut actions);
        self.render_status_bar(ctx, backend_label);

        let mut center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
        let central_frame = if self.script_mode_active || self.shader_mode_active || self.ui_mode_active || self.animator_fullscreen || self.workspace_mode == WorkspaceMode::Mode2D {
            Frame::new()
                .fill(Palette::BG_DEEP)
                .inner_margin(Margin::same(6))
        } else {
            Frame::NONE.inner_margin(Margin::same(6))
        };

        if self.pending_clear_camera_lock {
            self.camera_locked_to_selection = false;
            set_camera_focus_lock(ctx, false);
            self.pending_clear_camera_lock = false;
        }
        if self.selected_node_id.is_none() && self.scene.selected_id.is_none() {
            self.camera_locked_to_selection = false;
            set_camera_focus_lock(ctx, false);
        } else {
            self.camera_locked_to_selection = camera_focus_lock_enabled(ctx);
        }
        self.sync_selection_with_explorer();

        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
        if self
            .dock
            .tick_animations(dt, self.settings.panel_animation_speed)
            || self.animator.playing
        {
            ctx.request_repaint();
        }
        if (self.animator_split_mode || self.animator_fullscreen)
            && self
                .scene
                .resolve_animation_player_node(self.selected_node_id)
                .is_none()
        {
            self.close_animator();
        }
        self.dock.bottom_expanded = self.bottom_expanded;

        let mut last_vp_rect = Rect::NOTHING;
        CentralPanel::default()
            .frame(central_frame)
            .show(ctx, |ui| {
                let outer = ui.clip_rect();
                let mut area = ui.max_rect();
                if self.ime_inset_px > 0.0 {
                    area.max.y = (area.max.y - self.ime_inset_px).max(area.min.y + 80.0);
                }
                if self.animator_fullscreen {
                    self.panel_layout.active_splitter = None;
                    self.gizmo_drag_start = None;
                    center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
                    last_vp_rect = area;
                    crate::animator::render_animator_panel(self, ui, area, false);
                    return;
                }
                if self.animator_split_mode {
                    self.panel_layout.active_splitter = None;
                    let gap = DockMetrics::GAP;
                    let half_w = ((area.width() - gap) * 0.5).max(1.0);
                    let vp_rect = Rect::from_min_size(area.min, vec2(half_w, area.height()));
                    let anim_rect = Rect::from_min_max(
                        pos2(vp_rect.right() + gap, area.top()),
                        area.max,
                    );
                    last_vp_rect = vp_rect;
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
                    } else if self.playtest_window_mode == PlaytestWindowMode::Windowed {
                        render_docked_playtest_overlay(self, ui, vp_rect, &mut actions);
                    }
                    let _ = ui.interact(
                        anim_rect,
                        ui.id().with("bbe_animator_panel_sink"),
                        Sense::click_and_drag(),
                    );
                    crate::animator::render_animator_panel(self, ui, anim_rect, true);
                    return;
                }
                let (initial_dock_area, _, _, initial_zones) =
                    self.compute_effective_dock_layout(area);

                let modal_open = self.any_modal_open();
                let (left_hovered, right_hovered, bottom_hovered, left_v_hovered, right_v_hovered) =
                    if !modal_open {
                        self.handle_dock_zone_splitters(ui, initial_dock_area, &initial_zones)
                    } else {
                        self.panel_layout.active_splitter = None;
                        (false, false, false, false, false)
                    };

                self.dock.bottom_expanded = self.bottom_expanded;
                let (_, left_rail_rect, right_rail_rect, zones) =
                    self.compute_effective_dock_layout(area);
                let vp_rect = zones.viewport;
                last_vp_rect = vp_rect;

                if !self.script_mode_active && !self.shader_mode_active && self.workspace_mode == WorkspaceMode::Mode3D {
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

                if self.script_mode_active {
                    center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
                    ui.painter()
                        .rect_filled(vp_rect, CornerRadius::same(7), Palette::BG_DEEP);
                    render_center_script_editor(self, ui, vp_rect);
                } else if self.shader_mode_active {
                    center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
                    ui.painter()
                        .rect_filled(vp_rect, CornerRadius::same(7), Palette::BG_DEEP);
                    crate::shader_studio::render_center_shader_editor(self, ui, vp_rect);
                } else if self.ui_mode_active {
                    center_vp_px = Some([0.0, 0.0, 0.0, 0.0]);
                    ui.painter()
                        .rect_filled(vp_rect, CornerRadius::same(7), Palette::BG_DEEP);
                    crate::ui_mode::render_ui_mode_canvas(self, ui, vp_rect);
                } else {
                    match self.workspace_mode {
                        WorkspaceMode::Mode3D => {
                            center_vp_px = Some(rect_to_px(vp_rect, screen_px, pixels_per_point));
                            if self.playtest_running {
                                if self.playtest_window_mode == PlaytestWindowMode::Windowed {
                                    render_docked_playtest_overlay(self, ui, vp_rect, &mut actions);
                                }
                            } else if self.game_mode_active {
                                crate::playtest::render_docked_game_preview_overlay(
                                    self,
                                    ui,
                                    vp_rect,
                                    &mut actions,
                                );
                            } else {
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
                            if self.playtest_running {
                                if self.playtest_window_mode == PlaytestWindowMode::Windowed {
                                    render_docked_playtest_overlay(self, ui, vp_rect, &mut actions);
                                }
                            } else {
                                render_2d_canvas(self, ui, vp_rect, false, &mut actions);
                                if self.game_mode_active {
                                    crate::playtest::render_docked_game_preview_overlay(
                                        self,
                                        ui,
                                        vp_rect,
                                        &mut actions,
                                    );
                                }
                            }
                        }
                    }
                }

                let left_rail_mode = self.left_rail_panels();
                if let Some(r) = left_rail_rect {
                    self.render_minimized_side_rail(ui, "left", r, &left_rail_mode);
                }
                if let Some(r) = zones.left_top {
                    self.render_dock_zone(ui, DockZone::LeftTop, r, &mut actions);
                }
                if let Some(r) = zones.left_bottom {
                    self.render_dock_zone(ui, DockZone::LeftBottom, r, &mut actions);
                }

                let right_rail_mode = self.right_rail_panels();
                if let Some(r) = right_rail_rect {
                    self.render_minimized_side_rail(ui, "right", r, &right_rail_mode);
                }
                if let Some(r) = zones.right_top {
                    self.render_dock_zone(ui, DockZone::RightTop, r, &mut actions);
                }
                if let Some(r) = zones.right_bottom {
                    self.render_dock_zone(ui, DockZone::RightBottom, r, &mut actions);
                }

                if let Some(r) = zones.bottom {
                    self.render_dock_zone(ui, DockZone::Bottom, r, &mut actions);
                }

                self.paint_dock_zone_splitters(
                    ui,
                    &zones,
                    left_hovered,
                    right_hovered,
                    bottom_hovered,
                    left_v_hovered,
                    right_v_hovered,
                );
                dock::render_drop_overlay(ctx, area, &mut self.dock);
            });

        let viewport_rect_px = center_vp_px;

        self.render_import_progress_overlay(ctx, last_vp_rect, &mut actions);
        self.render_hamburger_menu(ctx);
        self.render_modals(ctx, &mut actions);
        self.flush_pending_anim_saves();

        StudioFrameOutput {
            viewport_rect_px,
            wants_keyboard: ctx.wants_keyboard_input(),
            actions,
        }
    }


    pub fn flush_pending_anim_saves(&mut self) {
        if !self.animator.pending_save_temp && self.animator.pending_save_named.is_none() {
            return;
        }
        let Some(proj) = self.active_project.clone() else {
            self.animator.pending_save_temp = false;
            self.animator.pending_save_named = None;
            return;
        };
        let Some(player_id) = self
            .scene
            .resolve_animation_player_node(self.selected_node_id)
        else {
            self.animator.pending_save_temp = false;
            self.animator.pending_save_named = None;
            return;
        };
        let anim_dir = self.storage.animations_dir(&proj);
        if let Some(save_name) = self.animator.pending_save_named.take() {
            let safe: String = save_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                .collect();
            let file_stem = if safe.is_empty() { "clip".to_string() } else { safe };
            let target_path = anim_dir.join(format!("{file_stem}.anim"));
            if let Some(player) = self.scene.node_by_id_mut(player_id) {
                let active_idx = player
                    .animation_player
                    .clips
                    .iter()
                    .position(|c| c.name == player.animation_player.active_clip)
                    .unwrap_or(0);
                if let Some(clip) = player.animation_player.clips.get_mut(active_idx)
                {
                    let old_temp = clip.file_path.clone();
                    clip.is_temp = false;
                    clip.file_path = Some(format!("assets/animations/{file_stem}.anim"));
                    if clip.save_anim_file(&target_path).is_ok() {
                        if let Some(old_rel) = old_temp {
                            if old_rel.contains(".temp_") {
                                let old_abs = self.storage.project_dir(&proj).join(old_rel);
                                let _ = std::fs::remove_file(old_abs);
                            }
                        }
                        self.log_info(format!("Saved animation to assets/animations/{file_stem}.anim"));
                    }
                }
            }
            self.animator.pending_save_temp = false;
            return;
        }
        if self.animator.pending_save_temp {
            self.animator.pending_save_temp = false;
            if let Some(player) = self.scene.node_by_id_mut(player_id) {
                let active_idx = player
                    .animation_player
                    .clips
                    .iter()
                    .position(|c| c.name == player.animation_player.active_clip)
                    .unwrap_or(0);
                if let Some(clip) = player.animation_player.clips.get_mut(active_idx)
                {
                    let rel = if let Some(ref existing) = clip.file_path {
                        existing.clone()
                    } else {
                        let id_part = if clip.id.is_empty() { "clip" } else { clip.id.as_str() };
                        let p = format!("assets/animations/.temp_{id_part}.anim");
                        clip.file_path = Some(p.clone());
                        p
                    };
                    let abs = self.storage.project_dir(&proj).join(rel);
                    let _ = clip.save_anim_file(&abs);
                }
            }
        }
    }

    fn left_rail_panels(&self) -> Vec<DockPanelId> {
        let mut panels = Vec::new();
        if self.explorer_minimized && self.dock.has_left() {
            for p in self.dock.left_panels() {
                if !panels.contains(&p) {
                    panels.push(p);
                }
            }
        }
        for p in [DockPanelId::Explorer, DockPanelId::Files] {
            if self.dock.find_panel_zone(p).is_none() && !panels.contains(&p) {
                panels.push(p);
            }
        }
        panels
    }

    fn right_rail_panels(&self) -> Vec<DockPanelId> {
        let mut panels = Vec::new();
        if self.properties_minimized && self.dock.has_right() {
            for p in self.dock.right_panels() {
                if !panels.contains(&p) {
                    panels.push(p);
                }
            }
        }
        for p in [
            DockPanelId::Properties,
            DockPanelId::Spline,
            DockPanelId::World,
        ] {
            if self.dock.find_panel_zone(p).is_none() && !panels.contains(&p) {
                panels.push(p);
            }
        }
        panels
    }

    fn bottom_rail_panels(&self) -> Vec<DockPanelId> {
        let mut panels = Vec::new();
        if !self.bottom_expanded {
            if let Some(group) = &self.dock.bottom {
                for &p in &group.tabs {
                    if !panels.contains(&p) {
                        panels.push(p);
                    }
                }
            }
        }
        if self.dock.find_panel_zone(DockPanelId::Output).is_none()
            && !panels.contains(&DockPanelId::Output)
        {
            panels.push(DockPanelId::Output);
        }
        panels
    }

    fn render_minimized_side_rail(
        &mut self,
        ui: &mut egui::Ui,
        rail_key: &str,
        rail_rect: Rect,
        panels: &[DockPanelId],
    ) {
        let _ = ui.interact(
            rail_rect,
            ui.id().with(("bbe_rail_sink", rail_key)),
            Sense::click_and_drag(),
        );
        ui.scope_builder(UiBuilder::new().max_rect(rail_rect), |ui| {
            ui.shrink_clip_rect(rail_rect);
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(3, 6))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for &panel_id in panels {
                            let (btn_rect, resp) =
                                ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                            let fill = if resp.hovered() {
                                Palette::BG_HOVER
                            } else {
                                Palette::BG_SURFACE
                            };
                            let stroke = if resp.hovered() {
                                Palette::BORDER_BRIGHT
                            } else {
                                Palette::BORDER
                            };
                            ui.painter()
                                .rect_filled(btn_rect, CornerRadius::same(6), fill);
                            ui.painter().rect_stroke(
                                btn_rect,
                                CornerRadius::same(6),
                                Stroke::new(1.0_f32, stroke),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                btn_rect.center(),
                                Align2::CENTER_CENTER,
                                panel_id.icon(),
                                FontId::proportional(13.0),
                                if resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    Palette::TEXT_PRIMARY
                                },
                            );
                            if resp
                                .on_hover_text(format!("Restore {}", panel_id.title()))
                                .clicked()
                            {
                                self.restore_panel(panel_id);
                            }
                        }
                    });
                });
        });
    }

    fn compute_effective_dock_layout(
        &self,
        area: Rect,
    ) -> (Rect, Option<Rect>, Option<Rect>, DockZoneRects) {
        let gap = DockMetrics::GAP;
        let mut dock_area = area;
        let left_rail = if !self.left_rail_panels().is_empty() {
            let rail =
                Rect::from_min_size(area.min, vec2(DockMetrics::COLLAPSED_RAIL_W, area.height()));
            dock_area.min.x = (rail.right() + gap).min(dock_area.max.x);
            Some(rail)
        } else {
            None
        };
        let right_rail = if !self.right_rail_panels().is_empty() {
            let rail = Rect::from_min_max(
                pos2(
                    (area.right() - DockMetrics::COLLAPSED_RAIL_W).max(dock_area.min.x),
                    area.top(),
                ),
                area.max,
            );
            dock_area.max.x = (rail.left() - gap).max(dock_area.min.x);
            Some(rail)
        } else {
            None
        };
        let mut zones = self.dock.compute_zone_rects(dock_area);
        if self.explorer_minimized {
            zones.left_top = None;
            zones.left_bottom = None;
            zones.viewport.min.x = dock_area.min.x;
            if let Some(ref mut b) = zones.bottom {
                b.min.x = zones.viewport.min.x;
            }
        }
        if self.properties_minimized {
            zones.right_top = None;
            zones.right_bottom = None;
            zones.viewport.max.x = dock_area.max.x;
            if let Some(ref mut b) = zones.bottom {
                b.max.x = zones.viewport.max.x;
            }
        }
        (dock_area, left_rail, right_rail, zones)
    }

    fn render_dock_zone(
        &mut self,
        ui: &mut egui::Ui,
        zone: DockZone,
        zone_rect: Rect,
        actions: &mut Vec<StudioAction>,
    ) {
        let is_left_min =
            self.explorer_minimized && matches!(zone, DockZone::LeftTop | DockZone::LeftBottom);
        let is_right_min =
            self.properties_minimized && matches!(zone, DockZone::RightTop | DockZone::RightBottom);

        let active_panel = match zone {
            DockZone::LeftTop => self.dock.left_top.as_ref().map(|g| g.active),
            DockZone::LeftBottom => self.dock.left_bottom.as_ref().map(|g| g.active),
            DockZone::RightTop => self.dock.right_top.as_ref().map(|g| g.active),
            DockZone::RightBottom => self.dock.right_bottom.as_ref().map(|g| g.active),
            DockZone::Bottom => self.dock.bottom.as_ref().map(|g| g.active),
        };
        let Some(panel_id) = active_panel else {
            return;
        };

        let zone_key = match zone {
            DockZone::LeftTop => "left_top",
            DockZone::LeftBottom => "left_bottom",
            DockZone::RightTop => "right_top",
            DockZone::RightBottom => "right_bottom",
            DockZone::Bottom => "bottom",
        };
        let _ = ui.interact(
            zone_rect,
            ui.id().with(("bbe_dock_sink", zone_key)),
            Sense::click_and_drag(),
        );

        let bottom_solo_output = zone == DockZone::Bottom
            && self
                .dock
                .bottom
                .as_ref()
                .is_some_and(|g| g.tabs.len() == 1 && g.tabs[0] == DockPanelId::Output);

        let mut close_clicked: Option<DockPanelId> = None;
        let content_rect = if is_left_min || is_right_min || bottom_solo_output {
            zone_rect
        } else {
            let tab_h = 26.0;
            let tab_rect = Rect::from_min_size(zone_rect.min, vec2(zone_rect.width(), tab_h));
            ui.scope_builder(UiBuilder::new().max_rect(tab_rect), |ui| {
                ui.shrink_clip_rect(tab_rect);
                let (group_opt, dragging, drag_origin) = match zone {
                    DockZone::LeftTop => (
                        self.dock.left_top.as_mut(),
                        &mut self.dock.dragging_panel,
                        &mut self.dock.drag_origin,
                    ),
                    DockZone::LeftBottom => (
                        self.dock.left_bottom.as_mut(),
                        &mut self.dock.dragging_panel,
                        &mut self.dock.drag_origin,
                    ),
                    DockZone::RightTop => (
                        self.dock.right_top.as_mut(),
                        &mut self.dock.dragging_panel,
                        &mut self.dock.drag_origin,
                    ),
                    DockZone::RightBottom => (
                        self.dock.right_bottom.as_mut(),
                        &mut self.dock.dragging_panel,
                        &mut self.dock.drag_origin,
                    ),
                    DockZone::Bottom => (
                        self.dock.bottom.as_mut(),
                        &mut self.dock.dragging_panel,
                        &mut self.dock.drag_origin,
                    ),
                };
                if let Some(group) = group_opt {
                    dock::render_tab_bar(ui, group, dragging, drag_origin, &mut close_clicked);
                }
            });
            Rect::from_min_max(
                pos2(zone_rect.left(), (zone_rect.top() + tab_h + 2.0).min(zone_rect.bottom())),
                zone_rect.max,
            )
        };

        if let Some(closed) = close_clicked {
            self.dock.remove_panel(closed);
            if !self.dock.has_bottom() {
                self.set_bottom_expanded(false);
            }
            return;
        }

        match panel_id {
            DockPanelId::Explorer => {
                let mut state = std::mem::take(&mut self.explorer_state);
                state.clipboard_has_node = self.node_clipboard.is_some();
                let ctx_actions =
                    explorer::render_explorer_card_with_state(self, ui, content_rect, &mut state);
                self.explorer_state = state;
                self.sync_selection_with_explorer();
                for act in ctx_actions {
                    self.handle_explorer_context_action(act, actions);
                }
            }
            DockPanelId::Files => {
                let selected_ids = self.scene.effective_selected_ids();
                let target_ids = if selected_ids.is_empty() {
                    self.selected_node_id.into_iter().collect::<Vec<_>>()
                } else {
                    selected_ids
                };
                let has_selected_3d = target_ids.iter().any(|&id| {
                    self.scene
                        .node_by_id(id)
                        .is_some_and(|n| n.kind.is_3d_mesh())
                });
                let long_press_secs = (self.settings.long_press_ms as f64) / 1000.0;
                let mut fb_actions = Vec::new();
                ui.scope_builder(UiBuilder::new().max_rect(content_rect), |ui| {
                    ui.shrink_clip_rect(content_rect);
                    Frame::new()
                        .fill(Palette::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            file_browser::render_file_browser(
                                ui,
                                &mut self.file_browser,
                                has_selected_3d,
                                long_press_secs,
                                &mut fb_actions,
                            );
                        });
                });
                for act in fb_actions {
                    match act {
                        FileBrowserAction::AssignAsAlbedo(tex_path) => {
                            if !target_ids.is_empty() {
                                self.push_undo();
                                let mut updated = 0usize;
                                for &id in &target_ids {
                                    if let Some(node) = self.scene.node_by_id_mut(id) {
                                        node.material.albedo_texture = Some(tex_path.clone());
                                        updated += 1;
                                    }
                                }
                                if updated > 0 {
                                    self.dirty = true;
                                    self.bump_scene_revision();
                                    self.log_info(format!(
                                        "Assigned albedo texture '{tex_path}' to {updated} node(s)"
                                    ));
                                }
                            }
                        }
                        FileBrowserAction::AssignAsEmission(tex_path) => {
                            if !target_ids.is_empty() {
                                self.push_undo();
                                let mut updated = 0usize;
                                for &id in &target_ids {
                                    if let Some(node) = self.scene.node_by_id_mut(id) {
                                        node.material.emission_texture = Some(tex_path.clone());
                                        if node.material.emission_strength == 0.0 {
                                            node.material.emission_strength = 1.5;
                                        }
                                        updated += 1;
                                    }
                                }
                                if updated > 0 {
                                    self.dirty = true;
                                    self.bump_scene_revision();
                                    self.log_info(format!(
                                        "Assigned emission texture '{tex_path}' to {updated} node(s)"
                                    ));
                                }
                            }
                        }
                        FileBrowserAction::SpawnModelInScene(model_path) => {
                            self.pending_file_actions
                                .push(FileBrowserAction::SpawnModelInScene(model_path));
                        }
                        FileBrowserAction::AssignMeshToSelected(model_path) => {
                            self.pending_file_actions
                                .push(FileBrowserAction::AssignMeshToSelected(model_path));
                        }
                        FileBrowserAction::InspectMetadata(asset_path) => {
                            self.pending_file_actions
                                .push(FileBrowserAction::InspectMetadata(asset_path));
                        }
                        FileBrowserAction::UnpackArchive(archive_path) => {
                            self.log_info(format!("Queued unpack for '{archive_path}'"));
                            self.pending_file_actions
                                .push(FileBrowserAction::UnpackArchive(archive_path));
                        }
                        FileBrowserAction::RequestImport => {
                            self.pending_import_request = true;
                            self.pending_import_kind = Some(ImportRequestKind::AnyAsset);
                        }
                        other => {
                            self.pending_file_actions.push(other);
                        }
                    }
                }
            }
            DockPanelId::Properties => {
                self.sync_selection_with_explorer();
                let textures = std::mem::take(&mut self.available_textures);
                let meshes = std::mem::take(&mut self.available_meshes);
                let audio = std::mem::take(&mut self.available_audio);
                render_properties_card_with_all_assets(
                    self,
                    ui,
                    content_rect,
                    &textures,
                    &meshes,
                    &audio,
                );
                self.available_textures = textures;
                self.available_meshes = meshes;
                self.available_audio = audio;
            }
            DockPanelId::Spline => {
                crate::world_panel::render_spline_window(self, ui, content_rect, actions);
            }
            DockPanelId::World => {
                crate::world_panel::render_world_window(self, ui, content_rect, actions);
            }
            DockPanelId::Output => {
                render_bottom_dock_card(self, ui, content_rect, bottom_solo_output);
            }
        }
    }

    fn handle_dock_zone_splitters(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        zones: &DockZoneRects,
    ) -> (bool, bool, bool, bool, bool) {
        let hit_t = DockMetrics::SPLITTER_HIT_THICKNESS;
        let gap = DockMetrics::GAP;

        let right_occupied = zones
            .right_top
            .or(zones.right_bottom)
            .map(|r| r.width() + gap)
            .unwrap_or(0.0);
        let left_occupied = zones
            .left_top
            .or(zones.left_bottom)
            .map(|r| r.width() + gap)
            .unwrap_or(0.0);

        let mut left_hovered = false;
        if let Some(left_ref) = zones.left_top.or(zones.left_bottom) {
            let left_cx = left_ref.right() + gap * 0.5;
            let left_hit = Rect::from_center_size(
                pos2(left_cx, area.center().y),
                vec2(hit_t, area.height()),
            );
            let left_resp = ui.interact(
                left_hit,
                Id::new("bbe_splitter_left"),
                Sense::click_and_drag(),
            );
            left_hovered = left_resp.hovered() || left_resp.dragged();
            if left_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if left_resp.double_clicked() {
                self.explorer_minimized = false;
                self.dock.set_left_width_target(DockMetrics::EXPLORER_DEFAULT_W);
            }
            if left_resp.drag_started() || left_resp.dragged() {
                self.panel_layout.active_splitter = Some(DockSplitter::Left);
                if let Some(pos) = left_resp.interact_pointer_pos() {
                    let target_w = (pos.x - area.left()).max(0.0);
                    if target_w < DockMetrics::EXPLORER_COLLAPSE_THRESHOLD {
                        self.explorer_minimized = true;
                    } else {
                        self.explorer_minimized = false;
                        let max_allowed = (area.width()
                            - right_occupied
                            - gap
                            - DockMetrics::VIEWPORT_MIN_W)
                            .clamp(DockMetrics::EXPLORER_MIN_W, DockMetrics::EXPLORER_MAX_W);
                        let clamped = target_w.clamp(DockMetrics::EXPLORER_MIN_W, max_allowed);
                        self.dock.set_left_width_target(clamped);
                    }
                }
            }
        }

        let mut left_v_hovered = false;
        if let (Some(lt), Some(lb)) = (zones.left_top, zones.left_bottom) {
            let split_cy = (lt.bottom() + lb.top()) * 0.5;
            let split_hit = Rect::from_center_size(
                pos2(lt.center().x, split_cy),
                vec2(lt.width(), hit_t),
            );
            let split_resp = ui.interact(
                split_hit,
                Id::new("bbe_splitter_left_v"),
                Sense::click_and_drag(),
            );
            left_v_hovered = split_resp.hovered() || split_resp.dragged();
            if left_v_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if split_resp.double_clicked() {
                self.dock.set_left_split_ratio_target(0.5);
            }
            if split_resp.drag_started() || split_resp.dragged() {
                if let Some(pos) = split_resp.interact_pointer_pos() {
                    if area.height() > 1.0 {
                        let ratio = ((pos.y - area.top()) / area.height()).clamp(0.2, 0.8);
                        self.dock.set_left_split_ratio_target(ratio);
                    }
                }
            }
        }

        let mut right_hovered = false;
        if let Some(right_ref) = zones.right_top.or(zones.right_bottom) {
            let right_cx = right_ref.left() - gap * 0.5;
            let right_hit = Rect::from_center_size(
                pos2(right_cx, area.center().y),
                vec2(hit_t, area.height()),
            );
            let right_resp = ui.interact(
                right_hit,
                Id::new("bbe_splitter_right"),
                Sense::click_and_drag(),
            );
            right_hovered = right_resp.hovered() || right_resp.dragged();
            if right_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if right_resp.double_clicked() {
                self.properties_minimized = false;
                self.dock
                    .set_right_width_target(DockMetrics::PROPERTIES_DEFAULT_W);
            }
            if right_resp.drag_started() || right_resp.dragged() {
                self.panel_layout.active_splitter = Some(DockSplitter::Right);
                if let Some(pos) = right_resp.interact_pointer_pos() {
                    let target_w = (area.right() - pos.x).max(0.0);
                    if target_w < DockMetrics::PROPERTIES_COLLAPSE_THRESHOLD {
                        self.properties_minimized = true;
                    } else {
                        self.properties_minimized = false;
                        let max_allowed = (area.width()
                            - left_occupied
                            - gap
                            - DockMetrics::VIEWPORT_MIN_W)
                            .clamp(DockMetrics::PROPERTIES_MIN_W, DockMetrics::PROPERTIES_MAX_W);
                        let clamped = target_w.clamp(DockMetrics::PROPERTIES_MIN_W, max_allowed);
                        self.dock.set_right_width_target(clamped);
                    }
                }
            }
        }

        let mut right_v_hovered = false;
        if let (Some(rt), Some(rb)) = (zones.right_top, zones.right_bottom) {
            let split_cy = (rt.bottom() + rb.top()) * 0.5;
            let split_hit = Rect::from_center_size(
                pos2(rt.center().x, split_cy),
                vec2(rt.width(), hit_t),
            );
            let split_resp = ui.interact(
                split_hit,
                Id::new("bbe_splitter_right_v"),
                Sense::click_and_drag(),
            );
            right_v_hovered = split_resp.hovered() || split_resp.dragged();
            if right_v_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if split_resp.double_clicked() {
                self.dock.set_right_split_ratio_target(0.5);
            }
            if split_resp.drag_started() || split_resp.dragged() {
                if let Some(pos) = split_resp.interact_pointer_pos() {
                    if area.height() > 1.0 {
                        let ratio = ((pos.y - area.top()) / area.height()).clamp(0.2, 0.8);
                        self.dock.set_right_split_ratio_target(ratio);
                    }
                }
            }
        }

        let mut bottom_hovered = false;
        if self.bottom_expanded && zones.bottom.is_some() {
            let bot_cy = zones.viewport.bottom() + gap * 0.5;
            let bot_hit = Rect::from_center_size(
                pos2(zones.viewport.center().x, bot_cy),
                vec2(zones.viewport.width(), hit_t),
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
                self.dock
                    .set_bottom_height_target(DockMetrics::BOTTOM_DEFAULT_H);
            }
            if bot_resp.drag_started() || bot_resp.dragged() {
                self.panel_layout.active_splitter = Some(DockSplitter::Bottom);
                if let Some(pos) = bot_resp.interact_pointer_pos() {
                    let target_h = (area.bottom() - pos.y).max(0.0);
                    if target_h < DockMetrics::BOTTOM_COLLAPSE_THRESHOLD {
                        self.set_bottom_expanded(false);
                    } else {
                        let max_h = (area.height() * DockMetrics::BOTTOM_MAX_FRAC)
                            .min((area.height() - gap - DockMetrics::VIEWPORT_MIN_H).max(0.0))
                            .max(DockMetrics::BOTTOM_MIN_H);
                        let clamped = target_h.clamp(DockMetrics::BOTTOM_MIN_H, max_h);
                        self.dock.set_bottom_height_target(clamped);
                    }
                }
            }
        }

        if !ui.ctx().input(|i| i.pointer.any_down()) {
            self.panel_layout.active_splitter = None;
        }

        (
            left_hovered,
            right_hovered,
            bottom_hovered,
            left_v_hovered,
            right_v_hovered,
        )
    }

    fn paint_dock_zone_splitters(
        &self,
        ui: &mut egui::Ui,
        zones: &DockZoneRects,
        left_hovered: bool,
        right_hovered: bool,
        bottom_hovered: bool,
        left_v_hovered: bool,
        right_v_hovered: bool,
    ) {
        let p = ui.painter();
        let gap = DockMetrics::GAP;

        if let Some(left_ref) = zones.left_top.or(zones.left_bottom) {
            let left_col = if self.panel_layout.active_splitter == Some(DockSplitter::Left) {
                Palette::ACCENT
            } else if left_hovered {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            };
            let left_pill = Rect::from_center_size(
                pos2(left_ref.right() + gap * 0.5, zones.viewport.center().y),
                vec2(3.0, 32.0),
            );
            p.rect_filled(left_pill, CornerRadius::same(2), left_col);
        }

        if let (Some(lt), Some(lb)) = (zones.left_top, zones.left_bottom) {
            let col = if left_v_hovered {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            };
            let pill = Rect::from_center_size(
                pos2(lt.center().x, (lt.bottom() + lb.top()) * 0.5),
                vec2(28.0, 3.0),
            );
            p.rect_filled(pill, CornerRadius::same(2), col);
        }

        if let Some(right_ref) = zones.right_top.or(zones.right_bottom) {
            let right_col = if self.panel_layout.active_splitter == Some(DockSplitter::Right) {
                Palette::ACCENT
            } else if right_hovered {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            };
            let right_pill = Rect::from_center_size(
                pos2(right_ref.left() - gap * 0.5, zones.viewport.center().y),
                vec2(3.0, 32.0),
            );
            p.rect_filled(right_pill, CornerRadius::same(2), right_col);
        }

        if let (Some(rt), Some(rb)) = (zones.right_top, zones.right_bottom) {
            let col = if right_v_hovered {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            };
            let pill = Rect::from_center_size(
                pos2(rt.center().x, (rt.bottom() + rb.top()) * 0.5),
                vec2(28.0, 3.0),
            );
            p.rect_filled(pill, CornerRadius::same(2), col);
        }

        if self.bottom_expanded && zones.bottom.is_some() {
            let bot_col = if self.panel_layout.active_splitter == Some(DockSplitter::Bottom) {
                Palette::ACCENT
            } else if bottom_hovered {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            };
            let bot_pill = Rect::from_center_size(
                pos2(
                    zones.viewport.center().x,
                    zones.viewport.bottom() + gap * 0.5,
                ),
                vec2(36.0, 3.0),
            );
            p.rect_filled(bot_pill, CornerRadius::same(2), bot_col);
        }
    }

    fn render_project_manager(&mut self, ctx: &egui::Context, actions: &mut Vec<StudioAction>) {
        let now_ui = ctx.input(|i| i.time);
        let now_unix = now_unix_secs();
        let screen_w = ctx.screen_rect().width();
        let sidebar_w = if screen_w < 640.0 { 150.0 } else { 172.0 };

        egui::SidePanel::left("bbe_hub_sidebar")
            .resizable(false)
            .exact_width(sidebar_w)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(0x12, 0x12, 0x14))
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(12, 14)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (logo_rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                    paint_bbe_logo(ui.painter(), logo_rect);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("BludosBitten")
                                .size(13.0)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("Projects")
                                .size(10.0)
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                });

                ui.add_space(18.0);
                let nav_items: [(HubTab, &str, &str); 4] = [
                    (HubTab::Home, icons::HOME, "Home"),
                    (HubTab::Recent, icons::CLOCK, "Recent"),
                    (HubTab::AllProjects, icons::FOLDER, "All Projects"),
                    (HubTab::Favorites, icons::STAR, "Favorites"),
                ];
                ui.spacing_mut().item_spacing.y = 4.0;
                for (tab, icon, label) in nav_items {
                    let active = self.hub_tab == tab;
                    let pill_fill = if active {
                        Color32::from_rgb(0x23, 0x26, 0x30)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let text_col = if active {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    };
                    let btn = Button::new(
                        RichText::new(format!("{icon}   {label}"))
                            .size(11.5)
                            .color(text_col),
                    )
                    .fill(pill_fill)
                    .stroke(if active {
                        Stroke::new(1.0_f32, Palette::BORDER_BRIGHT)
                    } else {
                        Stroke::NONE
                    })
                    .corner_radius(CornerRadius::same(8))
                    .min_size(vec2(ui.available_width(), 30.0));
                    let resp = ui.add(btn);
                    if resp.clicked() {
                        self.hub_tab = tab;
                        self.project_menu_open = None;
                    }
                }
            });

        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Palette::BG_DEEP)
                    .inner_margin(Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                let screen = ui.max_rect();

                ui.horizontal(|ui| {
                    let right_btns_w = 70.0_f32;
                    let search_w = (ui.available_width() - right_btns_w).clamp(120.0, 320.0);
                    Frame::new()
                        .fill(Palette::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_width(search_w);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(icons::SEARCH)
                                        .size(11.5)
                                        .color(Palette::TEXT_MUTED),
                                );
                                let reserve = if self.project_search.is_empty() { 4.0 } else { 18.0 };
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.project_search)
                                        .frame(false)
                                        .font(FontId::proportional(11.0))
                                        .hint_text("Search projects...")
                                        .desired_width((ui.available_width() - reserve).max(60.0)),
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
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(30.0, 30.0)),
                            )
                            .on_hover_text("Studio Settings")
                            .clicked()
                        {
                            self.settings_modal = true;
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::FOLDER_PLUS)
                                        .size(13.5)
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_PANEL)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(30.0, 30.0)),
                            )
                            .on_hover_text("Import project folder")
                            .clicked()
                        {
                            self.pending_project_import_request = true;
                        }
                    });
                });

                if !self.storage_access_granted {
                    ui.add_space(8.0);
                    Frame::new()
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}  Storage access not granted — projects save to app-private storage.",
                                        icons::HARD_DRIVE
                                    ))
                                    .size(10.5)
                                    .color(Palette::TEXT_SECONDARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Grant Access")
                                                    .size(10.0)
                                                    .strong()
                                                    .color(Palette::BG_DEEP),
                                            )
                                            .fill(Palette::ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(5))
                                            .min_size(vec2(84.0, 22.0)),
                                        )
                                        .clicked()
                                    {
                                        self.pending_storage_access_request = true;
                                    }
                                });
                            });
                        });
                }

                if let Some((toast_msg, is_err, expires_at)) = self.hub_status_toast.clone() {
                    if expires_at > 0.0 && now_ui > expires_at {
                        self.hub_status_toast = None;
                    } else {
                        ui.add_space(8.0);
                        let accent = if is_err { Palette::DANGER } else { Palette::SUCCESS };
                        Frame::new()
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, accent))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if is_err { icons::ALERT_CIRCLE } else { icons::CHECK_CIRCLE_2 })
                                            .size(12.0)
                                            .color(accent),
                                    );
                                    ui.label(
                                        RichText::new(&toast_msg)
                                            .size(10.5)
                                            .color(Palette::TEXT_PRIMARY),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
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
                                            self.hub_status_toast = None;
                                        }
                                    });
                                });
                            });
                    }
                }

                ui.add_space(12.0);
                let query = self.project_search.trim().to_ascii_lowercase();
                let filtered: Vec<ProjectEntry> = self
                    .cached_project_entries
                    .iter()
                    .filter(|e| {
                        query.is_empty()
                            || e.dir_name.to_ascii_lowercase().contains(&query)
                            || e.manifest.name.to_ascii_lowercase().contains(&query)
                    })
                    .cloned()
                    .collect();

                let mut recent_sorted = filtered.clone();
                recent_sorted.sort_by(|a, b| {
                    b.manifest
                        .updated_at
                        .cmp(&a.manifest.updated_at)
                        .then_with(|| {
                            a.manifest
                                .name
                                .to_ascii_lowercase()
                                .cmp(&b.manifest.name.to_ascii_lowercase())
                        })
                });

                let mut sorted_entries = match self.hub_tab {
                    HubTab::Favorites => filtered
                        .iter()
                        .filter(|e| e.manifest.favorite)
                        .cloned()
                        .collect::<Vec<_>>(),
                    _ => filtered.clone(),
                };
                match self.project_sort_mode {
                    ProjectSortMode::LastModified => {
                        sorted_entries.sort_by(|a, b| {
                            b.manifest
                                .updated_at
                                .cmp(&a.manifest.updated_at)
                                .then_with(|| {
                                    a.manifest
                                        .name
                                        .to_ascii_lowercase()
                                        .cmp(&b.manifest.name.to_ascii_lowercase())
                                })
                        });
                    }
                    ProjectSortMode::Name => {
                        sorted_entries.sort_by(|a, b| {
                            a.manifest
                                .name
                                .to_ascii_lowercase()
                                .cmp(&b.manifest.name.to_ascii_lowercase())
                        });
                    }
                    ProjectSortMode::Created => {
                        sorted_entries.sort_by(|a, b| {
                            b.manifest
                                .created_at
                                .cmp(&a.manifest.created_at)
                                .then_with(|| {
                                    a.manifest
                                        .name
                                        .to_ascii_lowercase()
                                        .cmp(&b.manifest.name.to_ascii_lowercase())
                                })
                        });
                    }
                }
                if self.hub_tab == HubTab::Recent {
                    sorted_entries = recent_sorted.clone();
                }

                let mut to_open: Option<String> = None;
                let mut to_toggle_menu: Option<(String, Pos2)> = None;
                let mut open_create_modal = false;
                let mut switch_to_recent = false;
                let active_menu_target = self.project_menu_open.clone();

                ui.add_space(6.0);
                let sep_rect = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover()).0;
                ui.painter().hline(
                    sep_rect.x_range(),
                    sep_rect.center().y,
                    Stroke::new(1.0_f32, Palette::BORDER),
                );
                ui.add_space(4.0);

                ScrollArea::vertical()
                    .id_salt("bbe_hub_projects_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        let avail_w = ui.available_width().max(180.0);

                        if self.hub_tab == HubTab::Home && !recent_sorted.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Recent Projects")
                                        .size(13.5)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(format!("See all {}", icons::ARROW_RIGHT))
                                                    .size(10.5)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        switch_to_recent = true;
                                    }
                                });
                            });
                            ui.add_space(6.0);

                            let recent_top: Vec<&ProjectEntry> =
                                recent_sorted.iter().take(4).collect();
                            let gap = 8.0_f32;
                            let cols = (((avail_w + gap) / (150.0 + gap)).floor() as usize)
                                .clamp(1, 4);
                            let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32))
                                / (cols as f32))
                                .floor()
                                .max(1.0);
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                let chunks: Vec<&[&ProjectEntry]> =
                                    recent_top.chunks(cols).collect();
                                for (row_i, row_chunk) in chunks.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                        for (col_i, entry) in row_chunk.iter().enumerate() {
                                            if col_i > 0 {
                                                ui.add_space(gap);
                                            }
                                            render_hub_project_card(
                                                ui,
                                                entry,
                                                card_w,
                                                now_unix,
                                                active_menu_target.as_deref()
                                                    == Some(entry.dir_name.as_str()),
                                                "recent",
                                                &mut to_open,
                                                &mut to_toggle_menu,
                                            );
                                        }
                                    });
                                    if row_i + 1 < chunks.len() {
                                        ui.add_space(gap);
                                    }
                                }
                            });
                            ui.add_space(6.0);
                        }

                        let section_title = match self.hub_tab {
                            HubTab::Home | HubTab::AllProjects => "All Projects",
                            HubTab::Recent => "Recent Projects",
                            HubTab::Favorites => "Favorite Projects",
                        };

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(section_title)
                                    .size(13.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::LIST)
                                                .size(12.0)
                                                .color(if !self.project_grid_view {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_MUTED
                                                }),
                                        )
                                        .fill(if !self.project_grid_view {
                                            Palette::BG_ELEVATED
                                        } else {
                                            Palette::BG_PANEL
                                        })
                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(vec2(26.0, 24.0)),
                                    )
                                    .on_hover_text("List View")
                                    .clicked()
                                {
                                    self.project_grid_view = false;
                                }
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::LAYOUT_GRID)
                                                .size(12.0)
                                                .color(if self.project_grid_view {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_MUTED
                                                }),
                                        )
                                        .fill(if self.project_grid_view {
                                            Palette::BG_ELEVATED
                                        } else {
                                            Palette::BG_PANEL
                                        })
                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(vec2(26.0, 24.0)),
                                    )
                                    .on_hover_text("Grid View")
                                    .clicked()
                                {
                                    self.project_grid_view = true;
                                }

                                if self.hub_tab != HubTab::Recent {
                                    egui::ComboBox::from_id_salt("bbe_hub_sort_combo")
                                        .width(126.0)
                                        .selected_text(format!(
                                            "Sort by: {}",
                                            self.project_sort_mode.label()
                                        ))
                                        .show_ui(ui, |ui| {
                                            for mode in [
                                                ProjectSortMode::LastModified,
                                                ProjectSortMode::Name,
                                                ProjectSortMode::Created,
                                            ] {
                                                if ui
                                                    .selectable_label(
                                                        self.project_sort_mode == mode,
                                                        mode.label(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.project_sort_mode = mode;
                                                }
                                            }
                                        });
                                }
                            });
                        });
                        ui.add_space(8.0);

                        if self.project_grid_view {
                            let gap = 8.0_f32;
                            let cols = (((avail_w + gap) / (150.0 + gap)).floor() as usize)
                                .clamp(1, 4);
                            let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32))
                                / (cols as f32))
                                .floor()
                                .max(1.0);
                            let total_items = sorted_entries.len() + 1;
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                let mut idx = 0usize;
                                while idx < total_items {
                                    let row_end = (idx + cols).min(total_items);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                        for i in idx..row_end {
                                            if i > idx {
                                                ui.add_space(gap);
                                            }
                                            if i < sorted_entries.len() {
                                                let entry = &sorted_entries[i];
                                                render_hub_project_card(
                                                    ui,
                                                    entry,
                                                    card_w,
                                                    now_unix,
                                                    active_menu_target.as_deref()
                                                        == Some(entry.dir_name.as_str()),
                                                    "grid",
                                                    &mut to_open,
                                                    &mut to_toggle_menu,
                                                );
                                            } else if render_create_new_project_card(
                                                ui, card_w, 98.0,
                                            ) {
                                                open_create_modal = true;
                                            }
                                        }
                                    });
                                    idx = row_end;
                                    if idx < total_items {
                                        ui.add_space(gap);
                                    }
                                }
                            });
                        } else {
                            let gap = 8.0_f32;
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                for entry in &sorted_entries {
                                    render_hub_project_list_row(
                                        ui,
                                        entry,
                                        now_unix,
                                        active_menu_target.as_deref()
                                            == Some(entry.dir_name.as_str()),
                                        &mut to_open,
                                        &mut to_toggle_menu,
                                    );
                                    ui.add_space(gap);
                                }
                                if render_create_new_project_card(ui, avail_w, 46.0) {
                                    open_create_modal = true;
                                }
                            });
                        }

                        ui.add_space(24.0);
                    });

                if switch_to_recent {
                    self.hub_tab = HubTab::Recent;
                    self.project_menu_open = None;
                }
                if open_create_modal {
                    self.project_menu_open = None;
                    self.create_project_modal = true;
                }

                let menu_anchor_id = Id::new("bbe_hub_context_menu_anchor");
                if let Some((proj, anchor)) = to_toggle_menu {
                    if self.project_menu_open.as_deref() == Some(proj.as_str()) {
                        self.project_menu_open = None;
                    } else {
                        self.project_menu_open = Some(proj);
                        ctx.data_mut(|d| d.insert_temp(menu_anchor_id, anchor));
                    }
                }

                if let Some(menu_proj) = self.project_menu_open.clone() {
                    let stored_anchor = ctx
                        .data(|d| d.get_temp::<Pos2>(menu_anchor_id))
                        .unwrap_or_else(|| pos2(screen.right() - 180.0, 96.0));
                    let menu_pos = pos2(
                        (stored_anchor.x - 148.0).clamp(screen.left() + 8.0, (screen.right() - 168.0).max(8.0)),
                        stored_anchor.y.clamp(screen.top() + 8.0, (screen.bottom() - 220.0).max(8.0)),
                    );
                    let is_fav = self
                        .cached_project_entries
                        .iter()
                        .find(|e| e.dir_name == menu_proj)
                        .is_some_and(|e| e.manifest.favorite);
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
                                    ui.set_width(156.0);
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
                                            icons::STAR,
                                            if is_fav { "Unfavorite" } else { "Favorite" },
                                            if is_fav { Palette::AMBER } else { Palette::TEXT_PRIMARY },
                                        ) {
                                            let _ = self
                                                .storage
                                                .set_project_favorite(&menu_proj, !is_fav);
                                            self.refresh_projects_cache();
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

                if let Some(p) = to_open {
                    self.open_project_async(&p);
                }
            });
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, fps: f32, actions: &mut Vec<StudioAction>) {
        let now = ctx.input(|i| i.time);
        if self.fps_last_update_time < 0.0 || (now - self.fps_last_update_time) >= 0.30 {
            self.fps_last_update_time = now;
            self.fps_text_cache.clear();
            let _ = std::fmt::Write::write_fmt(&mut self.fps_text_cache, format_args!("{fps:.0} fps"));
        }
        if self.cached_top_proj_key != self.active_project {
            self.cached_top_proj_key = self.active_project.clone();
            let proj_name = self.active_project.as_deref().unwrap_or("Project");
            self.cached_top_proj_label.clear();
            let _ = std::fmt::Write::write_fmt(
                &mut self.cached_top_proj_label,
                format_args!("{}  {proj_name}", icons::ARROW_LEFT),
            );
        }
        self.hamburger_opened_this_frame = false;
        TopBottomPanel::top("bbe_top_menu_bar")
            .exact_height(40.0)
            .frame(
                Frame::new()
                    .fill(Palette::BG_BAR)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(10, 6)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect();
                let bar_h = 28.0_f32;
                let narrow = bar_rect.width() < 760.0;
                let compact = bar_rect.width() < 660.0;
                let item_gap = if compact { 4.0_f32 } else { 5.0_f32 };
                let right_reserved = if bar_rect.width() >= 540.0 {
                    if compact {
                        78.0_f32
                    } else if narrow {
                        84.0_f32
                    } else {
                        96.0_f32
                    }
                } else {
                    36.0_f32
                };
                let center_cluster_w = if compact {
                    238.0_f32
                } else if narrow {
                    268.0_f32
                } else {
                    316.0_f32
                };
                let left_tools_w = 2.0 + 28.0 * 3.0 + item_gap * 4.0;
                let avail_proj_w = (bar_rect.width()
                    - left_tools_w
                    - center_cluster_w
                    - right_reserved
                    - 10.0)
                    .max(36.0);
                let max_proj_w = if compact {
                    76.0_f32
                } else if narrow {
                    96.0_f32
                } else {
                    148.0_f32
                }
                .min(avail_proj_w);

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = item_gap;

                    let max_chars = ((max_proj_w - 18.0) / 6.2).floor().max(4.0) as usize;
                    let proj_label = truncate_label(&self.cached_top_proj_label, max_chars);
                    let hub_btn = ui
                        .scope(|ui| {
                            ui.set_max_width(max_proj_w);
                            ui.add(
                                Button::new(
                                    RichText::new(proj_label)
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .truncate()
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(vec2(0.0, bar_h)),
                            )
                            .on_hover_text("Return to Project Hub")
                        })
                        .inner;
                    if hub_btn.clicked() {
                        if self.settings.confirm_before_quit || self.dirty {
                            self.confirm_quit_open = true;
                        } else {
                            if self.playtest_running {
                                self.stop_playtest(actions);
                            }
                            self.active_project = None;
                            self.project_name.clear();
                            self.reset_camera_focus_lock();
                            self.refresh_projects_cache();
                        }
                        return;
                    }

                    ui.add_space(2.0);
                    let can_undo = self.undo_stack.can_undo();
                    if ui
                        .add_enabled(
                            can_undo,
                            Button::new(RichText::new(icons::UNDO_2).size(12.0).color(if can_undo {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_MUTED
                            }))
                            .fill(if can_undo {
                                Palette::BG_SURFACE
                            } else {
                                Palette::BG_BAR
                            })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if can_undo {
                                    Palette::BORDER
                                } else {
                                    Palette::ROW_SEP
                                },
                            ))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(28.0, bar_h)),
                        )
                        .on_hover_text("Undo (Ctrl+Z)")
                        .clicked()
                    {
                        self.undo();
                    }
                    let can_redo = self.undo_stack.can_redo();
                    if ui
                        .add_enabled(
                            can_redo,
                            Button::new(RichText::new(icons::REDO_2).size(12.0).color(if can_redo {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_MUTED
                            }))
                            .fill(if can_redo {
                                Palette::BG_SURFACE
                            } else {
                                Palette::BG_BAR
                            })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if can_redo {
                                    Palette::BORDER
                                } else {
                                    Palette::ROW_SEP
                                },
                            ))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(28.0, bar_h)),
                        )
                        .on_hover_text("Redo (Ctrl+Shift+Z)")
                        .clicked()
                    {
                        self.redo();
                    }

                    let (save_rect, save_resp) =
                        ui.allocate_exact_size(vec2(28.0, bar_h), Sense::click());
                    if self.dirty {
                        ui.painter().rect_stroke(
                            save_rect.expand(2.5),
                            CornerRadius::same(8),
                            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
                            egui::StrokeKind::Outside,
                        );
                        ui.painter().rect_stroke(
                            save_rect.expand(1.0),
                            CornerRadius::same(7),
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 64)),
                            egui::StrokeKind::Outside,
                        );
                    }
                    let save_fill = if self.dirty {
                        if save_resp.hovered() {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                        } else {
                            Palette::BG_ACTIVE
                        }
                    } else if save_resp.hovered() {
                        Palette::BG_HOVER
                    } else {
                        Palette::BG_SURFACE
                    };
                    let save_stroke = if self.dirty {
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 210))
                    } else {
                        Stroke::new(1.0_f32, Palette::BORDER)
                    };
                    ui.painter()
                        .rect_filled(save_rect, CornerRadius::same(6), save_fill);
                    ui.painter().rect_stroke(
                        save_rect,
                        CornerRadius::same(6),
                        save_stroke,
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        save_rect.center(),
                        Align2::CENTER_CENTER,
                        icons::SAVE,
                        FontId::proportional(12.5),
                        if self.dirty || save_resp.hovered() {
                            Color32::WHITE
                        } else {
                            Palette::TEXT_SECONDARY
                        },
                    );
                    if save_resp
                        .on_hover_text(if self.dirty {
                            "Save Scene (Unsaved Changes, Ctrl+S)"
                        } else {
                            "Save Scene (Ctrl+S)"
                        })
                        .clicked()
                    {
                        self.save_active_scene();
                    }
                    ui.add_space(4.0);
                    let (exp_rect, exp_resp) =
                        ui.allocate_exact_size(vec2(bar_h, bar_h), Sense::click());
                    let exp_fill = if self.export_modal_open {
                        Palette::ACCENT.gamma_multiply(0.28)
                    } else if exp_resp.hovered() {
                        Palette::BG_ELEVATED
                    } else {
                        Color32::TRANSPARENT
                    };
                    let exp_stroke = if self.export_modal_open {
                        Stroke::new(1.0_f32, Palette::ACCENT)
                    } else if exp_resp.hovered() {
                        Stroke::new(1.0_f32, Palette::BORDER)
                    } else {
                        Stroke::NONE
                    };
                    ui.painter()
                        .rect_filled(exp_rect, CornerRadius::same(6), exp_fill);
                    ui.painter().rect_stroke(
                        exp_rect,
                        CornerRadius::same(6),
                        exp_stroke,
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        exp_rect.center(),
                        Align2::CENTER_CENTER,
                        icons::PACKAGE,
                        FontId::proportional(12.5),
                        if self.export_modal_open || exp_resp.hovered() {
                            Color32::WHITE
                        } else {
                            Palette::TEXT_SECONDARY
                        },
                    );
                    if exp_resp.on_hover_text("Export Game").clicked() {
                        self.export_modal_open = true;
                        self.export_last_status = None;
                    }

                    let free_w = (ui.available_width() - right_reserved - center_cluster_w).max(0.0);
                    let center_pad = if compact {
                        (free_w * 0.45).max(2.0)
                    } else {
                        (free_w * 0.48).max(4.0)
                    };
                    ui.add_space(center_pad);

                    let pill_inner_h = bar_h - 4.0;
                    let transport_btn_w = if compact { 24.0_f32 } else { 26.0_f32 };
                    Frame::new()
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(3, 2))
                        .show(ui, |ui| {
                            ui.set_height(pill_inner_h);
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                ui.spacing_mut().button_padding = vec2(
                                    if compact {
                                        4.0
                                    } else if narrow {
                                        5.0
                                    } else {
                                        8.0
                                    },
                                    0.0,
                                );
                                let shader_active = self.shader_mode_active;
                                let script_active = !shader_active && self.script_mode_active;
                                let ui_active = !shader_active && !script_active && self.ui_mode_active;
                                let game_active = !shader_active && !script_active && !ui_active && (self.game_mode_active || self.playtest_running);
                                let home_active = !shader_active && !script_active && !ui_active && !game_active;

                                for (idx, lbl, active) in [
                                    (0u8, "Home", home_active),
                                    (1, "UI", ui_active),
                                    (2, "Game", game_active),
                                    (3, "Shader", shader_active),
                                    (4, "Script", script_active),
                                ] {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(lbl).size(10.5).color(if active {
                                                    Color32::WHITE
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
                                            .min_size(vec2(0.0, pill_inner_h)),
                                        )
                                        .clicked()
                                    {
                                        match idx {
                                            0 => {
                                                self.script_mode_active = false;
                                                self.shader_mode_active = false;
                                                self.ui_mode_active = false;
                                                self.game_mode_active = false;
                                                self.playtest_window_mode = PlaytestWindowMode::Windowed;
                                                self.top_ribbon_tab = 0;
                                                self.workspace_mode = WorkspaceMode::Mode3D;
                                            }
                                            1 => {
                                                self.script_mode_active = false;
                                                self.shader_mode_active = false;
                                                self.game_mode_active = false;
                                                self.ui_mode_active = !self.ui_mode_active;
                                                self.top_ribbon_tab = if self.ui_mode_active { 1 } else { 0 };
                                            }
                                            2 => {
                                                self.script_mode_active = false;
                                                self.shader_mode_active = false;
                                                self.ui_mode_active = false;
                                                self.game_mode_active = true;
                                                self.playtest_window_mode = PlaytestWindowMode::Windowed;
                                                self.ui_anim_preview_time = 0.0;
                                                self.top_ribbon_tab = 2;
                                                self.bump_scene_revision();
                                            }
                                            3 => {
                                                self.ui_mode_active = false;
                                                self.game_mode_active = false;
                                                self.script_mode_active = false;
                                                self.shader_mode_active = !self.shader_mode_active;
                                                self.top_ribbon_tab = if self.shader_mode_active { 3 } else { 0 };
                                            }
                                            4 => {
                                                self.ui_mode_active = false;
                                                self.game_mode_active = false;
                                                self.shader_mode_active = false;
                                                self.script_mode_active = !self.script_mode_active;
                                                self.top_ribbon_tab = if self.script_mode_active { 4 } else { 0 };
                                            }
                                            _ => {}
                                        }
                                    }
                                    if idx == 2 {
                                        let is_fs = game_active
                                            && self.playtest_window_mode == PlaytestWindowMode::Fullscreen;
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(icons::MAXIMIZE_2)
                                                        .size(10.0)
                                                        .color(if is_fs || game_active {
                                                            Color32::WHITE
                                                        } else {
                                                            Palette::TEXT_MUTED
                                                        }),
                                                )
                                                .fill(if is_fs {
                                                    Palette::ACCENT
                                                } else {
                                                    Color32::TRANSPARENT
                                                })
                                                .stroke(Stroke::NONE)
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(18.0, pill_inner_h)),
                                            )
                                            .on_hover_text("Fullscreen Game View")
                                            .clicked()
                                        {
                                            self.script_mode_active = false;
                                            self.shader_mode_active = false;
                                            self.ui_mode_active = false;
                                            self.game_mode_active = true;
                                            self.top_ribbon_tab = 2;
                                            self.playtest_window_mode = PlaytestWindowMode::Fullscreen;
                                            self.bump_scene_revision();
                                        }
                                    }
                                }
                            });
                        });

                    ui.add_space(if compact {
                        4.0
                    } else if narrow {
                        6.0
                    } else {
                        10.0
                    });

                    Frame::new()
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(3, 2))
                        .show(ui, |ui| {
                            ui.set_height(pill_inner_h);
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                ui.spacing_mut().button_padding = vec2(0.0, 0.0);
                                let is_playing = self.playtest_running && !self.playtest_paused;
                                let play_col = if is_playing {
                                    Color32::WHITE
                                } else {
                                    Palette::TEXT_PRIMARY
                                };
                                let play_fill = if is_playing {
                                    Palette::BG_ACTIVE
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::PLAY).size(12.0).color(play_col),
                                        )
                                        .fill(play_fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(transport_btn_w, pill_inner_h)),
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

                                let pause_col = if self.playtest_paused {
                                    Color32::WHITE
                                } else {
                                    Palette::TEXT_MUTED
                                };
                                let pause_fill = if self.playtest_paused {
                                    Palette::BG_ACTIVE
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::PAUSE).size(11.5).color(pause_col),
                                        )
                                        .fill(pause_fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(transport_btn_w, pill_inner_h)),
                                    )
                                    .on_hover_text("Pause")
                                    .clicked()
                                {
                                    self.toggle_pause_playtest(actions);
                                }

                                let stop_col = if self.playtest_running {
                                    Color32::WHITE
                                } else {
                                    Palette::TEXT_MUTED
                                };
                                let stop_fill = if self.playtest_running {
                                    Palette::BG_ACTIVE
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::SQUARE).size(10.5).color(stop_col),
                                        )
                                        .fill(stop_fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(transport_btn_w, pill_inner_h)),
                                    )
                                    .on_hover_text("Stop")
                                    .clicked()
                                {
                                    if self.playtest_running {
                                        self.stop_playtest(actions);
                                    }
                                }
                            });
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (menu_rect, menu_resp) =
                            ui.allocate_exact_size(vec2(28.0, bar_h), Sense::click());
                        let menu_fill = if self.hamburger_menu_open {
                            Palette::BG_ACTIVE
                        } else if menu_resp.hovered() {
                            Palette::BG_HOVER
                        } else {
                            Palette::BG_SURFACE
                        };
                        let menu_stroke = if self.hamburger_menu_open {
                            Stroke::new(1.0_f32, Palette::BORDER_BRIGHT)
                        } else {
                            Stroke::new(1.0_f32, Palette::BORDER)
                        };
                        ui.painter()
                            .rect_filled(menu_rect, CornerRadius::same(6), menu_fill);
                        ui.painter().rect_stroke(
                            menu_rect,
                            CornerRadius::same(6),
                            menu_stroke,
                            egui::StrokeKind::Inside,
                        );
                        let cx = menu_rect.center().x;
                        let cy = menu_rect.center().y;
                        let line_stroke = Stroke::new(1.5_f32, Palette::TEXT_PRIMARY);
                        for dy in [-4.0_f32, 0.0, 4.0] {
                            ui.painter().line_segment(
                                [pos2(cx - 6.0, cy + dy), pos2(cx + 6.0, cy + dy)],
                                line_stroke,
                            );
                        }
                        self.hamburger_btn_rect = Some(menu_rect);
                        if menu_resp.on_hover_text("Studio Menu").clicked() {
                            self.hamburger_menu_open = !self.hamburger_menu_open;
                            self.hamburger_opened_this_frame = self.hamburger_menu_open;
                        }
                        if bar_rect.width() >= 540.0 {
                            ui.label(
                                RichText::new(self.fps_text_cache.as_str())
                                    .size(10.0)
                                    .color(Palette::TEXT_MUTED),
                            );
                        }
                    });
                });
            });
    }

    fn render_status_bar(&mut self, ctx: &egui::Context, backend_label: &str) {
        if self.console_logs.is_empty() {
            self.error_log_count = 0;
        }
        let sel_count = self.scene.effective_selected_ids().len();
        let node_count = self.scene.nodes.len();
        let left_key = (self.gizmo_mode, sel_count, node_count);
        if self.cached_status_left_key != left_key {
            self.cached_status_left_key = left_key;
            let tool_name = match self.gizmo_mode {
                GizmoMode::Select => "Select tool",
                GizmoMode::Move => "Move tool",
                GizmoMode::Rotate => "Rotate tool",
                GizmoMode::Scale => "Scale tool",
            };
            self.cached_status_left.clear();
            let _ = std::fmt::Write::write_fmt(
                &mut self.cached_status_left,
                format_args!("{tool_name}  |  {sel_count} selected  |  {node_count} nodes  |"),
            );
        }

        let diag_count = self.syntax_diagnostics.len();
        let syntax_ok = diag_count == 0;
        let script_name_ref = match self.active_script_tab {
            ScriptTab::Main => "main",
            ScriptTab::File => self
                .active_script_file_path
                .as_deref()
                .unwrap_or("script"),
            ScriptTab::None => "none",
            ScriptTab::Node(id) => self
                .scene
                .node_by_id(id)
                .map(|n| n.name.as_str())
                .unwrap_or("main"),
        };
        if self.cached_status_script_key.0 != self.active_script_tab
            || self.cached_status_script_key.1 != script_name_ref
            || self.cached_status_script_key.2 != diag_count
        {
            self.cached_status_script_key = (
                self.active_script_tab,
                script_name_ref.to_string(),
                diag_count,
            );
            self.cached_status_script.clear();
            if self.active_script_tab == ScriptTab::None {
                self.cached_status_script.push_str("No script");
            } else {
                let base = if script_name_ref.to_ascii_lowercase().ends_with(".bb") && script_name_ref.len() > 3 {
                    &script_name_ref[..script_name_ref.len() - 3]
                } else {
                    script_name_ref
                };
                if syntax_ok {
                    let _ = std::fmt::Write::write_fmt(
                        &mut self.cached_status_script,
                        format_args!("{base}.bb OK"),
                    );
                } else {
                    let _ = std::fmt::Write::write_fmt(
                        &mut self.cached_status_script,
                        format_args!("{base}.bb ({diag_count} err)"),
                    );
                }
            }
        }

        let error_count = diag_count + self.error_log_count;
        if self.cached_status_output_key != error_count {
            self.cached_status_output_key = error_count;
            self.cached_status_output.clear();
            if error_count > 0 {
                let _ = std::fmt::Write::write_fmt(
                    &mut self.cached_status_output,
                    format_args!("Output ({error_count})"),
                );
            } else {
                self.cached_status_output.push_str("Output");
            }
        }

        TopBottomPanel::bottom("bbe_status_bar")
            .exact_height(24.0)
            .frame(
                Frame::new()
                    .fill(Palette::BG_BAR)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(10, 2)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let scene_tag = if self.dirty {
                        format!("{}*", self.active_scene_name)
                    } else {
                        self.active_scene_name.clone()
                    };
                    ui.label(
                        RichText::new(scene_tag)
                            .size(9.5)
                            .strong()
                            .color(if self.dirty {
                                Color32::WHITE
                            } else {
                                Palette::TEXT_SECONDARY
                            }),
                    );
                    ui.label(RichText::new("|").size(9.5).color(Palette::BORDER_BRIGHT));
                    ui.label(
                        RichText::new(self.cached_status_left.as_str())
                            .size(9.5)
                            .color(Palette::TEXT_MUTED),
                    );

                    let script_col = if !syntax_ok {
                        Palette::DANGER
                    } else if self.script_mode_active {
                        Color32::WHITE
                    } else {
                        Palette::TEXT_MUTED
                    };
                    if ui
                        .add(
                            Button::new(
                                RichText::new(self.cached_status_script.as_str())
                                    .size(9.5)
                                    .color(script_col),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Toggle Center Script Editor")
                        .clicked()
                    {
                        self.script_mode_active = !self.script_mode_active;
                    }

                    ui.label(RichText::new("|").size(9.5).color(Palette::BORDER_BRIGHT));
                    let anim_active = self.is_animator_active();
                    let (anim_rect, anim_resp) =
                        ui.allocate_exact_size(vec2(22.0, 18.0), Sense::click());
                    let anim_fill = if anim_active {
                        Palette::BG_ACTIVE
                    } else if anim_resp.hovered() {
                        Palette::BG_HOVER
                    } else {
                        Palette::BG_SURFACE
                    };
                    let anim_border = if anim_active {
                        Palette::ACCENT
                    } else {
                        Palette::BORDER
                    };
                    ui.painter()
                        .rect_filled(anim_rect, CornerRadius::same(4), anim_fill);
                    ui.painter().rect_stroke(
                        anim_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, anim_border),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        anim_rect.center(),
                        Align2::CENTER_CENTER,
                        icons::CLAPPERBOARD,
                        FontId::proportional(10.5),
                        if anim_active || anim_resp.hovered() {
                            Color32::WHITE
                        } else {
                            Palette::TEXT_MUTED
                        },
                    );
                    if anim_resp.on_hover_text("BludosMate").clicked() {
                        self.toggle_animator_status_button();
                    }

                    let bottom_restore = self.bottom_rail_panels();
                    if !bottom_restore.is_empty() {
                        for panel_id in bottom_restore {
                            let (btn_rect, btn_resp) =
                                ui.allocate_exact_size(vec2(22.0, 18.0), Sense::click());
                            let fill = if btn_resp.hovered() {
                                Palette::BG_HOVER
                            } else {
                                Palette::BG_SURFACE
                            };
                            ui.painter()
                                .rect_filled(btn_rect, CornerRadius::same(4), fill);
                            ui.painter().rect_stroke(
                                btn_rect,
                                CornerRadius::same(4),
                                Stroke::new(1.0_f32, Palette::BORDER),
                                egui::StrokeKind::Inside,
                            );
                            let is_output = panel_id == DockPanelId::Output;
                            ui.painter().text(
                                btn_rect.center(),
                                Align2::CENTER_CENTER,
                                panel_id.icon(),
                                FontId::proportional(10.5),
                                if (is_output && error_count > 0) || btn_resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    Palette::TEXT_MUTED
                                },
                            );
                            if is_output && error_count > 0 {
                                ui.painter().circle_filled(
                                    pos2(btn_rect.right() - 3.5, btn_rect.top() + 3.5),
                                    2.2,
                                    Palette::DANGER,
                                );
                            }
                            let hover_label = if is_output {
                                self.cached_status_output.clone()
                            } else {
                                format!("Restore {}", panel_id.title())
                            };
                            if btn_resp.on_hover_text(hover_label).clicked() {
                                self.restore_panel(panel_id);
                            }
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

    pub fn close_animator(&mut self) {
        crate::animator::stop_animator_and_restore_pose(self);
        self.animator_fullscreen = false;
        self.animator_split_mode = false;
        if self.bottom_expanded && self.bottom_tab == BottomTab::Animator {
            self.set_bottom_expanded(false);
        }
    }

    fn toggle_animator_status_button(&mut self) {
        if self.animator_split_mode
            || self.animator_fullscreen
            || (self.bottom_expanded && self.bottom_tab == BottomTab::Animator)
        {
            self.close_animator();
        } else {
            self.animator_split_mode = true;
            self.animator_fullscreen = false;
        }
    }

    fn render_hamburger_menu(&mut self, ctx: &egui::Context) {
        if !self.hamburger_menu_open {
            return;
        }
        let screen = ctx.screen_rect();
        let menu_w = 232.0_f32;
        let est_h = 296.0_f32;
        let anchor = if let Some(btn) = self.hamburger_btn_rect {
            pos2(btn.right() - menu_w, btn.bottom() + 4.0)
        } else {
            pos2(screen.right() - menu_w - 8.0, screen.top() + 42.0)
        };
        let popup_pos = pos2(
            anchor
                .x
                .clamp(screen.left() + 6.0, (screen.right() - menu_w - 6.0).max(screen.left() + 6.0)),
            anchor
                .y
                .clamp(screen.top() + 6.0, (screen.bottom() - est_h - 6.0).max(screen.top() + 6.0)),
        );

        let mut close_menu = false;
        let area_resp = Area::new(Id::new("bbe_hamburger_menu"))
            .order(Order::Foreground)
            .fixed_pos(popup_pos)
            .interactable(true)
            .show(ctx, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                Frame::new()
                    .fill(Palette::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 12.0);
                        ScrollArea::vertical()
                            .id_salt("bbe_hamburger_menu_scroll")
                            .max_height(280.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 2.0;

                                if hamburger_menu_row(
                                    ui,
                                    icons::PACKAGE,
                                    "Export Game...",
                                    false,
                                ) {
                                    self.export_modal_open = true;
                                    self.export_last_status = None;
                                    close_menu = true;
                                }
                                if hamburger_menu_row(
                                    ui,
                                    icons::LINK,
                                    "MCP Server (AI Link)...",
                                    self.mcp_stats.running,
                                ) {
                                    self.mcp_modal_open = true;
                                    self.mcp_status_notice = None;
                                    if let Some(id) = &self.mcp_identity {
                                        self.mcp_public_url_buf = id.public_url.clone();
                                        self.mcp_relay_url_buf = id.relay_base_url.clone();
                                    }
                                    close_menu = true;
                                }
                                if hamburger_menu_row(
                                    ui,
                                    icons::SLIDERS_HORIZONTAL,
                                    "Project Settings",
                                    false,
                                ) {
                                    self.project_settings_open = true;
                                    close_menu = true;
                                }
                                if hamburger_menu_row(ui, icons::SETTINGS, "Studio Settings", false) {
                                    self.settings_modal = true;
                                    close_menu = true;
                                }

                                hamburger_menu_divider(ui);

                                if hamburger_menu_row(
                                    ui,
                                    icons::BOX,
                                    "Import 3D Model (.glb / .fbx / .obj)",
                                    false,
                                ) {
                                    self.pending_import_request = true;
                                    self.pending_import_kind = Some(ImportRequestKind::Model3D);
                                    close_menu = true;
                                }
                                if hamburger_menu_row(
                                    ui,
                                    icons::PACKAGE,
                                    "Import Asset Pack (.bbpak / .zip)",
                                    false,
                                ) {
                                    self.pending_import_request = true;
                                    self.pending_import_kind = Some(ImportRequestKind::AssetPack);
                                    close_menu = true;
                                }

                                hamburger_menu_divider(ui);

                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("PANELS")
                                        .size(9.0)
                                        .strong()
                                        .color(Palette::TEXT_MUTED),
                                );
                                ui.add_space(1.0);

                                for panel_id in [
                                    DockPanelId::Explorer,
                                    DockPanelId::Files,
                                    DockPanelId::Properties,
                                                            DockPanelId::Spline,
                                    DockPanelId::World,
                                    DockPanelId::Output,
                                ] {
                                    let is_open = self.is_panel_open(panel_id);
                                    if hamburger_menu_row(
                                        ui,
                                        panel_id.icon(),
                                        panel_id.title(),
                                        is_open,
                                    ) {
                                        self.toggle_panel(panel_id);
                                    }
                                }

                                hamburger_menu_divider(ui);

                                if hamburger_menu_row(
                                    ui,
                                    icons::ROTATE_CCW,
                                    "Reset Panel Layout",
                                    false,
                                ) {
                                    self.reset_panel_layout();
                                    close_menu = true;
                                }
                            });
                    });
            });

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            close_menu = true;
        }
        if !self.hamburger_opened_this_frame {
            let clicked_outside = ctx.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !area_resp.response.rect.contains(p)
                            && !self.hamburger_btn_rect.is_some_and(|b| b.contains(p))
                    })
            });
            if clicked_outside {
                close_menu = true;
            }
        }
        if close_menu {
            self.hamburger_menu_open = false;
        }
    }

    fn apply_color_target_rgba_no_undo(&mut self, target: &ColorTarget, rgba: [f32; 4]) {
        let rgb = [rgba[0], rgba[1], rgba[2]];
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
            ColorTarget::EnvVolumetricFogColor => {
                self.scene.environment.volumetric_fog.color = rgb;
                self.scene.environment.volumetric_fog.preset = 4;
            }
            ColorTarget::EnvVolumetricCloudColor => {
                self.scene.environment.volumetric_clouds.color = rgb;
                self.scene.environment.volumetric_clouds.preset = 4;
            }
            ColorTarget::NodeVolumetricCloudColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.volumetric_cloud.color = rgb;
                    node.volumetric_cloud.preset = 5;
                }
            }
            ColorTarget::NodeSprite2DColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.node_2d.color = rgba;
                }
            }
            ColorTarget::NodeTilemap2DColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.tilemap_2d.color = rgba;
                }
            }
            ColorTarget::NodeParticleColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.particles.color = rgba;
                }
            }
            ColorTarget::NodeParticleEndColor(id) => {
                if let Some(node) = self.scene.node_by_id_mut(id) {
                    node.particles.end_color = rgba;
                }
            }
        }
        self.bump_scene_revision();
    }

    fn render_modals(&mut self, ctx: &egui::Context, actions: &mut Vec<StudioAction>) {
        self.render_project_load_modals(ctx);
        if let Some(mut picker) = self.color_picker.take() {
            let mut preview_rgba: Option<[f32; 4]> = None;
            let outcome = render_color_wheel_modal_with_preview(ctx, &mut picker, |rgba| {
                preview_rgba = Some(rgba);
            });
            if let Some(rgba) = preview_rgba {
                if self.color_picker_snapshot.is_none() {
                    self.color_picker_snapshot = Some(self.scene.clone());
                    self.color_picker_prev_dirty = self.dirty;
                }
                self.apply_color_target_rgba_no_undo(&picker.target, rgba);
                self.dirty = true;
            }
            match outcome {
                ColorPickerOutcome::Open => {
                    self.color_picker = Some(picker);
                }
                ColorPickerOutcome::Applied(rgb) => {
                    let final_rgba = [rgb[0], rgb[1], rgb[2], picker.state.alpha];
                    let orig = picker.state.original_rgb;
                    let orig_rgba = [orig[0], orig[1], orig[2], picker.state.original_alpha];
                    let changed = (0..4).any(|i| (final_rgba[i] - orig_rgba[i]).abs() > 1e-6);
                    if let Some(snapshot) = self.color_picker_snapshot.take() {
                        if changed {
                            self.undo_stack.push(snapshot);
                            self.apply_color_target_rgba_no_undo(&picker.target, final_rgba);
                            self.dirty = true;
                        } else {
                            self.apply_color_target_rgba_no_undo(&picker.target, orig_rgba);
                            self.dirty = self.color_picker_prev_dirty;
                        }
                    } else if changed {
                        self.push_undo();
                        self.apply_color_target_rgba_no_undo(&picker.target, final_rgba);
                        self.dirty = true;
                    }
                }
                ColorPickerOutcome::Cancelled => {
                    let orig = picker.state.original_rgb;
                    let orig_a = picker.state.original_alpha;
                    self.apply_color_target_rgba_no_undo(
                        &picker.target,
                        [orig[0], orig[1], orig[2], orig_a],
                    );
                    if self.color_picker_snapshot.take().is_some() {
                        self.dirty = self.color_picker_prev_dirty;
                    }
                }
            }
        }

        if self.add_node_popup_open {
            render_create_node_modal(self, ctx);
        }

        if self.missing_camera_modal {
            let mut close = false;
            let mut add_and_play = false;
            let outcome = show_draggable_modal(
                ctx,
                "bbe_missing_camera_modal",
                "Camera3D Required",
                vec2(340.0, 148.0),
                false,
                |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Playtest requires a Camera3D node in the scene.")
                            .size(11.0)
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Add an active Camera3D now to launch Playtest from its viewpoint.",
                        )
                        .size(10.0)
                        .color(Palette::TEXT_MUTED),
                    );
                },
                |ui| {
                    let add_btn = Button::new(
                        RichText::new(format!("{} Add Camera3D", icons::PLUS))
                            .size(10.5)
                            .strong()
                            .color(Palette::BG_DEEP),
                    )
                    .fill(Palette::ACCENT)
                    .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add_sized(vec2(126.0, 24.0), add_btn).clicked() {
                        add_and_play = true;
                    }
                    let cancel_btn = Button::new(
                        RichText::new("Cancel")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add_sized(vec2(68.0, 24.0), cancel_btn).clicked() {
                        close = true;
                    }
                },
            );
            if add_and_play {
                self.push_undo();
                let cam_id = self.scene.add_node(NodeKind::Camera, None);
                for node in &mut self.scene.nodes {
                    if node.kind == NodeKind::Camera {
                        node.camera.is_active = node.id == cam_id;
                    }
                }
                self.expand_ancestors(cam_id);
                self.selected_node_id = Some(cam_id);
                self.scene.select_node(Some(cam_id));
                self.dirty = true;
                self.bump_scene_revision();
                self.missing_camera_modal = false;
                self.start_playtest(actions);
            } else if close || outcome.closed {
                self.missing_camera_modal = false;
            }
        }

        if self.export_modal_open {
            let mut close_export = false;
            let mut trigger_export = false;
            let mut trigger_install: Option<PathBuf> = None;
            let mut trigger_rotate_key = false;
            let mut settings_changed = false;

            let templates_dir = self.storage.templates_dir();
            let _ = bbe_engine::game_export::install_bundled_templates(&templates_dir);
            let default_android_tpl = templates_dir.join("bbe-android-template.apk");
            let default_windows_tpl = templates_dir.join("bbe-windows-template.exe");
            let default_linux_tpl = templates_dir.join("bbe-linux-template");

            let resolved_android_tpl = if !self.project_settings.android_template_path.trim().is_empty() {
                PathBuf::from(self.project_settings.android_template_path.trim())
            } else if default_android_tpl.is_file() {
                default_android_tpl.clone()
            } else if let Some(self_apk) = &self.android_template_apk_path {
                self_apk.clone()
            } else {
                default_android_tpl.clone()
            };
            let resolved_windows_tpl = if self.project_settings.windows_template_path.trim().is_empty() {
                default_windows_tpl.clone()
            } else {
                PathBuf::from(self.project_settings.windows_template_path.trim())
            };
            let resolved_linux_tpl = if self.project_settings.linux_template_path.trim().is_empty() {
                default_linux_tpl.clone()
            } else {
                PathBuf::from(self.project_settings.linux_template_path.trim())
            };

            let active_proj = self
                .active_project
                .clone()
                .unwrap_or_else(|| self.project_settings.app_name.clone());
            let exports_dir = self.storage.exports_dir(&active_proj);
            let safe_app: String = self
                .project_settings
                .app_name
                .trim()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                .collect();
            let safe_app = if safe_app.is_empty() { "BbeGame".to_string() } else { safe_app };
            let ver_tag = self.project_settings.version_name.trim().to_string();
            let ver_tag = if ver_tag.is_empty() { "1.0.0" } else { &ver_tag };

            let default_out_path = match self.export_selected_target {
                ExportGameTarget::AndroidApk => {
                    if self.project_settings.export_use_gradle {
                        exports_dir.join(format!("{safe_app}-android-gradle"))
                    } else {
                        exports_dir.join(format!("{safe_app}-v{ver_tag}.apk"))
                    }
                }
                ExportGameTarget::WindowsExe => exports_dir.join(format!("{safe_app}-win64.zip")),
                ExportGameTarget::LinuxTarGz => exports_dir.join(format!("{safe_app}-linux-x86_64.tar.gz")),
                ExportGameTarget::BbpakArchive => exports_dir.join(format!("{safe_app}-v{ver_tag}.bbpak")),
            };
            if self.export_output_path.trim().is_empty() {
                self.export_output_path = default_out_path.display().to_string();
            }
            let out_path = PathBuf::from(self.export_output_path.trim());

            let pkg_valid = {
                let pkg = self.project_settings.package_id.trim();
                let segs: Vec<&str> = pkg.split('.').collect();
                segs.len() >= 2
                    && segs.iter().all(|seg| {
                        !seg.is_empty()
                            && seg.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                            && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    })
            };
            let app_valid = !self.project_settings.app_name.trim().is_empty();
            let can_export = app_valid && (self.export_selected_target != ExportGameTarget::AndroidApk || pkg_valid);

            let outcome = show_draggable_modal(
                ctx,
                "bbe_export_game_modal",
                "Export Game",
                vec2(540.0, 540.0),
                true,
                |ui| {
                    apply_input_visuals(ui);
                    // Target platform tabs
                    ui.horizontal(|ui| {
                        for (tgt, label) in [
                            (ExportGameTarget::AndroidApk, "Android (.apk)"),
                            (ExportGameTarget::WindowsExe, "Windows (.zip)"),
                            (ExportGameTarget::LinuxTarGz, "Linux (.tar.gz)"),
                            (ExportGameTarget::BbpakArchive, "BBE Pak (.bbpak)"),
                        ] {
                            let sel = self.export_selected_target == tgt;
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(label)
                                            .size(10.5)
                                            .strong()
                                            .color(if sel {
                                                Palette::BG_DEEP
                                            } else {
                                                Palette::TEXT_SECONDARY
                                            }),
                                    )
                                    .fill(if sel {
                                        Palette::ACCENT
                                    } else {
                                        Palette::BG_SURFACE
                                    })
                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(118.0, 24.0)),
                                )
                                .clicked()
                            {
                                self.export_selected_target = tgt;
                                self.export_output_path.clear();
                            }
                        }
                    });
                    ui.add_space(8.0);

                    egui::ScrollArea::vertical()
                        .max_height(330.0)
                        .show(ui, |ui| {
                            // Common identity fields
                            ui.label(
                                RichText::new("App Name")
                                    .size(10.0)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            let app_stroke = if app_valid {
                                Stroke::new(1.0_f32, Palette::BORDER)
                            } else {
                                Stroke::new(1.5_f32, Palette::DANGER)
                            };
                            egui::Frame::NONE
                                .stroke(app_stroke)
                                .corner_radius(CornerRadius::same(4))
                                .show(ui, |ui| {
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(
                                                &mut self.project_settings.app_name,
                                            )
                                            .desired_width(f32::INFINITY)
                                            .frame(false)
                                            .margin(egui::Margin::symmetric(8, 4)),
                                        )
                                        .changed()
                                    {
                                        settings_changed = true;
                                    }
                                });

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Version Name")
                                            .size(10.0)
                                            .color(Palette::TEXT_SECONDARY),
                                    );
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(
                                                &mut self.project_settings.version_name,
                                            )
                                            .desired_width(140.0),
                                        )
                                        .changed()
                                    {
                                        settings_changed = true;
                                    }
                                });
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Version Code")
                                            .size(10.0)
                                            .color(Palette::TEXT_SECONDARY),
                                    );
                                    let mut vc = self.project_settings.version_code.max(1);
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut vc)
                                                .range(1..=999_999)
                                                .speed(1),
                                        )
                                        .changed()
                                    {
                                        self.project_settings.version_code = vc;
                                        settings_changed = true;
                                    }
                                });
                            });

                            if self.export_selected_target == ExportGameTarget::AndroidApk {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Android Package Name")
                                        .size(10.0)
                                        .color(Palette::TEXT_SECONDARY),
                                );
                                let pkg_stroke = if pkg_valid {
                                    Stroke::new(1.0_f32, Palette::BORDER)
                                } else {
                                    Stroke::new(1.5_f32, Palette::DANGER)
                                };
                                egui::Frame::NONE
                                    .stroke(pkg_stroke)
                                    .corner_radius(CornerRadius::same(4))
                                    .show(ui, |ui| {
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(
                                                    &mut self.project_settings.package_id,
                                                )
                                                .desired_width(f32::INFINITY)
                                                .frame(false)
                                                .margin(egui::Margin::symmetric(8, 4))
                                                .hint_text("com.studio.mygame"),
                                            )
                                            .changed()
                                        {
                                            settings_changed = true;
                                        }
                                    });
                                if !pkg_valid {
                                    ui.label(
                                        RichText::new("! Use reverse-DNS format like com.studio.mygame")
                                            .size(9.5)
                                            .color(Palette::DANGER),
                                    );
                                }

                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Android Permissions")
                                        .size(10.0)
                                        .color(Palette::TEXT_SECONDARY),
                                );
                                const PERM_OPTIONS: &[(&str, &str)] = &[
                                    ("INTERNET", "android.permission.INTERNET"),
                                    ("VIBRATE", "android.permission.VIBRATE"),
                                    ("RECORD_AUDIO (Voice)", "android.permission.RECORD_AUDIO"),
                                    ("ACCESS_NETWORK_STATE", "android.permission.ACCESS_NETWORK_STATE"),
                                    ("WAKE_LOCK", "android.permission.WAKE_LOCK"),
                                ];
                                ui.horizontal_wrapped(|ui| {
                                    for &(label, perm) in PERM_OPTIONS {
                                        let mut has = self
                                            .project_settings
                                            .android_permissions
                                            .iter()
                                            .any(|p| p == perm);
                                        if ui.checkbox(&mut has, label).changed() {
                                            if has {
                                                self.project_settings
                                                    .android_permissions
                                                    .push(perm.to_string());
                                            } else {
                                                self.project_settings
                                                    .android_permissions
                                                    .retain(|p| p != perm);
                                            }
                                            settings_changed = true;
                                        }
                                    }
                                });

                                ui.add_space(8.0);
                                if ui
                                    .checkbox(
                                        &mut self.project_settings.export_use_gradle,
                                        "Export Gradle source project instead of fast (~5s) template APK",
                                    )
                                    .changed()
                                {
                                    settings_changed = true;
                                }

                                if !self.project_settings.export_use_gradle {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("APK signing")
                                            .size(10.0)
                                            .color(Palette::TEXT_SECONDARY),
                                    );
                                    egui::ComboBox::from_id_salt("bbe_export_signing")
                                        .selected_text(self.project_settings.export_signing.clone())
                                        .show_ui(ui, |ui| {
                                            for mode in ["debug", "project", "keystore"] {
                                                if ui
                                                    .selectable_label(
                                                        self.project_settings.export_signing == mode,
                                                        mode,
                                                    )
                                                    .clicked()
                                                {
                                                    self.project_settings.export_signing =
                                                        mode.to_string();
                                                    settings_changed = true;
                                                }
                                            }
                                        });
                                    if self.project_settings.export_signing == "keystore" {
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(
                                                    &mut self.project_settings.keystore_path,
                                                )
                                                .desired_width(f32::INFINITY)
                                                .hint_text("User keystore path (.jks / .keystore)"),
                                            )
                                            .changed()
                                        {
                                            settings_changed = true;
                                        }
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(
                                                    &mut self.project_settings.keystore_alias,
                                                )
                                                .desired_width(f32::INFINITY)
                                                .hint_text("Key alias"),
                                            )
                                            .changed()
                                        {
                                            settings_changed = true;
                                        }
                                        ui.label(
                                            RichText::new(
                                                "Set BBE_EXPORT_KEYSTORE_PASSWORD before exporting with a user keystore.",
                                            )
                                            .size(9.0)
                                            .color(Palette::TEXT_MUTED),
                                        );
                                    }
                                    ui.add_space(4.0);
                                    let exists = resolved_android_tpl.is_file();
                                    ui.label(
                                        RichText::new(if exists {
                                            format!("Template ready: {}", resolved_android_tpl.display())
                                        } else {
                                            format!(
                                                "Template missing: place bbe-android-template.apk at {}",
                                                resolved_android_tpl.display()
                                            )
                                        })
                                        .size(9.5)
                                        .color(if exists {
                                            Palette::SUCCESS
                                        } else {
                                            Palette::WARNING
                                        }),
                                    );
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(
                                                &mut self.project_settings.android_template_path,
                                            )
                                            .desired_width(f32::INFINITY)
                                            .hint_text("Optional custom bbe-android-template.apk path..."),
                                        )
                                        .changed()
                                    {
                                        settings_changed = true;
                                    }
                                    ui.add_space(4.0);
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(
                                                &mut self.project_settings.custom_icon_path,
                                            )
                                            .desired_width(f32::INFINITY)
                                            .hint_text("Optional custom app icon (.png) path (or place icon.png in project)..."),
                                        )
                                        .changed()
                                    {
                                        settings_changed = true;
                                    }

                                    ui.add_space(8.0);
                                    let vault_dir = self
                                        .signing_key_vault_dir
                                        .clone()
                                        .unwrap_or_else(bbe_engine::signing::default_external_key_vault_dir);
                                    let active_pkg = self.project_settings.package_id.trim().to_string();
                                    if !active_pkg.is_empty() && self.signing_key_checked_pkg != active_pkg {
                                        self.signing_key_checked_pkg = active_pkg.clone();
                                        self.signing_key_info =
                                            bbe_engine::signing::inspect_project_key(&vault_dir, &active_pkg);
                                    }
                                    egui::Frame::new()
                                        .fill(Palette::BG_SURFACE)
                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("APK Signing Key (Unique Per Project · Outside App Data)")
                                                        .size(10.0)
                                                        .strong()
                                                        .color(Palette::TEXT_PRIMARY),
                                                );
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    let btn_label = if self.signing_key_info.is_some() {
                                                        "Rotate Key"
                                                    } else {
                                                        "Generate Key"
                                                    };
                                                    if ui
                                                        .add_enabled(
                                                            !active_pkg.is_empty(),
                                                            Button::new(
                                                                RichText::new(btn_label)
                                                                    .size(9.5)
                                                                    .color(Palette::TEXT_PRIMARY),
                                                            )
                                                            .fill(Palette::BG_DEEP)
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                            .corner_radius(CornerRadius::same(4))
                                                            .min_size(vec2(78.0, 20.0)),
                                                        )
                                                        .clicked()
                                                    {
                                                        trigger_rotate_key = true;
                                                    }
                                                });
                                            });
                                            ui.add_space(3.0);
                                            if let Some(info) = &self.signing_key_info {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Encrypted key ready · {} · {}",
                                                        info.alias, info.algorithm
                                                    ))
                                                    .size(9.5)
                                                    .color(Palette::SUCCESS),
                                                );
                                                ui.label(
                                                    RichText::new(format!("SHA-256: {}", info.sha256_fingerprint))
                                                        .size(8.5)
                                                        .monospace()
                                                        .color(Palette::TEXT_SECONDARY),
                                                );
                                                ui.label(
                                                    RichText::new(format!("Vault: {}", info.vault_file_path))
                                                        .size(8.5)
                                                        .color(Palette::TEXT_MUTED),
                                                );
                                            } else {
                                                ui.label(
                                                    RichText::new(
                                                        "A unique encrypted ECDSA P-256 signing key will be auto-generated on export and saved outside app data so uninstalling never loses it.",
                                                    )
                                                    .size(9.0)
                                                    .color(Palette::TEXT_SECONDARY),
                                                );
                                                ui.label(
                                                    RichText::new(format!("Vault Dir: {}", vault_dir.display()))
                                                        .size(8.5)
                                                        .color(Palette::TEXT_MUTED),
                                                );
                                            }
                                        });
                                }
                            } else if self.export_selected_target == ExportGameTarget::WindowsExe {
                                ui.add_space(8.0);
                                let exists = resolved_windows_tpl.is_file();
                                ui.label(
                                    RichText::new(if exists {
                                        format!("Template ready: {}", resolved_windows_tpl.display())
                                    } else {
                                        format!(
                                            "Template missing: place bbe-windows-template.exe at {}",
                                            resolved_windows_tpl.display()
                                        )
                                    })
                                    .size(9.5)
                                    .color(if exists {
                                        Palette::SUCCESS
                                    } else {
                                        Palette::WARNING
                                    }),
                                );
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(
                                            &mut self.project_settings.windows_template_path,
                                        )
                                        .desired_width(f32::INFINITY)
                                        .hint_text("Optional custom bbe-windows-template.exe path..."),
                                    )
                                    .changed()
                                {
                                    settings_changed = true;
                                }
                            } else if self.export_selected_target == ExportGameTarget::LinuxTarGz {
                                ui.add_space(8.0);
                                let exists = resolved_linux_tpl.is_file();
                                ui.label(
                                    RichText::new(if exists {
                                        format!("Template ready: {}", resolved_linux_tpl.display())
                                    } else {
                                        format!(
                                            "Template missing: place bbe-linux-template at {}",
                                            resolved_linux_tpl.display()
                                        )
                                    })
                                    .size(9.5)
                                    .color(if exists {
                                        Palette::SUCCESS
                                    } else {
                                        Palette::WARNING
                                    }),
                                );
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(
                                            &mut self.project_settings.linux_template_path,
                                        )
                                        .desired_width(f32::INFINITY)
                                        .hint_text("Optional custom bbe-linux-template path..."),
                                    )
                                    .changed()
                                {
                                    settings_changed = true;
                                }
                            }

                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Output path")
                                    .size(10.0)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.export_output_path)
                                        .desired_width(f32::INFINITY)
                                        .hint_text(default_out_path.display().to_string()),
                                )
                                .changed()
                            {
                                settings_changed = false;
                            }
                            ui.label(
                                RichText::new(format!(
                                    "Orientation {} · {} FPS · {}",
                                    self.project_settings.orientation,
                                    self.project_settings.target_fps,
                                    self.project_settings.renderer_preference
                                ))
                                .size(9.5)
                                .color(Palette::TEXT_MUTED),
                            );
                            if self.export_in_progress {
                                ui.label(
                                    RichText::new("Export in progress...")
                                        .size(10.0)
                                        .color(Palette::ACCENT),
                                );
                            }

                            if let Some(status) = &self.export_last_status {
                                ui.add_space(6.0);
                                match status {
                                    Ok(msg) => {
                                        ui.label(
                                            RichText::new(msg)
                                                .size(10.0)
                                                .color(Palette::SUCCESS),
                                        );
                                    }
                                    Err(err) => {
                                        ui.label(
                                            RichText::new(format!("Export failed: {err}"))
                                                .size(10.0)
                                                .color(Palette::DANGER),
                                        );
                                    }
                                }
                            }
                        });
                },
                |ui| {
                    if ui
                        .add_enabled(
                            can_export,
                            Button::new(
                                RichText::new("Export Now")
                                    .size(11.0)
                                    .strong()
                                    .color(if can_export {
                                        Palette::BG_DEEP
                                    } else {
                                        Palette::TEXT_MUTED
                                    }),
                            )
                            .fill(if can_export {
                                Palette::ACCENT
                            } else {
                                Palette::BG_SURFACE
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(96.0, 26.0)),
                        )
                        .clicked()
                        && can_export
                    {
                        trigger_export = true;
                    }
                    if let Some(apk_p) = self.export_last_apk_path.clone() {
                        if apk_p.is_file()
                            && ui
                                .add(
                                    Button::new(
                                        RichText::new("Install APK")
                                            .size(11.0)
                                            .strong()
                                            .color(Palette::BG_DEEP),
                                    )
                                    .fill(Palette::SUCCESS)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(vec2(92.0, 26.0)),
                                )
                                .clicked()
                        {
                            trigger_install = Some(apk_p);
                        }
                    }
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
                            .min_size(vec2(68.0, 26.0)),
                        )
                        .clicked()
                    {
                        close_export = true;
                    }
                },
            );
            if outcome.closed {
                close_export = true;
            }
            if settings_changed {
                if let Some(proj) = self.active_project.clone() {
                    let _ = self.storage.save_project_settings(&proj, &self.project_settings);
                }
            }
            if trigger_export && can_export {
                let tpl_path = match self.export_selected_target {
                    ExportGameTarget::AndroidApk => resolved_android_tpl,
                    ExportGameTarget::WindowsExe => resolved_windows_tpl,
                    ExportGameTarget::LinuxTarGz => resolved_linux_tpl,
                    ExportGameTarget::BbpakArchive => PathBuf::new(),
                };
                self.export_in_progress = true;
                actions.push(StudioAction::ExportGame {
                    target: self.export_selected_target,
                    app_name: self.project_settings.app_name.trim().to_string(),
                    package_id: self.project_settings.package_id.trim().to_string(),
                    version_code: self.project_settings.version_code.max(1),
                    version_name: self.project_settings.version_name.trim().to_string(),
                    permissions: self.project_settings.android_permissions.clone(),
                    use_gradle: self.project_settings.export_use_gradle,
                    template_path: tpl_path,
                    out_path,
                });
            }
            if trigger_rotate_key {
                actions.push(StudioAction::RotateSigningKey {
                    package_id: self.project_settings.package_id.trim().to_string(),
                    app_name: self.project_settings.app_name.trim().to_string(),
                });
            }
            if let Some(apk_path) = trigger_install {
                actions.push(StudioAction::InstallExportedApk { apk_path });
            }
            if close_export {
                self.export_modal_open = false;
            }
        }

        if self.mcp_modal_open {
            let mut close_mcp = false;
            let mut toggle_enabled: Option<bool> = None;
            let mut save_public_url: Option<String> = None;
            let mut save_relay_url: Option<String> = None;
            let mut rotate_token = false;
            let prev_status_notice = self.mcp_status_notice.clone();
            let mut next_status_notice: Option<String> = None;

            let title = format!("{}  MCP Server", icons::SERVER);
            let is_running = self.mcp_stats.running;
            let bound_port = self.mcp_stats.bound_port;
            let total_requests = self.mcp_stats.total_requests;
            let last_tool = self.mcp_stats.last_tool.clone();
            let last_error = self.mcp_stats.last_error.clone();
            let relay_connected = self.mcp_stats.relay_connected;
            let relay_quota_used = self.mcp_stats.relay_quota_used;
            let relay_quota_limit = self.mcp_stats.relay_quota_limit;
            let lan_ip = if self.mcp_stats.lan_ip.is_empty() {
                "127.0.0.1".to_string()
            } else {
                self.mcp_stats.lan_ip.clone()
            };

            let effective_id = self.mcp_identity.clone().map(|mut id| {
                if bound_port != 0 {
                    id.port = bound_port;
                }
                id
            });

            let outcome = show_draggable_modal(
                ctx,
                "bbe_mcp_modal",
                &title,
                vec2(620.0, 396.0),
                false,
                |ui| {
                    let body_rect = ui.max_rect();
                    let sidebar_w = if body_rect.width() < 460.0 {
                        116.0_f32
                    } else {
                        136.0_f32
                    };
                    let sidebar_rect = Rect::from_min_max(
                        body_rect.min,
                        pos2(
                            (body_rect.left() + sidebar_w).min(body_rect.right() - 140.0),
                            body_rect.max.y,
                        ),
                    );
                    let divider_x = sidebar_rect.right() + 6.0;
                    let content_rect = Rect::from_min_max(
                        pos2((divider_x + 8.0).min(body_rect.right()), body_rect.min.y),
                        body_rect.max,
                    );

                    ui.painter().line_segment(
                        [
                            pos2(divider_x, body_rect.top()),
                            pos2(divider_x, body_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, Palette::BORDER),
                    );

                    // Left sidebar: Live status card + 3 clean tabs
                    ui.scope_builder(UiBuilder::new().max_rect(sidebar_rect), |ui| {
                        ui.shrink_clip_rect(sidebar_rect);
                        ui.spacing_mut().item_spacing.y = 4.0;

                        let status_col = if is_running {
                            Palette::SUCCESS
                        } else {
                            Palette::TEXT_MUTED
                        };
                        Frame::new()
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 3.5, status_col);
                                    ui.label(
                                        RichText::new(if is_running { "LIVE" } else { "OFFLINE" })
                                            .size(10.5)
                                            .strong()
                                            .color(status_col),
                                    );
                                    if is_running && bound_port != 0 {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!(":{bound_port}"))
                                                        .size(10.0)
                                                        .monospace()
                                                        .color(Palette::TEXT_MUTED),
                                                );
                                            },
                                        );
                                    }
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("43 Tools · 7 Docs")
                                        .size(9.5)
                                        .color(Palette::TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("Calls: {total_requests}"))
                                        .size(9.5)
                                        .monospace()
                                        .color(Palette::TEXT_MUTED),
                                );
                                if !last_tool.is_empty() {
                                    ui.label(
                                        RichText::new(format!("Last: {last_tool}"))
                                            .size(9.0)
                                            .monospace()
                                            .color(Palette::ACCENT),
                                    );
                                }
                            });

                        ui.add_space(4.0);
                        let tabs: [(u8, &str, &str); 3] = [
                            (0, icons::LINK, "Connect"),
                            (1, icons::TERMINAL, "AI Clients"),
                            (2, icons::SHIELD, "Relay & Key"),
                        ];
                        for (idx, icon, label) in tabs {
                            let selected = self.mcp_modal_tab == idx;
                            let row_w = ui.available_width();
                            let (btn_rect, resp) =
                                ui.allocate_exact_size(vec2(row_w, 28.0), Sense::click());
                            let fill = if selected {
                                Palette::BG_ACTIVE
                            } else if resp.hovered() {
                                Palette::BG_HOVER
                            } else {
                                Palette::BG_PANEL
                            };
                            ui.painter()
                                .rect_filled(btn_rect, CornerRadius::same(6), fill);
                            if selected {
                                ui.painter().rect_stroke(
                                    btn_rect,
                                    CornerRadius::same(6),
                                    Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let fg = if selected {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_SECONDARY
                            };
                            ui.painter().text(
                                pos2(btn_rect.left() + 10.0, btn_rect.center().y),
                                Align2::LEFT_CENTER,
                                icon,
                                FontId::proportional(11.5),
                                if selected { Palette::ACCENT } else { fg },
                            );
                            ui.painter().text(
                                pos2(btn_rect.left() + 28.0, btn_rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(11.0),
                                fg,
                            );
                            if resp.clicked() {
                                self.mcp_modal_tab = idx;
                                self.mcp_confirm_rotate = false;
                            }
                        }
                    });

                    // Right content area
                    if content_rect.width() > 40.0 {
                        ui.scope_builder(UiBuilder::new().max_rect(content_rect), |ui| {
                            ui.shrink_clip_rect(content_rect);
                            ScrollArea::vertical()
                                .id_salt(("bbe_mcp_content_scroll", self.mcp_modal_tab))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width((ui.available_width() - 4.0).max(180.0));
                                    ui.spacing_mut().item_spacing.y = 8.0;

                                    let Some(id) = effective_id.as_ref() else {
                                        Frame::new()
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::same(12))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(
                                                        "Initializing permanent device MCP identity...",
                                                    )
                                                    .size(11.5)
                                                    .color(Palette::TEXT_SECONDARY),
                                                );
                                            });
                                        return;
                                    };

                                    let primary_url = id.primary_permanent_url(&lan_ip);
                                    let masked_url = {
                                        if let Some((base, _tok)) = primary_url.split_once("?token=") {
                                            format!("{base}?token=••••••••••••••••")
                                        } else {
                                            primary_url.clone()
                                        }
                                    };
                                    let displayed_url = if self.mcp_token_visible {
                                        primary_url.clone()
                                    } else {
                                        masked_url
                                    };

                                    match self.mcp_modal_tab {
                                        0 => {
                                            // TAB 0: CONNECT
                                            let has_public_url = id.permanent_public_url().is_some();
                                            let has_relay_url = id.permanent_relay_url().is_some();
                                            let is_https = primary_url.starts_with("https://");

                                            // Status header (compact, zero text overlap with Stop/Start button)
                                            Frame::new()
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::same(10))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.vertical(|ui| {
                                                            ui.spacing_mut().item_spacing.y = 2.0;
                                                            ui.label(
                                                                RichText::new(if is_running {
                                                                    "MCP Server Running"
                                                                } else {
                                                                    "MCP Server Stopped"
                                                                })
                                                                .size(11.5)
                                                                .strong()
                                                                .color(Palette::TEXT_PRIMARY),
                                                            );
                                                            let (status_txt, status_col) = if has_public_url {
                                                                (
                                                                    format!(
                                                                        "{} · Custom Link · :{}",
                                                                        if is_https { "HTTPS" } else { "HTTP" },
                                                                        id.port
                                                                    ),
                                                                    if is_https {
                                                                        Palette::SUCCESS
                                                                    } else {
                                                                        Palette::WARNING
                                                                    },
                                                                )
                                                            } else if has_relay_url {
                                                                let capped = relay_quota_limit > 0 && relay_quota_used >= relay_quota_limit;
                                                                let tag = if relay_quota_limit > 0 {
                                                                    if capped {
                                                                        "Public Tunnel [LIMITED] · Daily Cap Reached"
                                                                    } else if relay_connected {
                                                                        "Public Tunnel [LIMITED] · Live"
                                                                    } else {
                                                                        "Public Tunnel [LIMITED] · Connecting"
                                                                    }
                                                                } else if relay_connected {
                                                                    "Relay Live"
                                                                } else {
                                                                    "Relay Connecting"
                                                                };
                                                                (
                                                                    format!("HTTPS · {tag} · :{}", id.port),
                                                                    if capped {
                                                                        Palette::DANGER
                                                                    } else if relay_connected {
                                                                        Palette::SUCCESS
                                                                    } else {
                                                                        Palette::WARNING
                                                                    },
                                                                )
                                                            } else {
                                                                (
                                                                    format!("HTTP · LAN {lan_ip}:{}", id.port),
                                                                    Palette::WARNING,
                                                                )
                                                            };
                                                            ui.label(
                                                                RichText::new(status_txt)
                                                                    .size(9.5)
                                                                    .monospace()
                                                                    .color(status_col),
                                                            );
                                                        });
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                let is_on = id.enabled || is_running;
                                                                let (btn_lbl, btn_fill, btn_stroke, btn_fg) = if is_on {
                                                                    (
                                                                        format!("{} Stop Server", icons::POWER),
                                                                        Color32::from_rgba_unmultiplied(
                                                                            Palette::DANGER.r(),
                                                                            Palette::DANGER.g(),
                                                                            Palette::DANGER.b(),
                                                                            32,
                                                                        ),
                                                                        Palette::DANGER,
                                                                        Palette::DANGER,
                                                                    )
                                                                } else {
                                                                    (
                                                                        format!("{} Start Server", icons::POWER),
                                                                        Color32::from_rgba_unmultiplied(
                                                                            Palette::SUCCESS.r(),
                                                                            Palette::SUCCESS.g(),
                                                                            Palette::SUCCESS.b(),
                                                                            34,
                                                                        ),
                                                                        Palette::SUCCESS,
                                                                        Palette::SUCCESS,
                                                                    )
                                                                };
                                                                let pwr_btn = Button::new(
                                                                    RichText::new(btn_lbl)
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(btn_fg),
                                                                )
                                                                .fill(btn_fill)
                                                                .stroke(Stroke::new(1.0_f32, btn_stroke))
                                                                .corner_radius(CornerRadius::same(6));
                                                                if ui
                                                                    .add_sized(vec2(104.0, 28.0), pwr_btn)
                                                                    .clicked()
                                                                {
                                                                    toggle_enabled = Some(!is_on);
                                                                }
                                                            },
                                                        );
                                                    });
                                                    if !has_public_url && has_relay_url && relay_quota_limit > 0 {
                                                        let remaining = relay_quota_limit.saturating_sub(relay_quota_used);
                                                        let rem_frac = (remaining as f32 / relay_quota_limit as f32).clamp(0.0, 1.0);
                                                        let fmt_k = |n: u64| -> String {
                                                            if n >= 1000 {
                                                                format!("{:.1}k", n as f64 / 1000.0)
                                                            } else {
                                                                n.to_string()
                                                            }
                                                        };
                                                        let bar_col = if rem_frac <= 0.05 {
                                                            Palette::DANGER
                                                        } else if rem_frac <= 0.20 {
                                                            Palette::WARNING
                                                        } else {
                                                            Palette::TEXT_PRIMARY
                                                        };
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new("Daily Public Tunnel Usage [LIMITED]")
                                                                    .size(9.0)
                                                                    .color(Palette::TEXT_MUTED),
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(Align::Center),
                                                                |ui| {
                                                                    ui.label(
                                                                        RichText::new(format!(
                                                                            "{} / {} left today",
                                                                            fmt_k(remaining),
                                                                            fmt_k(relay_quota_limit)
                                                                        ))
                                                                        .size(9.0)
                                                                        .monospace()
                                                                        .color(bar_col),
                                                                    );
                                                                },
                                                            );
                                                        });
                                                        let (bar_rect, _) = ui.allocate_exact_size(
                                                            vec2(ui.available_width(), 4.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().rect_filled(
                                                            bar_rect,
                                                            CornerRadius::same(2),
                                                            Palette::BG_ELEVATED,
                                                        );
                                                        let fill_w = (bar_rect.width() * rem_frac).max(0.0);
                                                        if fill_w > 0.5 {
                                                            let fill_rect = Rect::from_min_size(
                                                                bar_rect.min,
                                                                vec2(fill_w, bar_rect.height()),
                                                            );
                                                            ui.painter().rect_filled(
                                                                fill_rect,
                                                                CornerRadius::same(2),
                                                                bar_col,
                                                            );
                                                        }
                                                    }
                                                });

                                            // Endpoint card
                                            Frame::new()
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::same(10))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("Endpoint")
                                                                .size(11.0)
                                                                .strong()
                                                                .color(Palette::TEXT_PRIMARY),
                                                        );
                                                        ui.add_space(4.0);
                                                        Frame::new()
                                                            .fill(Palette::BG_DEEP)
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                            .corner_radius(CornerRadius::same(4))
                                                            .inner_margin(Margin::symmetric(6, 1))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new(&id.device_id)
                                                                        .size(10.0)
                                                                        .monospace()
                                                                        .strong()
                                                                        .color(Palette::ACCENT),
                                                                );
                                                            });
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                let eye_icon = if self.mcp_token_visible {
                                                                    icons::EYE_OFF
                                                                } else {
                                                                    icons::EYE
                                                                };
                                                                let eye_lbl = if self.mcp_token_visible {
                                                                    format!("{eye_icon} Hide")
                                                                } else {
                                                                    format!("{eye_icon} Reveal")
                                                                };
                                                                let eye_btn = Button::new(
                                                                    RichText::new(eye_lbl)
                                                                        .size(10.0)
                                                                        .color(Palette::TEXT_SECONDARY),
                                                                )
                                                                .fill(Palette::BG_PANEL)
                                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                                .corner_radius(CornerRadius::same(5));
                                                                if ui
                                                                    .add_sized(vec2(66.0, 24.0), eye_btn)
                                                                    .clicked()
                                                                {
                                                                    self.mcp_token_visible =
                                                                        !self.mcp_token_visible;
                                                                }
                                                            },
                                                        );
                                                    });

                                                    ui.add_space(4.0);
                                                    Frame::new()
                                                        .fill(Palette::BG_DEEP)
                                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                        .corner_radius(CornerRadius::same(6))
                                                        .inner_margin(Margin::symmetric(8, 6))
                                                        .show(ui, |ui| {
                                                            ui.set_width(ui.available_width());
                                                            ScrollArea::horizontal()
                                                                .id_salt("bbe_mcp_url_hscroll")
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        RichText::new(&displayed_url)
                                                                            .size(10.5)
                                                                            .monospace()
                                                                            .color(Palette::TEXT_PRIMARY),
                                                                    );
                                                                });
                                                        });

                                                    ui.add_space(6.0);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                        let copy_link_btn = Button::new(
                                                            RichText::new(format!(
                                                                "{} Copy Link",
                                                                icons::COPY
                                                            ))
                                                            .size(10.5)
                                                            .strong()
                                                            .color(Palette::BG_DEEP),
                                                        )
                                                        .fill(Palette::ACCENT)
                                                        .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                                                        .corner_radius(CornerRadius::same(6));
                                                        if ui
                                                            .add_sized(vec2(108.0, 28.0), copy_link_btn)
                                                            .clicked()
                                                        {
                                                            ctx.copy_text(primary_url.clone());
                                                            next_status_notice = Some(
                                                                "Copied MCP link.".to_string(),
                                                            );
                                                        }

                                                        let copy_json_btn = Button::new(
                                                            RichText::new(format!(
                                                                "{} Claude JSON",
                                                                icons::CODE
                                                            ))
                                                            .size(10.5)
                                                            .color(Palette::TEXT_PRIMARY),
                                                        )
                                                        .fill(Palette::BG_PANEL)
                                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                                                        .corner_radius(CornerRadius::same(6));
                                                        if ui
                                                            .add_sized(vec2(114.0, 28.0), copy_json_btn)
                                                            .clicked()
                                                        {
                                                            ctx.copy_text(id.claude_config_json(&lan_ip));
                                                            next_status_notice = Some(
                                                                "Copied Claude JSON.".to_string(),
                                                            );
                                                        }

                                                        let copy_id_btn = Button::new(
                                                            RichText::new(format!(
                                                                "{} ID",
                                                                icons::COPY
                                                            ))
                                                            .size(10.0)
                                                            .color(Palette::TEXT_SECONDARY),
                                                        )
                                                        .fill(Palette::BG_PANEL)
                                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                        .corner_radius(CornerRadius::same(6));
                                                        if ui
                                                            .add_sized(vec2(48.0, 28.0), copy_id_btn)
                                                            .clicked()
                                                        {
                                                            ctx.copy_text(id.device_id.clone());
                                                            next_status_notice = Some(
                                                                "Copied Device ID.".to_string(),
                                                            );
                                                        }

                                                        if has_public_url || has_relay_url {
                                                            let lan_btn = Button::new(
                                                                RichText::new("LAN")
                                                                    .size(10.0)
                                                                    .color(Palette::TEXT_SECONDARY),
                                                            )
                                                            .fill(Palette::BG_PANEL)
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                            .corner_radius(CornerRadius::same(6));
                                                            if ui
                                                                .add_sized(vec2(44.0, 28.0), lan_btn)
                                                                .clicked()
                                                            {
                                                                ctx.copy_text(id.permanent_local_url(&lan_ip));
                                                                next_status_notice = Some(
                                                                    "Copied LAN link.".to_string(),
                                                                );
                                                            }
                                                        }
                                                    });
                                                });

                                            // Attach Custom Public HTTPS Link card (ngrok / Cloudflare / Tailscale / custom domain)
                                            Frame::new()
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::same(10))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("Public HTTPS Link")
                                                                .size(11.0)
                                                                .strong()
                                                                .color(Palette::TEXT_PRIMARY),
                                                        );
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                ui.label(
                                                                    RichText::new("ngrok · Cloudflare · Tailscale")
                                                                        .size(9.0)
                                                                        .color(Palette::TEXT_MUTED),
                                                                );
                                                            },
                                                        );
                                                    });
                                                    ui.add_space(4.0);
                                                    ui.horizontal(|ui| {
                                                        let show_clear = !self.mcp_public_url_buf.trim().is_empty()
                                                            || has_public_url;
                                                        let btns_w = if show_clear { 128.0 } else { 70.0 };
                                                        let input_w = (ui.available_width() - btns_w).max(120.0);
                                                        let te_resp = ui.add_sized(
                                                            vec2(input_w, 26.0),
                                                            egui::TextEdit::singleline(
                                                                &mut self.mcp_public_url_buf,
                                                            )
                                                            .hint_text("https://your-domain.ngrok-free.app")
                                                            .font(FontId::monospace(10.0)),
                                                        );
                                                        if te_resp.lost_focus()
                                                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                                        {
                                                            save_public_url = Some(
                                                                self.mcp_public_url_buf.trim().to_string(),
                                                            );
                                                        }

                                                        let attach_btn = Button::new(
                                                            RichText::new("Attach")
                                                                .size(10.0)
                                                                .strong()
                                                                .color(Palette::BG_DEEP),
                                                        )
                                                        .fill(Palette::ACCENT)
                                                        .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                                                        .corner_radius(CornerRadius::same(5));
                                                        if ui.add_sized(vec2(60.0, 26.0), attach_btn).clicked() {
                                                            save_public_url = Some(
                                                                self.mcp_public_url_buf.trim().to_string(),
                                                            );
                                                        }

                                                        if show_clear {
                                                            let clear_btn = Button::new(
                                                                RichText::new("Clear")
                                                                    .size(10.0)
                                                                    .color(Palette::TEXT_SECONDARY),
                                                            )
                                                            .fill(Palette::BG_PANEL)
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                            .corner_radius(CornerRadius::same(5));
                                                            if ui.add_sized(vec2(52.0, 26.0), clear_btn).clicked() {
                                                                self.mcp_public_url_buf.clear();
                                                                save_public_url = Some(String::new());
                                                            }
                                                        }
                                                    });
                                                });
                                        }
                                        1 => {
                                            // TAB 1: AI CLIENTS (payloads built lazily on click — zero per-frame allocations)
                                            let cards: [(u8, &str, &str, &str, &str); 4] = [
                                                (
                                                    0,
                                                    "Claude Desktop / Web",
                                                    "claude_desktop_config.json or Connectors",
                                                    "Copy JSON",
                                                    "Copied Claude JSON.",
                                                ),
                                                (
                                                    1,
                                                    "Cursor / Windsurf",
                                                    "~/.cursor/mcp.json",
                                                    "Copy JSON",
                                                    "Copied Cursor JSON.",
                                                ),
                                                (
                                                    2,
                                                    "Gemini CLI",
                                                    "~/.gemini/settings.json",
                                                    "Copy JSON",
                                                    "Copied Gemini CLI JSON.",
                                                ),
                                                (
                                                    3,
                                                    "cURL Ping",
                                                    "JSON-RPC initialize test",
                                                    "Copy cURL",
                                                    "Copied cURL command.",
                                                ),
                                            ];

                                            for (kind, card_title, card_desc, btn_txt, notice) in cards {
                                                Frame::new()
                                                    .fill(Palette::BG_SURFACE)
                                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                    .corner_radius(CornerRadius::same(7))
                                                    .inner_margin(Margin::symmetric(10, 8))
                                                    .show(ui, |ui| {
                                                        ui.set_width(ui.available_width());
                                                        ui.horizontal(|ui| {
                                                            ui.vertical(|ui| {
                                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                                ui.label(
                                                                    RichText::new(card_title)
                                                                        .size(11.0)
                                                                        .strong()
                                                                        .color(Palette::TEXT_PRIMARY),
                                                                );
                                                                ui.label(
                                                                    RichText::new(card_desc)
                                                                        .size(9.5)
                                                                        .color(Palette::TEXT_MUTED),
                                                                );
                                                            });
                                                            ui.with_layout(
                                                                Layout::right_to_left(Align::Center),
                                                                |ui| {
                                                                    let copy_btn = Button::new(
                                                                        RichText::new(format!(
                                                                            "{} {btn_txt}",
                                                                            icons::COPY
                                                                        ))
                                                                        .size(10.0)
                                                                        .color(Palette::TEXT_PRIMARY),
                                                                    )
                                                                    .fill(Palette::BG_PANEL)
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        Palette::BORDER_BRIGHT,
                                                                    ))
                                                                    .corner_radius(CornerRadius::same(5));
                                                                    if ui
                                                                        .add_sized(vec2(92.0, 26.0), copy_btn)
                                                                        .clicked()
                                                                    {
                                                                        let payload = match kind {
                                                                            0 => id.claude_config_json(&lan_ip),
                                                                            1 => format!(
                                                                                "{{\n  \"mcpServers\": {{\n    \"bludos-bitten-engine\": {{\n      \"url\": \"{primary_url}\",\n      \"headers\": {{\n        \"Authorization\": \"Bearer {}\"\n      }}\n    }}\n  }}\n}}",
                                                                                id.bearer_token
                                                                            ),
                                                                            2 => format!(
                                                                                "{{\n  \"mcpServers\": {{\n    \"bludos-bitten-engine\": {{\n      \"httpUrl\": \"{primary_url}\",\n      \"headers\": {{\n        \"Authorization\": \"Bearer {}\"\n      }}\n    }}\n  }}\n}}",
                                                                                id.bearer_token
                                                                            ),
                                                                            _ => format!(
                                                                                "curl -sS -X POST \"{primary_url}\" -H \"Content-Type: application/json\" -H \"Authorization: Bearer {}\" -d '{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{}}}}'",
                                                                                id.bearer_token
                                                                            ),
                                                                        };
                                                                        ctx.copy_text(payload);
                                                                        next_status_notice =
                                                                            Some(notice.to_string());
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    });
                                            }
                                        }
                                        _ => {
                                            // TAB 2: RELAY & KEY
                                            Frame::new()
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::same(10))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("Self-Hosted Relay")
                                                                .size(11.0)
                                                                .strong()
                                                                .color(Palette::TEXT_PRIMARY),
                                                        );
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                let (badge_col, badge_txt) = if relay_connected {
                                                                    (Palette::SUCCESS, "CONNECTED")
                                                                } else if id.permanent_relay_url().is_some() {
                                                                    (Palette::WARNING, "CONNECTING")
                                                                } else {
                                                                    (Palette::TEXT_MUTED, "OFF")
                                                                };
                                                                ui.label(
                                                                    RichText::new(badge_txt)
                                                                        .size(9.5)
                                                                        .strong()
                                                                        .color(badge_col),
                                                                );
                                                            },
                                                        );
                                                    });
                                                    ui.label(
                                                        RichText::new("Cloudflare Worker or self-hosted bbe-mcp-relay URL (free 100k/day [LIMITED]).")
                                                            .size(9.5)
                                                            .color(Palette::TEXT_MUTED),
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut self.mcp_relay_url_buf,
                                                        )
                                                        .hint_text("https://bbe-mcp-relay.<subdomain>.workers.dev")
                                                        .font(FontId::monospace(10.5))
                                                        .desired_width(f32::INFINITY),
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.horizontal(|ui| {
                                                        let save_btn = Button::new(
                                                            RichText::new(format!(
                                                                "{} Save Relay",
                                                                icons::CHECK
                                                            ))
                                                            .size(10.5)
                                                            .strong()
                                                            .color(Palette::BG_DEEP),
                                                        )
                                                        .fill(Palette::ACCENT)
                                                        .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                                                        .corner_radius(CornerRadius::same(5));
                                                        if ui.add_sized(vec2(104.0, 26.0), save_btn).clicked() {
                                                            save_relay_url = Some(
                                                                self.mcp_relay_url_buf.trim().to_string(),
                                                            );
                                                        }

                                                        if !self.mcp_relay_url_buf.trim().is_empty()
                                                            || id.permanent_relay_url().is_some()
                                                        {
                                                            let clear_btn = Button::new(
                                                                RichText::new("Clear")
                                                                    .size(10.0)
                                                                    .color(Palette::TEXT_SECONDARY),
                                                            )
                                                            .fill(Palette::BG_PANEL)
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                            .corner_radius(CornerRadius::same(5));
                                                            if ui
                                                                .add_sized(vec2(64.0, 26.0), clear_btn)
                                                                .clicked()
                                                            {
                                                                self.mcp_relay_url_buf.clear();
                                                                save_relay_url = Some(String::new());
                                                            }
                                                        }
                                                    });
                                                });

                                            Frame::new()
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::same(10))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.label(
                                                        RichText::new("Secret Token")
                                                            .size(11.0)
                                                            .strong()
                                                            .color(Palette::TEXT_PRIMARY),
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.horizontal(|ui| {
                                                        if self.mcp_confirm_rotate {
                                                            let confirm_btn = Button::new(
                                                                RichText::new(format!(
                                                                    "{} Confirm Rotate",
                                                                    icons::REFRESH_CW
                                                                ))
                                                                .size(10.5)
                                                                .strong()
                                                                .color(Palette::BG_DEEP),
                                                            )
                                                            .fill(Palette::WARNING)
                                                            .stroke(Stroke::new(1.0_f32, Palette::WARNING))
                                                            .corner_radius(CornerRadius::same(5));
                                                            if ui
                                                                .add_sized(vec2(138.0, 28.0), confirm_btn)
                                                                .clicked()
                                                            {
                                                                self.mcp_confirm_rotate = false;
                                                                rotate_token = true;
                                                            }
                                                            let cancel_btn = Button::new(
                                                                RichText::new("Cancel")
                                                                    .size(10.0)
                                                                    .color(Palette::TEXT_SECONDARY),
                                                            )
                                                            .fill(Palette::BG_PANEL)
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                            .corner_radius(CornerRadius::same(5));
                                                            if ui
                                                                .add_sized(vec2(64.0, 28.0), cancel_btn)
                                                                .clicked()
                                                            {
                                                                self.mcp_confirm_rotate = false;
                                                            }
                                                        } else {
                                                            let rot_btn = Button::new(
                                                                RichText::new(format!(
                                                                    "{} Rotate Token",
                                                                    icons::REFRESH_CW
                                                                ))
                                                                .size(10.5)
                                                                .color(Palette::TEXT_PRIMARY),
                                                            )
                                                            .fill(Palette::BG_PANEL)
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                                                            .corner_radius(CornerRadius::same(5));
                                                            if ui
                                                                .add_sized(vec2(124.0, 28.0), rot_btn)
                                                                .clicked()
                                                            {
                                                                self.mcp_confirm_rotate = true;
                                                            }
                                                        }
                                                    });

                                                    if !id.vault_file_path.is_empty() {
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new("Documents/BludosBittenKeys")
                                                                    .size(9.5)
                                                                    .monospace()
                                                                    .color(Palette::TEXT_MUTED),
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(Align::Center),
                                                                |ui| {
                                                                    let cp_btn = Button::new(
                                                                        RichText::new("Copy Path")
                                                                            .size(9.5)
                                                                            .color(Palette::TEXT_SECONDARY),
                                                                    )
                                                                    .fill(Palette::BG_PANEL)
                                                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                                    .corner_radius(CornerRadius::same(4));
                                                                    if ui
                                                                        .add_sized(vec2(68.0, 22.0), cp_btn)
                                                                        .clicked()
                                                                    {
                                                                        ctx.copy_text(
                                                                            id.vault_file_path.clone(),
                                                                        );
                                                                        next_status_notice = Some(
                                                                            "Copied vault path.".to_string(),
                                                                        );
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    }
                                                });
                                        }
                                    }

                                    ui.add_space(4.0);
                                });
                        });
                    }
                },
                |ui| {
                    let done_btn = Button::new(
                        RichText::new("Done")
                            .size(10.5)
                            .strong()
                            .color(Palette::BG_DEEP),
                    )
                    .fill(Palette::ACCENT)
                    .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add_sized(vec2(68.0, 26.0), done_btn).clicked() {
                        close_mcp = true;
                    }

                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if let Some(err) = &last_error {
                            ui.label(
                                RichText::new(format!("Error: {err}"))
                                    .size(10.0)
                                    .color(Palette::DANGER),
                            );
                        } else if let Some(notice) = &prev_status_notice {
                            ui.label(
                                RichText::new(format!("{} {notice}", icons::CHECK))
                                    .size(10.0)
                                    .color(Palette::SUCCESS),
                            );
                        } else if bound_port != 0 {
                            ui.label(
                                RichText::new(format!("Local :{bound_port}"))
                                    .size(9.5)
                                    .monospace()
                                    .color(Palette::TEXT_MUTED),
                            );
                        }
                    });
                },
            );

            if let Some(notice) = next_status_notice {
                self.mcp_status_notice = Some(notice);
                ctx.request_repaint();
            }
            if outcome.closed {
                close_mcp = true;
            }
            if let Some(en) = toggle_enabled {
                actions.push(StudioAction::McpSetEnabled(en));
            }
            if let Some(url) = save_public_url {
                actions.push(StudioAction::McpSavePublicUrl(url));
            }
            if let Some(url) = save_relay_url {
                actions.push(StudioAction::McpSaveRelayUrl(url));
            }
            if rotate_token {
                actions.push(StudioAction::McpRotateToken);
            }
            if close_mcp {
                self.mcp_modal_open = false;
                self.mcp_confirm_rotate = false;
            }
        }
        if self.create_project_modal {
            let mut close = false;
            let mut create_now = false;
            let default_dir_str = self
                .storage
                .default_projects_dir()
                .to_string_lossy()
                .to_string();
            if self.new_project_dir.trim().is_empty() {
                self.new_project_dir = default_dir_str.clone();
            }
            let custom_parent_path = {
                let trimmed = self.new_project_dir.trim();
                if trimmed.is_empty() || trimmed == default_dir_str {
                    None
                } else {
                    Some(std::path::PathBuf::from(trimmed))
                }
            };
            let name_validation = self.storage.validate_new_project_name(
                &self.new_project_name,
                custom_parent_path.as_deref(),
            );
            let platform_valid = self.new_project_target_desktop || self.new_project_target_android;
            let can_create = name_validation.is_ok() && platform_valid;

            let outcome = show_draggable_modal(
                ctx,
                "bbe_create_project_modal",
                "New Project",
                vec2(420.0, 348.0),
                true,
                |ui| {
                    apply_input_visuals(ui);
                    ui.label(
                        RichText::new("Project Name")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(3.0);
                    let name_err = name_validation.as_ref().err();
                    let name_frame_stroke = if name_err.is_some() {
                        Stroke::new(1.5_f32, Palette::DANGER)
                    } else {
                        Stroke::new(1.0_f32, Palette::BORDER)
                    };
                    egui::Frame::NONE
                        .stroke(name_frame_stroke)
                        .corner_radius(CornerRadius::same(4))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_project_name)
                                    .desired_width(f32::INFINITY)
                                    .frame(false)
                                    .margin(egui::Margin::symmetric(8, 5))
                                    .hint_text("Enter project name..."),
                            );
                        });
                    if let Some(err_msg) = name_err {
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(format!("! {err_msg}"))
                                .size(10.0)
                                .color(Palette::DANGER),
                        );
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Project Directory")
                                .size(10.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("Default")
                                            .size(9.5)
                                            .color(Palette::TEXT_SECONDARY),
                                    )
                                    .fill(Palette::BG_SURFACE)
                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(vec2(52.0, 18.0)),
                                )
                                .clicked()
                            {
                                self.new_project_dir = default_dir_str.clone();
                            }
                        });
                    });
                    ui.add_space(3.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_project_dir)
                            .desired_width(f32::INFINITY)
                            .hint_text("Choose folder path..."),
                    );
                    let preview_dir = std::path::PathBuf::from(self.new_project_dir.trim())
                        .join(self.new_project_name.trim());
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!("Path: {}", preview_dir.to_string_lossy()))
                            .size(9.5)
                            .color(Palette::TEXT_MUTED),
                    );

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Target Platforms")
                                .size(10.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        let universal =
                            self.new_project_target_desktop && self.new_project_target_android;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let badge = if universal {
                                "Universal"
                            } else if self.new_project_target_desktop {
                                "Desktop Only"
                            } else if self.new_project_target_android {
                                "Android Only"
                            } else {
                                "Select at least one"
                            };
                            let badge_color = if platform_valid {
                                Palette::ACCENT
                            } else {
                                Palette::DANGER
                            };
                            ui.label(RichText::new(badge).size(9.5).strong().color(badge_color));
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.new_project_target_desktop, "Desktop (PC)");
                        ui.add_space(10.0);
                        ui.checkbox(&mut self.new_project_target_android, "Android");
                        ui.add_space(10.0);
                        let mut both =
                            self.new_project_target_desktop && self.new_project_target_android;
                        if ui.checkbox(&mut both, "Universal").changed() {
                            self.new_project_target_desktop = both;
                            self.new_project_target_android = both;
                        }
                    });
                    if !platform_valid {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("! Select at least one target platform.")
                                .size(10.0)
                                .color(Palette::DANGER),
                        );
                    }
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Target platforms can be changed later in Project Settings.")
                            .size(9.5)
                            .color(Palette::TEXT_MUTED),
                    );
                    if self.new_project_template == "2d_platformer" {
                        self.new_project_template = "empty_3d".to_string();
                    }
                },
                |ui| {
                    let create_btn = ui.add_enabled(
                        can_create,
                        Button::new(
                            RichText::new("Create & Open")
                                .size(11.0)
                                .strong()
                                .color(if can_create {
                                    Palette::BG_DEEP
                                } else {
                                    Palette::TEXT_MUTED
                                }),
                        )
                        .fill(if can_create {
                            Palette::ACCENT
                        } else {
                            Palette::BG_SURFACE
                        })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(104.0, 26.0)),
                    );
                    if create_btn.clicked() && can_create {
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
                            .min_size(vec2(68.0, 26.0)),
                        )
                        .clicked()
                    {
                        close = true;
                    }
                },
            );
            if outcome.closed {
                close = true;
            }
            if create_now && can_create {
                let name = self.new_project_name.trim().to_string();
                let tpl = self.new_project_template.clone();
                let desktop = self.new_project_target_desktop;
                let android = self.new_project_target_android;
                match self.storage.create_project_with_options(
                    &name,
                    &tpl,
                    custom_parent_path.as_deref(),
                    desktop,
                    android,
                ) {
                    Ok(settings) => {
                        self.open_created_project(settings, &tpl);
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
            let mut close = false;
            let mut apply_rename = false;
            let outcome = show_draggable_modal(
                ctx,
                "bbe_rename_project_modal",
                "Rename Project",
                vec2(292.0, 146.0),
                true,
                |ui| {
                    apply_input_visuals(ui);
                    ui.label(
                        RichText::new("New Project Name")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.rename_project_buf)
                            .desired_width(f32::INFINITY),
                    );
                },
                |ui| {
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
                },
            );
            if outcome.closed {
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
            let mut close = false;
            let mut create_scene = false;
            let outcome = show_draggable_modal(
                ctx,
                "bbe_new_scene_modal",
                "New Scene",
                vec2(292.0, 146.0),
                true,
                |ui| {
                    apply_input_visuals(ui);
                    ui.label(
                        RichText::new("Scene Name")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_scene_name)
                            .desired_width(f32::INFINITY),
                    );
                    if let Some(err) = self.new_scene_error.as_deref() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err).size(10.0).color(Palette::DANGER));
                    }
                },
                |ui| {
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
                        create_scene = true;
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
                },
            );
            if outcome.closed {
                close = true;
            }
            if create_scene {
                if let Some(proj) = self.active_project.clone() {
                    let name = self.new_scene_name.trim().to_string();
                    if name.is_empty() {
                        self.new_scene_error = Some("Scene name cannot be empty.".to_string());
                    } else if self.cached_scenes.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                        self.new_scene_error = Some(format!("Scene '{name}' already exists."));
                    } else {
                        if self.dirty {
                            self.save_active_scene();
                        }
                        self.new_scene_error = None;
                        let doc = SceneDocument::from_template(&name, "empty_3d");
                        if self.storage.save_scene(&proj, &name, &doc).is_ok() {
                            self.scene = doc;
                            self.active_scene_name = name;
                            self.scene_load_failed = false;
                            self.selected_node_id = self.scene.environment_id();
                            self.collapsed_nodes.clear();
                            self.explorer_search.clear();
                            self.undo_stack.clear();
                            self.dirty = false;
                            self.sync_ui_overlay_default();
                            self.active_script_tab = ScriptTab::Main;
                            self.syntax_cache_src.clear();
                            self.refresh_syntax_check();
                            self.refresh_project_assets_cache();
                            self.bump_scene_revision();
                            self.new_scene_modal = false;
                        }
                    }
                }
            } else if close {
                self.new_scene_modal = false;
                self.new_scene_error = None;
            }
        }

        if self.settings_modal {
            let changed = settings::render_studio_settings_modal(
                ctx,
                &mut self.settings_modal,
                &mut self.settings_tab,
                &mut self.settings,
            );
            if changed {
                self.settings_dirty = true;
                self.apply_settings();
            }
        }

        if self.project_settings_open {
            let proj_name = self
                .active_project
                .clone()
                .unwrap_or_else(|| self.project_settings.app_name.clone());
            let proj_path = self.storage.project_dir(&proj_name);
            let proj_path_str = proj_path.display().to_string();
            let mut export_requested = false;
            let mut create_splash_requested = false;
            let changed = settings::render_project_settings_modal(
                ctx,
                &mut self.project_settings_open,
                &mut self.project_settings_tab,
                &mut self.project_settings,
                &proj_path_str,
                &mut export_requested,
                &mut create_splash_requested,
            );
            if changed {
                let target_cast = self.project_settings.shadows_enabled;
                let target_bias = self.project_settings.shadow_bias.clamp(0.0001, 0.02);
                let target_dist = self.project_settings.shadow_distance.clamp(12.0, 120.0);
                let light_changed = self.scene.nodes.iter().any(|node| {
                    matches!(node.kind, NodeKind::SunLight | NodeKind::DirectionalLight)
                        && (node.light.cast_shadows != target_cast
                            || (node.light.shadow_bias - target_bias).abs() > f32::EPSILON
                            || (node.light.shadow_distance - target_dist).abs() > f32::EPSILON)
                });
                if light_changed {
                    self.push_undo();
                    for node in &mut self.scene.nodes {
                        if matches!(node.kind, NodeKind::SunLight | NodeKind::DirectionalLight) {
                            node.light.cast_shadows = target_cast;
                            node.light.shadow_bias = target_bias;
                            node.light.shadow_distance = target_dist;
                        }
                    }
                    self.dirty = true;
                }
                if let Err(e) = self
                    .storage
                    .save_project_settings(&proj_name, &self.project_settings)
                {
                    self.log_error(format!("Failed saving project.json: {e}"));
                }
                self.bump_scene_revision();
            }
            if create_splash_requested {
                let splash_name = {
                    let raw = self
                        .project_settings
                        .splash_scene
                        .trim()
                        .trim_end_matches(".json")
                        .trim_end_matches(".scene");
                    if raw.is_empty() {
                        "Splash".to_string()
                    } else {
                        raw.to_string()
                    }
                };
                if let Some(proj) = self.active_project.clone() {
                    if self.dirty {
                        let current_scene = self.active_scene_name.clone();
                        let _ = self.storage.save_scene(&proj, &current_scene, &self.scene);
                        self.dirty = false;
                    }
                    let mut splash_doc = self
                        .storage
                        .load_scene(&proj, &splash_name)
                        .unwrap_or_else(|_| {
                            let target_main = self.project_settings.main_scene.clone();
                            SceneDocument::new_ui_splash_scene(&splash_name, &target_main)
                        });
                    splash_doc.ui_only = true;
                    if let Err(e) = self.storage.save_scene(&proj, &splash_name, &splash_doc) {
                        self.log_error(format!("Failed saving splash scene '{splash_name}': {e}"));
                    } else {
                        self.project_settings.splash_scene = splash_name.clone();
                        let _ = self
                            .storage
                            .save_project_settings(&proj, &self.project_settings);
                        self.scene = splash_doc;
                        self.active_scene_name = splash_name.clone();
                        self.ui_mode_active = true;
                        self.script_mode_active = false;
                        self.shader_mode_active = false;
                        self.dirty = false;
                        self.bump_scene_revision();
                        self.log_info(format!(
                            "Opened UI+Script splash scene '{splash_name}' (3D pass disabled)."
                        ));
                    }
                }
                self.project_settings_open = false;
            }
            if export_requested {
                let out_path = proj_path.join(format!("{}.bbpak", self.project_settings.app_name));
                actions.push(StudioAction::ExportBbpak {
                    app_name: self.project_settings.app_name.clone(),
                    package_id: self.project_settings.package_id.clone(),
                    out_path,
                });
                self.project_settings_open = false;
            }
        }

        if self.save_prefab_modal {
            let mut close = false;
            let mut save_now = false;
            let outcome = show_draggable_modal(
                ctx,
                "bbe_save_prefab_modal",
                "Save Prefab",
                vec2(292.0, 146.0),
                true,
                |ui| {
                    apply_input_visuals(ui);
                    ui.label(
                        RichText::new("Prefab Name")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.prefab_name_buf)
                            .desired_width(f32::INFINITY),
                    );
                },
                |ui| {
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
                        save_now = true;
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
                },
            );
            if outcome.closed {
                close = true;
            }
            if save_now {
                if let (Some(proj), Some(sel_id)) =
                    (self.active_project.clone(), self.selected_node_id)
                {
                    let name = self.prefab_name_buf.clone();
                    match self
                        .storage
                        .save_prefab_subtree(&proj, &name, &self.scene, sel_id)
                    {
                        Ok(()) => {
                            let cleaned: String = name
                                .trim()
                                .chars()
                                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
                                .collect();
                            let safe = {
                                let trimmed = cleaned.trim();
                                if trimmed.is_empty() {
                                    "Untitled"
                                } else {
                                    trimmed
                                }
                            };
                            let rel_path = format!("prefabs/{safe}.json");
                            let needs_update = self.scene.node_by_id(sel_id).is_some_and(|n| {
                                n.prefab_source.as_deref() != Some(rel_path.as_str())
                            });
                            if needs_update {
                                self.push_undo();
                                if let Some(node) = self.scene.node_by_id_mut(sel_id) {
                                    node.prefab_source = Some(rel_path);
                                }
                                self.dirty = true;
                                self.bump_scene_revision();
                            }
                            self.refresh_project_assets_cache();
                            self.log_info(format!("Saved prefab '{name}'"));
                        }
                        Err(e) => self.log_error(format!("Prefab save failed: {e}")),
                    }
                }
                self.save_prefab_modal = false;
            } else if close {
                self.save_prefab_modal = false;
            }
        }

        if self.confirm_quit_open {
            let proj_name = self
                .active_project
                .as_deref()
                .unwrap_or("current project")
                .to_string();
            let is_dirty = self.dirty;
            let mut save_and_leave = false;
            let mut leave_unsaved = false;
            let mut cancel = false;
            let title = format!("{}  Leave Project?", icons::ARROW_LEFT);
            let outcome = show_draggable_modal(
                ctx,
                "bbe_confirm_quit_modal",
                &title,
                vec2(356.0, 152.0),
                false,
                |ui| {
                    ui.style_mut().interaction.selectable_labels = false;
                    let msg = if is_dirty {
                        format!(
                            "You have unsaved changes in '{proj_name}'. Save before returning to the Project Hub?"
                        )
                    } else {
                        format!("Return to the Project Hub and close '{proj_name}'?")
                    };
                    ui.add(
                        egui::Label::new(RichText::new(msg).size(11.0).color(Palette::TEXT_PRIMARY))
                            .wrap()
                            .selectable(false),
                    );
                },
                |ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Save & Leave")
                                    .size(10.5)
                                    .strong()
                                    .color(Palette::BG_DEEP),
                            )
                            .fill(Palette::ACCENT)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(96.0, 26.0)),
                        )
                        .clicked()
                    {
                        save_and_leave = true;
                    }
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Leave Without Saving")
                                    .size(10.5)
                                    .color(Palette::WARNING),
                            )
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(126.0, 26.0)),
                        )
                        .clicked()
                    {
                        leave_unsaved = true;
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
                            .min_size(vec2(62.0, 26.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                },
            );
            if outcome.closed {
                cancel = true;
            }
            if save_and_leave {
                if self.playtest_running {
                    self.stop_playtest(actions);
                }
                self.save_active_scene();
                self.active_project = None;
                self.project_name.clear();
                self.reset_camera_focus_lock();
                self.confirm_quit_open = false;
                self.refresh_projects_cache();
            } else if leave_unsaved {
                if self.playtest_running {
                    self.stop_playtest(actions);
                }
                self.dirty = false;
                self.active_project = None;
                self.project_name.clear();
                self.reset_camera_focus_lock();
                self.confirm_quit_open = false;
                self.refresh_projects_cache();
            } else if cancel {
                self.confirm_quit_open = false;
            }
        }

        if let Some(old_scene) = self.rename_scene_modal.clone() {
            let mut close = false;
            let mut do_rename = false;
            let outcome = show_draggable_modal(
                ctx,
                "bbe_rename_scene_modal",
                "Rename Scene",
                vec2(292.0, 146.0),
                true,
                |ui| {
                    apply_input_visuals(ui);
                    ui.label(
                        RichText::new("New Scene Name")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.rename_scene_buf)
                            .desired_width(f32::INFINITY),
                    );
                },
                |ui| {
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
                        do_rename = true;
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
                },
            );
            if outcome.closed {
                close = true;
            }
            if do_rename {
                let target = self.rename_scene_buf.trim().to_string();
                match self.rename_scene(&old_scene, &target) {
                    Ok(()) => {
                        self.rename_scene_modal = None;
                    }
                    Err(e) => {
                        self.log_error(e);
                    }
                }
            } else if close {
                self.rename_scene_modal = None;
            }
        }
    }

    fn render_import_progress_overlay(&mut self, ctx: &egui::Context, vp_rect: Rect, actions: &mut Vec<StudioAction>) {
        if vp_rect.width() < 40.0 || vp_rect.height() < 40.0 {
            return;
        }
        let now = ctx.input(|i| i.time);
        let mut dismiss = false;
        let Some(state) = self.import_progress.as_mut() else {
            return;
        };
        if !state.active && !state.completed && state.error.is_none() {
            return;
        }
        if state.completed && state.error.is_none() {
            let finished_at = *state.finished_at.get_or_insert(now);
            if now - finished_at >= 2.5 {
                self.import_progress = None;
                actions.push(StudioAction::DismissImportProgress);
                return;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        } else if state.active {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        let filename = state.filename.clone();
        let stage = state.stage.clone();
        let detail = state.detail.clone();
        let progress = state.progress.clamp(0.0, 1.0);
        let completed = state.completed;
        let error = state.error.clone();
        let nodes_created = state.nodes_created;
        let textures_applied = state.textures_applied;
        let textures_total = state.textures_total;
        let lights_converted = state.lights_converted;
        let custom_props_imported = state.custom_props_imported;

        let card_w = (vp_rect.width() - 24.0).clamp(200.0, 310.0);
        let pill_rect = bottom_action_pill_rect(vp_rect);
        let card_left = vp_rect.right() - 12.0 - card_w;
        let anchor_y = if card_left < pill_rect.right() + 8.0 {
            (pill_rect.top() - 8.0).max(vp_rect.top() + 56.0)
        } else {
            (vp_rect.bottom() - 12.0).max(vp_rect.top() + 56.0)
        };
        let anchor_pos = pos2((vp_rect.right() - 12.0).max(vp_rect.left() + card_w), anchor_y);

        Area::new(Id::new("bbe_import_progress_toast"))
            .order(Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(anchor_pos)
            .interactable(true)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(Palette::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(11, 9))
                    .show(ui, |ui| {
                        ui.set_width(card_w);
                        ui.horizontal(|ui| {
                            let title = if filename.is_empty() {
                                "Importing Asset".to_string()
                            } else {
                                filename.clone()
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title)
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .truncate()
                                .selectable(false),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::X)
                                                .size(12.0)
                                                .color(Palette::TEXT_PRIMARY),
                                        )
                                        .fill(Palette::BG_SURFACE)
                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(20.0, 20.0)),
                                    )
                                    .on_hover_text("Close")
                                    .clicked()
                                {
                                    dismiss = true;
                                }
                            });
                        });

                        ui.add_space(3.0);
                        if let Some(err_msg) = &error {
                            ui.label(
                                RichText::new(err_msg)
                                    .size(9.5)
                                    .color(Palette::DANGER),
                            );
                        } else if !stage.is_empty() {
                            ui.label(
                                RichText::new(&stage)
                                    .size(9.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                        }
                        if !detail.is_empty() && error.is_none() {
                            ui.label(
                                RichText::new(&detail)
                                    .size(9.0)
                                    .color(Palette::TEXT_MUTED),
                            );
                        }

                        ui.add_space(5.0);
                        let bar_w = ui.available_width().max(40.0);
                        let (bar_rect, _) = ui.allocate_exact_size(vec2(bar_w, 4.0), Sense::hover());
                        ui.painter().rect_filled(
                            bar_rect,
                            CornerRadius::same(2),
                            Palette::BG_SURFACE,
                        );
                        let fill_w = (bar_rect.width() * progress).clamp(0.0, bar_rect.width());
                        if fill_w > 0.5 {
                            let fill_col = if error.is_some() {
                                Palette::DANGER
                            } else if completed {
                                Palette::SUCCESS
                            } else {
                                Palette::TEXT_PRIMARY
                            };
                            let fill_rect = Rect::from_min_size(bar_rect.min, vec2(fill_w, 4.0));
                            ui.painter().rect_filled(fill_rect, CornerRadius::same(2), fill_col);
                        }

                        if completed && error.is_none() {
                            ui.add_space(5.0);
                            let stats = format!(
                                "{nodes_created} nodes · {textures_applied}/{textures_total} tex · {lights_converted} lights · {custom_props_imported} props"
                            );
                            ui.label(
                                RichText::new(stats)
                                    .size(9.0)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                        }
                    });
            });

        if dismiss {
            self.import_progress = None;
            actions.push(StudioAction::DismissImportProgress);
        }
    }

}

pub fn paint_bbe_logo(painter: &egui::Painter, rect: Rect) {
    // Pure-monochrome "Bitten Monolith" logo matching Android launcher & splash screen.
    let map = |x: f32, y: f32| -> Pos2 {
        pos2(
            rect.left() + (x / 64.0) * rect.width(),
            rect.top() + (y / 64.0) * rect.height(),
        )
    };
    let s = (rect.width().min(rect.height()) / 64.0).max(0.25);

    // Obsidian rounded tile background + subtle machined rim
    painter.rect(
        rect,
        CornerRadius::same((14.0 * s).round().clamp(3.0, 24.0) as u8),
        Color32::from_rgb(0x11, 0x11, 0x14),
        Stroke::new((1.5 * s).max(0.8), Color32::from_rgb(0x2D, 0x2D, 0x34)),
        egui::StrokeKind::Inside,
    );

    // Architectural white-silver monolith "B" upper and lower halves with signature bite notch
    let fg = Color32::from_rgb(0xF3, 0xF3, 0xF5);
    let bg = Color32::from_rgb(0x11, 0x11, 0x14);
    let shadow = Color32::from_rgb(0xC8, 0xC8, 0xD0);

    // Left vertical spine
    painter.add(egui::Shape::convex_polygon(
        vec![map(18.0, 14.0), map(31.0, 14.0), map(31.0, 50.0), map(18.0, 50.0)],
        fg,
        Stroke::NONE,
    ));
    // Upper lobe
    painter.add(egui::Shape::convex_polygon(
        vec![
            map(29.0, 14.0),
            map(41.0, 14.0),
            map(46.0, 19.0),
            map(46.0, 26.5),
            map(35.0, 32.0),
            map(29.0, 32.0),
        ],
        fg,
        Stroke::NONE,
    ));
    // Lower lobe (slightly stepped silver for depth)
    painter.add(egui::Shape::convex_polygon(
        vec![
            map(29.0, 32.0),
            map(35.0, 32.0),
            map(47.0, 38.0),
            map(47.0, 45.5),
            map(42.0, 50.0),
            map(29.0, 50.0),
        ],
        shadow,
        Stroke::NONE,
    ));
    // Crisp angular bite cutout on right flank
    painter.add(egui::Shape::convex_polygon(
        vec![map(49.0, 24.0), map(35.0, 32.0), map(49.0, 40.0)],
        bg,
        Stroke::NONE,
    ));
}

fn format_relative_time(updated_at: u64, now_secs: u64) -> String {
    if updated_at == 0 {
        return "Just now".to_string();
    }
    let diff = now_secs.saturating_sub(updated_at);
    if diff < 60 {
        "Just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else if diff < 604_800 {
        format!("{}d ago", diff / 86_400)
    } else {
        format!("{}w ago", diff / 604_800)
    }
}

fn render_hub_project_card(
    ui: &mut egui::Ui,
    entry: &ProjectEntry,
    card_w: f32,
    now_unix: u64,
    is_menu_target: bool,
    salt: &str,
    to_open: &mut Option<String>,
    to_toggle_menu: &mut Option<(String, Pos2)>,
) {
    let is_2d = entry.manifest.dimension.eq_ignore_ascii_case("2D");
    let rel_time = format_relative_time(entry.manifest.updated_at, now_unix);
    let card_h = 98.0_f32;
    let (card_rect, card_resp) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
    let hovered = card_resp.hovered();
    let fill = if is_menu_target {
        Palette::BG_ELEVATED
    } else if hovered {
        Color32::from_rgb(0x18, 0x1A, 0x22)
    } else {
        Color32::from_rgb(0x14, 0x15, 0x1A)
    };
    let stroke_col = if is_menu_target || hovered {
        Palette::BORDER_BRIGHT
    } else {
        Palette::BORDER
    };
    ui.painter()
        .rect_filled(card_rect, CornerRadius::same(10), fill);
    ui.painter().rect_stroke(
        card_rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, stroke_col),
        egui::StrokeKind::Inside,
    );

    let mut menu_clicked = false;
    let inner = card_rect.shrink2(vec2(10.0, 9.0));
    {
        let mut child_ui = ui.new_child(UiBuilder::new().max_rect(inner));
        let ui = &mut child_ui;
        ui.shrink_clip_rect(inner);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                let (badge_rect, _) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::hover());
                ui.painter()
                    .rect_filled(badge_rect, CornerRadius::same(6), Palette::BG_INPUT);
                ui.painter().rect_stroke(
                    badge_rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    if is_2d { icons::LAYERS } else { icons::BOX },
                    FontId::proportional(14.0),
                    Palette::TEXT_PRIMARY,
                );
                if entry.manifest.favorite {
                    ui.label(
                        RichText::new(icons::STAR)
                            .size(10.5)
                            .color(Palette::AMBER),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let menu_btn = ui
                        .push_id(("hub_card_menu", salt, &entry.dir_name), |ui| {
                            paint_hub_more_button(
                                ui,
                                vec2(22.0, 22.0),
                                if is_menu_target {
                                    Palette::TEXT_PRIMARY
                                } else {
                                    Palette::TEXT_MUTED
                                },
                            )
                        })
                        .inner;
                    if menu_btn.clicked() {
                        *to_toggle_menu =
                            Some((entry.dir_name.clone(), pos2(menu_btn.rect.right(), menu_btn.rect.bottom() + 2.0)));
                        menu_clicked = true;
                    }
                });
            });

            ui.add(
                egui::Label::new(
                    RichText::new(&entry.manifest.name)
                        .size(12.0)
                        .strong()
                        .color(Palette::TEXT_PRIMARY),
                )
                .truncate()
                .selectable(false),
            );

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(icons::CLOCK)
                        .size(9.5)
                        .color(Palette::TEXT_MUTED),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{rel_time}  •  {}", entry.manifest.dimension))
                            .size(9.5)
                            .color(Palette::TEXT_MUTED),
                    )
                    .truncate()
                    .selectable(false),
                );
            });
        });
    }

    if !menu_clicked {
        if card_resp.secondary_clicked() {
            *to_toggle_menu = Some((entry.dir_name.clone(), pos2(card_rect.right(), card_rect.top() + 24.0)));
        } else if card_resp.clicked() {
            *to_open = Some(entry.dir_name.clone());
        }
    }
}

fn render_hub_project_list_row(
    ui: &mut egui::Ui,
    entry: &ProjectEntry,
    now_unix: u64,
    is_menu_target: bool,
    to_open: &mut Option<String>,
    to_toggle_menu: &mut Option<(String, Pos2)>,
) {
    let is_2d = entry.manifest.dimension.eq_ignore_ascii_case("2D");
    let rel_time = format_relative_time(entry.manifest.updated_at, now_unix);
    let row_w = ui.available_width().max(180.0);
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(row_w, 46.0), Sense::click());
    let fill = if is_menu_target {
        Palette::BG_ELEVATED
    } else if row_resp.hovered() {
        Color32::from_rgb(0x18, 0x1A, 0x22)
    } else {
        Color32::from_rgb(0x14, 0x15, 0x1A)
    };
    ui.painter()
        .rect_filled(row_rect, CornerRadius::same(8), fill);
    ui.painter().rect_stroke(
        row_rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0_f32,
            if is_menu_target || row_resp.hovered() {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );

    let mut menu_clicked = false;
    let inner = row_rect.shrink2(vec2(10.0, 6.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        ui.shrink_clip_rect(inner);
        ui.horizontal_centered(|ui| {
            let (badge_rect, _) = ui.allocate_exact_size(vec2(32.0, 28.0), Sense::hover());
            ui.painter()
                .rect_filled(badge_rect, CornerRadius::same(6), Palette::BG_INPUT);
            ui.painter().text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                if is_2d { icons::LAYERS } else { icons::BOX },
                FontId::proportional(14.0),
                Palette::TEXT_PRIMARY,
            );
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&entry.manifest.name)
                            .size(12.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    if entry.manifest.favorite {
                        ui.label(
                            RichText::new(icons::STAR)
                                .size(10.0)
                                .color(Palette::AMBER),
                        );
                    }
                });
                ui.label(
                    RichText::new(format!(
                        "{} {rel_time}  •  {}  •  {}",
                        icons::CLOCK,
                        entry.manifest.dimension,
                        entry.primary_scene
                    ))
                    .size(9.5)
                    .color(Palette::TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let menu_btn = ui
                    .push_id(("hub_list_menu", &entry.dir_name), |ui| {
                        paint_hub_more_button(
                            ui,
                            vec2(24.0, 24.0),
                            if is_menu_target {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_MUTED
                            },
                        )
                    })
                    .inner;
                if menu_btn.clicked() {
                    *to_toggle_menu =
                        Some((entry.dir_name.clone(), pos2(menu_btn.rect.right(), menu_btn.rect.bottom() + 2.0)));
                    menu_clicked = true;
                }
            });
        });
    });

    if !menu_clicked {
        if row_resp.secondary_clicked() {
            *to_toggle_menu = Some((entry.dir_name.clone(), pos2(row_rect.right(), row_rect.top() + 24.0)));
        } else if row_resp.clicked() {
            *to_open = Some(entry.dir_name.clone());
        }
    }
}

fn paint_hub_more_button(ui: &mut egui::Ui, size: Vec2, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let col = if resp.hovered() {
        Palette::TEXT_PRIMARY
    } else {
        color
    };
    let c = rect.center();
    for dy in [-4.5_f32, 0.0, 4.5] {
        ui.painter().circle_filled(pos2(c.x, c.y + dy), 1.35, col);
    }
    resp
}

fn paint_dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let dash = 6.0_f32;
    let gap = 4.0_f32;
    let step = dash + gap;
    let mut x = rect.left() + 4.0;
    while x < rect.right() - 4.0 {
        let x2 = (x + dash).min(rect.right() - 4.0);
        painter.line_segment([pos2(x, rect.top()), pos2(x2, rect.top())], stroke);
        painter.line_segment([pos2(x, rect.bottom()), pos2(x2, rect.bottom())], stroke);
        x += step;
    }
    let mut y = rect.top() + 4.0;
    while y < rect.bottom() - 4.0 {
        let y2 = (y + dash).min(rect.bottom() - 4.0);
        painter.line_segment([pos2(rect.left(), y), pos2(rect.left(), y2)], stroke);
        painter.line_segment([pos2(rect.right(), y), pos2(rect.right(), y2)], stroke);
        y += step;
    }
}

fn render_create_new_project_card(ui: &mut egui::Ui, width: f32, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let fill = if resp.hovered() {
        Color32::from_rgb(0x17, 0x19, 0x20)
    } else {
        Color32::from_rgb(0x11, 0x12, 0x17)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    paint_dashed_rect(
        ui.painter(),
        rect.shrink(1.0),
        Stroke::new(
            1.0_f32,
            if resp.hovered() {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            },
        ),
    );
    let label_col = if resp.hovered() {
        Palette::TEXT_PRIMARY
    } else {
        Palette::TEXT_MUTED
    };
    if height >= 70.0 {
        ui.painter().text(
            pos2(rect.center().x, rect.center().y - 10.0),
            Align2::CENTER_CENTER,
            icons::PLUS,
            FontId::proportional(18.0),
            label_col,
        );
        ui.painter().text(
            pos2(rect.center().x, rect.center().y + 12.0),
            Align2::CENTER_CENTER,
            "Create New Project",
            FontId::proportional(11.0),
            label_col,
        );
    } else {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("{}  Create New Project", icons::PLUS),
            FontId::proportional(11.5),
            label_col,
        );
    }
    resp.clicked()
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


fn hamburger_menu_divider(ui: &mut egui::Ui) {
    ui.add_space(3.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(40.0), 1.0), Sense::hover());
    ui.painter().line_segment(
        [pos2(rect.left() + 4.0, rect.center().y), pos2(rect.right() - 4.0, rect.center().y)],
        Stroke::new(1.0_f32, Palette::ROW_SEP),
    );
    ui.add_space(3.0);
}

fn hamburger_menu_row(ui: &mut egui::Ui, icon: &str, label: &str, checked: bool) -> bool {
    let row_w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(row_w, 28.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), Palette::BG_HOVER);
    }
    let inner = rect.shrink2(vec2(8.0, 2.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        ui.shrink_clip_rect(inner);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(
                egui::Label::new(
                    RichText::new(icon)
                        .size(11.5)
                        .color(if checked {
                            Palette::ACCENT
                        } else {
                            Palette::TEXT_SECONDARY
                        }),
                )
                .selectable(false),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .size(10.5)
                        .color(Palette::TEXT_PRIMARY),
                )
                .truncate()
                .selectable(false),
            );
            if checked {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(icons::CHECK)
                                .size(11.0)
                                .color(Palette::SUCCESS),
                        )
                        .selectable(false),
                    );
                });
            }
        });
    });
    resp.clicked()
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 4 {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod wave4b_tests {
    use super::*;
    use bbe_renderer::PrimitiveShape;

    fn make_studio(tag: &str) -> (BbeStudioUi, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "bbe_wave4b_{tag}_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut studio = BbeStudioUi::new(dir.clone());
        let project = studio
            .storage
            .create_project("Wave4B Long Project Name For Narrow Bar", "3D")
            .expect("create project");
        studio.open_created_project(project, "3D");
        (studio, dir)
    }

    #[test]
    fn side_and_bottom_rails_cover_partial_close_and_docked_bottom() {
        let (mut studio, dir) = make_studio("rails");
        assert!(studio.left_rail_panels().is_empty());
        assert!(studio.right_rail_panels().is_empty());
        assert_eq!(studio.bottom_rail_panels(), vec![DockPanelId::Output]);

        studio.dock.remove_panel(DockPanelId::Files);
        assert_eq!(studio.left_rail_panels(), vec![DockPanelId::Files]);
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(960.0, 540.0));
        let (_, left_rail, _, zones) = studio.compute_effective_dock_layout(area);
        let rail = left_rail.expect("left rail shown while Explorer stays open");
        let lt = zones.left_top.expect("Explorer stays open beside rail");
        assert!(lt.left() >= rail.right());

        studio.dock.move_panel(DockPanelId::Explorer, DockZone::RightTop);
        studio.dock.remove_panel(DockPanelId::Properties);
        assert_eq!(studio.right_rail_panels(), vec![DockPanelId::Properties]);
        let (_, _, right_rail, zones2) = studio.compute_effective_dock_layout(area);
        let rrail = right_rail.expect("right rail shown while Explorer stays right");
        let rt = zones2.right_top.expect("right dock stays open beside rail");
        assert!(rt.right() <= rrail.left());

        studio.dock.restore_panel(DockPanelId::Files);
        studio.dock.move_panel(DockPanelId::Files, DockZone::Bottom);
        studio.set_bottom_expanded(false);
        let bot = studio.bottom_rail_panels();
        assert!(bot.contains(&DockPanelId::Output));
        assert!(bot.contains(&DockPanelId::Files));

        let _ = std::fs::remove_dir_all(&dir);
    }


    #[test]
    fn dynamic_3d_node_wireframes_scale_with_range_angle_shadow_and_extents() {
        let (mut studio, dir) = make_studio("dynamic_wireframes");
        let spot_id = studio.scene.add_node(NodeKind::SpotLight, None);
        if let Some(n) = studio.scene.node_by_id_mut(spot_id) {
            n.light.range = 40.0;
            n.light.spot_angle_deg = 70.0;
            n.light.cast_shadows = true;
            n.light.shadow_distance = 20.0;
        }
        studio.selected_node_id = Some(spot_id);
        let mut params = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        let max_spot_depth = params
            .collider_wireframes
            .iter()
            .filter_map(|w| w.custom_edges.as_ref())
            .flat_map(|e| e.iter())
            .map(|(a, b)| a[1].abs().max(b[1].abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            (max_spot_depth - 40.0).abs() < 0.05,
            "SpotLight wireframe must reach full range 40.0m, got {max_spot_depth}"
        );
        if let Some(n) = studio.scene.node_by_id_mut(spot_id) {
            n.light.range = 15.0;
            n.light.spot_angle_deg = 90.0;
        }
        let mut params2 = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params2);
        let max_spot_depth2 = params2
            .collider_wireframes
            .iter()
            .filter_map(|w| w.custom_edges.as_ref())
            .flat_map(|e| e.iter())
            .map(|(a, b)| a[1].abs().max(b[1].abs()))
            .fold(0.0_f32, f32::max);
        let max_spot_radius2 = params2
            .collider_wireframes
            .iter()
            .filter_map(|w| w.custom_edges.as_ref())
            .flat_map(|e| e.iter())
            .map(|(a, b)| (a[0] * a[0] + a[2] * a[2]).sqrt().max((b[0] * b[0] + b[2] * b[2]).sqrt()))
            .fold(0.0_f32, f32::max);
        assert!((max_spot_depth2 - 15.0).abs() < 0.05);
        assert!(
            (max_spot_radius2 - 15.0).abs() < 0.2,
            "90-deg SpotLight at 15m range should have ~15m rim radius, got {max_spot_radius2}"
        );

        let pt_id = studio.scene.add_node(NodeKind::PointLight, None);
        if let Some(n) = studio.scene.node_by_id_mut(pt_id) {
            n.light.range = 18.0;
            n.light.cast_shadows = true;
            n.light.shadow_distance = 10.0;
        }
        studio.selected_node_id = Some(pt_id);
        let mut params3 = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params3);
        assert!(
            params3.collider_wireframes.iter().any(|w| w.shape == 1 && (w.scale[0] - 36.0).abs() < 0.05),
            "PointLight should emit diameter=36.0 range sphere"
        );
        assert!(
            params3.collider_wireframes.iter().any(|w| w.shape == 1 && (w.scale[0] - 20.0).abs() < 0.05),
            "PointLight should emit diameter=20.0 shadow sphere"
        );

        let aud_id = studio.scene.add_node(NodeKind::AudioSource, None);
        if let Some(n) = studio.scene.node_by_id_mut(aud_id) {
            n.audio.spatial = true;
            n.audio.max_distance = 24.0;
            n.audio.min_distance = 3.0;
        }
        studio.selected_node_id = Some(aud_id);
        let mut params4 = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params4);
        assert!(
            params4.collider_wireframes.iter().any(|w| w.shape == 1 && (w.scale[0] - 48.0).abs() < 0.05),
            "AudioSource should emit max_distance sphere"
        );
        assert!(
            params4.collider_wireframes.iter().any(|w| w.shape == 1 && (w.scale[0] - 6.0).abs() < 0.05),
            "AudioSource should emit min_distance sphere"
        );

        let fog_id = studio.scene.add_node(NodeKind::FogVolume3D, None);
        if let Some(n) = studio.scene.node_by_id_mut(fog_id) {
            n.fog_volume.extents = [4.0, 2.5, 6.0];
        }
        studio.selected_node_id = Some(fog_id);
        let mut params5 = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params5);
        assert!(
            params5.collider_wireframes.iter().any(|w| w.shape == 0 && (w.scale[0] - 8.0).abs() < 0.05 && (w.scale[1] - 5.0).abs() < 0.05 && (w.scale[2] - 12.0).abs() < 0.05),
            "FogVolume3D wireframe must match full shader box (extents * 2)"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tonemap4_directional_shadow_distance_mesh3d_and_collider_wireframes() {
        let (mut studio, dir) = make_studio("scene_sync");
        assert_eq!(NodeKind::Mesh3D.primitive_shape(), Some(PrimitiveShape::Cube));

        studio.scene.post_process.tonemap_mode = 4;
        for n in &mut studio.scene.nodes {
            if n.kind == NodeKind::SunLight {
                n.light.enabled = false;
            }
        }
        let dl_id = studio.scene.add_node(NodeKind::DirectionalLight, None);
        if let Some(dl) = studio.scene.node_by_id_mut(dl_id) {
            dl.light.enabled = true;
            dl.light.cast_shadows = false;
            dl.light.shadow_bias = 0.0025;
            dl.light.shadow_distance = 135.0;
        }

        let tz_id = studio.scene.add_node(NodeKind::TriggerZone, None);
        if let Some(tz) = studio.scene.node_by_id_mut(tz_id) {
            tz.trigger.half_extents = [2.0, 3.0, 4.0];
        }

        let pl_id = studio.scene.add_node(NodeKind::Plane, None);
        if let Some(pl) = studio.scene.node_by_id_mut(pl_id) {
            pl.collider.enabled = true;
            pl.collider.shape = ColliderShapeKind::Plane;
            pl.collider.size = [5.0, 1.0, 6.0];
            pl.transform.position = [10.0, 0.0, 0.0];
            pl.transform.scale = [1.0, 1.0, 1.0];
            pl.transform.rotation_deg = [0.0, 90.0, 0.0];
            pl.collider.offset = [1.0, 0.0, 0.0];
        }

        studio.settings.show_collider_wireframes = true;
        let mut params = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);

        assert_eq!(params.tonemap_mode, 4);
        assert!(!params.cast_shadows);
        assert!((params.shadow_bias - 0.0025).abs() < 1e-5);
        assert!((params.shadow_distance - 135.0).abs() < 1e-4);

        let tz_wf = params
            .collider_wireframes
            .iter()
            .find(|w| (w.scale[0] - 4.0).abs() < 1e-4 && (w.scale[1] - 6.0).abs() < 1e-4)
            .expect("trigger zone wireframe with half_extents * 2");
        assert!((tz_wf.scale[2] - 8.0).abs() < 1e-4);

        let pl_wf = params
            .collider_wireframes
            .iter()
            .find(|w| (w.scale[1] - 0.08).abs() < 1e-4 && (w.scale[0] - 5.0).abs() < 1e-4)
            .expect("plane wireframe with thin 0.08 Y-scale");
        assert!((pl_wf.position[0] - 10.0).abs() < 1e-3);
        assert!((pl_wf.position[2] + 1.0).abs() < 1e-3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn async_project_open_loads_in_background_and_closes_on_first_frame() {
        let dir = std::env::temp_dir().join("bbe_test_async_open_ok");
        let _ = std::fs::remove_dir_all(&dir);
        let mut ui = BbeStudioUi::new(dir.clone());
        ui.storage.create_project("AsyncDemo", "empty_3d").unwrap();
        ui.open_project_async("AsyncDemo");
        assert!(ui.is_project_loading());
        let ctx = egui::Context::default();
        for _ in 0..40 {
            let _ = ctx.run(egui::RawInput::default(), |c| {
                ui.update_frame(c, [1280, 720], 2.0, 60.0, "Vulkan", 0.0, 0.0);
            });
            if ui.active_project.as_deref() == Some("AsyncDemo") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(ui.active_project.as_deref(), Some("AsyncDemo"));
        assert!(ui.is_project_loading());
        ui.notify_first_frame_rendered();
        assert!(!ui.is_project_loading());
        assert!(ui.project_load_error.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn async_project_open_shows_error_dialog_on_corrupt_scene() {
        let dir = std::env::temp_dir().join("bbe_test_async_open_err");
        let _ = std::fs::remove_dir_all(&dir);
        let mut ui = BbeStudioUi::new(dir.clone());
        ui.storage.create_project("BrokenProj", "empty_3d").unwrap();
        let scene_path = ui.storage.scene_path("BrokenProj", "Main");
        std::fs::write(&scene_path, "{ not valid json").unwrap();
        ui.open_project_async("BrokenProj");
        for _ in 0..40 {
            ui.poll_project_load();
            if ui.project_load_error.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!ui.is_project_loading());
        assert!(ui.active_project.is_none());
        let (proj, err) = ui.project_load_error.clone().expect("error dialog expected");
        assert_eq!(proj, "BrokenProj");
        assert!(err.contains("Main.json"));
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |c| {
            ui.update_frame(c, [1280, 720], 2.0, 60.0, "Vulkan", 0.0, 0.0);
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn top_bar_renders_cleanly_at_narrow_widths_without_panic() {
        let (mut studio, dir) = make_studio("topbar");
        let ctx = egui::Context::default();
        for w in [540.0_f32, 600.0, 640.0, 1280.0] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 360.0))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                let mut actions = Vec::new();
                studio.render_top_bar(ctx, 60.0, &mut actions);
            });
            assert!(studio.hamburger_btn_rect.is_some());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wave1d_model_collider_alpha_custom_props_defaults_and_back_button() {
        let dir = std::env::temp_dir().join("bbe_wave1d_ui_test");
        let mut studio = BbeStudioUi::new(dir.clone());

        let mesh_id = studio
            .scene
            .add_node_with_defaults(NodeKind::Mesh3D, None, true, true);
        let mesh = studio.scene.node_by_id(mesh_id).unwrap();
        assert_eq!(mesh.collider.shape, ColliderShapeKind::Model);
        assert!(mesh.collider.enabled);
        assert!(mesh.physics.ccd_enabled);

        let cube_no_col = studio
            .scene
            .add_node_with_defaults(NodeKind::Cube, None, false, false);
        let cube = studio.scene.node_by_id(cube_no_col).unwrap();
        assert!(!cube.collider.enabled);
        assert!(!cube.physics.ccd_enabled);

        if let Some(m) = studio.scene.node_by_id_mut(mesh_id) {
            m.material.opacity = 0.65;
            m.material.alpha_mode = 2;
            m.material.alpha_cutoff = 0.35;
            m.material.has_packed_ao = true;
            m.custom_properties
                .insert("faction".to_string(), "rebels".to_string());
        }

        let json = serde_json::to_string(&studio.scene).unwrap();
        let reloaded: SceneDocument = serde_json::from_str(&json).unwrap();
        let rm = reloaded.node_by_id(mesh_id).unwrap();
        assert!((rm.material.opacity - 0.65).abs() < 1e-5);
        assert_eq!(rm.material.alpha_mode, 2);
        assert!((rm.material.alpha_cutoff - 0.35).abs() < 1e-5);
        assert!(rm.material.has_packed_ao);
        assert_eq!(
            rm.custom_properties.get("faction").map(|s| s.as_str()),
            Some("rebels")
        );

        studio.settings.show_collider_wireframes = true;
        studio.settings.shadow_enabled = false;
        let mut params = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        assert!(!params.cast_shadows);
        let obj = params.objects.iter().find(|o| o.id == mesh_id as u64).unwrap();
        assert!((obj.opacity - 0.65).abs() < 1e-5);
        assert_eq!(obj.alpha_mode, 2);
        assert!((obj.alpha_cutoff - 0.35).abs() < 1e-5);
        assert!(params.collider_wireframes.iter().any(|c| c.shape == 4));

        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        studio.new_scene_modal = true;
        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(!studio.new_scene_modal);

        studio.rename_scene_modal = Some("Main".to_string());
        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(studio.rename_scene_modal.is_none());

        studio.import_progress = Some(ImportProgressState {
            active: false,
            filename: "hero.glb".to_string(),
            stage: "Done".to_string(),
            progress: 1.0,
            detail: String::new(),
            completed: true,
            error: None,
            finished_at: None,
            nodes_created: 5,
            meshes_created: 3,
            materials_applied: 2,
            textures_applied: 4,
            textures_total: 4,
            lights_converted: 1,
            custom_props_imported: 2,
        });
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let mut test_actions = Vec::new();
            studio.render_import_progress_overlay(
                ctx,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 480.0)),
                &mut test_actions,
            );
        });
        assert!(studio.import_progress.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn properties_and_explorer_touch_never_bleeds_to_viewport_and_camera_syncs() {
        let (mut studio, dir) = make_studio("touch_isolation_wave1b");
        studio.selected_node_id = None;
        studio.scene.select_node(None);

        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let mut run_step = |events: Vec<egui::Event>| -> Vec<StudioAction> {
            let mut out = Vec::new();
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                let frame = studio.update_frame(ctx, [1280, 720], 1.0, 60.0, "Vulkan", 0.0, 0.0);
                out = frame.actions;
            });
            out
        };

        let _ = run_step(Vec::new());

        let prop_start = pos2(1140.0, 360.0);
        let prop_end = pos2(1190.0, 410.0);
        let _ = run_step(vec![egui::Event::PointerMoved(prop_start)]);
        let _ = run_step(vec![
            egui::Event::PointerMoved(prop_start),
            egui::Event::PointerButton {
                pos: prop_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let prop_drag = run_step(vec![egui::Event::PointerMoved(prop_end)]);
        assert!(!prop_drag.iter().any(|a| matches!(
            a,
            StudioAction::OrbitCamera(_, _)
                | StudioAction::PanCamera(_, _)
                | StudioAction::DragGizmo3D { .. }
                | StudioAction::SurfaceDrag3D { .. }
                | StudioAction::TapPick3D(_, _)
        )));
        let prop_release = run_step(vec![egui::Event::PointerButton {
            pos: prop_end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(!prop_release.iter().any(|a| matches!(
            a,
            StudioAction::OrbitCamera(_, _) | StudioAction::TapPick3D(_, _)
        )));

        let exp_start = pos2(120.0, 420.0);
        let exp_end = pos2(160.0, 460.0);
        let _ = run_step(vec![egui::Event::PointerMoved(exp_start)]);
        let _ = run_step(vec![
            egui::Event::PointerMoved(exp_start),
            egui::Event::PointerButton {
                pos: exp_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let exp_drag = run_step(vec![egui::Event::PointerMoved(exp_end)]);
        assert!(!exp_drag.iter().any(|a| matches!(
            a,
            StudioAction::OrbitCamera(_, _)
                | StudioAction::PanCamera(_, _)
                | StudioAction::DragGizmo3D { .. }
                | StudioAction::SurfaceDrag3D { .. }
                | StudioAction::TapPick3D(_, _)
        )));

        let cam_id = studio.add_node_and_select(NodeKind::Camera);
        assert_eq!(studio.selected_node_id, Some(cam_id));
        assert_eq!(studio.scene.selected_id, Some(cam_id));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wave2b_camera_priority_override_and_light_shadow_parity() {
        let (mut studio, dir) = make_studio("wave2b_sync_polish");
        for n in &mut studio.scene.nodes {
            if n.kind == NodeKind::Camera {
                n.visible = false;
            }
        }

        let cam_low = studio.scene.add_node(NodeKind::Camera, None);
        if let Some(c) = studio.scene.node_by_id_mut(cam_low) {
            c.camera.is_active = true;
            c.camera.priority = 1;
            c.camera.orthographic = false;
            c.camera.ortho_size = 5.0;
            c.camera.clear_color = [0.08, 0.10, 0.14];
        }
        let cam_high = studio.scene.add_node(NodeKind::Camera, None);
        if let Some(c) = studio.scene.node_by_id_mut(cam_high) {
            c.camera.is_active = true;
            c.camera.priority = 10;
            c.camera.orthographic = true;
            c.camera.ortho_size = 12.5;
            c.camera.clear_color = [0.2, 0.3, 0.4];
        }
        let cam_tie = studio.scene.add_node(NodeKind::Camera, None);
        if let Some(c) = studio.scene.node_by_id_mut(cam_tie) {
            c.camera.is_active = true;
            c.camera.priority = 10;
        }
        let cam_inactive_higher = studio.scene.add_node(NodeKind::Camera, None);
        if let Some(c) = studio.scene.node_by_id_mut(cam_inactive_higher) {
            c.camera.is_active = false;
            c.camera.priority = 99;
        }

        assert_eq!(studio.active_camera_3d().map(|c| c.id), Some(cam_high));

        studio.playtest_running = true;
        let pt_id = studio.scene.add_node(NodeKind::PointLight, None);
        if let Some(pt) = studio.scene.node_by_id_mut(pt_id) {
            pt.light.enabled = true;
            pt.light.cast_shadows = true;
            pt.light.range = 8.0;
            pt.light.shadow_distance = 25.0;
        }

        studio.project_settings.shadows_enabled = false;
        let mut params = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        let ov = params.active_camera_override.expect("active camera override");
        assert!(ov.orthographic);
        assert!((ov.ortho_size - 12.5).abs() < 1e-5);
        assert_eq!(ov.clear_color, Some([0.2, 0.3, 0.4]));
        let pl = params.lights.iter().find(|l| l.id == pt_id as u64).unwrap();
        assert!(!pl.cast_shadows);
        assert!((pl.shadow_range - 8.0).abs() < 1e-5);

        if let Some(c) = studio.scene.node_by_id_mut(cam_high) {
            c.camera.clear_color = [0.08, 0.10, 0.14];
        }
        studio.project_settings.shadows_enabled = true;
        studio.settings.shadow_enabled = true;
        studio.sync_to_live_params(&mut params);
        let ov2 = params.active_camera_override.expect("active camera override");
        assert_eq!(ov2.clear_color, None);
        let pl2 = params.lights.iter().find(|l| l.id == pt_id as u64).unwrap();
        assert!(pl2.cast_shadows);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn animator_active_suppresses_selection_outline_and_wires_skeleton_id() {
        let (mut studio, dir) = make_studio("animator_outline_skeleton");
        let mesh_id = studio.scene.add_node(NodeKind::Mesh3D, None);
        if let Some(n) = studio.scene.node_by_id_mut(mesh_id) {
            n.mesh.skeleton_id = Some(42);
        }
        studio.selected_node_id = Some(mesh_id);
        studio.settings.highlight_selected_outline = true;
        studio.playtest_running = false;
        studio.animator_split_mode = false;
        studio.animator_fullscreen = false;
        studio.set_bottom_expanded(false);
        studio.bottom_tab = BottomTab::Output;

        assert!(!studio.is_animator_active());
        let mut params = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        assert!(params.highlight_selected);
        let obj = params
            .objects
            .iter()
            .find(|o| o.id == mesh_id as u64)
            .expect("mesh object in live scene params");
        assert_eq!(obj.skeleton_id, Some(42));

        studio.animator_split_mode = true;
        assert!(studio.is_animator_active());
        studio.sync_to_live_params(&mut params);
        assert!(!params.highlight_selected);
        studio.animator_split_mode = false;

        studio.animator_fullscreen = true;
        assert!(studio.is_animator_active());
        studio.sync_to_live_params(&mut params);
        assert!(!params.highlight_selected);
        studio.animator_fullscreen = false;

        studio.bottom_tab = BottomTab::Animator;
        assert!(!studio.is_animator_active());
        studio.set_bottom_expanded(true);
        assert!(studio.is_animator_active());
        studio.sync_to_live_params(&mut params);
        assert!(!params.highlight_selected);

        studio.set_bottom_expanded(false);
        assert!(!studio.is_animator_active());
        studio.sync_to_live_params(&mut params);
        assert!(params.highlight_selected);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_aligns_initial_viewport_state_with_studio_settings_default() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_d8_defaults_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let studio = BbeStudioUi::new(dir.clone());
        let defaults = StudioSettings::default();
        assert_eq!(studio.show_stats, defaults.show_fps_overlay);
        assert_eq!(studio.show_grid, defaults.show_grid);
        assert_eq!(studio.wireframe, defaults.wireframe_shading);
        assert_eq!(studio.is_ortho, defaults.orthographic);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_and_scene_switch_resets_camera_focus_lock() {
        let (mut studio, dir) = make_studio("d8_cam_lock_reset");
        let project_name = studio.project_name.clone();
        let ctx = egui::Context::default();

        studio.camera_locked_to_selection = true;
        set_camera_focus_lock(&ctx, true);
        assert!(camera_focus_lock_enabled(&ctx));

        studio.switch_scene("Level2");
        assert!(!studio.camera_locked_to_selection);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let _ = studio.update_frame(ctx, [1280, 720], 1.0, 60.0, "Vulkan", 0.0, 0.0);
        });
        assert!(!studio.camera_locked_to_selection);
        assert!(!camera_focus_lock_enabled(&ctx));

        studio.camera_locked_to_selection = true;
        set_camera_focus_lock(&ctx, true);
        studio.open_project(&project_name);
        assert!(!studio.camera_locked_to_selection);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let _ = studio.update_frame(ctx, [1280, 720], 1.0, 60.0, "Vulkan", 0.0, 0.0);
        });
        assert!(!studio.camera_locked_to_selection);
        assert!(!camera_focus_lock_enabled(&ctx));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn compute_focus_bounds_covers_multi_select_custom_mesh_skeleton_and_bone() {
        let (mut studio, dir) = make_studio("d8_focus_bounds");
        let mut custom_bounds: HashMap<String, ([f32; 3], [f32; 3])> = HashMap::new();
        custom_bounds.insert(
            "assets/meshes/crate.glb".to_string(),
            ([-1.0, 0.0, -2.0], [3.0, 4.0, 2.0]),
        );

        let env_id = studio.scene.environment_id();
        studio.selected_node_id = env_id;
        studio.scene.clear_multi_select();
        studio.scene.selected_id = env_id;
        assert_eq!(studio.compute_focus_bounds(env_id, &custom_bounds), None);

        let mesh_id = studio.scene.add_node(NodeKind::Mesh3D, None);
        if let Some(m) = studio.scene.node_by_id_mut(mesh_id) {
            m.transform.position = [10.0, 0.0, 0.0];
            m.transform.scale = [2.0, 1.0, 1.0];
            m.mesh.mesh_path = Some("assets/meshes/crate.glb".to_string());
        }
        let (mc, mr) = studio
            .compute_focus_bounds(Some(mesh_id), &custom_bounds)
            .expect("custom mesh bounds");
        assert!((mc[0] - 12.0).abs() < 1e-4);
        assert!((mc[1] - 2.0).abs() < 1e-4);
        assert!((mc[2] - 0.0).abs() < 1e-4);
        let expected_r = Vec3::new(4.0, 2.0, 2.0).length();
        assert!((mr - expected_r).abs() < 1e-4);

        let cube_a = studio.scene.add_node(NodeKind::Cube, None);
        if let Some(a) = studio.scene.node_by_id_mut(cube_a) {
            a.transform.position = [-4.0, 0.0, 0.0];
        }
        let cube_b = studio.scene.add_node(NodeKind::Cube, None);
        if let Some(b) = studio.scene.node_by_id_mut(cube_b) {
            b.transform.position = [4.0, 0.0, 0.0];
        }
        studio.scene.selected_ids = vec![cube_a, cube_b];
        let (uc, ur) = studio
            .compute_focus_bounds(Some(cube_a), &custom_bounds)
            .expect("multi-select bounds");
        assert!((uc[0] - 0.0).abs() < 1e-4);
        assert!((uc[1] - 0.0).abs() < 1e-4);
        assert!((uc[2] - 0.0).abs() < 1e-4);
        let expected_multi_r = Vec3::new(4.5, 0.5, 0.5).length();
        assert!((ur - expected_multi_r).abs() < 1e-4);
        studio.scene.clear_multi_select();

        let empty_skel = studio.scene.add_node(NodeKind::Skeleton3D, None);
        if let Some(s) = studio.scene.node_by_id_mut(empty_skel) {
            s.transform.position = [1.0, 2.0, 3.0];
        }
        let (esc, esr) = studio
            .compute_focus_bounds(Some(empty_skel), &custom_bounds)
            .expect("empty skeleton fallback bounds");
        assert!((esc[0] - 1.0).abs() < 1e-4);
        assert!((esc[1] - 2.0).abs() < 1e-4);
        assert!((esc[2] - 3.0).abs() < 1e-4);
        assert!((esr - 0.5).abs() < 1e-4);

        let bone_id = studio.scene.add_node(NodeKind::Bone3D, Some(empty_skel));
        if let Some(b) = studio.scene.node_by_id_mut(bone_id) {
            b.transform.position = [0.0, 0.0, 0.0];
            b.bone.length = 2.0;
        }
        let (bc, br) = studio
            .compute_focus_bounds(Some(bone_id), &custom_bounds)
            .expect("bone bounds");
        assert!((bc[0] - 1.0).abs() < 1e-4);
        assert!((bc[1] - 3.0).abs() < 1e-4);
        assert!((bc[2] - 3.0).abs() < 1e-4);
        assert!((br - 1.0).abs() < 1e-4);

        let (sc, sr) = studio
            .compute_focus_bounds(Some(empty_skel), &custom_bounds)
            .expect("skeleton with bone bounds");
        assert!((sc[0] - 1.0).abs() < 1e-4);
        assert!((sc[1] - 3.0).abs() < 1e-4);
        assert!((sc[2] - 3.0).abs() < 1e-4);
        assert!((sr - 1.0).abs() < 1e-4);

        let skinned_mesh = studio.scene.add_node(NodeKind::Mesh3D, None);
        if let Some(m) = studio.scene.node_by_id_mut(skinned_mesh) {
            m.transform.position = [100.0, 200.0, 300.0];
            m.mesh.mesh_path = Some("rig/hero.glb".to_string());
            m.mesh.skeleton_id = Some(empty_skel);
        }
        let mut skinned_bounds = HashMap::new();
        skinned_bounds.insert(
            "rig/hero.glb".to_string(),
            ([-0.5, 0.0, -0.5], [0.5, 2.0, 0.5]),
        );
        let (smc, _) = studio
            .compute_focus_bounds(Some(skinned_mesh), &skinned_bounds)
            .expect("skinned mesh bounds in skeleton space");
        assert!((smc[0] - 1.0).abs() < 1e-4);
        assert!((smc[1] - 3.0).abs() < 1e-4);
        assert!((smc[2] - 3.0).abs() < 1e-4);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bottom_animator_status_button_toggles_cleanly() {
        let (mut studio, dir) = make_studio("bottom_animator_status_button");
        studio.animator_split_mode = false;
        studio.animator_fullscreen = false;
        studio.set_bottom_expanded(false);
        studio.bottom_tab = BottomTab::Output;
        assert!(!studio.is_animator_active());

        studio.toggle_animator_status_button();
        assert!(studio.animator_split_mode);
        assert!(!studio.animator_fullscreen);
        assert!(studio.is_animator_active());

        studio.toggle_animator_status_button();
        assert!(!studio.animator_split_mode);
        assert!(!studio.animator_fullscreen);
        assert!(!studio.is_animator_active());

        studio.animator_fullscreen = true;
        assert!(studio.is_animator_active());
        studio.toggle_animator_status_button();
        assert!(!studio.animator_split_mode);
        assert!(!studio.animator_fullscreen);
        assert!(!studio.is_animator_active());

        studio.bottom_tab = BottomTab::Animator;
        studio.set_bottom_expanded(true);
        assert!(studio.is_animator_active());
        studio.toggle_animator_status_button();
        assert!(!studio.bottom_expanded);
        assert!(!studio.is_animator_active());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn csg_godot_child_subtract_and_roblox_multiselect_union_bake_standalone() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_csg_bake_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut studio = BbeStudioUi::new(dir.clone());
        let env_id = studio.scene.nodes[0].id;

        // 1. Godot-style CSG hierarchy: wall Cube + child door Cube with Subtract
        let wall_id = studio.scene.add_node(NodeKind::Cube, Some(env_id));
        if let Some(w) = studio.scene.node_by_id_mut(wall_id) {
            w.name = "Wall".to_string();
            w.transform.position = [2.0, 1.5, 0.0];
            w.transform.scale = [4.0, 3.0, 0.4];
        }
        let door_id = studio.scene.add_node(NodeKind::Cube, Some(wall_id));
        if let Some(d) = studio.scene.node_by_id_mut(door_id) {
            d.transform.position = [0.0, -0.15, 0.0];
            d.transform.scale = [0.3, 0.65, 2.5];
            d.mesh.csg_op = crate::model::CsgOperation::Subtract;
        }

        let rel_path = studio
            .apply_csg_and_bake(wall_id, None)
            .expect("Godot CSG child subtract bake should succeed");
        assert!(rel_path.starts_with("assets/models/csg_Wall_"));
        assert!(dir.join(&rel_path).exists(), "baked .obj must exist on disk");
        // Child operand must be deleted so Wall is completely standalone
        assert!(studio.scene.node_by_id(door_id).is_none());
        let wall = studio.scene.node_by_id(wall_id).expect("wall node kept");
        assert_eq!(wall.kind, NodeKind::Mesh3D);
        assert_eq!(wall.mesh.mesh_path.as_deref(), Some(rel_path.as_str()));
        assert_eq!(wall.transform.scale, [1.0, 1.0, 1.0]);
        assert_eq!(wall.collider.shape, crate::model::ColliderShapeKind::Model);

        // Undo must restore both Wall and DoorCut
        studio.undo();
        assert!(studio.scene.node_by_id(door_id).is_some());

        // 2. Roblox-style Multi-Select Union & Bake
        let a_id = studio.scene.add_node(NodeKind::Cube, Some(env_id));
        let b_id = studio.scene.add_node(NodeKind::Cube, Some(env_id));
        if let Some(b) = studio.scene.node_by_id_mut(b_id) {
            b.transform.position = [0.5, 0.0, 0.0];
        }
        studio.scene.selected_ids = vec![a_id, b_id];
        let union_rel = studio
            .apply_csg_and_bake(a_id, Some(crate::model::CsgOperation::Union))
            .expect("Roblox multi-select union bake should succeed");
        assert!(dir.join(&union_rel).exists());
        assert!(studio.scene.node_by_id(b_id).is_none(), "merged operand must be removed");
        assert_eq!(
            studio.scene.node_by_id(a_id).and_then(|n| n.mesh.mesh_path.as_deref()),
            Some(union_rel.as_str())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

}
