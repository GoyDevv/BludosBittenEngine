use crate::icons;
use crate::modal::show_draggable_modal;
use crate::model::{NodeKind, SceneDocument};
use crate::studio::{BbeStudioUi, BottomTab, ScriptTab};
use crate::theme::Palette;
use egui::{
    Align, Area, Button, Color32, CornerRadius, FontId, Frame, Id, Key, Label, Layout, Margin,
    Order, Pos2, Rect, Response, RichText, ScrollArea, Sense, Stroke, TextEdit, UiBuilder, Vec2,
    pos2, vec2,
};
use std::collections::HashSet;
use std::time::Duration;

pub const LONG_PRESS_DURATION_SECS: f64 = 0.42;
pub const LONG_PRESS_MAX_DRAG_PX: f32 = 10.0;
pub const CONTEXT_MENU_MAX_HEIGHT: f32 = 260.0;
pub const CONTEXT_MENU_WIDTH: f32 = 204.0;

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
        "3D / Environment",
        &[
            NodeKind::Node3D,
            NodeKind::Mesh3D,
            NodeKind::Cube,
            NodeKind::Sphere,
            NodeKind::Cylinder,
            NodeKind::Capsule,
            NodeKind::Plane,
            NodeKind::Camera,
            NodeKind::AudioSource,
            NodeKind::TriggerZone,
            NodeKind::ParticleEmitter,
            NodeKind::Decal,
            NodeKind::ReflectionProbe,
        ],
    ),
    (
        "Lighting",
        &[
            NodeKind::SunLight,
            NodeKind::DirectionalLight,
            NodeKind::PointLight,
            NodeKind::SpotLight,
        ],
    ),
    ("Script", &[NodeKind::Script]),
    (
        "2D",
        &[NodeKind::Sprite2D, NodeKind::Camera2D, NodeKind::Tilemap2D],
    ),
    (
        "UI",
        &[
            NodeKind::ScreenGui,
            NodeKind::UiPanel,
            NodeKind::UiLabel,
            NodeKind::UiButton,
            NodeKind::UiProgressBar,
            NodeKind::UiJoystick,
        ],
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
        NodeKind::SunLight => "Directional sunlight casting shadows across the scene.",
        NodeKind::DirectionalLight => "Directional light source with configurable shadow range and bias.",
        NodeKind::PointLight => "Omnidirectional point light illuminating nearby surfaces.",
        NodeKind::SpotLight => "Focused cone spotlight with adjustable angle and range.",
        NodeKind::Script => "Attachable .bb v1.0 script node with on once and on repeat hooks.",
        NodeKind::Sprite2D => "2D colored sprite with transform, z-index, and 2D physics.",
        NodeKind::Camera2D => "2D orthographic viewport camera with zoom control.",
        NodeKind::Tilemap2D => "Grid-based 2D tilemap with interactive paint and erase brush.",
        NodeKind::ScreenGui => "HUD overlay container for grouping screen-space UI controls.",
        NodeKind::UiPanel => "Screen-space container panel with background fill and anchor.",
        NodeKind::UiLabel => "Screen-space text label for HUD readouts and titles.",
        NodeKind::UiButton => "Interactive touch and click button bound to an action ID.",
        NodeKind::UiProgressBar => "Horizontal progress bar for health, stamina, or loading.",
        NodeKind::UiJoystick => "Virtual on-screen thumbstick outputting 2D input axes.",
    }
}

