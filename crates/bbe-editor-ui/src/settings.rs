use crate::icons;
use crate::modal::show_draggable_modal;
use crate::model::{PHYSICS_LAYER_COUNT, ProjectSettings};
use crate::theme::{Palette, apply_input_visuals};
use egui::{
    Align, Button, ComboBox, CornerRadius, DragValue, FontId, Frame, Layout, Margin, Rect,
    RichText, ScrollArea, Sense, Slider, Stroke, TextEdit, UiBuilder, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsScope {
    Studio,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    General,
    Viewport,
    Camera,
    Renderer,
    Rendering,
    Physics,
    Editor,
    Project,
    InputMap,
    Window,
    Audio,
    Export,
}

pub type StudioSettingsTab = SettingsCategory;
pub type ProjectSettingsTab = SettingsCategory;

pub const STUDIO_CATEGORIES: &'static [SettingsCategory] = &[
    SettingsCategory::General,
    SettingsCategory::Viewport,
    SettingsCategory::Camera,
    SettingsCategory::Renderer,
    SettingsCategory::Editor,
];

pub const PROJECT_CATEGORIES: &'static [SettingsCategory] = &[
    SettingsCategory::Project,
    SettingsCategory::Window,
    SettingsCategory::InputMap,
    SettingsCategory::Physics,
    SettingsCategory::Audio,
    SettingsCategory::Export,
];

impl SettingsCategory {
    pub const ALL: &'static [SettingsCategory] = &[
        SettingsCategory::General,
        SettingsCategory::Viewport,
        SettingsCategory::Camera,
        SettingsCategory::Renderer,
        SettingsCategory::Editor,
        SettingsCategory::Project,
        SettingsCategory::Window,
        SettingsCategory::InputMap,
        SettingsCategory::Physics,
        SettingsCategory::Audio,
        SettingsCategory::Export,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsCategory::General => "General",
            SettingsCategory::Viewport => "Viewport",
            SettingsCategory::Camera => "Camera",
            SettingsCategory::Renderer => "Renderer",
            SettingsCategory::Rendering => "Rendering",
            SettingsCategory::Physics => "Physics",
            SettingsCategory::Editor => "Editor",
            SettingsCategory::Project => "Project",
            SettingsCategory::InputMap => "Input Map",
            SettingsCategory::Window => "Window",
            SettingsCategory::Audio => "Audio",
            SettingsCategory::Export => "Export",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            SettingsCategory::General => icons::SLIDERS_HORIZONTAL,
            SettingsCategory::Viewport => icons::GRID_3X3,
            SettingsCategory::Camera => icons::CAMERA,
            SettingsCategory::Renderer => icons::MONITOR,
            SettingsCategory::Rendering => icons::SPARKLES,
            SettingsCategory::Physics => icons::ATOM,
            SettingsCategory::Editor => icons::LAYOUT_DASHBOARD,
            SettingsCategory::Project => icons::FOLDER,
            SettingsCategory::InputMap => icons::GAMEPAD_2,
            SettingsCategory::Window => icons::MONITOR,
            SettingsCategory::Audio => icons::SPARKLES,
            SettingsCategory::Export => icons::PACKAGE,
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            SettingsCategory::General => "Autosave, interface scaling, and history limits",
            SettingsCategory::Viewport => "Grid overlays, shading modes, and transform snapping",
            SettingsCategory::Camera => "Field of view, clipping planes, and orbit navigation",
            SettingsCategory::Renderer => "Render scale, MSAA, frame pacing, and FPS overlay",
            SettingsCategory::Rendering => "Post-processing lives in Environment; shadows live in SunLight",
            SettingsCategory::Physics => "Per-project gravity, solver precision, and collider defaults",
            SettingsCategory::Editor => "Touch gestures, panel motion, and gizmo visual aids",
            SettingsCategory::Project => "Per-project identity, target platforms, and runtime defaults",
            SettingsCategory::InputMap => "Keyboard and controller action bindings for .bb scripts",
            SettingsCategory::Window => "Window size, display mode, vsync, and GI quality preset",
            SettingsCategory::Audio => "Per-project audio bus volumes for exported games",
            SettingsCategory::Export => "Package and deploy the active project",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioSettings {
    pub autosave_enabled: bool,
    pub autosave_interval_secs: u32,
    pub confirm_before_quit: bool,
    pub show_fps_overlay: bool,
    pub ui_scale: f32,
    pub compact_inspector: bool,
    pub undo_history_limit: u32,

    pub show_grid: bool,
    pub grid_subdivisions: u32,
    pub grid_size: f32,
    pub wireframe_shading: bool,
    pub orthographic: bool,
    pub snap_transforms: bool,
    pub translate_snap: f32,
    pub rotate_snap_deg: f32,
    pub scale_snap: f32,
    pub show_orientation_cube: bool,
    pub show_collider_wireframes: bool,

    pub fov_deg: f32,
    pub near_clip: f32,
    pub far_clip: f32,
    pub orbit_sensitivity: f32,
    pub pan_sensitivity: f32,
    pub zoom_sensitivity: f32,
    pub invert_orbit_y: bool,
    pub smooth_camera_focus: bool,
    pub focus_lerp_speed: f32,

    pub render_scale: f32,
    pub shadow_enabled: bool,
    pub shadow_bias: f32,
    pub bloom_enabled: bool,
    pub bloom_intensity: f32,
    pub tonemap_mode: u32,
    pub exposure: f32,
    pub msaa_samples: u32,
    pub vsync_mailbox: bool,
    pub target_fps: u32,

    pub gravity_y: f32,
    pub solver_iterations: u32,
    pub fixed_timestep_hz: u32,
    pub default_colliders_on_primitives: bool,
    pub ccd_default: bool,

    pub long_press_ms: u32,
    pub panel_animation_speed: f32,
    pub show_gizmo_labels: bool,
    pub highlight_selected_outline: bool,
}

impl Default for StudioSettings {
    fn default() -> Self {
        Self {
            autosave_enabled: true,
            autosave_interval_secs: 60,
            confirm_before_quit: true,
            show_fps_overlay: true,
            ui_scale: 1.0,
            compact_inspector: false,
            undo_history_limit: 128,

            show_grid: true,
            grid_subdivisions: 10,
            grid_size: 1.0,
            wireframe_shading: false,
            orthographic: false,
            snap_transforms: false,
            translate_snap: 0.5,
            rotate_snap_deg: 15.0,
            scale_snap: 0.1,
            show_orientation_cube: true,
            show_collider_wireframes: false,

            fov_deg: 60.0,
            near_clip: 0.1,
            far_clip: 1000.0,
            orbit_sensitivity: 1.0,
            pan_sensitivity: 1.0,
            zoom_sensitivity: 1.0,
            invert_orbit_y: false,
            smooth_camera_focus: true,
            focus_lerp_speed: 10.0,

            render_scale: 1.0,
            shadow_enabled: true,
            shadow_bias: 0.0001,
            bloom_enabled: true,
            bloom_intensity: 0.35,
            tonemap_mode: 0,
            exposure: 1.0,
            msaa_samples: 1,
            vsync_mailbox: true,
            target_fps: 60,

            gravity_y: -9.81,
            solver_iterations: 8,
            fixed_timestep_hz: 60,
            default_colliders_on_primitives: true,
            ccd_default: false,

            long_press_ms: 420,
            panel_animation_speed: 14.0,
            show_gizmo_labels: true,
            highlight_selected_outline: true,
        }
    }
}

fn f32_differs(a: f32, b: f32) -> bool {
    (a - b).abs() > 1e-5
}

impl StudioSettings {
    pub fn load_from_path(path: &Path) -> StudioSettings {
        match std::fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str::<StudioSettings>(&raw).unwrap_or_default(),
            Err(_) => StudioSettings::default(),
        }
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        bbe_engine::write_atomic_bytes(path, json.as_bytes())
    }

    pub fn sync_viewport_toggles(
        &mut self,
        show_grid: bool,
        wireframe_shading: bool,
        orthographic: bool,
        show_fps_overlay: bool,
    ) -> bool {
        let mut changed = false;
        if self.show_grid != show_grid {
            self.show_grid = show_grid;
            changed = true;
        }
        if self.wireframe_shading != wireframe_shading {
            self.wireframe_shading = wireframe_shading;
            changed = true;
        }
        if self.orthographic != orthographic {
            self.orthographic = orthographic;
            changed = true;
        }
        if self.show_fps_overlay != show_fps_overlay {
            self.show_fps_overlay = show_fps_overlay;
            changed = true;
        }
        changed
    }

    pub fn is_modified(&self) -> bool {
        STUDIO_CATEGORIES
            .iter()
            .any(|&cat| self.category_is_modified(cat))
    }

