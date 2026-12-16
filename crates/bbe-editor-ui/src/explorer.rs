use crate::icons;
use crate::model::NodeKind;
use crate::studio::BbeStudioUi;
use crate::theme::Palette;
use egui::{
    Align, Button, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, ScrollArea,
    Stroke, UiBuilder, vec2,
};

const NODE_GROUPS: &[(&str, &[NodeKind])] = &[
    (
        "3D Primitives",
        &[
            NodeKind::Cube,
            NodeKind::Sphere,
            NodeKind::Cylinder,
            NodeKind::Capsule,
            NodeKind::Plane,
            NodeKind::Node3D,
        ],
    ),
    (
        "Lights & Camera",
        &[
            NodeKind::SunLight,
            NodeKind::PointLight,
            NodeKind::SpotLight,
            NodeKind::Camera,
        ],
    ),
    (
        "Audio, Triggers & FX",
        &[
            NodeKind::AudioSource,
            NodeKind::TriggerZone,
            NodeKind::ParticleEmitter,
        ],
    ),
    (
        "2D Nodes",
        &[NodeKind::Sprite2D, NodeKind::Camera2D, NodeKind::Tilemap2D],
    ),
    (
        "ScreenGUI Controls",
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

pub fn node_icon_and_color(kind: NodeKind) -> (&'static str, Color32) {
    let icon = match kind {
        NodeKind::Environment => icons::GLOBE,
        NodeKind::SunLight => icons::SUN,
        NodeKind::PointLight => icons::LIGHTBULB,
        NodeKind::SpotLight => icons::FLASHLIGHT,
        NodeKind::Cube => icons::BOX,
        NodeKind::Sphere => icons::CIRCLE,
        NodeKind::Cylinder | NodeKind::Capsule => icons::CYLINDER,
        NodeKind::Plane => icons::SQUARE,
        NodeKind::Node3D => icons::BOXES,
        NodeKind::Camera => icons::CAMERA,
        NodeKind::ScreenGui => icons::LAYOUT_DASHBOARD,
        NodeKind::UiPanel => icons::SQUARE,
        NodeKind::UiLabel => icons::TYPE,
        NodeKind::UiButton => icons::MOUSE_POINTER_2,
        NodeKind::UiProgressBar => icons::GAUGE,
        NodeKind::UiJoystick => icons::GAMEPAD_2,
        NodeKind::Sprite2D => icons::IMAGE,
        NodeKind::Camera2D => icons::CAMERA,
        NodeKind::Tilemap2D => icons::GRID_3X3,
        NodeKind::ParticleEmitter => icons::SPARKLES,
        NodeKind::AudioSource => icons::VOLUME_2,
        NodeKind::TriggerZone => icons::TARGET,
    };
    (icon, Palette::TEXT_SECONDARY)
}

pub fn render_explorer_card(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        if studio.explorer_minimized {
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(4, 6))
                .show(ui, |ui| {
                    ui.set_min_size(vec2((rect.width() - 8.0).max(20.0), (rect.height() - 12.0).max(20.0)));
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
                            .on_hover_text("Expand Explorer")
                            .clicked()
                        {
                            studio.explorer_minimized = false;
                            ui.ctx().request_repaint();
                        }
                        ui.add_space(6.0);
                        if ui
                            .add_sized(
                                vec2(24.0, 24.0),
                                Button::new(
                                    RichText::new(icons::LIST_TREE)
                                        .size(12.5)
                                        .color(Palette::TEXT_SECONDARY),
                                )
                                .fill(Palette::BG_ELEVATED)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(5)),
                            )
                            .on_hover_text(format!("Explorer ({} nodes)", studio.scene.nodes.len()))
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
                ui.set_min_size(vec2((rect.width() - 16.0).max(40.0), (rect.height() - 16.0).max(40.0)));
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
                            .on_hover_text("Add Node")
                            .clicked()
                        {
                            studio.add_node_popup_open = !studio.add_node_popup_open;
                        }
                    });
                });

                if studio.add_node_popup_open {
                    ui.add_space(5.0);
                    Frame::new()
                        .fill(Palette::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{}  Add Node", icons::PLUS))
                                        .size(10.5)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(icons::X)
                                                    .size(11.0)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        studio.add_node_popup_open = false;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ScrollArea::vertical()
                                .id_salt("bbe_add_node_scroll")
                                .max_height(180.0)
                                .show(ui, |ui| {
                                    for (group, kinds) in NODE_GROUPS {
                                        ui.label(
                                            RichText::new(*group)
                                                .size(9.5)
                                                .strong()
                                                .color(Palette::TEXT_MUTED),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                            for kind in *kinds {
                                                let (ic, _) = node_icon_and_color(*kind);
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new(format!(
                                                                "{ic} {}",
                                                                kind.display_name()
                                                            ))
                                                            .size(10.0)
                                                            .color(Palette::TEXT_PRIMARY),
                                                        )
                                                        .fill(Palette::BG_SURFACE)
                                                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                        .corner_radius(CornerRadius::same(4))
                                                        .min_size(vec2(0.0, 21.0)),
                                                    )
                                                    .clicked()
                                                {
                                                    studio.add_node_and_select(*kind);
                                                    studio.add_node_popup_open = false;
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }
                                });
                        });
                }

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
                                    egui::TextEdit::singleline(&mut studio.explorer_search)
                                        .frame(false)
                                        .font(egui::FontId::proportional(10.0))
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

                let mut pending_select: Option<u32> = None;
                let mut pending_toggle_collapse: Option<u32> = None;
                let mut pending_toggle_vis: Option<u32> = None;
                let mut pending_dup: Option<u32> = None;
                let mut pending_delete: Option<u32> = None;

                ScrollArea::vertical()
                    .id_salt("bbe_explorer_tree")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for root_id in roots {
                            render_tree_node(
                                studio,
                                ui,
                                root_id,
                                0,
                                &query,
                                &mut pending_select,
                                &mut pending_toggle_collapse,
                                &mut pending_toggle_vis,
                                &mut pending_dup,
                                &mut pending_delete,
                            );
                        }
                    });

                if let Some(id) = pending_toggle_collapse {
                    if !studio.collapsed_nodes.remove(&id) {
                        studio.collapsed_nodes.insert(id);
                    }
                }
                if let Some(id) = pending_select {
                    studio.selected_node_id = Some(id);
                }
                if let Some(id) = pending_toggle_vis {
                    studio.push_undo();
                    if let Some(node) = studio.scene.node_by_id_mut(id) {
                        node.visible = !node.visible;
                        studio.dirty = true;
                    }
                }
                if let Some(id) = pending_dup {
                    studio.duplicate_selected_or(id);
                }
                if let Some(id) = pending_delete {
                    studio.delete_node_by_id(id);
                }
            });
    });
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
    pending_select: &mut Option<u32>,
    pending_toggle_collapse: &mut Option<u32>,
    pending_toggle_vis: &mut Option<u32>,
    pending_dup: &mut Option<u32>,
    pending_delete: &mut Option<u32>,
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
    let (icon_glyph, _) = node_icon_and_color(node.kind);

    let row_fill = if is_selected {
        Palette::BG_ELEVATED
    } else {
        Color32::TRANSPARENT
    };

    Frame::new()
        .fill(row_fill)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(4, 2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(20.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if depth > 0 {
                    ui.add_space((depth as f32) * 11.0);
                }

                let chevron = if has_children && is_expanded {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                };
                let chevron_col = if has_children {
                    Palette::TEXT_MUTED
                } else {
                    Color32::from_rgb(0x46, 0x4A, 0x56)
                };
                if ui
                    .add(
                        Button::new(RichText::new(chevron).size(9.0).color(chevron_col))
                            .frame(false),
                    )
                    .clicked()
                    && has_children
                {
                    *pending_toggle_collapse = Some(node_id);
                }

                let icon_col = if !node.visible {
                    Palette::TEXT_MUTED
                } else if is_selected {
                    Palette::TEXT_PRIMARY
                } else {
                    Palette::TEXT_SECONDARY
                };
                ui.label(RichText::new(icon_glyph).size(11.5).color(icon_col));

                let name_col = if !node.visible {
                    Palette::TEXT_MUTED
                } else if is_selected {
                    Palette::TEXT_PRIMARY
                } else {
                    Color32::from_rgb(0xD4, 0xD7, 0xDF)
                };
                if ui
                    .add(
                        Button::new(RichText::new(&node.name).size(10.5).color(name_col))
                            .frame(false),
                    )
                    .clicked()
                {
                    *pending_select = Some(node_id);
                }

                if is_selected {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        if node.kind.is_deletable()
                            && ui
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
                            *pending_delete = Some(node_id);
                        }
                        if !matches!(node.kind, NodeKind::Environment | NodeKind::ScreenGui)
                            && ui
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
                            *pending_dup = Some(node_id);
                        }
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
                            *pending_toggle_vis = Some(node_id);
                        }
                    });
                }
            });
        });

    if is_expanded {
        for child_id in children {
            render_tree_node(
                studio,
                ui,
                child_id,
                depth + 1,
                query,
                pending_select,
                pending_toggle_collapse,
                pending_toggle_vis,
                pending_dup,
                pending_delete,
            );
        }
    }
}
