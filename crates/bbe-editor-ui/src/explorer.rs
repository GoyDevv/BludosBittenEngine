use crate::model::NodeKind;
use crate::studio::BbeStudioUi;
use crate::theme::Palette;
use egui::{Align, Button, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, SidePanel, Stroke, vec2};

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

pub fn render_explorer_panel(studio: &mut BbeStudioUi, ctx: &egui::Context) {
    if studio.explorer_minimized {
        SidePanel::left("bbe_explorer_rail")
            .resizable(false)
            .exact_width(32.0)
            .frame(
                Frame::new()
                    .fill(Palette::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(3, 6)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let expand_btn = ui
                        .add_sized(
                            vec2(24.0, 26.0),
                            Button::new(RichText::new("▶").size(12.0).color(Palette::TEXT_PRIMARY)),
                        )
                        .on_hover_text("Expand Explorer");
                    if expand_btn.clicked() {
                        studio.explorer_minimized = false;
                        ctx.request_repaint();
                    }
                    ui.add_space(6.0);
                    let badge_btn = ui
                        .add_sized(
                            vec2(24.0, 24.0),
                            Button::new(
                                RichText::new(format!("{}", studio.scene.nodes.len()))
                                    .size(10.0)
                                    .strong()
                                    .color(Palette::ACCENT),
                            )
                            .fill(Palette::BG_SURFACE),
                        )
                        .on_hover_text("Open Explorer");
                    if badge_btn.clicked() {
                        studio.explorer_minimized = false;
                        ctx.request_repaint();
                    }
                });
            });
        return;
    }

    SidePanel::left("bbe_explorer_dock")
        .resizable(true)
        .default_width(232.0)
        .width_range(180.0..=360.0)
        .frame(
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .inner_margin(Margin::same(6)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let header = ui.add(
                    Button::new(
                        RichText::new("Explorer")
                            .size(12.5)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .frame(false),
                );
                if header.clicked() {
                    studio.explorer_minimized = true;
                    ctx.request_repaint();
                }
                ui.label(
                    RichText::new(format!("({})", studio.scene.nodes.len()))
                        .size(11.0)
                        .color(Palette::TEXT_MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_sized(
                            vec2(24.0, 24.0),
                            Button::new(RichText::new("◀").size(11.0)),
                        )
                        .on_hover_text("Minimize Explorer")
                        .clicked()
                    {
                        studio.explorer_minimized = true;
                        ctx.request_repaint();
                    }
                    let add_resp = ui.add_sized(
                        vec2(54.0, 24.0),
                        Button::new(
                            RichText::new("+ Add")
                                .size(11.5)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        )
                        .fill(Palette::ACCENT_SOFT)
                        .stroke(Stroke::new(1.0_f32, Palette::ACCENT)),
                    );
                    if add_resp.clicked() {
                        studio.add_node_popup_open = !studio.add_node_popup_open;
                    }
                });
            });

            if studio.add_node_popup_open {
                Frame::new()
                    .fill(Palette::BG_DEEP)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_STRONG))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Add Node")
                                    .size(11.0)
                                    .strong()
                                    .color(Palette::AMBER),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    studio.add_node_popup_open = false;
                                }
                            });
                        });
                        ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                            for (group, kinds) in NODE_GROUPS {
                                ui.label(
                                    RichText::new(*group)
                                        .size(10.5)
                                        .strong()
                                        .color(Palette::TEXT_MUTED),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    for kind in *kinds {
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(kind.display_name()).size(11.0),
                                                )
                                                .min_size(vec2(0.0, 24.0)),
                                            )
                                            .clicked()
                                        {
                                            studio.add_node_and_select(*kind);
                                            studio.add_node_popup_open = false;
                                        }
                                    }
                                });
                                ui.add_space(3.0);
                            }
                        });
                    });
            }

            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut studio.explorer_search)
                        .hint_text("Filter nodes...")
                        .desired_width(ui.available_width() - 26.0),
                );
                if !studio.explorer_search.is_empty() && ui.small_button("×").clicked() {
                    studio.explorer_search.clear();
                }
            });
            ui.add_space(4.0);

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
            let mut pending_toggle_vis: Option<u32> = None;
            let mut pending_dup: Option<u32> = None;
            let mut pending_delete: Option<u32> = None;

            ScrollArea::vertical()
                .id_salt("bbe_explorer_tree")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for root_id in roots {
                        render_tree_node(
                            studio,
                            ui,
                            root_id,
                            0,
                            &query,
                            &mut pending_select,
                            &mut pending_toggle_vis,
                            &mut pending_dup,
                            &mut pending_delete,
                        );
                    }
                });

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
    let is_selected = studio.selected_node_id == Some(node_id);
    let badge_color = match node.kind {
        NodeKind::Environment => Palette::AMBER,
        NodeKind::ScreenGui => Palette::ACCENT,
        k if k.is_ui() => Color32::from_rgb(0x60, 0xA5, 0xFA),
        k if k.is_light() => Color32::from_rgb(0xFB, 0xBF, 0x24),
        k if k.is_2d() => Palette::SUCCESS,
        _ => Palette::TEXT_MUTED,
    };

    let row_fill = if is_selected {
        Palette::ACCENT_SOFT
    } else {
        Color32::TRANSPARENT
    };
    let row_stroke = if is_selected {
        Stroke::new(1.0_f32, Palette::ACCENT)
    } else {
        Stroke::NONE
    };

    Frame::new()
        .fill(row_fill)
        .stroke(row_stroke)
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(4, 2))
        .show(ui, |ui| {
            ui.set_min_height(24.0);
            ui.horizontal(|ui| {
                if depth > 0 {
                    ui.add_space((depth as f32) * 12.0);
                }
                ui.label(
                    RichText::new(node.kind.badge())
                        .size(9.5)
                        .monospace()
                        .strong()
                        .color(badge_color),
                );
                let name_color = if node.visible {
                    Palette::TEXT_PRIMARY
                } else {
                    Palette::TEXT_MUTED
                };
                let label_resp = ui.add(
                    Button::new(RichText::new(&node.name).size(11.5).color(name_color))
                        .frame(false),
                );
                if label_resp.clicked() {
                    *pending_select = Some(node_id);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if node.kind.is_deletable()
                        && ui
                            .add(Button::new(RichText::new("×").size(11.0).color(Palette::DANGER)).frame(false))
                            .on_hover_text("Delete")
                            .clicked()
                    {
                        *pending_delete = Some(node_id);
                    }
                    if !matches!(node.kind, NodeKind::Environment | NodeKind::ScreenGui)
                        && ui
                            .add(Button::new(RichText::new("⧉").size(10.5).color(Palette::TEXT_MUTED)).frame(false))
                            .on_hover_text("Duplicate")
                            .clicked()
                    {
                        *pending_dup = Some(node_id);
                    }
                    let vis_icon = if node.visible { "●" } else { "○" };
                    let vis_col = if node.visible {
                        Palette::TEXT_PRIMARY
                    } else {
                        Palette::TEXT_MUTED
                    };
                    if ui
                        .add(Button::new(RichText::new(vis_icon).size(10.5).color(vis_col)).frame(false))
                        .on_hover_text("Toggle Visibility")
                        .clicked()
                    {
                        *pending_toggle_vis = Some(node_id);
                    }
                });
            });
        });

    let children = studio.scene.children_of(Some(node_id));
    for child_id in children {
        render_tree_node(
            studio,
            ui,
            child_id,
            depth + 1,
            query,
            pending_select,
            pending_toggle_vis,
            pending_dup,
            pending_delete,
        );
    }
}