    pub fn category_is_modified(&self, category: SettingsCategory) -> bool {
        let d = Self::default();
        match category {
            SettingsCategory::General => {
                self.autosave_enabled != d.autosave_enabled
                    || self.autosave_interval_secs != d.autosave_interval_secs
                    || self.confirm_before_quit != d.confirm_before_quit
                    || f32_differs(self.ui_scale, d.ui_scale)
                    || self.compact_inspector != d.compact_inspector
                    || self.undo_history_limit != d.undo_history_limit
            }
            SettingsCategory::Viewport => {
                self.show_grid != d.show_grid
                    || self.grid_subdivisions != d.grid_subdivisions
                    || f32_differs(self.grid_size, d.grid_size)
                    || self.wireframe_shading != d.wireframe_shading
                    || self.orthographic != d.orthographic
                    || self.snap_transforms != d.snap_transforms
                    || f32_differs(self.translate_snap, d.translate_snap)
                    || f32_differs(self.rotate_snap_deg, d.rotate_snap_deg)
                    || f32_differs(self.scale_snap, d.scale_snap)
                    || self.show_orientation_cube != d.show_orientation_cube
                    || self.show_collider_wireframes != d.show_collider_wireframes
            }
            SettingsCategory::Camera => {
                f32_differs(self.fov_deg, d.fov_deg)
                    || f32_differs(self.near_clip, d.near_clip)
                    || f32_differs(self.far_clip, d.far_clip)
                    || f32_differs(self.orbit_sensitivity, d.orbit_sensitivity)
                    || f32_differs(self.pan_sensitivity, d.pan_sensitivity)
                    || f32_differs(self.zoom_sensitivity, d.zoom_sensitivity)
                    || self.invert_orbit_y != d.invert_orbit_y
                    || self.smooth_camera_focus != d.smooth_camera_focus
                    || f32_differs(self.focus_lerp_speed, d.focus_lerp_speed)
            }
            SettingsCategory::Renderer | SettingsCategory::Rendering => {
                f32_differs(self.render_scale, d.render_scale)
                    || self.show_fps_overlay != d.show_fps_overlay
                    || self.msaa_samples != d.msaa_samples
                    || self.vsync_mailbox != d.vsync_mailbox
                    || self.target_fps != d.target_fps
            }
            SettingsCategory::Physics => {
                f32_differs(self.gravity_y, d.gravity_y)
                    || self.solver_iterations != d.solver_iterations
                    || self.fixed_timestep_hz != d.fixed_timestep_hz
                    || self.default_colliders_on_primitives != d.default_colliders_on_primitives
                    || self.ccd_default != d.ccd_default
            }
            SettingsCategory::Editor => {
                self.long_press_ms != d.long_press_ms
                    || f32_differs(self.panel_animation_speed, d.panel_animation_speed)
                    || self.show_gizmo_labels != d.show_gizmo_labels
                    || self.highlight_selected_outline != d.highlight_selected_outline
            }
            SettingsCategory::Project
            | SettingsCategory::InputMap
            | SettingsCategory::Export
            | SettingsCategory::Window
            | SettingsCategory::Audio => false,
        }
    }

    pub fn reset_category(&mut self, category: SettingsCategory) -> bool {
        if !self.category_is_modified(category) {
            return false;
        }
        let d = Self::default();
        match category {
            SettingsCategory::General => {
                self.autosave_enabled = d.autosave_enabled;
                self.autosave_interval_secs = d.autosave_interval_secs;
                self.confirm_before_quit = d.confirm_before_quit;
                self.ui_scale = d.ui_scale;
                self.compact_inspector = d.compact_inspector;
                self.undo_history_limit = d.undo_history_limit;
            }
            SettingsCategory::Viewport => {
                self.show_grid = d.show_grid;
                self.grid_subdivisions = d.grid_subdivisions;
                self.grid_size = d.grid_size;
                self.wireframe_shading = d.wireframe_shading;
                self.orthographic = d.orthographic;
                self.snap_transforms = d.snap_transforms;
                self.translate_snap = d.translate_snap;
                self.rotate_snap_deg = d.rotate_snap_deg;
                self.scale_snap = d.scale_snap;
                self.show_orientation_cube = d.show_orientation_cube;
                self.show_collider_wireframes = d.show_collider_wireframes;
            }
            SettingsCategory::Camera => {
                self.fov_deg = d.fov_deg;
                self.near_clip = d.near_clip;
                self.far_clip = d.far_clip;
                self.orbit_sensitivity = d.orbit_sensitivity;
                self.pan_sensitivity = d.pan_sensitivity;
                self.zoom_sensitivity = d.zoom_sensitivity;
                self.invert_orbit_y = d.invert_orbit_y;
                self.smooth_camera_focus = d.smooth_camera_focus;
                self.focus_lerp_speed = d.focus_lerp_speed;
            }
            SettingsCategory::Renderer | SettingsCategory::Rendering => {
                self.render_scale = d.render_scale;
                self.show_fps_overlay = d.show_fps_overlay;
                self.msaa_samples = d.msaa_samples;
                self.vsync_mailbox = d.vsync_mailbox;
                self.target_fps = d.target_fps;
            }
            SettingsCategory::Physics => {
                self.gravity_y = d.gravity_y;
                self.solver_iterations = d.solver_iterations;
                self.fixed_timestep_hz = d.fixed_timestep_hz;
                self.default_colliders_on_primitives = d.default_colliders_on_primitives;
                self.ccd_default = d.ccd_default;
            }
            SettingsCategory::Editor => {
                self.long_press_ms = d.long_press_ms;
                self.panel_animation_speed = d.panel_animation_speed;
                self.show_gizmo_labels = d.show_gizmo_labels;
                self.highlight_selected_outline = d.highlight_selected_outline;
            }
            SettingsCategory::Project
            | SettingsCategory::InputMap
            | SettingsCategory::Export
            | SettingsCategory::Window
            | SettingsCategory::Audio => return false,
        }
        true
    }

    pub fn categories_modified(&self, categories: &[SettingsCategory]) -> bool {
        categories.iter().any(|&cat| self.category_is_modified(cat))
    }

    pub fn reset_categories(&mut self, categories: &[SettingsCategory]) -> bool {
        let mut any = false;
        for &cat in categories {
            if self.reset_category(cat) {
                any = true;
            }
        }
        any
    }

    pub fn reset_all(&mut self) -> bool {
        if !self.is_modified() {
            return false;
        }
        *self = Self::default();
        true
    }
}

pub fn project_category_is_modified(ps: &ProjectSettings, category: SettingsCategory) -> bool {
    let d = ProjectSettings::default();
    match category {
        SettingsCategory::Project => {
            ps.orientation != d.orientation
                || ps.target_desktop != d.target_desktop
                || ps.target_android != d.target_android
                || ps.renderer_preference != d.renderer_preference
                || ps.target_fps != d.target_fps
                || ps.shadows_enabled != d.shadows_enabled
                || ps.shadow_resolution != d.shadow_resolution
                || f32_differs(ps.shadow_distance, d.shadow_distance)
                || f32_differs(ps.shadow_bias, d.shadow_bias)
                || ps.soft_shadows != d.soft_shadows
                || ps.texture_cache_budget_mb != d.texture_cache_budget_mb
                || ps.max_lights != d.max_lights
                || f32_differs(ps.max_draw_distance, d.max_draw_distance)
                || f32_differs(ps.global_lod_bias, d.global_lod_bias)
                || ps.physics_max_substeps != d.physics_max_substeps
        }
        SettingsCategory::InputMap => ps.input_map != d.input_map,
        SettingsCategory::Window => {
            ps.window_width != d.window_width
                || ps.window_height != d.window_height
                || ps.window_mode != d.window_mode
                || ps.vsync != d.vsync
                || ps.gi_quality != d.gi_quality
        }
        SettingsCategory::Audio => ps.audio_buses != d.audio_buses,
        SettingsCategory::Physics => {
            f32_differs(ps.gravity_y, d.gravity_y)
                || ps.solver_iterations != d.solver_iterations
                || ps.fixed_timestep_hz != d.fixed_timestep_hz
                || ps.default_colliders_on_primitives != d.default_colliders_on_primitives
                || ps.ccd_default != d.ccd_default
                || ps.normalized_layer_names() != d.normalized_layer_names()
                || ps.physics_collision_matrix != d.physics_collision_matrix
        }
        _ => false,
    }
}