pub fn node_icon_and_color(kind: NodeKind) -> (&'static str, Color32) {
    match kind {
        NodeKind::Environment => (icons::GLOBE, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        NodeKind::SunLight => (icons::SUN, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::DirectionalLight => (icons::SUN_MEDIUM, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::PointLight => (icons::LIGHTBULB, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::SpotLight => (icons::FLASHLIGHT, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::Script => (icons::FILE_CODE_2, Color32::from_rgb(0x6E, 0xC8, 0x8E)),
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
        NodeKind::Sprite2D => (icons::IMAGE, Color32::from_rgb(0xA8, 0x8B, 0xF5)),
        NodeKind::Camera2D => (icons::CAMERA, Color32::from_rgb(0xA8, 0x8B, 0xF5)),
        NodeKind::Tilemap2D => (icons::GRID_3X3, Color32::from_rgb(0xA8, 0x8B, 0xF5)),
        NodeKind::ScreenGui => (icons::LAYOUT_DASHBOARD, Color32::from_rgb(0x56, 0xC8, 0xC8)),
        NodeKind::UiPanel => (icons::SQUARE, Color32::from_rgb(0x56, 0xC8, 0xC8)),
        NodeKind::UiLabel => (icons::TYPE, Color32::from_rgb(0x56, 0xC8, 0xC8)),
        NodeKind::UiButton => (icons::MOUSE_POINTER_2, Color32::from_rgb(0x56, 0xC8, 0xC8)),
        NodeKind::UiProgressBar => (icons::GAUGE, Color32::from_rgb(0x56, 0xC8, 0xC8)),
        NodeKind::UiJoystick => (icons::GAMEPAD_2, Color32::from_rgb(0x56, 0xC8, 0xC8)),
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

pub fn render_explorer_context_menu(
    studio: &BbeStudioUi,
    ctx: &egui::Context,
    state: &mut ExplorerInteractionState,
) -> Option<ExplorerContextAction> {
    let menu = state.context_menu?;
    let Some(node) = studio.scene.node_by_id(menu.node_id) else {
        state.close_context_menu();
        return None;
    };

    let screen = ctx.screen_rect();
    let est_size = vec2(CONTEXT_MENU_WIDTH, CONTEXT_MENU_MAX_HEIGHT + 34.0);
    let clamped_pos = clamp_popup_pos(menu.anchor_pos, est_size, screen);

    let node_id = node.id;
    let is_env = node.kind == NodeKind::Environment;
    let is_deletable = node.kind.is_deletable();
    let env_id = studio.scene.environment_id();
    let can_unparent = !is_env && node.parent_id.is_some_and(|pid| Some(pid) != env_id);
    let can_group = if state.multi_select_mode && !state.multi_selected_ids.is_empty() {
        state.multi_selected_ids.iter().any(|&id| {
            studio
                .scene
                .node_by_id(id)
                .is_some_and(|n| n.kind != NodeKind::Environment)
        })
    } else {
        studio
            .selected_node_id
            .or(studio.scene.selected_id)
            .or(Some(node_id))
            .and_then(|id| studio.scene.node_by_id(id))
            .is_some_and(|n| n.kind != NodeKind::Environment)
    };
    let can_ungroup = !is_env && !studio.scene.children_of(Some(node_id)).is_empty();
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
    let any_multi_locked = is_multi_ctx
        && state.multi_selected_ids.iter().any(|&id| {
            studio.scene.node_by_id(id).is_some_and(|n| n.locked)
        });
    let any_multi_deletable = is_multi_ctx
        && state.multi_selected_ids.iter().any(|&id| {
            studio.scene.node_by_id(id).is_some_and(|n| n.kind.is_deletable())
        });
    let any_multi_unparentable = is_multi_ctx
        && state.multi_selected_ids.iter().any(|&id| {
            studio
                .scene
                .node_by_id(id)
                .is_some_and(|n| n.kind != NodeKind::Environment && n.parent_id.is_some_and(|pid| Some(pid) != env_id))
        });

    let mut emitted: Option<ExplorerContextAction> = None;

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
                                    if any_multi_locked { icons::UNLOCK } else { icons::LOCK },
                                    if any_multi_locked { "Unlock Selected" } else { "Lock Selected" },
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
                                    !is_env,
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

fn apply_local_context_action(studio: &mut BbeStudioUi, action: ExplorerContextAction) {
    match action {
        ExplorerContextAction::AddChildNode(id) => {
            studio.selected_node_id = Some(id);
            studio.open_create_node_modal();
        }
        ExplorerContextAction::Duplicate(id) => {
            studio.duplicate_selected_or(id);
        }
        ExplorerContextAction::Rename(id) => {
            if let Some(node) = studio.scene.node_by_id(id) {
                if node.kind != NodeKind::Environment {
                    studio.renaming_node_id = Some(id);
                    studio.rename_node_buf = node.name.clone();
                }
            }
        }
        ExplorerContextAction::ToggleVisibility(id) => {
            studio.push_undo();
            if let Some(node) = studio.scene.node_by_id_mut(id) {
                node.visible = !node.visible;
                studio.dirty = true;
                studio.bump_scene_revision();
            }
        }
        ExplorerContextAction::ToggleLock(id) => {
            studio.push_undo();
            if let Some(node) = studio.scene.node_by_id_mut(id) {
                if node.kind != NodeKind::Environment {
                    node.locked = !node.locked;
                    studio.dirty = true;
                    studio.bump_scene_revision();
                }
            }
        }
        ExplorerContextAction::DeleteSelected => {
            let ids: Vec<u32> = studio
                .scene
                .effective_selected_ids()
                .into_iter()
                .filter(|id| {
                    studio
                        .scene
                        .node_by_id(*id)
                        .is_some_and(|n| n.kind.is_deletable())
                })
                .collect();
            if !ids.is_empty() {
                studio.push_undo();
                for id in ids {
                    let _ = studio.scene.delete_node(id);
                }
                studio.selected_node_id = studio.scene.selected_id;
                studio.dirty = true;
                studio.bump_scene_revision();
            }
        }
        ExplorerContextAction::DuplicateSelected => {
            let ids = studio.scene.effective_selected_ids();
            if !ids.is_empty() {
                studio.push_undo();
                let mut last_new = None;
                for id in ids {
                    if let Some(new_id) = studio.scene.duplicate_node(id) {
                        last_new = Some(new_id);
                    }
                }
                if let Some(nid) = last_new {
                    studio.selected_node_id = Some(nid);
                    studio.dirty = true;
                    studio.bump_scene_revision();
                }
            }
        }
        ExplorerContextAction::ToggleVisibilitySelected => {
            let ids = studio.scene.effective_selected_ids();
            if !ids.is_empty() {
                studio.push_undo();
                let any_vis = ids
                    .iter()
                    .any(|id| studio.scene.node_by_id(*id).is_some_and(|n| n.visible));
                for id in ids {
                    if let Some(node) = studio.scene.node_by_id_mut(id) {
                        node.visible = !any_vis;
                    }
                }
                studio.dirty = true;
                studio.bump_scene_revision();
            }
        }
        ExplorerContextAction::ToggleLockSelected => {
            let ids = studio.scene.effective_selected_ids();
            if !ids.is_empty() {
                studio.push_undo();
                let any_locked = ids
                    .iter()
                    .any(|id| studio.scene.node_by_id(*id).is_some_and(|n| n.locked));
                for id in ids {
                    if let Some(node) = studio.scene.node_by_id_mut(id) {
                        if node.kind != NodeKind::Environment {
                            node.locked = !any_locked;
                        }
                    }
                }
                studio.dirty = true;
                studio.bump_scene_revision();
            }
        }
        ExplorerContextAction::UnparentSelected => {
            if let Some(env_id) = studio.scene.environment_id() {
                let ids = studio.scene.effective_selected_ids();
                if !ids.is_empty() {
                    studio.push_undo();
                    let mut changed = false;
                    for id in ids {
                        if studio.scene.reparent_node(id, env_id) {
                            changed = true;
                        }
                    }
                    if changed {
                        studio.dirty = true;
                        studio.bump_scene_revision();
                    }
                }
            }
        }
        ExplorerContextAction::SaveBranchAsPrefab(id) => {
            if let Some(name) = studio.scene.node_by_id(id).map(|n| n.name.clone()) {
                let proj = studio.project_name.clone();
                match studio
                    .storage
                    .save_prefab_subtree(&proj, &name, &studio.scene, id)
                {
                    Ok(()) => {
                        if let Some(node) = studio.scene.node_by_id_mut(id) {
                            node.prefab_source = Some(format!("prefabs/{name}.json"));
                        }
                        studio.log_info(format!("Saved prefab branch '{name}'"));
                    }
                    Err(e) => {
                        studio.log_info(format!("Failed to save prefab: {e}"));
                    }
                }
            }
        }
        ExplorerContextAction::UnparentToRoot(id) => {
            if let Some(env_id) = studio.scene.environment_id() {
                studio.push_undo();
                if studio.scene.reparent_node(id, env_id) {
                    studio.expand_ancestors(id);
                    studio.dirty = true;
                    studio.bump_scene_revision();
                    studio.log_info(format!("Unparented node #{id} to Environment"));
                }
            }
        }
        ExplorerContextAction::GroupSelected => {
            let ids = studio.scene.effective_selected_ids();
            let target_ids = if ids.is_empty() {
                studio.selected_node_id.into_iter().collect::<Vec<_>>()
            } else {
                ids
            };
            studio.push_undo();
            if let Some(group_id) = studio.scene.group_nodes(&target_ids) {
                studio.selected_node_id = Some(group_id);
                studio.expand_ancestors(group_id);
                studio.dirty = true;
                studio.bump_scene_revision();
                studio.log_info(format!("Grouped {} node(s)", target_ids.len()));
            }
        }
        ExplorerContextAction::Ungroup(id) => {
            studio.push_undo();
            if studio.scene.ungroup_node(id) {
                studio.selected_node_id = studio.scene.selected_id;
                studio.dirty = true;
                studio.bump_scene_revision();
                studio.log_info(format!("Ungrouped node #{id}"));
            }
        }
        ExplorerContextAction::Delete(id) => {
            studio.delete_node_by_id(id);
        }
        ExplorerContextAction::CopyNode(_)
        | ExplorerContextAction::CutNode(_)
        | ExplorerContextAction::PasteNode(_)
        | ExplorerContextAction::FocusCamera(_) => {}
    }
}

pub fn render_explorer_card(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    let state_id = Id::new("bbe_explorer_interaction_state");
    let mut state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<ExplorerInteractionState>(state_id))
        .unwrap_or_default();
    let actions = render_explorer_card_with_state(studio, ui, rect, &mut state);
    for action in actions {
        apply_local_context_action(studio, action);
    }
    ui.ctx().data_mut(|d| d.insert_temp(state_id, state));
}

pub fn render_explorer_card_with_state(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut ExplorerInteractionState,
) -> Vec<ExplorerContextAction> {
    state.prune_missing_nodes(&studio.scene);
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
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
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
                                .filter(|n| {
                                    n.parent_id.is_some()
                                        && !studio.scene.children_of(Some(n.id)).is_empty()
                                })
                                .map(|n| n.id)
                                .collect();
                            if to_collapse.is_empty() {
                                to_collapse = studio
                                    .scene
                                    .nodes
                                    .iter()
                                    .filter(|n| !studio.scene.children_of(Some(n.id)).is_empty())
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

                if studio.explorer_search_visible {
                    ui.add_space(5.0);
                    let row_w = ui.available_width().max(80.0);
                    let multi_w = 54.0_f32;
                    let gap = 4.0_f32;
                    let search_w = (row_w - multi_w - gap).max(40.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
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
                        if render_multi_select_pill(ui, state.multi_select_mode, multi_w).clicked()
                        {
                            let next = !state.multi_select_mode;
                            let collapsed =
                                state.set_multi_select_mode(next, studio.selected_node_id);
                            if !next && studio.selected_node_id != collapsed {
                                studio.selected_node_id = collapsed;
                                studio.bump_scene_revision();
                            }
                        }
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
                let mut roots = studio.scene.children_of(None);
                roots.sort_by_key(|id| {
                    studio
                        .scene
                        .node_by_id(*id)
                        .map(|n| match n.kind {
                            NodeKind::Environment => 0,
                            NodeKind::ScreenGui => 1,
                            _ => 2,
                        })
                        .unwrap_or(3)
                });

                let mut actions = TreeRowActions::default();
                let renaming_id = studio.renaming_node_id;
                let mut rename_buf = studio.rename_node_buf.clone();
                let dragging_id = studio.explorer_drag_node_id;

                let bottom_bar_h = 62.0;
                let tree_max_h = (ui.available_height() - bottom_bar_h - 4.0).max(48.0);
                ScrollArea::vertical()
                    .id_salt("bbe_explorer_tree")
                    .max_height(tree_max_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for root_id in roots {
                            render_tree_node(
                                studio,
                                ui,
                                root_id,
                                0,
                                &query,
                                renaming_id,
                                &mut rename_buf,
                                dragging_id,
                                state,
                                &mut actions,
                            );
                        }
                    });

                studio.rename_node_buf = rename_buf;

                ui.add_space(4.0);
                Frame::new()
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(6, 5))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(sel_id) = studio.selected_node_id {
                            if let Some(sel_node) = studio.scene.node_by_id(sel_id) {
                                let sel_name = sel_node.name.clone();
                                let sel_kind = sel_node.kind;
                                let sel_vis = sel_node.visible;
                                let sel_locked = sel_node.locked;
                                ui.horizontal(|ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(&sel_name)
                                                .size(10.0)
                                                .strong()
                                                .color(Palette::TEXT_PRIMARY),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                    let btn_h = 24.0;
                                    if sel_kind != NodeKind::Environment {
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(format!("{} Rename", icons::PEN_TOOL))
                                                        .size(9.5)
                                                        .color(Palette::TEXT_PRIMARY),
                                                )
                                                .fill(Palette::BG_ELEVATED)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(0.0, btn_h)),
                                            )
                                            .clicked()
                                        {
                                            actions.start_rename = Some(sel_id);
                                        }
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(format!("{} Dup", icons::COPY))
                                                        .size(9.5)
                                                        .color(Palette::TEXT_PRIMARY),
                                                )
                                                .fill(Palette::BG_ELEVATED)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(0.0, btn_h)),
                                            )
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
                                                    .size(10.5)
                                                    .color(if sel_vis {
                                                        Palette::TEXT_PRIMARY
                                                    } else {
                                                        Palette::TEXT_MUTED
                                                    }),
                                            )
                                            .fill(Palette::BG_ELEVATED)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(4))
                                            .min_size(vec2(26.0, btn_h)),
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
                                                        .size(10.5)
                                                        .color(if sel_locked {
                                                            Palette::ACCENT
                                                        } else {
                                                            Palette::TEXT_MUTED
                                                        }),
                                                )
                                                .fill(Palette::BG_ELEVATED)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(26.0, btn_h)),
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
                                                    RichText::new(format!("{} Edit", icons::CODE_2))
                                                        .size(9.5)
                                                        .color(Color32::from_rgb(0x6E, 0xC8, 0x8E)),
                                                )
                                                .fill(Palette::BG_ELEVATED)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(0.0, btn_h)),
                                            )
                                            .clicked()
                                        {
                                            actions.open_script = Some(sel_id);
                                        }
                                    }
                                    if sel_kind.is_deletable() {
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(icons::TRASH_2)
                                                        .size(10.5)
                                                        .color(Palette::DANGER),
                                                )
                                                .fill(Palette::BG_ELEVATED)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(26.0, btn_h)),
                                            )
                                            .on_hover_text("Delete Node")
                                            .clicked()
                                        {
                                            actions.delete = Some(sel_id);
                                        }
                                    }
                                });
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.add(
                                    Label::new(
                                        RichText::new("Select a node for actions")
                                            .size(9.5)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .selectable(false),
                                );
                            });
                        }
                    });

                if let Some((node_id, anchor_pos, opened_at)) = actions.open_context_menu {
                    state.context_menu = Some(ExplorerContextMenuState {
                        node_id,
                        anchor_pos,
                        opened_at,
                    });
                    studio.explorer_drag_node_id = None;
                }

                if let Some(drag_start) = actions.start_drag {
                    if !state.is_context_menu_open() {
                        studio.explorer_drag_node_id = Some(drag_start);
                    }
                }
                if let Some((child_id, new_parent_id, insert_idx)) = actions.reorder {
                    studio.push_undo();
                    if studio
                        .scene
                        .reorder_node(child_id, new_parent_id, insert_idx)
                    {
                        studio.expand_ancestors(child_id);
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        studio.log_info(format!("Reordered node #{child_id}"));
                    }
                    studio.explorer_drag_node_id = None;
                } else if let Some((child_id, new_parent_id)) = actions.reparent {
                    studio.push_undo();
                    if studio.scene.reparent_node(child_id, new_parent_id) {
                        studio.expand_ancestors(child_id);
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        studio.log_info(format!("Reparented node #{child_id}"));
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
                }
                if let Some(id) = actions.open_script {
                    studio.selected_node_id = Some(id);
                    studio.bottom_expanded = true;
                    studio.bottom_tab = BottomTab::Script;
                    studio.active_script_tab = ScriptTab::Node(id);
                    studio.refresh_syntax_check();
                }
                if let Some(id) = actions.start_rename {
                    if let Some(node) = studio.scene.node_by_id(id) {
                        if node.kind != NodeKind::Environment {
                            studio.renaming_node_id = Some(id);
                            studio.rename_node_buf = node.name.clone();
                        }
                    }
                }
                if let Some((id, new_name)) = actions.commit_rename {
                    let trimmed = new_name.trim().to_string();
                    if !trimmed.is_empty() {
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
                    studio.push_undo();
                    if let Some(node) = studio.scene.node_by_id_mut(id) {
                        node.visible = !node.visible;
                        studio.dirty = true;
                        studio.bump_scene_revision();
                    }
                }
                if let Some(id) = actions.toggle_lock {
                    studio.push_undo();
                    if let Some(node) = studio.scene.node_by_id_mut(id) {
                        if node.kind != NodeKind::Environment {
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
                    studio.delete_node_by_id(id);
                }
            });
    });

    if let Some(ctx_action) = render_explorer_context_menu(studio, ui.ctx(), state) {
        emitted_context_actions.push(ctx_action);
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

fn subtree_matches(studio: &BbeStudioUi, node_id: u32, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if let Some(node) = studio.scene.node_by_id(node_id) {
        if node.name.to_ascii_lowercase().contains(query)
            || node.kind.display_name().to_ascii_lowercase().contains(query)
        {
            return true;
        }
    }
    for child in studio.scene.children_of(Some(node_id)) {
        if subtree_matches(studio, child, query) {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn render_tree_node(
    studio: &BbeStudioUi,
    ui: &mut egui::Ui,
    node_id: u32,
    depth: usize,
    query: &str,
    renaming_id: Option<u32>,
    rename_buf: &mut String,
    dragging_id: Option<u32>,
    state: &mut ExplorerInteractionState,
    actions: &mut TreeRowActions,
) {
    if !subtree_matches(studio, node_id, query) {
        return;
    }
    let Some(node) = studio.scene.node_by_id(node_id) else {
        return;
    };
    let children = studio.scene.children_of(Some(node_id));
    let has_children = !children.is_empty();
    let is_expanded = !studio.collapsed_nodes.contains(&node_id) || !query.is_empty();
    let is_selected = studio.selected_node_id == Some(node_id);
    let multi_mode = state.multi_select_mode;
    let is_multi_selected = multi_mode && state.multi_selected_ids.contains(&node_id);
    let is_renaming = renaming_id == Some(node_id);
    let (icon_glyph, base_icon_col) = node_icon_and_color(node.kind);

    let (now, primary_down, pointer_pos, pointer_released) = ui.input(|i| {
        (
            i.time,
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
            i.pointer.primary_released(),
        )
    });
    let row_h = 24.0;
    let avail_w = ui.available_width().max(40.0);
    let row_sense = if node.kind != NodeKind::Environment && !is_renaming && !multi_mode {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(avail_w, row_h), row_sense);

    let can_drop_onto = dragging_id.is_some_and(|did| studio.scene.can_reparent(did, node_id));
    let can_drop_sibling = dragging_id.is_some_and(|did| {
        did != node_id
            && node.parent_id.is_some_and(|pid| studio.scene.can_reparent(did, pid))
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
                        let siblings = studio.scene.children_of(Some(pid));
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

    let drop_onto = drop_zone == Some(1);
    let row_fill = if drop_onto {
        Palette::BG_ACTIVE
    } else if is_multi_selected {
        Palette::BG_ACTIVE
    } else if is_selected {
        Palette::BG_ELEVATED
    } else if row_resp.hovered() {
        Palette::BG_SURFACE
    } else {
        Color32::TRANSPARENT
    };
    if row_fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(4), row_fill);
    }
    if drop_zone == Some(0) {
        ui.painter().line_segment(
            [pos2(row_rect.left() + 4.0, row_rect.top()), pos2(row_rect.right() - 4.0, row_rect.top())],
            Stroke::new(2.0_f32, Palette::ACCENT),
        );
    } else if drop_zone == Some(2) {
        ui.painter().line_segment(
            [pos2(row_rect.left() + 4.0, row_rect.bottom()), pos2(row_rect.right() - 4.0, row_rect.bottom())],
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
                ui.add_space((depth as f32) * 10.0);
            }

            if has_children {
                let chevron = if is_expanded {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                };
                if ui
                    .add_sized(
                        vec2(24.0, 22.0),
                        Button::new(
                            RichText::new(chevron)
                                .size(12.5)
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
                ui.add_space(24.0);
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

            let icon_col = if !node.visible {
                Palette::TEXT_MUTED
            } else {
                base_icon_col
            };
            ui.add(
                Label::new(RichText::new(icon_glyph).size(11.5).color(icon_col)).selectable(false),
            );

            let trailing_w = {
                let mut w = 0.0;
                if is_selected && !multi_mode && node.kind != NodeKind::Environment {
                    w += 18.0;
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
                let name_col = if !node.visible {
                    Palette::TEXT_MUTED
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
                                .truncate()
                                .selectable(false),
                        );
                    },
                );
            }

            if (is_selected && !multi_mode && node.kind != NodeKind::Environment)
                || (node.locked && node.kind != NodeKind::Environment)
                || !node.visible
            {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if is_selected && !multi_mode && node.kind != NodeKind::Environment {
                        let (grip_rect, grip_resp) =
                            ui.allocate_exact_size(vec2(18.0, 20.0), Sense::drag());
                        let grip_col = if grip_resp.hovered() || grip_resp.dragged() {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        };
                        ui.painter().text(
                            grip_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "≡",
                            FontId::proportional(12.0),
                            grip_col,
                        );
                        if grip_resp.drag_started() {
                            actions.start_drag = Some(node_id);
                            action_clicked = true;
                        }
                        grip_resp.on_hover_text("Drag to reparent");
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

        if !suppress_click
            && !multi_mode
            && node.kind != NodeKind::Environment
            && row_resp.drag_started()
        {
            actions.start_drag = Some(node_id);
            state.long_press = None;
        }

        if !suppress_click {
            if multi_mode {
                if row_resp.clicked() {
                    actions.toggle_multi = Some(node_id);
                }
            } else if row_resp.double_clicked() {
                if node.kind.is_script() {
                    actions.open_script = Some(node_id);
                } else if node.kind != NodeKind::Environment {
                    actions.start_rename = Some(node_id);
                }
            } else if row_resp.clicked() {
                actions.select = Some(node_id);
            }
        }
    }

    if is_expanded {
        for child_id in children {
            render_tree_node(
                studio,
                ui,
                child_id,
                depth + 1,
                query,
                renaming_id,
                rename_buf,
                dragging_id,
                state,
                actions,
            );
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
}
