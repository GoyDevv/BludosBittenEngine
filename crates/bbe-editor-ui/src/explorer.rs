use crate::icons;
use crate::modal::show_draggable_modal;
use crate::model::NodeKind;
use crate::studio::{BbeStudioUi, BottomTab, ScriptTab};
use crate::theme::Palette;
use egui::{
    Align, Button, Color32, CornerRadius, FontId, Frame, Id, Key, Label, Layout, Margin, Rect,
    RichText, ScrollArea, Sense, Stroke, TextEdit, UiBuilder, vec2,
};

pub const CREATE_NODE_CATEGORIES: &[(&str, &[NodeKind])] = &[
    (
        "3D / Environment",
        &[
            NodeKind::Node3D,
            NodeKind::Cube,
            NodeKind::Sphere,
            NodeKind::Cylinder,
            NodeKind::Capsule,
            NodeKind::Plane,
            NodeKind::Camera,
            NodeKind::AudioSource,
            NodeKind::TriggerZone,
            NodeKind::ParticleEmitter,
        ],
    ),
    (
        "Lighting",
        &[NodeKind::SunLight, NodeKind::PointLight, NodeKind::SpotLight],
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
        NodeKind::Camera => "3D perspective camera used during playtest.",
        NodeKind::AudioSource => "Spatial or 2D audio emitter for sound effects and music.",
        NodeKind::TriggerZone => "Invisible 3D volume that detects overlapping actors.",
        NodeKind::ParticleEmitter => "Real-time 3D particle emitter for sparks, smoke, and bursts.",
        NodeKind::SunLight => "Directional sunlight casting shadows across the scene.",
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
        NodeKind::PointLight => (icons::LIGHTBULB, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::SpotLight => (icons::FLASHLIGHT, Color32::from_rgb(0xF0, 0xB8, 0x4C)),
        NodeKind::Script => (icons::FILE_CODE_2, Color32::from_rgb(0x6E, 0xC8, 0x8E)),
        NodeKind::Cube => (icons::BOX, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Sphere => (icons::CIRCLE, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Cylinder | NodeKind::Capsule => {
            (icons::CYLINDER, Color32::from_rgb(0x7C, 0xA8, 0xF0))
        }
        NodeKind::Plane => (icons::SQUARE, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Node3D => (icons::BOXES, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::Camera => (icons::CAMERA, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        NodeKind::AudioSource => (icons::VOLUME_2, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::TriggerZone => (icons::TARGET, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        NodeKind::ParticleEmitter => (icons::SPARKLES, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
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
                                                            .monospace()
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

pub fn render_explorer_card(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        ui.style_mut().interaction.selectable_labels = false;
        if studio.explorer_minimized {
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(4, 6))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(
                        (rect.width() - 8.0).max(20.0),
                        (rect.height() - 12.0).max(20.0),
                    ));
                    ui.vertical_centered(|ui| {
                        if ui
                            .add_sized(
                                vec2(24.0, 24.0),
                                Button::new(
                                    RichText::new(icons::PANEL_LEFT_OPEN)
                                        .size(13.0)
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(5)),
                            )
                            .on_hover_text(format!(
                                "Expand Explorer ({} nodes)",
                                studio.scene.nodes.len()
                            ))
                            .clicked()
                        {
                            studio.explorer_minimized = false;
                            ui.ctx().request_repaint();
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{}", studio.scene.nodes.len()))
                                .size(9.5)
                                .strong()
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                });
            return;
        }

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
                    ui.label(
                        RichText::new("Explorer")
                            .size(11.5)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::X)
                                        .size(11.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Collapse Explorer")
                            .clicked()
                        {
                            studio.explorer_minimized = true;
                            ui.ctx().request_repaint();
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
                    Frame::new()
                        .fill(Palette::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(7, 3))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let reserve = if studio.explorer_search.is_empty() {
                                    2.0
                                } else {
                                    18.0
                                };
                                ui.add(
                                    TextEdit::singleline(&mut studio.explorer_search)
                                        .frame(false)
                                        .font(FontId::proportional(10.0))
                                        .hint_text("Search nodes...")
                                        .desired_width((ui.available_width() - reserve).max(40.0)),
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

                ScrollArea::vertical()
                    .id_salt("bbe_explorer_tree")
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
                                &mut actions,
                            );
                        }
                    });

                studio.rename_node_buf = rename_buf;

                if let Some(drag_start) = actions.start_drag {
                    studio.explorer_drag_node_id = Some(drag_start);
                }
                if let Some((child_id, new_parent_id)) = actions.reparent {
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
                }

                if let Some(id) = actions.toggle_collapse {
                    if !studio.collapsed_nodes.remove(&id) {
                        studio.collapsed_nodes.insert(id);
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
                if let Some(id) = actions.dup {
                    studio.duplicate_selected_or(id);
                }
                if let Some(id) = actions.delete {
                    studio.delete_node_by_id(id);
                }
            });
    });
}

#[derive(Default)]
struct TreeRowActions {
    select: Option<u32>,
    toggle_collapse: Option<u32>,
    toggle_vis: Option<u32>,
    dup: Option<u32>,
    delete: Option<u32>,
    open_script: Option<u32>,
    start_rename: Option<u32>,
    commit_rename: Option<(u32, String)>,
    cancel_rename: bool,
    start_drag: Option<u32>,
    reparent: Option<(u32, u32)>,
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
    let is_renaming = renaming_id == Some(node_id);
    let (icon_glyph, base_icon_col) = node_icon_and_color(node.kind);

    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let pointer_released = ui.input(|i| i.pointer.primary_released());
    let can_drop = dragging_id.is_some_and(|did| studio.scene.can_reparent(did, node_id));

    let row_h = 22.0;
    let avail_w = ui.available_width().max(40.0);
    let (row_rect, row_resp) =
        ui.allocate_exact_size(vec2(avail_w, row_h), Sense::click_and_drag());

    let drop_hovered = can_drop && pointer_pos.is_some_and(|p| row_rect.contains(p));
    if drop_hovered && pointer_released {
        if let Some(did) = dragging_id {
            actions.reparent = Some((did, node_id));
        }
    }

    let row_fill = if drop_hovered {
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
    if drop_hovered {
        ui.painter().rect_stroke(
            row_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, Palette::ACCENT),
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
                        vec2(12.0, 18.0),
                        Button::new(RichText::new(chevron).size(9.0).color(Palette::TEXT_MUTED))
                            .frame(false),
                    )
                    .clicked()
                {
                    actions.toggle_collapse = Some(node_id);
                    action_clicked = true;
                }
            } else {
                ui.add_space(12.0);
            }

            let icon_col = if !node.visible {
                Palette::TEXT_MUTED
            } else {
                base_icon_col
            };
            ui.add(Label::new(RichText::new(icon_glyph).size(11.5).color(icon_col)).selectable(false));

            let trailing_w = if is_selected {
                let mut w = 20.0;
                if node.kind.is_script() {
                    w += 18.0;
                }
                if node.kind != NodeKind::Environment {
                    w += 18.0;
                }
                if node.kind.is_deletable() {
                    w += 18.0;
                }
                w
            } else if node.kind.is_script() {
                18.0
            } else {
                0.0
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
                } else if is_selected {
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

            if is_selected || node.kind.is_script() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if is_selected && node.kind.is_deletable() {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::TRASH_2)
                                        .size(10.5)
                                        .color(Palette::DANGER),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Delete Node")
                            .clicked()
                        {
                            actions.delete = Some(node_id);
                            action_clicked = true;
                        }
                    }
                    if is_selected && node.kind != NodeKind::Environment {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::COPY)
                                        .size(10.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Duplicate Node")
                            .clicked()
                        {
                            actions.dup = Some(node_id);
                            action_clicked = true;
                        }
                    }
                    if node.kind.is_script() {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::CODE_2)
                                        .size(10.5)
                                        .color(Color32::from_rgb(0x6E, 0xC8, 0x8E)),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Open Script Editor")
                            .clicked()
                        {
                            actions.open_script = Some(node_id);
                            action_clicked = true;
                        }
                    }
                    if is_selected {
                        let vis_icon = if node.visible {
                            icons::EYE
                        } else {
                            icons::EYE_OFF
                        };
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(vis_icon)
                                        .size(10.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Toggle Visibility")
                            .clicked()
                        {
                            actions.toggle_vis = Some(node_id);
                            action_clicked = true;
                        }
                    }
                });
            }
        });
    });

    if !action_clicked && !is_renaming {
        if row_resp.drag_started() && node.kind != NodeKind::Environment {
            actions.start_drag = Some(node_id);
        }
        if row_resp.double_clicked() {
            if node.kind.is_script() {
                actions.open_script = Some(node_id);
            } else if node.kind != NodeKind::Environment {
                actions.start_rename = Some(node_id);
            }
        } else if row_resp.clicked() {
            actions.select = Some(node_id);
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
                actions,
            );
        }
    }
}