pub fn reset_project_category(ps: &mut ProjectSettings, category: SettingsCategory) -> bool {
    if !project_category_is_modified(ps, category) {
        return false;
    }
    let d = ProjectSettings::default();
    match category {
        SettingsCategory::Project => {
            ps.orientation = d.orientation;
            ps.target_desktop = d.target_desktop;
            ps.target_android = d.target_android;
            ps.renderer_preference = d.renderer_preference;
            ps.target_fps = d.target_fps;
            ps.shadows_enabled = d.shadows_enabled;
            ps.shadow_resolution = d.shadow_resolution;
            ps.shadow_distance = d.shadow_distance;
            ps.shadow_bias = d.shadow_bias;
            ps.soft_shadows = d.soft_shadows;
            ps.texture_cache_budget_mb = d.texture_cache_budget_mb;
            ps.max_lights = d.max_lights;
            ps.max_draw_distance = d.max_draw_distance;
            ps.global_lod_bias = d.global_lod_bias;
            ps.physics_max_substeps = d.physics_max_substeps;
        }
        SettingsCategory::InputMap => {
            ps.input_map = d.input_map;
        }
        SettingsCategory::Window => {
            ps.window_width = d.window_width;
            ps.window_height = d.window_height;
            ps.window_mode = d.window_mode;
            ps.vsync = d.vsync;
            ps.gi_quality = d.gi_quality;
        }
        SettingsCategory::Audio => {
            ps.audio_buses = d.audio_buses;
        }
        SettingsCategory::Physics => {
            ps.gravity_y = d.gravity_y;
            ps.solver_iterations = d.solver_iterations;
            ps.fixed_timestep_hz = d.fixed_timestep_hz;
            ps.default_colliders_on_primitives = d.default_colliders_on_primitives;
            ps.ccd_default = d.ccd_default;
            ps.physics_layer_names = d.physics_layer_names;
            ps.physics_collision_matrix = d.physics_collision_matrix;
        }
        _ => return false,
    }
    true
}

const SETTING_ROW_H: f32 = 26.0;
const SETTING_RIGHT_PAD: f32 = 6.0;
const SETTING_VAL_BOX_W: f32 = 88.0;

fn render_setting_row(
    ui: &mut egui::Ui,
    label: &str,
    is_modified: bool,
    control: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let avail_w = ui.available_width().max(180.0);
    let (row_rect, _) = ui.allocate_exact_size(vec2(avail_w, SETTING_ROW_H), Sense::hover());

    ui.painter().line_segment(
        [
            pos2(row_rect.left(), row_rect.bottom()),
            pos2(row_rect.right(), row_rect.bottom()),
        ],
        Stroke::new(1.0_f32, Palette::ROW_SEP),
    );

    let right_edge = (row_rect.right() - SETTING_RIGHT_PAD).max(row_rect.left() + 80.0);
    let label_w = ((avail_w - SETTING_RIGHT_PAD - 12.0) * 0.42).clamp(92.0, 168.0);
    let label_rect = Rect::from_min_max(
        row_rect.min,
        pos2((row_rect.left() + label_w).min(right_edge - 8.0), row_rect.max.y),
    );
    let control_rect = Rect::from_min_max(
        pos2(label_rect.right() + 6.0, row_rect.min.y),
        pos2(right_edge.max(label_rect.right() + 12.0), row_rect.max.y),
    );

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(label_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(label_rect);
            let label_color = if is_modified {
                Palette::TEXT_PRIMARY
            } else {
                Palette::TEXT_SECONDARY
            };
            ui.add(
                egui::Label::new(RichText::new(label).size(10.5).color(label_color))
                    .truncate()
                    .selectable(false),
            );
        },
    );

    let mut control_changed = false;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(control_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(control_rect);
            apply_input_visuals(ui);
            control_changed = control(ui);
        },
    );

    control_changed
}

pub fn setting_bool_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut bool,
    default_val: bool,
) -> bool {
    let is_modified = *value != default_val;
    render_setting_row(ui, label, is_modified, |ui| {
        let text = if *value { "Enabled" } else { "Disabled" };
        let resp = ui.checkbox(value, RichText::new(text).size(10.0).color(Palette::TEXT_MUTED));
        resp.changed()
    })
}

pub fn setting_slider_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    default_val: f32,
    range: RangeInclusive<f32>,
    step: f64,
    suffix: &str,
) -> bool {
    let is_modified = f32_differs(*value, default_val);
    render_setting_row(ui, label, is_modified, |ui| {
        let full = ui.available_rect_before_wrap();
        let gap = 6.0;
        let val_w = SETTING_VAL_BOX_W.min((full.width() - 48.0).max(56.0));
        let track_w = (full.width() - val_w - gap).max(36.0);
        let track_rect = Rect::from_min_size(full.min, vec2(track_w, full.height()));
        let val_rect = Rect::from_min_size(
            pos2(track_rect.right() + gap, full.min.y),
            vec2(val_w, full.height()),
        );
        let mut changed = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(track_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().slider_width = (track_w - 4.0).max(32.0);
                let slider = Slider::new(value, range.clone())
                    .step_by(step)
                    .show_value(false);
                changed |= ui.add(slider).changed();
            },
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(val_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let mut drag = DragValue::new(value)
                    .range(range)
                    .speed(step.max(0.005));
                if !suffix.is_empty() {
                    drag = drag.suffix(suffix);
                }
                changed |= ui.add_sized(vec2(val_w, 20.0), drag).changed();
            },
        );
        changed
    })
}

pub fn setting_u32_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    default_val: u32,
    range: RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    let is_modified = *value != default_val;
    render_setting_row(ui, label, is_modified, |ui| {
        let full = ui.available_rect_before_wrap();
        let gap = 6.0;
        let val_w = SETTING_VAL_BOX_W.min((full.width() - 48.0).max(56.0));
        let track_w = (full.width() - val_w - gap).max(36.0);
        let track_rect = Rect::from_min_size(full.min, vec2(track_w, full.height()));
        let val_rect = Rect::from_min_size(
            pos2(track_rect.right() + gap, full.min.y),
            vec2(val_w, full.height()),
        );
        let mut changed = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(track_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().slider_width = (track_w - 4.0).max(32.0);
                let slider = Slider::new(value, range.clone()).show_value(false);
                changed |= ui.add(slider).changed();
            },
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(val_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let mut drag = DragValue::new(value).range(range).speed(1.0);
                if !suffix.is_empty() {
                    drag = drag.suffix(suffix);
                }
                changed |= ui.add_sized(vec2(val_w, 20.0), drag).changed();
            },
        );
        changed
    })
}

pub fn setting_combo_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut u32,
    default_val: u32,
    options: &[(u32, &str)],
) -> bool {
    let is_modified = *value != default_val;
    render_setting_row(ui, label, is_modified, |ui| {
        let selected_label = options
            .iter()
            .find(|(v, _)| *v == *value)
            .map(|(_, s)| *s)
            .unwrap_or("Custom");
        let mut local_changed = false;
        let combo_w = ui.available_width().clamp(84.0, 172.0);
        ComboBox::from_id_salt(id_salt)
            .selected_text(RichText::new(selected_label).size(10.5).color(Palette::TEXT_PRIMARY))
            .width(combo_w)
            .show_ui(ui, |ui| {
                for &(opt_val, opt_label) in options {
                    if ui
                        .selectable_value(
                            value,
                            opt_val,
                            RichText::new(opt_label).size(10.5),
                        )
                        .changed()
                    {
                        local_changed = true;
                    }
                }
            });
        local_changed
    })
}

pub fn setting_text_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    hint: &str,
) -> bool {
    render_setting_row(ui, label, false, |ui| {
        let w = ui.available_width().max(80.0);
        ui.add(
            TextEdit::singleline(value)
                .desired_width(w)
                .hint_text(hint)
                .font(FontId::proportional(10.5)),
        )
        .changed()
    })
}

pub fn setting_string_combo_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut String,
    default_val: &str,
    options: &[&str],
) -> bool {
    let is_modified = value.as_str() != default_val;
    render_setting_row(ui, label, is_modified, |ui| {
        let mut local_changed = false;
        let combo_w = ui.available_width().clamp(84.0, 172.0);
        ComboBox::from_id_salt(id_salt)
            .selected_text(RichText::new(value.as_str()).size(10.5).color(Palette::TEXT_PRIMARY))
            .width(combo_w)
            .show_ui(ui, |ui| {
                for &opt in options {
                    if ui
                        .selectable_label(value.as_str() == opt, RichText::new(opt).size(10.5))
                        .clicked()
                    {
                        if value.as_str() != opt {
                            *value = opt.to_string();
                            local_changed = true;
                        }
                    }
                }
            });
        local_changed
    })
}

fn render_section_header(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .size(9.0)
            .strong()
            .color(Palette::TEXT_MUTED),
    );
    ui.add_space(2.0);
}

fn render_info_card(ui: &mut egui::Ui, label: &str, value: &str) {
    Frame::NONE
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(label.to_uppercase())
                    .size(8.5)
                    .strong()
                    .color(Palette::TEXT_MUTED),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(value)
                    .size(11.0)
                    .color(Palette::TEXT_PRIMARY),
            );
        });
}

fn render_studio_category_content(
    ui: &mut egui::Ui,
    category: SettingsCategory,
    settings: &mut StudioSettings,
) -> bool {
    let d = StudioSettings::default();
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(category.icon())
                .size(13.0)
                .color(Palette::TEXT_PRIMARY),
        );
        ui.label(
            RichText::new(category.label())
                .size(12.5)
                .strong()
                .color(Palette::TEXT_PRIMARY),
        );
    });
    ui.label(
        RichText::new(category.subtitle())
            .size(9.5)
            .color(Palette::TEXT_MUTED),
    );
    ui.add_space(4.0);

    match category {
        SettingsCategory::General => {
            render_section_header(ui, "Autosave & Session");
            changed |= setting_bool_row(
                ui,
                "Autosave Enabled",
                &mut settings.autosave_enabled,
                d.autosave_enabled,
            );
            changed |= setting_u32_row(
                ui,
                "Autosave Interval",
                &mut settings.autosave_interval_secs,
                d.autosave_interval_secs,
                10..=600,
                " s",
            );
            changed |= setting_bool_row(
                ui,
                "Confirm Before Quit",
                &mut settings.confirm_before_quit,
                d.confirm_before_quit,
            );
            render_section_header(ui, "Interface & History");
            changed |= setting_slider_row(
                ui,
                "UI Scale",
                &mut settings.ui_scale,
                d.ui_scale,
                0.80..=1.25,
                0.05,
                "x",
            );
            changed |= setting_bool_row(
                ui,
                "Compact Inspector",
                &mut settings.compact_inspector,
                d.compact_inspector,
            );
            changed |= setting_u32_row(
                ui,
                "Undo History Limit",
                &mut settings.undo_history_limit,
                d.undo_history_limit,
                16..=512,
                "",
            );
        }
        SettingsCategory::Viewport => {
            render_section_header(ui, "Grid & Guides");
            changed |= setting_bool_row(ui, "Show Grid", &mut settings.show_grid, d.show_grid);
            changed |= setting_u32_row(
                ui,
                "Grid Subdivisions",
                &mut settings.grid_subdivisions,
                d.grid_subdivisions,
                2..=32,
                "",
            );
            changed |= setting_slider_row(
                ui,
                "Grid Cell Size",
                &mut settings.grid_size,
                d.grid_size,
                0.25..=10.0,
                0.25,
                " m",
            );
            changed |= setting_bool_row(
                ui,
                "Orientation Cube",
                &mut settings.show_orientation_cube,
                d.show_orientation_cube,
            );
            changed |= setting_bool_row(
                ui,
                "Collider Wireframes",
                &mut settings.show_collider_wireframes,
                d.show_collider_wireframes,
            );
            render_section_header(ui, "Shading & Projection");
            changed |= setting_bool_row(
                ui,
                "Wireframe Shading",
                &mut settings.wireframe_shading,
                d.wireframe_shading,
            );
            changed |= setting_bool_row(
                ui,
                "Orthographic View",
                &mut settings.orthographic,
                d.orthographic,
            );
            render_section_header(ui, "Transform Snapping");
            changed |= setting_bool_row(
                ui,
                "Snap Transforms",
                &mut settings.snap_transforms,
                d.snap_transforms,
            );
            changed |= setting_slider_row(
                ui,
                "Translate Snap",
                &mut settings.translate_snap,
                d.translate_snap,
                0.05..=5.0,
                0.05,
                " m",
            );
            changed |= setting_slider_row(
                ui,
                "Rotate Snap",
                &mut settings.rotate_snap_deg,
                d.rotate_snap_deg,
                1.0..=90.0,
                1.0,
                " deg",
            );
            changed |= setting_slider_row(
                ui,
                "Scale Snap",
                &mut settings.scale_snap,
                d.scale_snap,
                0.05..=1.0,
                0.05,
                "x",
            );
        }
        SettingsCategory::Camera => {
            render_section_header(ui, "Lens & Clipping");
            changed |= setting_slider_row(
                ui,
                "Field of View",
                &mut settings.fov_deg,
                d.fov_deg,
                30.0..=110.0,
                1.0,
                " deg",
            );
            changed |= setting_slider_row(
                ui,
                "Near Clip Plane",
                &mut settings.near_clip,
                d.near_clip,
                0.01..=5.0,
                0.01,
                " m",
            );
            changed |= setting_slider_row(
                ui,
                "Far Clip Plane",
                &mut settings.far_clip,
                d.far_clip,
                50.0..=5000.0,
                50.0,
                " m",
            );
            render_section_header(ui, "Navigation");
            changed |= setting_slider_row(
                ui,
                "Orbit Sensitivity",
                &mut settings.orbit_sensitivity,
                d.orbit_sensitivity,
                0.2..=3.0,
                0.05,
                "x",
            );
            changed |= setting_slider_row(
                ui,
                "Pan Sensitivity",
                &mut settings.pan_sensitivity,
                d.pan_sensitivity,
                0.2..=3.0,
                0.05,
                "x",
            );
            changed |= setting_slider_row(
                ui,
                "Zoom Sensitivity",
                &mut settings.zoom_sensitivity,
                d.zoom_sensitivity,
                0.2..=3.0,
                0.05,
                "x",
            );
            changed |= setting_bool_row(
                ui,
                "Invert Orbit Y",
                &mut settings.invert_orbit_y,
                d.invert_orbit_y,
            );
            render_section_header(ui, "Focus Transition");
            changed |= setting_bool_row(
                ui,
                "Smooth Camera Focus",
                &mut settings.smooth_camera_focus,
                d.smooth_camera_focus,
            );
            changed |= setting_slider_row(
                ui,
                "Focus Lerp Speed",
                &mut settings.focus_lerp_speed,
                d.focus_lerp_speed,
                2.0..=30.0,
                0.5,
                "",
            );
        }
        SettingsCategory::Renderer | SettingsCategory::Rendering => {
            render_section_header(ui, "Viewport Resolution");
            changed |= setting_slider_row(
                ui,
                "Render Scale",
                &mut settings.render_scale,
                d.render_scale,
                0.50..=1.00,
                0.05,
                "x",
            );
            render_section_header(ui, "Quality & Frame Pacing");
            changed |= setting_bool_row(
                ui,
                "Show FPS Overlay",
                &mut settings.show_fps_overlay,
                d.show_fps_overlay,
            );
            changed |= setting_u32_row(
                ui,
                "Target FPS",
                &mut settings.target_fps,
                d.target_fps,
                30..=240,
                " fps",
            );
            changed |= setting_combo_row(
                ui,
                "bbe_settings_msaa_samples",
                "MSAA Samples",
                &mut settings.msaa_samples,
                d.msaa_samples,
                &[(1, "Off (1x)"), (2, "2x MSAA"), (4, "4x MSAA"), (8, "8x MSAA")],
            );
            changed |= setting_bool_row(
                ui,
                "VSync Mailbox",
                &mut settings.vsync_mailbox,
                d.vsync_mailbox,
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(icons::INFO).size(11.0).color(Palette::TEXT_MUTED));
                ui.label(
                    RichText::new(
                        "Post-processing is configured per scene in Environment; shadows are configured on SunLight.",
                    )
                    .size(9.5)
                    .color(Palette::TEXT_MUTED),
                );
            });
        }
        SettingsCategory::Editor => {
            render_section_header(ui, "Input & Motion");
            changed |= setting_u32_row(
                ui,
                "Long Press Delay",
                &mut settings.long_press_ms,
                d.long_press_ms,
                180..=900,
                " ms",
            );
            changed |= setting_slider_row(
                ui,
                "Panel Anim Speed",
                &mut settings.panel_animation_speed,
                d.panel_animation_speed,
                4.0..=30.0,
                0.5,
                "",
            );
            render_section_header(ui, "Viewport Aids");
            changed |= setting_bool_row(
                ui,
                "Show Gizmo Labels",
                &mut settings.show_gizmo_labels,
                d.show_gizmo_labels,
            );
            changed |= setting_bool_row(
                ui,
                "Selection Outline",
                &mut settings.highlight_selected_outline,
                d.highlight_selected_outline,
            );
        }
        _ => {}
    }

    changed
}

fn render_project_category_content(
    ui: &mut egui::Ui,
    category: SettingsCategory,
    project_settings: &mut ProjectSettings,
    project_path: &str,
    on_export_requested: &mut bool,
    on_create_splash_requested: &mut bool,
    close_modal: &mut bool,
) -> bool {
    let d = ProjectSettings::default();
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(category.icon())
                .size(13.0)
                .color(Palette::TEXT_PRIMARY),
        );
        ui.label(
            RichText::new(category.label())
                .size(12.5)
                .strong()
                .color(Palette::TEXT_PRIMARY),
        );
    });
    ui.label(
        RichText::new(category.subtitle())
            .size(9.5)
            .color(Palette::TEXT_MUTED),
    );
    ui.add_space(4.0);

    match category {
        SettingsCategory::Project => {
            render_section_header(ui, "Identity");
            changed |= setting_text_row(
                ui,
                "App Name",
                &mut project_settings.app_name,
                "MyGame",
            );
            changed |= setting_text_row(
                ui,
                "Package ID",
                &mut project_settings.package_id,
                "com.studio.mygame",
            );
            render_section_header(ui, "Target Platforms");
            changed |= setting_bool_row(
                ui,
                "Desktop (Windows / Linux)",
                &mut project_settings.target_desktop,
                d.target_desktop,
            );
            changed |= setting_bool_row(
                ui,
                "Android (Mobile)",
                &mut project_settings.target_android,
                d.target_android,
            );
            let plat_summary = match (project_settings.target_desktop, project_settings.target_android) {
                (true, true) => "Universal (Desktop + Android)",
                (true, false) => "Desktop Only",
                (false, true) => "Android Only",
                (false, false) => "No target platform selected",
            };
            ui.label(
                RichText::new(format!("Active target profile: {plat_summary}"))
                    .size(10.0)
                    .color(if project_settings.target_desktop || project_settings.target_android {
                        Palette::TEXT_MUTED
                    } else {
                        Palette::DANGER
                    }),
            );
            render_section_header(ui, "Runtime");
            changed |= setting_string_combo_row(
                ui,
                "bbe_proj_orientation",
                "Orientation",
                &mut project_settings.orientation,
                &d.orientation,
                &["Landscape", "Portrait", "Auto"],
            );
            changed |= setting_string_combo_row(
                ui,
                "bbe_proj_renderer_pref",
                "Renderer",
                &mut project_settings.renderer_preference,
                &d.renderer_preference,
                &["Vulkan", "OpenGL ES"],
            );
            changed |= setting_u32_row(
                ui,
                "Target FPS",
                &mut project_settings.target_fps,
                d.target_fps,
                30..=240,
                " fps",
            );
            changed |= setting_text_row(
                ui,
                "Main Scene",
                &mut project_settings.main_scene,
                "main.scene",
            );
            changed |= setting_text_row(
                ui,
                "Splash Scene (UI+Script)",
                &mut project_settings.splash_scene,
                "Splash (optional)",
            );
            ui.horizontal(|ui| {
                let btn_label = if project_settings.splash_scene.trim().is_empty() {
                    "Create UI Splash Scene"
                } else {
                    "Edit UI Splash Scene"
                };
                if ui.button(RichText::new(btn_label).size(10.5)).clicked() {
                    *on_create_splash_requested = true;
                    *close_modal = true;
                }
                ui.label(
                    RichText::new("Runs UI + .bb scripts only (no 3D pass)")
                        .size(9.5)
                        .color(Palette::TEXT_MUTED),
                );
            });
            changed |= setting_text_row(
                ui,
                "Version",
                &mut project_settings.version_name,
                "1.0.0",
            );
            changed |= setting_text_row(
                ui,
                "Icon Path",
                &mut project_settings.custom_icon_path,
                "icon.png",
            );
            render_section_header(ui, "Shadows");
            changed |= setting_bool_row(
                ui,
                "Cast Shadows",
                &mut project_settings.shadows_enabled,
                d.shadows_enabled,
            );
            let mut res_label = match project_settings.shadow_resolution {
                512 => "512".to_string(),
                2048 => "2048".to_string(),
                4096 => "4096".to_string(),
                _ => "1024".to_string(),
            };
            let def_res_label = match d.shadow_resolution {
                512 => "512",
                2048 => "2048",
                4096 => "4096",
                _ => "1024",
            };
            if setting_string_combo_row(
                ui,
                "bbe_proj_shadow_res",
                "Shadow Resolution",
                &mut res_label,
                def_res_label,
                &["512", "1024", "2048", "4096"],
            ) {
                project_settings.shadow_resolution = res_label.parse::<u32>().unwrap_or(1024);
                changed = true;
            }
            changed |= setting_slider_row(
                ui,
                "Shadow Distance",
                &mut project_settings.shadow_distance,
                d.shadow_distance,
                12.0..=120.0,
                1.0,
                " m",
            );
            changed |= setting_slider_row(
                ui,
                "Shadow Bias",
                &mut project_settings.shadow_bias,
                d.shadow_bias,
                0.0001..=0.01,
                0.0001,
                "",
            );
            changed |= setting_bool_row(
                ui,
                "Soft Shadows",
                &mut project_settings.soft_shadows,
                d.soft_shadows,
            );
            render_section_header(ui, "Optimization & Budgets");
            changed |= setting_u32_row(
                ui,
                "Texture Cache Budget",
                &mut project_settings.texture_cache_budget_mb,
                d.texture_cache_budget_mb,
                32..=2048,
                " MB",
            );
            changed |= setting_u32_row(
                ui,
                "Max Active Lights",
                &mut project_settings.max_lights,
                d.max_lights,
                4..=64,
                "",
            );
            changed |= setting_slider_row(
                ui,
                "Max Draw Distance (0=Off)",
                &mut project_settings.max_draw_distance,
                d.max_draw_distance,
                0.0..=2000.0,
                10.0,
                " m",
            );
            changed |= setting_slider_row(
                ui,
                "Global Texture LOD Bias",
                &mut project_settings.global_lod_bias,
                d.global_lod_bias,
                -2.0..=4.0,
                0.1,
                "",
            );
            changed |= setting_u32_row(
                ui,
                "Physics Max Substeps",
                &mut project_settings.physics_max_substeps,
                d.physics_max_substeps,
                1..=8,
                "",
            );
            ui.add_space(6.0);
            let display_path = if project_path.trim().is_empty() {
                "Not set"
            } else {
                project_path
            };
            render_info_card(ui, "Project Path", display_path);
        }
        SettingsCategory::InputMap => {
            render_section_header(ui, "Add Action");
            let new_act_id = ui.id().with("bbe_input_map_new_action");
            let mut new_action_buf: String = ui
                .data_mut(|d| d.get_temp::<String>(new_act_id))
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut new_action_buf)
                        .desired_width(180.0)
                        .hint_text("e.g. crouch, reload, peek"),
                );
                let trimmed = new_action_buf.trim().to_string();
                let dup = !trimmed.is_empty()
                    && project_settings
                        .input_map
                        .iter()
                        .any(|a| a.name.eq_ignore_ascii_case(&trimmed));
                let can_add = !trimmed.is_empty() && !dup;
                if ui
                    .add_enabled(
                        can_add,
                        egui::Button::new(
                            RichText::new("+ Add Action")
                                .size(10.5)
                                .color(if can_add {
                                    Palette::BG_DEEP
                                } else {
                                    Palette::TEXT_MUTED
                                }),
                        )
                        .fill(if can_add {
                            Palette::ACCENT
                        } else {
                            Palette::BG_SURFACE
                        })
                        .corner_radius(CornerRadius::same(4)),
                    )
                    .clicked()
                    && can_add
                {
                    project_settings
                        .input_map
                        .push(crate::model::InputActionBinding {
                            name: trimmed,
                            keys: Vec::new(),
                            gamepad_buttons: Vec::new(),
                        });
                    new_action_buf.clear();
                    changed = true;
                }
                if dup {
                    ui.label(
                        RichText::new("Action already exists")
                            .size(10.0)
                            .color(Palette::DANGER),
                    );
                }
            });
            ui.data_mut(|d| d.insert_temp(new_act_id, new_action_buf));

            render_section_header(ui, "Action Bindings (.bb Input Map)");
            ui.label(
                RichText::new(r#"Query these in .bb scripts with is_action_down("name"), is_action_just_pressed("name"), or action_strength("name")."#)
                    .size(9.5)
                    .color(Palette::TEXT_MUTED),
            );
            ui.add_space(4.0);

            const KEY_CHOICES: &[&str] = &[
                "W", "A", "S", "D", "Space", "E", "F", "Q", "R", "C", "Shift", "Ctrl", "Tab",
                "Escape", "Enter", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight",
                "MouseLeft", "MouseRight", "1", "2", "3", "4",
            ];
            const PAD_CHOICES: &[&str] = &[
                "South", "East", "West", "North", "LB", "RB", "LT", "RT", "Start", "Select",
                "LeftStick", "RightStick", "DPadUp", "DPadDown", "DPadLeft", "DPadRight",
            ];

            let mut remove_action_idx: Option<usize> = None;
            for (idx, action) in project_settings.input_map.iter_mut().enumerate() {
                egui::Frame::NONE
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&action.name)
                                    .size(11.0)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button(
                                            RichText::new("Remove")
                                                .size(9.5)
                                                .color(Palette::DANGER),
                                        )
                                        .clicked()
                                    {
                                        remove_action_idx = Some(idx);
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);

                        // Keyboard bindings row
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Keys:")
                                    .size(9.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            let mut remove_key_idx = None;
                            for (ki, k) in action.keys.iter().enumerate() {
                                if ui
                                    .small_button(
                                        RichText::new(format!("{k} ×"))
                                            .size(9.5)
                                            .color(Palette::TEXT_PRIMARY),
                                    )
                                    .clicked()
                                {
                                    remove_key_idx = Some(ki);
                                }
                            }
                            if let Some(ki) = remove_key_idx {
                                action.keys.remove(ki);
                                changed = true;
                            }
                            egui::ComboBox::from_id_salt(ui.id().with(("add_key", idx)))
                                .selected_text("+ Key")
                                .width(78.0)
                                .show_ui(ui, |ui| {
                                    for &k in KEY_CHOICES {
                                        if ui.selectable_label(false, k).clicked()
                                            && !action.keys.iter().any(|x| x.eq_ignore_ascii_case(k))
                                        {
                                            action.keys.push(k.to_string());
                                            changed = true;
                                        }
                                    }
                                });
                        });

                        // Controller / Gamepad bindings row
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Controller:")
                                    .size(9.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                            let mut remove_pad_idx = None;
                            for (pi, p) in action.gamepad_buttons.iter().enumerate() {
                                if ui
                                    .small_button(
                                        RichText::new(format!("{p} ×"))
                                            .size(9.5)
                                            .color(Palette::ACCENT),
                                    )
                                    .clicked()
                                {
                                    remove_pad_idx = Some(pi);
                                }
                            }
                            if let Some(pi) = remove_pad_idx {
                                action.gamepad_buttons.remove(pi);
                                changed = true;
                            }
                            egui::ComboBox::from_id_salt(ui.id().with(("add_pad", idx)))
                                .selected_text("+ Button")
                                .width(86.0)
                                .show_ui(ui, |ui| {
                                    for &p in PAD_CHOICES {
                                        if ui.selectable_label(false, p).clicked()
                                            && !action
                                                .gamepad_buttons
                                                .iter()
                                                .any(|x| x.eq_ignore_ascii_case(p))
                                        {
                                            action.gamepad_buttons.push(p.to_string());
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                ui.add_space(4.0);
            }
            if let Some(rm) = remove_action_idx {
                project_settings.input_map.remove(rm);
                changed = true;
            }
        }
        SettingsCategory::Physics => {
            render_section_header(ui, "World Simulation");
            changed |= setting_slider_row(
                ui,
                "Gravity Y",
                &mut project_settings.gravity_y,
                d.gravity_y,
                -30.0..=30.0,
                0.1,
                " m/s2",
            );
            changed |= setting_u32_row(
                ui,
                "Solver Iterations",
                &mut project_settings.solver_iterations,
                d.solver_iterations,
                1..=32,
                "",
            );
            changed |= setting_u32_row(
                ui,
                "Fixed Timestep",
                &mut project_settings.fixed_timestep_hz,
                d.fixed_timestep_hz,
                30..=240,
                " Hz",
            );
            render_section_header(ui, "Defaults");
            changed |= setting_bool_row(
                ui,
                "Default Colliders",
                &mut project_settings.default_colliders_on_primitives,
                d.default_colliders_on_primitives,
            );
            changed |= setting_bool_row(
                ui,
                "CCD by Default",
                &mut project_settings.ccd_default,
                d.ccd_default,
            );

            project_settings.ensure_physics_layers_initialized();
            render_section_header(ui, "Physics Layers");
            let avail_w = ui.available_width().max(220.0);
            let col_w = ((avail_w - 8.0) * 0.5).max(100.0);
            for pair in 0..(PHYSICS_LAYER_COUNT / 2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for offset in 0..2 {
                        let idx = pair * 2 + offset;
                        ui.allocate_ui_with_layout(
                            vec2(col_w, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(
                                    RichText::new(format!("L{}", idx + 1))
                                        .size(10.0)
                                        .strong()
                                        .color(Palette::TEXT_MUTED),
                                );
                                apply_input_visuals(ui);
                                let resp = ui.add_sized(
                                    vec2((col_w - 26.0).max(60.0), 21.0),
                                    TextEdit::singleline(
                                        &mut project_settings.physics_layer_names[idx],
                                    )
                                    .font(FontId::proportional(11.0))
                                    .hint_text(format!("Layer {}", idx + 1)),
                                );
                                if resp.changed() {
                                    changed = true;
                                }
                            },
                        );
                    }
                });
            }

            render_section_header(ui, "Layer Collision Matrix");
            let names = project_settings.normalized_layer_names();
            let cell = 20.0_f32;
            let gap = 3.0_f32;
            let label_w = 88.0_f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.add_space(label_w + 4.0);
                for col in (0..PHYSICS_LAYER_COUNT).rev() {
                    let (hdr_rect, hdr_resp) =
                        ui.allocate_exact_size(vec2(cell, 18.0), Sense::hover());
                    ui.painter().text(
                        hdr_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("{}", col + 1),
                        FontId::proportional(9.5),
                        if hdr_resp.hovered() {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        },
                    );
                    hdr_resp.on_hover_text(format!("Layer {}: {}", col + 1, names[col]));
                }
            });
            for row in 0..PHYSICS_LAYER_COUNT {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let (lbl_rect, lbl_resp) =
                        ui.allocate_exact_size(vec2(label_w, cell), Sense::hover());
                    ui.painter().text(
                        pos2(lbl_rect.right() - 4.0, lbl_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        format!("{}: {}", row + 1, names[row]),
                        FontId::proportional(10.5),
                        Palette::TEXT_SECONDARY,
                    );
                    lbl_resp.on_hover_text(format!("Layer {}: {}", row + 1, names[row]));
                    for col in (row..PHYSICS_LAYER_COUNT).rev() {
                        let enabled = project_settings.layers_collide(row, col);
                        let (box_rect, resp) =
                            ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                        let fill = if enabled {
                            Palette::TEXT_PRIMARY
                        } else if resp.hovered() {
                            Palette::BG_ELEVATED
                        } else {
                            Palette::BG_SURFACE
                        };
                        let stroke = if resp.hovered() {
                            Stroke::new(1.2_f32, Palette::TEXT_PRIMARY)
                        } else {
                            Stroke::new(1.0_f32, Palette::BORDER)
                        };
                        ui.painter().rect(
                            box_rect,
                            CornerRadius::same(3),
                            fill,
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                        if enabled {
                            let c = box_rect.center();
                            ui.painter().line_segment(
                                [pos2(c.x - 4.0, c.y + 0.5), pos2(c.x - 1.0, c.y + 3.5)],
                                Stroke::new(1.7_f32, Palette::BG_DEEP),
                            );
                            ui.painter().line_segment(
                                [pos2(c.x - 1.0, c.y + 3.5), pos2(c.x + 4.5, c.y - 3.5)],
                                Stroke::new(1.7_f32, Palette::BG_DEEP),
                            );
                        }
                        if resp.clicked() {
                            project_settings.set_layers_collide(row, col, !enabled);
                            changed = true;
                        }
                        resp.on_hover_text(format!(
                            "{} x {}: {}",
                            names[row],
                            names[col],
                            if enabled { "Collide" } else { "Ignore" }
                        ));
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(label_w + 4.0);
                let disable_btn = ui.add_sized(
                    vec2(82.0, 22.0),
                    Button::new(
                        RichText::new("Disable All")
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4)),
                );
                if disable_btn.clicked() {
                    project_settings.set_all_layer_collisions(false);
                    changed = true;
                }
                let enable_btn = ui.add_sized(
                    vec2(82.0, 22.0),
                    Button::new(
                        RichText::new("Enable All")
                            .size(10.5)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4)),
                );
                if enable_btn.clicked() {
                    project_settings.set_all_layer_collisions(true);
                    changed = true;
                }
            });
        }
        SettingsCategory::Window => {
            render_section_header(ui, "Display");
            changed |= setting_u32_row(
                ui,
                "Window Width",
                &mut project_settings.window_width,
                d.window_width,
                320..=7680,
                " px",
            );
            changed |= setting_u32_row(
                ui,
                "Window Height",
                &mut project_settings.window_height,
                d.window_height,
                240..=4320,
                " px",
            );
            changed |= setting_string_combo_row(
                ui,
                "bbe_proj_window_mode",
                "Window Mode",
                &mut project_settings.window_mode,
                &d.window_mode,
                &["Windowed", "Fullscreen", "Borderless"],
            );
            changed |= setting_bool_row(
                ui,
                "VSync",
                &mut project_settings.vsync,
                d.vsync,
            );
            changed |= setting_string_combo_row(
                ui,
                "bbe_proj_gi_quality",
                "GI Quality",
                &mut project_settings.gi_quality,
                &d.gi_quality,
                &[
                    "off",
                    "performance",
                    "studio",
                    "indoor",
                    "outdoor",
                    "cinematic",
                    "torchlight",
                ],
            );
        }
        SettingsCategory::Audio => {
            render_section_header(ui, "Buses");
            if project_settings.audio_buses.is_empty() {
                project_settings.audio_buses = crate::model::default_audio_buses();
            }
            for bus in &mut project_settings.audio_buses {
                changed |= setting_bool_row(ui, &format!("{} Muted", bus.name), &mut bus.muted, false);
                let mut vol = bus.volume;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} Volume", bus.name)).size(11.0));
                    if ui
                        .add(Slider::new(&mut vol, 0.0..=2.0).show_value(true))
                        .changed()
                    {
                        bus.volume = vol;
                        changed = true;
                    }
                });
            }
        }
        SettingsCategory::Export => {
            ui.add_space(4.0);
            changed |= setting_text_row(
                ui,
                "Windows EXE Name",
                &mut project_settings.windows_exe_name,
                "Game.exe",
            );
            changed |= setting_text_row(
                ui,
                "Linux Binary Name",
                &mut project_settings.linux_binary_name,
                "game",
            );
            let display_name = if project_settings.app_name.trim().is_empty() {
                "Untitled Project"
            } else {
                project_settings.app_name.as_str()
            };
            render_info_card(ui, "Target Project", display_name);
            ui.add_space(8.0);
            Frame::NONE
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Build & Package")
                            .size(11.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(
                            "Export the active scene, scripts, and assets into a runnable build bundle.",
                        )
                        .size(10.0)
                        .color(Palette::TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    let export_btn = Button::new(
                        RichText::new(format!("{}  Export Project", icons::DOWNLOAD))
                            .size(11.0)
                            .strong()
                            .color(Palette::BG_DEEP),
                    )
                    .fill(Palette::ACCENT)
                    .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add_sized(vec2(148.0, 28.0), export_btn).clicked() {
                        *on_export_requested = true;
                        *close_modal = true;
                    }
                });
        }
        _ => {}
    }

    changed
}

struct SettingsShellOutcome {
    changed: bool,
    reset_all: bool,
    reset_tab: bool,
}

fn render_settings_shell(
    ctx: &egui::Context,
    modal_id: &str,
    title: &str,
    categories: &[SettingsCategory],
    open: &mut bool,
    active_tab: &mut SettingsCategory,
    scope_modified: bool,
    tab_modified: bool,
    is_cat_modified: impl Fn(SettingsCategory) -> bool,
    mut render_content: impl FnMut(&mut egui::Ui, SettingsCategory, &mut bool) -> bool,
) -> SettingsShellOutcome {
    if !*open || categories.is_empty() {
        return SettingsShellOutcome {
            changed: false,
            reset_all: false,
            reset_tab: false,
        };
    }
    if !categories.contains(active_tab) {
        *active_tab = categories[0];
    }

    let mut changed = false;
    let mut close_requested = false;
    let mut footer_close = false;
    let mut footer_reset_all = false;
    let mut footer_reset_tab = false;

    let outcome = show_draggable_modal(
        ctx,
        modal_id,
        title,
        vec2(620.0, 440.0),
        false,
        |ui| {
            let body_rect = ui.max_rect();
            let sidebar_w = if body_rect.width() < 460.0 {
                104.0_f32
            } else {
                128.0_f32
            };
            let sidebar_rect = Rect::from_min_max(
                body_rect.min,
                pos2(
                    (body_rect.left() + sidebar_w).min(body_rect.right() - 120.0),
                    body_rect.max.y,
                ),
            );
            let divider_x = sidebar_rect.right() + 4.0;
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

            ui.scope_builder(UiBuilder::new().max_rect(sidebar_rect), |ui| {
                ui.shrink_clip_rect(sidebar_rect);
                ScrollArea::vertical()
                    .id_salt((modal_id, "sidebar_scroll"))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for &cat in categories {
                            let selected = *active_tab == cat;
                            let modified = is_cat_modified(cat);
                            let row_w = ui.available_width();
                            let (btn_rect, resp) =
                                ui.allocate_exact_size(vec2(row_w, 26.0), Sense::click());
                            let fill = if selected {
                                Palette::BG_ACTIVE
                            } else if resp.hovered() {
                                Palette::BG_HOVER
                            } else {
                                Palette::BG_PANEL
                            };
                            let stroke = if selected {
                                Stroke::new(1.0_f32, Palette::BORDER_BRIGHT)
                            } else {
                                Stroke::NONE
                            };
                            ui.painter()
                                .rect_filled(btn_rect, CornerRadius::same(5), fill);
                            if stroke != Stroke::NONE {
                                ui.painter().rect_stroke(
                                    btn_rect,
                                    CornerRadius::same(5),
                                    stroke,
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let fg = if selected {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_SECONDARY
                            };
                            ui.painter().text(
                                pos2(btn_rect.left() + 8.0, btn_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                cat.icon(),
                                FontId::proportional(11.0),
                                fg,
                            );
                            ui.painter().text(
                                pos2(btn_rect.left() + 26.0, btn_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                cat.label(),
                                FontId::proportional(10.5),
                                fg,
                            );
                            if modified {
                                ui.painter().circle_filled(
                                    pos2(btn_rect.right() - 8.0, btn_rect.center().y),
                                    2.5,
                                    Palette::TEXT_SECONDARY,
                                );
                            }
                            if resp.clicked() {
                                *active_tab = cat;
                            }
                        }
                    });
            });

            if content_rect.width() > 24.0 {
                ui.scope_builder(UiBuilder::new().max_rect(content_rect), |ui| {
                    ui.shrink_clip_rect(content_rect);
                    ScrollArea::vertical()
                        .id_salt((modal_id, "content_scroll", *active_tab as u8))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 6.0).max(180.0));
                            if render_content(ui, *active_tab, &mut close_requested) {
                                changed = true;
                            }
                            ui.add_space(6.0);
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
            if ui.add_sized(vec2(64.0, 24.0), done_btn).clicked() {
                footer_close = true;
            }

            let reset_all_btn = Button::new(
                RichText::new(format!("{} Reset All", icons::ROTATE_CCW))
                    .size(10.0)
                    .color(if scope_modified {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    }),
            )
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(5));
            if ui
                .add_enabled(scope_modified, reset_all_btn)
                .on_hover_text("Restore settings in this dialog to factory defaults")
                .clicked()
            {
                footer_reset_all = true;
            }

            let reset_tab_btn = Button::new(
                RichText::new(format!("{} Reset Tab", icons::ROTATE_CCW))
                    .size(10.0)
                    .color(if tab_modified {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    }),
            )
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(5));
            if ui
                .add_enabled(tab_modified, reset_tab_btn)
                .on_hover_text("Restore current tab settings to defaults")
                .clicked()
            {
                footer_reset_tab = true;
            }
        },
    );

    if footer_close {
        close_requested = true;
    }

    if outcome.closed || close_requested {
        *open = false;
    }

    SettingsShellOutcome {
        changed,
        reset_all: footer_reset_all,
        reset_tab: footer_reset_tab,
    }
}

pub fn render_studio_settings_modal(
    ctx: &egui::Context,
    open: &mut bool,
    active_tab: &mut SettingsCategory,
    settings: &mut StudioSettings,
) -> bool {
    let scope_modified = settings.categories_modified(STUDIO_CATEGORIES);
    let tab_modified = settings.category_is_modified(*active_tab);
    let snapshot = settings.clone();
    let res = render_settings_shell(
        ctx,
        "bbe_studio_settings_modal",
        &format!("{}  Studio Settings", icons::SETTINGS),
        STUDIO_CATEGORIES,
        open,
        active_tab,
        scope_modified,
        tab_modified,
        |cat| snapshot.category_is_modified(cat),
        |ui, cat, _close| render_studio_category_content(ui, cat, settings),
    );
    let mut changed = res.changed;
    if res.reset_all && settings.reset_categories(STUDIO_CATEGORIES) {
        changed = true;
    }
    if res.reset_tab && settings.reset_category(*active_tab) {
        changed = true;
    }
    changed
}

pub fn render_project_settings_modal(
    ctx: &egui::Context,
    open: &mut bool,
    active_tab: &mut SettingsCategory,
    project_settings: &mut ProjectSettings,
    project_path: &str,
    on_export_requested: &mut bool,
    on_create_splash_requested: &mut bool,
) -> bool {
    let scope_modified = PROJECT_CATEGORIES
        .iter()
        .any(|&cat| project_category_is_modified(project_settings, cat));
    let tab_modified = project_category_is_modified(project_settings, *active_tab);
    let snapshot = project_settings.clone();
    let res = render_settings_shell(
        ctx,
        "bbe_project_settings_modal",
        &format!("{}  Project Settings", icons::SLIDERS_HORIZONTAL),
        PROJECT_CATEGORIES,
        open,
        active_tab,
        scope_modified,
        tab_modified,
        |cat| project_category_is_modified(&snapshot, cat),
        |ui, cat, close| {
            render_project_category_content(
                ui,
                cat,
                project_settings,
                project_path,
                on_export_requested,
                on_create_splash_requested,
                close,
            )
        },
    );
    let mut changed = res.changed;
    if res.reset_all {
        for &cat in PROJECT_CATEGORIES {
            if reset_project_category(project_settings, cat) {
                changed = true;
            }
        }
    }
    if res.reset_tab && reset_project_category(project_settings, *active_tab) {
        changed = true;
    }
    changed
}

pub fn render_settings_modal(
    ctx: &egui::Context,
    open: &mut bool,
    active_tab: &mut SettingsCategory,
    settings: &mut StudioSettings,
    _project_name: &str,
    _project_path: &str,
    _on_export_requested: &mut bool,
) -> bool {
    render_studio_settings_modal(ctx, open, active_tab, settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("bbe_settings_test_{tag}_{nanos}"))
    }

    #[test]
    fn default_values_match_spec() {
        let s = StudioSettings::default();
        assert!(s.autosave_enabled);
        assert_eq!(s.autosave_interval_secs, 60);
        assert!(s.confirm_before_quit);
        assert!(s.show_fps_overlay);
        assert!(!f32_differs(s.ui_scale, 1.0));
        assert!(!f32_differs(s.render_scale, 1.0));
        assert!(!s.compact_inspector);
        assert_eq!(s.undo_history_limit, 128);
        assert_eq!(s.msaa_samples, 1);
        assert!(s.vsync_mailbox);
        assert_eq!(s.target_fps, 60);
        assert!(!s.is_modified());
        assert!(STUDIO_CATEGORIES.contains(&SettingsCategory::Renderer));
        assert!(!PROJECT_CATEGORIES.contains(&SettingsCategory::Rendering));
        assert!(!PROJECT_CATEGORIES.contains(&SettingsCategory::Renderer));
    }

    #[test]
    fn json_persistence_roundtrip_and_fallbacks() {
        let dir = unique_temp_dir("roundtrip");
        let path = dir.join("nested").join("studio_settings.json");

        let missing = StudioSettings::load_from_path(&path);
        assert_eq!(missing, StudioSettings::default());

        let mut custom = StudioSettings::default();
        custom.autosave_enabled = false;
        custom.autosave_interval_secs = 180;
        custom.ui_scale = 1.25;
        custom.render_scale = 0.75;
        custom.fov_deg = 75.0;
        custom.msaa_samples = 4;
        custom.long_press_ms = 550;

        custom.save_to_path(&path).expect("save settings");
        assert!(path.exists());
        let loaded = StudioSettings::load_from_path(&path);
        assert_eq!(loaded, custom);

        std::fs::write(&path, "{ invalid json").expect("write corrupt");
        let fallback = StudioSettings::load_from_path(&path);
        assert_eq!(fallback, StudioSettings::default());

        std::fs::write(&path, r#"{"fov_deg": 82.0, "render_scale": 0.85}"#).expect("write partial");
        let partial = StudioSettings::load_from_path(&path);
        assert!(!f32_differs(partial.fov_deg, 82.0));
        assert!(!f32_differs(partial.render_scale, 0.85));
        assert_eq!(partial.autosave_interval_secs, 60);
        assert!(partial.show_grid);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_category_and_project_settings_scope() {
        let mut s = StudioSettings::default();
        s.ui_scale = 1.3;
        s.render_scale = 0.7;
        s.fov_deg = 85.0;
        s.long_press_ms = 600;

        assert!(s.category_is_modified(SettingsCategory::General));
        assert!(s.category_is_modified(SettingsCategory::Renderer));
        assert!(s.category_is_modified(SettingsCategory::Camera));
        assert!(s.category_is_modified(SettingsCategory::Editor));
        assert!(!s.category_is_modified(SettingsCategory::Viewport));

        assert!(s.reset_category(SettingsCategory::Renderer));
        assert!(!s.category_is_modified(SettingsCategory::Renderer));
        assert!(!f32_differs(s.render_scale, 1.0));

        assert!(s.reset_all());
        assert_eq!(s, StudioSettings::default());

        let mut ps = ProjectSettings::default();
        assert!(!project_category_is_modified(&ps, SettingsCategory::Physics));
        ps.gravity_y = -3.7;
        assert!(project_category_is_modified(&ps, SettingsCategory::Physics));
        assert!(reset_project_category(&mut ps, SettingsCategory::Physics));
        assert!(!f32_differs(ps.gravity_y, -9.81));
    }

    #[test]
    fn single_field_reset_helpers_and_modals_render() {
        let ctx = egui::Context::default();
        let mut open = true;
        let mut settings = StudioSettings::default();
        settings.autosave_enabled = false;
        settings.render_scale = 0.8;
        let mut project_settings = ProjectSettings::default();
        project_settings.gravity_y = -12.0;
        let mut export_requested = false;

        for &cat in STUDIO_CATEGORIES {
            let mut active_tab = cat;
            let mut raw = RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0)));
            let _ = ctx.run(raw, |c| {
                let _ = render_studio_settings_modal(c, &mut open, &mut active_tab, &mut settings);
            });
            assert!(open);
        }

        for &cat in PROJECT_CATEGORIES {
            let mut active_tab = cat;
            let mut raw = RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0)));
            let _ = ctx.run(raw, |c| {
                let mut create_splash_requested = false;
                let _ = render_project_settings_modal(
                    c,
                    &mut open,
                    &mut active_tab,
                    &mut project_settings,
                    "/tmp/DemoProject",
                    &mut export_requested,
                    &mut create_splash_requested,
                );
            });
            assert!(open);
        }

        let mut bool_val = false;
        let mut toggle_pos = None;
        let mut raw = RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(420.0, 260.0)));
        let _ = ctx.run(raw, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let _ = setting_bool_row(ui, "Autosave", &mut bool_val, true);
                let last_row = ui.min_rect();
                toggle_pos = Some(pos2(last_row.left() + 190.0, last_row.top() + 13.0));
            });
        });

        let click_pt = toggle_pos.expect("toggle checkbox position");
        let mut changed_on_click = false;
        for pressed in [true, false] {
            let mut click_raw = RawInput::default();
            click_raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(420.0, 260.0)));
            click_raw.events = vec![
                Event::PointerMoved(click_pt),
                Event::PointerButton {
                    pos: click_pt,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ];
            let _ = ctx.run(click_raw, |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    if setting_bool_row(ui, "Autosave", &mut bool_val, true) {
                        changed_on_click = true;
                    }
                });
            });
        }
        assert!(changed_on_click);
        assert!(bool_val);
    }

    #[test]
    fn atomic_save_roundtrip_leaves_no_tmp_files() {
        let dir = unique_temp_dir("atomic_roundtrip");
        let nested = dir.join("nested");
        let path = nested.join("studio_settings.json");

        let mut initial = StudioSettings::default();
        initial.show_grid = false;
        initial.wireframe_shading = true;
        initial.fov_deg = 72.0;
        initial.save_to_path(&path).expect("initial atomic save");

        let mut updated = initial.clone();
        updated.orthographic = true;
        updated.show_fps_overlay = false;
        updated.target_fps = 120;
        updated.save_to_path(&path).expect("overwrite atomic save");

        let loaded = StudioSettings::load_from_path(&path);
        assert_eq!(loaded, updated);

        let entries: Vec<String> = std::fs::read_dir(&nested)
            .expect("read settings dir")
            .map(|entry| {
                entry
                    .expect("dir entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(entries, vec!["studio_settings.json".to_string()]);
        assert!(!entries.iter().any(|name| name.contains(".tmp")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_viewport_toggles_detects_changes_and_updates_fields() {
        let mut settings = StudioSettings::default();
        assert!(!settings.sync_viewport_toggles(true, false, false, true));

        assert!(settings.sync_viewport_toggles(false, false, false, true));
        assert!(!settings.show_grid);
        assert!(!settings.sync_viewport_toggles(false, false, false, true));

        assert!(settings.sync_viewport_toggles(false, true, false, true));
        assert!(settings.wireframe_shading);

        assert!(settings.sync_viewport_toggles(false, true, true, true));
        assert!(settings.orthographic);

        assert!(settings.sync_viewport_toggles(false, true, true, false));
        assert!(!settings.show_fps_overlay);
        assert!(!settings.sync_viewport_toggles(false, true, true, false));
    }
}
