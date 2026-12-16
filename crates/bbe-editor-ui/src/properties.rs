use crate::color_picker::{ColorTarget, rgb_to_color32};
use crate::icons;
use crate::model::{BodyType3D, ColliderShapeKind, NodeKind, PostProcessSettings, UiAnchor};
use crate::studio::{BbeStudioUi, BottomTab, ScriptTab};
use crate::theme::{Palette, apply_input_visuals};
use egui::{
    Align, Align2, Button, Color32, ComboBox, CornerRadius, DragValue, FontId, Frame, Id, Label,
    Layout, Margin, PopupCloseBehavior, Rect, RichText, ScrollArea, Sense, Slider, Stroke,
    UiBuilder, pos2, vec2,
};

#[derive(Copy, Clone, Default)]
struct EditTrack {
    changed: bool,
    record_undo: bool,
}

impl EditTrack {
    fn merge(&mut self, other: Self) {
        self.changed |= other.changed;
        self.record_undo |= other.record_undo;
    }

    fn discrete(&mut self, resp: egui::Response) -> bool {
        if resp.changed() {
            self.changed = true;
            self.record_undo = true;
            true
        } else {
            false
        }
    }

    fn drag(&mut self, resp: egui::Response) -> bool {
        if resp.drag_started() {
            self.record_undo = true;
        }
        if resp.changed() {
            self.changed = true;
            if !resp.dragged() {
                self.record_undo = true;
            }
            true
        } else {
            false
        }
    }

    fn mark_discrete(&mut self) {
        self.changed = true;
        self.record_undo = true;
    }
}

pub fn compute_inspector_split_x(ui: &egui::Ui) -> f32 {
    let panel_left = ui.max_rect().left();
    let panel_w = ui.available_width().max(120.0);
    panel_left + (panel_w * 0.40).clamp(72.0, 118.0)
}

pub fn alloc_inspector_row(ui: &mut egui::Ui, split_x: f32, height: f32, key: &str) -> Rect {
    let avail_w = ui.available_width().max(90.0);
    let (row, _) = ui.allocate_exact_size(vec2(avail_w, height), Sense::hover());
    let clamped_split = split_x
        .min((row.right() - 44.0).max(row.left() + 28.0))
        .max(row.left() + 28.0);
    let label_right = (clamped_split - 6.0).max(row.left() + 20.0);
    let label_rect = Rect::from_min_max(row.min, pos2(label_right, row.max.y));

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(label_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(label_rect);
            ui.add(
                Label::new(
                    RichText::new(key)
                        .size(10.0)
                        .color(Palette::TEXT_SECONDARY),
                )
                .truncate()
                .selectable(false),
            );
        },
    );

    ui.painter().line_segment(
        [pos2(row.left(), row.bottom()), pos2(row.right(), row.bottom())],
        Stroke::new(1.0_f32, Palette::ROW_SEP),
    );

    Rect::from_min_max(pos2(clamped_split, row.min.y), row.max)
}

pub fn inspector_kv_row(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    value_ui: impl FnOnce(&mut egui::Ui),
) {
    let right_rect = alloc_inspector_row(ui, split_x, 22.0, key);
    let inner = right_rect.shrink2(vec2(0.0, 1.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(inner);
            apply_input_visuals(ui);
            value_ui(ui);
        },
    );
}

pub fn inspector_checkbox_row(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    value: &mut bool,
) -> bool {
    let mut toggled = false;
    inspector_kv_row(ui, split_x, key, |ui| {
        let (hit_r, resp) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::click());
        if resp.clicked() {
            *value = !*value;
            toggled = true;
        }
        let box_r =
            Rect::from_min_size(pos2(hit_r.left(), hit_r.center().y - 6.5), vec2(13.0, 13.0));
        if *value {
            ui.painter().rect_filled(
                box_r,
                CornerRadius::same(3),
                Color32::from_rgb(0xE8, 0xEA, 0xEE),
            );
            ui.painter().text(
                box_r.center(),
                Align2::CENTER_CENTER,
                icons::CHECK,
                FontId::proportional(9.0),
                Palette::BG_DEEP,
            );
        } else {
            ui.painter()
                .rect_filled(box_r, CornerRadius::same(3), Palette::BG_INPUT);
            ui.painter().rect_stroke(
                box_r,
                CornerRadius::same(3),
                Stroke::new(
                    1.0_f32,
                    if resp.hovered() {
                        Palette::TEXT_SECONDARY
                    } else {
                        Color32::from_rgb(0x60, 0x64, 0x70)
                    },
                ),
                egui::StrokeKind::Inside,
            );
        }
    });
    toggled
}

pub fn render_properties_card(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        if studio.properties_minimized {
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
                                    RichText::new(icons::PANEL_RIGHT_OPEN)
                                        .size(13.0)
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(5)),
                            )
                            .on_hover_text("Expand Properties")
                            .clicked()
                        {
                            studio.properties_minimized = false;
                            ui.ctx().request_repaint();
                        }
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
                        RichText::new("Properties")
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
                            .on_hover_text("Collapse Properties")
                            .clicked()
                        {
                            studio.properties_minimized = true;
                            ui.ctx().request_repaint();
                        }
                    });
                });

                ui.add_space(5.0);
                Frame::new()
                    .fill(Palette::BG_INPUT)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let reserve = if studio.properties_filter.is_empty() {
                                2.0
                            } else {
                                18.0
                            };
                            ui.add(
                                egui::TextEdit::singleline(&mut studio.properties_filter)
                                    .frame(false)
                                    .font(FontId::proportional(10.0))
                                    .hint_text("Filter Properties...")
                                    .desired_width((ui.available_width() - reserve).max(40.0)),
                            );
                            if !studio.properties_filter.is_empty()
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
                                studio.properties_filter.clear();
                            }
                        });
                    });
                ui.add_space(6.0);

                let Some(sel_id) = studio.selected_node_id else {
                    ui.label(
                        RichText::new("Select a node in Explorer.")
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    );
                    return;
                };

                let Some(kind) = studio.scene.node_by_id(sel_id).map(|n| n.kind) else {
                    ui.label(
                        RichText::new("Selected node no longer exists.")
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    );
                    return;
                };

                let filter = studio.properties_filter.trim().to_ascii_lowercase();
                let has_input = ui.ctx().input(|i| {
                    i.pointer.any_pressed()
                        || i.pointer.any_released()
                        || i.pointer.any_down()
                        || !i.events.is_empty()
                });
                let pre_edit_snapshot = if has_input {
                    Some(studio.scene.clone())
                } else {
                    None
                };

                let mut track = EditTrack::default();
                let mut open_script = false;
                let mut open_save_prefab = false;
                let mut trigger_burst = false;
                let mut quick_add_ui: Option<NodeKind> = None;
                let mut pending_color_picker: Option<(String, ColorTarget, [f32; 3])> = None;
                let mut pending_reparent: Option<u32> = None;
                let parent_candidates: Vec<(u32, String)> = if kind != NodeKind::Environment {
                    studio
                        .scene
                        .nodes
                        .iter()
                        .filter(|n| studio.scene.can_reparent(sel_id, n.id))
                        .map(|n| (n.id, n.name.clone()))
                        .collect()
                } else {
                    Vec::new()
                };
                let current_parent_label = studio
                    .scene
                    .node_by_id(sel_id)
                    .and_then(|n| n.parent_id)
                    .and_then(|pid| studio.scene.node_by_id(pid))
                    .map(|p| format!("{} ({})", p.name, p.kind.display_name()))
                    .unwrap_or_else(|| "Root".to_string());

                ScrollArea::vertical()
                    .id_salt("bbe_properties_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let split_x = compute_inspector_split_x(ui);
                        match kind {
                            NodeKind::Environment => {
                                track.merge(render_environment_properties(
                                    studio,
                                    ui,
                                    split_x,
                                    &filter,
                                    &mut pending_color_picker,
                                ));
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(render_identity_section(
                                        ui,
                                        split_x,
                                        node,
                                        &filter,
                                        &current_parent_label,
                                        &parent_candidates,
                                        &mut pending_reparent,
                                        &mut open_script,
                                        &mut open_save_prefab,
                                    ));
                                }
                            }
                            NodeKind::Script => {
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_script_node",
                                        "Script",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            if matches_filter(&filter, "Target")
                                                || matches_filter(&filter, "Parent")
                                            {
                                                kv_row(ui, split_x, "Parent Target", |ui| {
                                                    ui.add(
                                                        Label::new(
                                                            RichText::new(&current_parent_label)
                                                                .size(10.0)
                                                                .color(Palette::TEXT_PRIMARY),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    );
                                                });
                                            }
                                            if matches_filter(&filter, "Enabled") {
                                                if kv_checkbox_row(
                                                    ui,
                                                    split_x,
                                                    "Enabled",
                                                    &mut node.visible,
                                                ) {
                                                    t.mark_discrete();
                                                }
                                            }
                                            ui.add_space(4.0);
                                            if ui
                                                .add(
                                                    Button::new(
                                                        RichText::new(format!(
                                                            "{} Edit in Script Editor",
                                                            icons::FILE_CODE_2
                                                        ))
                                                        .size(10.0)
                                                        .color(Palette::TEXT_PRIMARY),
                                                    )
                                                    .fill(Palette::BG_SURFACE)
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        Palette::BORDER_BRIGHT,
                                                    ))
                                                    .corner_radius(CornerRadius::same(4))
                                                    .min_size(vec2(ui.available_width(), 22.0)),
                                                )
                                                .clicked()
                                            {
                                                open_script = true;
                                            }
                                            t
                                        },
                                    ));
                                    track.merge(render_identity_section(
                                        ui,
                                        split_x,
                                        node,
                                        &filter,
                                        &current_parent_label,
                                        &parent_candidates,
                                        &mut pending_reparent,
                                        &mut open_script,
                                        &mut open_save_prefab,
                                    ));
                                }
                            }
                            NodeKind::ScreenGui => {
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(render_identity_section(
                                        ui,
                                        split_x,
                                        node,
                                        &filter,
                                        &current_parent_label,
                                        &parent_candidates,
                                        &mut pending_reparent,
                                        &mut open_script,
                                        &mut open_save_prefab,
                                    ));
                                }
                                section_bar(
                                    ui,
                                    "prop_sec_screengui",
                                    "ScreenGUI Controls",
                                    true,
                                    |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                            for ui_kind in [
                                                NodeKind::UiPanel,
                                                NodeKind::UiLabel,
                                                NodeKind::UiButton,
                                                NodeKind::UiProgressBar,
                                                NodeKind::UiJoystick,
                                            ] {
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new(format!(
                                                                "{} {}",
                                                                icons::PLUS,
                                                                ui_kind.display_name()
                                                            ))
                                                            .size(9.5)
                                                            .color(Palette::TEXT_PRIMARY),
                                                        )
                                                        .fill(Palette::BG_SURFACE)
                                                        .stroke(Stroke::new(
                                                            1.0_f32,
                                                            Palette::BORDER,
                                                        ))
                                                        .corner_radius(CornerRadius::same(4))
                                                        .min_size(vec2(0.0, 20.0)),
                                                    )
                                                    .clicked()
                                                {
                                                    quick_add_ui = Some(ui_kind);
                                                }
                                            }
                                        });
                                        EditTrack::default()
                                    },
                                );
                            }
                            k if k.is_ui() => {
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_ui_ctrl",
                                        "UI Layout",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            if matches_filter(&filter, "Color") {
                                                let rgb = [
                                                    node.ui.color[0],
                                                    node.ui.color[1],
                                                    node.ui.color[2],
                                                ];
                                                if kv_color_row(ui, split_x, "Color", rgb) {
                                                    pending_color_picker = Some((
                                                        "UI Color".to_string(),
                                                        ColorTarget::NodeUiColor(sel_id),
                                                        rgb,
                                                    ));
                                                }
                                            }
                                            if matches_filter(&filter, "Anchor") {
                                                kv_row(ui, split_x, "Anchor", |ui| {
                                                    let mut chosen = node.ui.anchor;
                                                    ComboBox::from_id_salt("ui_anchor_combo")
                                                        .width(ui.available_width().max(48.0))
                                                        .selected_text(chosen.label())
                                                        .show_ui(ui, |ui| {
                                                            for a in UiAnchor::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut chosen,
                                                                        a,
                                                                        a.label(),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    node.ui.snap_to_anchor(a);
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                });
                                            }
                                            if matches_filter(&filter, "Pos X") {
                                                let max_x = (100.0 - node.ui.width_pct).max(0.0);
                                                let res = kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Pos X %",
                                                    &mut node.ui.offset_x_pct,
                                                    0.0..=max_x,
                                                    0.5,
                                                    1,
                                                    "%",
                                                );
                                                if res.changed {
                                                    node.ui.clamp_to_viewport();
                                                }
                                                t.merge(res);
                                            }
                                            if matches_filter(&filter, "Pos Y") {
                                                let max_y = (100.0 - node.ui.height_pct).max(0.0);
                                                let res = kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Pos Y %",
                                                    &mut node.ui.offset_y_pct,
                                                    0.0..=max_y,
                                                    0.5,
                                                    1,
                                                    "%",
                                                );
                                                if res.changed {
                                                    node.ui.clamp_to_viewport();
                                                }
                                                t.merge(res);
                                            }
                                            if matches_filter(&filter, "Width") {
                                                let res = kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Width %",
                                                    &mut node.ui.width_pct,
                                                    4.0..=100.0,
                                                    0.5,
                                                    1,
                                                    "%",
                                                );
                                                if res.changed {
                                                    node.ui.clamp_to_viewport();
                                                }
                                                t.merge(res);
                                            }
                                            if matches_filter(&filter, "Height") {
                                                let res = kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Height %",
                                                    &mut node.ui.height_pct,
                                                    3.0..=100.0,
                                                    0.5,
                                                    1,
                                                    "%",
                                                );
                                                if res.changed {
                                                    node.ui.clamp_to_viewport();
                                                }
                                                t.merge(res);
                                            }
                                            if matches_filter(&filter, "Text") {
                                                kv_row(ui, split_x, "Text", |ui| {
                                                    t.discrete(ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut node.ui.text,
                                                        )
                                                        .desired_width(
                                                            ui.available_width().max(48.0),
                                                        )
                                                        .font(FontId::proportional(10.0)),
                                                    ));
                                                });
                                            }
                                            if k == NodeKind::UiProgressBar
                                                && matches_filter(&filter, "Value")
                                            {
                                                t.merge(kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Value",
                                                    &mut node.ui.value,
                                                    0.0..=1.0,
                                                    0.01,
                                                    2,
                                                    "",
                                                ));
                                            }
                                            if matches!(k, NodeKind::UiButton | NodeKind::UiJoystick)
                                                && matches_filter(&filter, "Action")
                                            {
                                                kv_row(ui, split_x, "Action ID", |ui| {
                                                    t.discrete(ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut node.ui.action_id,
                                                        )
                                                        .desired_width(
                                                            ui.available_width().max(48.0),
                                                        )
                                                        .font(FontId::proportional(10.0)),
                                                    ));
                                                });
                                            }
                                            t
                                        },
                                    ));
                                    track.merge(render_identity_section(
                                        ui,
                                        split_x,
                                        node,
                                        &filter,
                                        &current_parent_label,
                                        &parent_candidates,
                                        &mut pending_reparent,
                                        &mut open_script,
                                        &mut open_save_prefab,
                                    ));
                                }
                            }
                            NodeKind::Sprite2D | NodeKind::Camera2D => {
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_2d_tf",
                                        "2D Transform",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            if matches_filter(&filter, "Position") {
                                                t.merge(kv_vec2_row(
                                                    ui,
                                                    split_x,
                                                    "Position",
                                                    &mut node.node_2d.position,
                                                    1.0,
                                                ));
                                            }
                                            if matches_filter(&filter, "Rotation") {
                                                t.merge(kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Rotation",
                                                    &mut node.node_2d.rotation_deg,
                                                    -180.0..=180.0,
                                                    1.0,
                                                    1,
                                                    "°",
                                                ));
                                            }
                                            if kind == NodeKind::Sprite2D {
                                                if matches_filter(&filter, "Size") {
                                                    t.merge(kv_vec2_row(
                                                        ui,
                                                        split_x,
                                                        "Size",
                                                        &mut node.node_2d.size,
                                                        1.0,
                                                    ));
                                                    node.node_2d.size[0] =
                                                        node.node_2d.size[0].clamp(4.0, 1024.0);
                                                    node.node_2d.size[1] =
                                                        node.node_2d.size[1].clamp(4.0, 1024.0);
                                                }
                                                if matches_filter(&filter, "Color") {
                                                    let rgb = [
                                                        node.node_2d.color[0],
                                                        node.node_2d.color[1],
                                                        node.node_2d.color[2],
                                                    ];
                                                    if kv_color_row(ui, split_x, "Color", rgb) {
                                                        pending_color_picker = Some((
                                                            "Sprite Color".to_string(),
                                                            ColorTarget::NodeSprite2DColor(sel_id),
                                                            rgb,
                                                        ));
                                                    }
                                                }
                                                if matches_filter(&filter, "Z-Index") {
                                                    t.merge(kv_drag_i32_row(
                                                        ui,
                                                        split_x,
                                                        "Z-Index",
                                                        &mut node.node_2d.z_index,
                                                    ));
                                                }
                                            } else if matches_filter(&filter, "Zoom") {
                                                t.merge(kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Zoom",
                                                    &mut node.node_2d.camera_zoom,
                                                    0.25..=4.0,
                                                    0.05,
                                                    2,
                                                    "",
                                                ));
                                            }
                                            t
                                        },
                                    ));
                                    if kind == NodeKind::Sprite2D {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_2d_phys",
                                            "Behavior",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Physics") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Physics",
                                                        &mut node.node_2d.physics_enabled,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Static") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Static",
                                                        &mut node.node_2d.is_static,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Mass") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Mass",
                                                        &mut node.node_2d.mass,
                                                        0.1..=100.0,
                                                        0.1,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                t
                                            },
                                        ));
                                    }
                                    track.merge(render_identity_section(
                                        ui,
                                        split_x,
                                        node,
                                        &filter,
                                        &current_parent_label,
                                        &parent_candidates,
                                        &mut pending_reparent,
                                        &mut open_script,
                                        &mut open_save_prefab,
                                    ));
                                }
                            }
                            NodeKind::Tilemap2D => {
                                let erase_mode = &mut studio.tilemap_erase_mode;
                                track.merge(section_bar(
                                    ui,
                                    "prop_sec_tilemap",
                                    "Tilemap2D Brush",
                                    true,
                                    |ui| {
                                        let mut t = EditTrack::default();
                                        ui.horizontal(|ui| {
                                            if ui
                                                .selectable_label(
                                                    !*erase_mode,
                                                    RichText::new(format!(
                                                        "{} Paint",
                                                        icons::PAINTBRUSH
                                                    ))
                                                    .size(10.0),
                                                )
                                                .clicked()
                                            {
                                                *erase_mode = false;
                                            }
                                            if ui
                                                .selectable_label(
                                                    *erase_mode,
                                                    RichText::new(format!(
                                                        "{} Erase",
                                                        icons::ERASER
                                                    ))
                                                    .size(10.0),
                                                )
                                                .clicked()
                                            {
                                                *erase_mode = true;
                                            }
                                        });
                                        if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                            if matches_filter(&filter, "Color") {
                                                let rgb = [
                                                    node.tilemap_2d.color[0],
                                                    node.tilemap_2d.color[1],
                                                    node.tilemap_2d.color[2],
                                                ];
                                                if kv_color_row(ui, split_x, "Color", rgb) {
                                                    pending_color_picker = Some((
                                                        "Tilemap Color".to_string(),
                                                        ColorTarget::NodeTilemap2DColor(sel_id),
                                                        rgb,
                                                    ));
                                                }
                                            }
                                            if matches_filter(&filter, "Tile Size") {
                                                t.merge(kv_drag_row(
                                                    ui,
                                                    split_x,
                                                    "Tile Size",
                                                    &mut node.tilemap_2d.tile_size,
                                                    8.0..=128.0,
                                                    1.0,
                                                    1,
                                                    "",
                                                ));
                                            }
                                            if matches_filter(&filter, "Collision") {
                                                if kv_checkbox_row(
                                                    ui,
                                                    split_x,
                                                    "Collision",
                                                    &mut node.tilemap_2d.collision_enabled,
                                                ) {
                                                    t.mark_discrete();
                                                }
                                            }
                                            if ui
                                                .add(
                                                    Button::new(
                                                        RichText::new(format!(
                                                            "{} Clear Tiles ({})",
                                                            icons::TRASH_2,
                                                            node.tilemap_2d.cells.len()
                                                        ))
                                                        .size(9.5)
                                                        .color(Palette::DANGER),
                                                    )
                                                    .fill(Palette::BG_SURFACE)
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        Palette::BORDER_BRIGHT,
                                                    ))
                                                    .corner_radius(CornerRadius::same(4))
                                                    .min_size(vec2(ui.available_width(), 22.0)),
                                                )
                                                .clicked()
                                            {
                                                node.tilemap_2d.cells.clear();
                                                t.mark_discrete();
                                            }
                                        }
                                        t
                                    },
                                ));
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(render_identity_section(
                                        ui,
                                        split_x,
                                        node,
                                        &filter,
                                        &current_parent_label,
                                        &parent_candidates,
                                        &mut pending_reparent,
                                        &mut open_script,
                                        &mut open_save_prefab,
                                    ));
                                }
                            }
                            _ => {
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    if kind.is_3d_mesh() {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_appearance",
                                            "Appearance",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Color")
                                                    || matches_filter(&filter, "Albedo")
                                                {
                                                    if kv_color_row(
                                                        ui,
                                                        split_x,
                                                        "Color",
                                                        node.material.base_color,
                                                    ) {
                                                        pending_color_picker = Some((
                                                            "Albedo Color".to_string(),
                                                            ColorTarget::NodeBaseColor(sel_id),
                                                            node.material.base_color,
                                                        ));
                                                    }
                                                }
                                                if matches_filter(&filter, "Visible") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Visible",
                                                        &mut node.visible,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Material") {
                                                    kv_row(ui, split_x, "Material", |ui| {
                                                        ui.add(
                                                            Label::new(
                                                                RichText::new("StandardPBR")
                                                                    .size(10.0)
                                                                    .color(Palette::TEXT_PRIMARY),
                                                            )
                                                            .selectable(false),
                                                        );
                                                    });
                                                }
                                                if matches_filter(&filter, "Roughness") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Roughness",
                                                        &mut node.material.roughness,
                                                        0.04..=1.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Metallic") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Metallic",
                                                        &mut node.material.metallic,
                                                        0.0..=1.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Emissive") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Emissive",
                                                        &mut node.material.emissive,
                                                        0.0..=10.0,
                                                        0.05,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_transform3d",
                                        "Transform",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            if matches_filter(&filter, "Position") {
                                                t.merge(kv_vec3_row(
                                                    ui,
                                                    split_x,
                                                    "Position",
                                                    &mut node.transform.position,
                                                    0.05,
                                                ));
                                            }
                                            if matches_filter(&filter, "Rotation") {
                                                t.merge(kv_vec3_row(
                                                    ui,
                                                    split_x,
                                                    "Rotation",
                                                    &mut node.transform.rotation_deg,
                                                    1.0,
                                                ));
                                            }
                                            if matches_filter(&filter, "Scale") {
                                                t.merge(kv_vec3_row(
                                                    ui,
                                                    split_x,
                                                    "Scale",
                                                    &mut node.transform.scale,
                                                    0.05,
                                                ));
                                            }
                                            t
                                        },
                                    ));

                                    if kind.is_3d_mesh() {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_mesh",
                                            "Mesh",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Primitive")
                                                    || matches_filter(&filter, "Shape")
                                                    || matches_filter(&filter, "Mesh")
                                                {
                                                    kv_row(ui, split_x, "Primitive", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "mesh_prim_kind",
                                                            sel_id,
                                                        ))
                                                        .selected_text(node.kind.display_name())
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for prim in [
                                                                NodeKind::Cube,
                                                                NodeKind::Sphere,
                                                                NodeKind::Cylinder,
                                                                NodeKind::Capsule,
                                                                NodeKind::Plane,
                                                            ] {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node.kind,
                                                                        prim,
                                                                        prim.display_name(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    node.collider.shape =
                                                                        match prim {
                                                                            NodeKind::Cube => ColliderShapeKind::Box,
                                                                            NodeKind::Sphere => ColliderShapeKind::Sphere,
                                                                            NodeKind::Cylinder => ColliderShapeKind::Cylinder,
                                                                            NodeKind::Capsule => ColliderShapeKind::Capsule,
                                                                            NodeKind::Plane => ColliderShapeKind::Plane,
                                                                            _ => node.collider.shape,
                                                                        };
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Cast Shadows") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Cast Shadows",
                                                        &mut node.mesh.cast_shadow,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Receive Shadows") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Receive Shadows",
                                                        &mut node.mesh.receive_shadows,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Double Sided") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Double Sided",
                                                        &mut node.mesh.double_sided,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                t
                                            },
                                        ));

                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_behavior",
                                            "Physics / RigidBody",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "RigidBody") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "RigidBody",
                                                        &mut node.physics.enabled,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Body Type") {
                                                    kv_row(ui, split_x, "Body Type", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "phys_body_type",
                                                            sel_id,
                                                        ))
                                                        .selected_text(
                                                            node.physics.body_type.label(),
                                                        )
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for bt in BodyType3D::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node.physics.body_type,
                                                                        bt,
                                                                        bt.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    node.physics.is_static =
                                                                        bt == BodyType3D::Static;
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Static")
                                                    || matches_filter(&filter, "Anchored")
                                                {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Anchored",
                                                        &mut node.physics.is_static,
                                                    ) {
                                                        node.physics.body_type =
                                                            if node.physics.is_static {
                                                                BodyType3D::Static
                                                            } else if node.physics.body_type
                                                                == BodyType3D::Static
                                                            {
                                                                BodyType3D::Dynamic
                                                            } else {
                                                                node.physics.body_type
                                                            };
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Mass") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Mass",
                                                        &mut node.physics.mass,
                                                        0.05..=500.0,
                                                        0.1,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Gravity Scale") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Gravity Scale",
                                                        &mut node.physics.gravity_scale,
                                                        -5.0..=5.0,
                                                        0.05,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Restitution") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Restitution",
                                                        &mut node.physics.restitution,
                                                        0.0..=1.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Friction") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Friction",
                                                        &mut node.collider.friction,
                                                        0.0..=2.0,
                                                        0.02,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Linear Damping") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Linear Damping",
                                                        &mut node.physics.linear_damping,
                                                        0.0..=10.0,
                                                        0.02,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Angular Damping") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Angular Damping",
                                                        &mut node.physics.angular_damping,
                                                        0.0..=10.0,
                                                        0.02,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "CCD") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "CCD",
                                                        &mut node.physics.ccd_enabled,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Lock Rotation") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Lock Rotation",
                                                        &mut node.physics.lock_rotation,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                t
                                            },
                                        ));

                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_collider",
                                            "Collider",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Collider Enabled")
                                                    || matches_filter(&filter, "Enabled")
                                                {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Collider Enabled",
                                                        &mut node.collider.enabled,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Shape") {
                                                    kv_row(ui, split_x, "Shape", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "collider_shape",
                                                            sel_id,
                                                        ))
                                                        .selected_text(node.collider.shape.label())
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for sh in ColliderShapeKind::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node.collider.shape,
                                                                        sh,
                                                                        sh.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                match node.collider.shape {
                                                    ColliderShapeKind::Box
                                                    | ColliderShapeKind::Plane => {
                                                        if matches_filter(&filter, "Size") {
                                                            t.merge(kv_vec3_row(
                                                                ui,
                                                                split_x,
                                                                "Size",
                                                                &mut node.collider.size,
                                                                0.05,
                                                            ));
                                                        }
                                                    }
                                                    ColliderShapeKind::Sphere => {
                                                        if matches_filter(&filter, "Radius") {
                                                            t.merge(kv_drag_row(
                                                                ui,
                                                                split_x,
                                                                "Radius",
                                                                &mut node.collider.radius,
                                                                0.05..=50.0,
                                                                0.05,
                                                                2,
                                                                "",
                                                            ));
                                                        }
                                                    }
                                                    ColliderShapeKind::Capsule
                                                    | ColliderShapeKind::Cylinder => {
                                                        if matches_filter(&filter, "Radius") {
                                                            t.merge(kv_drag_row(
                                                                ui,
                                                                split_x,
                                                                "Radius",
                                                                &mut node.collider.radius,
                                                                0.05..=50.0,
                                                                0.05,
                                                                2,
                                                                "",
                                                            ));
                                                        }
                                                        if matches_filter(&filter, "Height") {
                                                            t.merge(kv_drag_row(
                                                                ui,
                                                                split_x,
                                                                "Height",
                                                                &mut node.collider.height,
                                                                0.1..=100.0,
                                                                0.05,
                                                                2,
                                                                "",
                                                            ));
                                                        }
                                                    }
                                                    ColliderShapeKind::None => {}
                                                }
                                                if matches_filter(&filter, "Offset") {
                                                    t.merge(kv_vec3_row(
                                                        ui,
                                                        split_x,
                                                        "Offset",
                                                        &mut node.collider.offset,
                                                        0.05,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Trigger")
                                                    || matches_filter(&filter, "Sensor")
                                                {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Trigger / Sensor",
                                                        &mut node.collider.is_trigger,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Collision Layer")
                                                    || matches_filter(&filter, "Layer")
                                                {
                                                    kv_row(ui, split_x, "Collision Layer", |ui| {
                                                        t.drag(ui.add_sized(
                                                            vec2(
                                                                ui.available_width().max(44.0),
                                                                19.0,
                                                            ),
                                                            DragValue::new(
                                                                &mut node.collider.collision_layer,
                                                            )
                                                            .range(1..=32),
                                                        ));
                                                    });
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind.is_light() {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_light",
                                            "Light",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Enabled") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Enabled",
                                                        &mut node.light.enabled,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Color") {
                                                    let title = if kind == NodeKind::SunLight {
                                                        "Sun Color"
                                                    } else {
                                                        "Light Color"
                                                    };
                                                    if kv_color_row(
                                                        ui,
                                                        split_x,
                                                        "Color",
                                                        node.light.color,
                                                    ) {
                                                        pending_color_picker = Some((
                                                            title.to_string(),
                                                            ColorTarget::NodeLightColor(sel_id),
                                                            node.light.color,
                                                        ));
                                                    }
                                                }
                                                if matches_filter(&filter, "Intensity") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Intensity",
                                                        &mut node.light.intensity,
                                                        0.0..=32.0,
                                                        0.05,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if kind != NodeKind::SunLight
                                                    && matches_filter(&filter, "Range")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Range",
                                                        &mut node.light.range,
                                                        0.5..=200.0,
                                                        0.2,
                                                        1,
                                                        "",
                                                    ));
                                                }
                                                if kind == NodeKind::SpotLight
                                                    && matches_filter(&filter, "Spot Angle")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Spot Angle",
                                                        &mut node.light.spot_angle_deg,
                                                        5.0..=120.0,
                                                        0.5,
                                                        1,
                                                        "°",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Shadows") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Shadows",
                                                        &mut node.light.cast_shadows,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind == NodeKind::Camera {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_cam",
                                            "Camera",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Active") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Active",
                                                        &mut node.camera.is_active,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "FOV") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "FOV",
                                                        &mut node.camera.fov_deg,
                                                        20.0..=120.0,
                                                        0.5,
                                                        1,
                                                        "°",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Near") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Near Clip",
                                                        &mut node.camera.near_clip,
                                                        0.01..=10.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Far") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Far Clip",
                                                        &mut node.camera.far_clip,
                                                        10.0..=5000.0,
                                                        5.0,
                                                        0,
                                                        "",
                                                    ));
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind == NodeKind::TriggerZone {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_trigger",
                                            "Trigger Zone",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Extents") {
                                                    t.merge(kv_vec3_row(
                                                        ui,
                                                        split_x,
                                                        "Extents",
                                                        &mut node.trigger.half_extents,
                                                        0.05,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Enabled") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Enabled",
                                                        &mut node.trigger.enabled,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "One-Shot") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "One-Shot",
                                                        &mut node.trigger.one_shot,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind == NodeKind::AudioSource {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_audio",
                                            "Audio Source",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Clip") {
                                                    kv_row(ui, split_x, "Clip", |ui| {
                                                        t.discrete(ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut node.audio.clip_name,
                                                            )
                                                            .desired_width(
                                                                ui.available_width().max(48.0),
                                                            )
                                                            .font(FontId::proportional(10.0)),
                                                        ));
                                                    });
                                                }
                                                if matches_filter(&filter, "Volume") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Volume",
                                                        &mut node.audio.volume,
                                                        0.0..=2.0,
                                                        0.02,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Looping") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Looping",
                                                        &mut node.audio.looping,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Spatial") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Spatial",
                                                        &mut node.audio.spatial,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind == NodeKind::ParticleEmitter {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_vfx",
                                            "Particle Emitter",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Playing") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Playing",
                                                        &mut node.particles.playing,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Color") {
                                                    let rgb = [
                                                        node.particles.color[0],
                                                        node.particles.color[1],
                                                        node.particles.color[2],
                                                    ];
                                                    if kv_color_row(ui, split_x, "Color", rgb) {
                                                        pending_color_picker = Some((
                                                            "Particle Color".to_string(),
                                                            ColorTarget::NodeParticleColor(sel_id),
                                                            rgb,
                                                        ));
                                                    }
                                                }
                                                if matches_filter(&filter, "Rate") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Rate / s",
                                                        &mut node.particles.emission_rate,
                                                        0.0..=500.0,
                                                        1.0,
                                                        1,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Lifetime") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Lifetime",
                                                        &mut node.particles.lifetime,
                                                        0.1..=20.0,
                                                        0.05,
                                                        2,
                                                        "s",
                                                    ));
                                                }
                                                ui.add_space(3.0);
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new(format!(
                                                                "{} Test Burst",
                                                                icons::SPARKLES
                                                            ))
                                                            .size(10.0)
                                                            .color(Palette::TEXT_PRIMARY),
                                                        )
                                                        .fill(Palette::BG_SURFACE)
                                                        .stroke(Stroke::new(
                                                            1.0_f32,
                                                            Palette::BORDER_BRIGHT,
                                                        ))
                                                        .corner_radius(CornerRadius::same(4))
                                                        .min_size(vec2(ui.available_width(), 22.0)),
                                                    )
                                                    .clicked()
                                                {
                                                    trigger_burst = true;
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    track.merge(render_identity_section(
                                        ui,
                                        split_x,
                                        node,
                                        &filter,
                                        &current_parent_label,
                                        &parent_candidates,
                                        &mut pending_reparent,
                                        &mut open_script,
                                        &mut open_save_prefab,
                                    ));
                                }
                            }
                        }
                    });

                if track.record_undo {
                    if let Some(snap) = pre_edit_snapshot {
                        studio.undo_stack.push(snap);
                    } else {
                        studio.push_undo();
                    }
                }
                if track.changed {
                    studio.dirty = true;
                    studio.bump_scene_revision();
                }
                if let Some(new_parent_id) = pending_reparent {
                    studio.push_undo();
                    if studio.scene.reparent_node(sel_id, new_parent_id) {
                        studio.expand_ancestors(sel_id);
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        studio.log_info(format!("Reparented node #{sel_id}"));
                    }
                }
                if let Some((title, target, rgb)) = pending_color_picker {
                    studio.open_color_picker(title, target, rgb);
                }
                if open_script {
                    studio.bottom_expanded = true;
                    studio.bottom_tab = BottomTab::Script;
                    studio.active_script_tab = ScriptTab::Node(sel_id);
                    studio.refresh_syntax_check();
                }
                if open_save_prefab {
                    if let Some(n) = studio.scene.node_by_id(sel_id) {
                        studio.prefab_name_buf = n.name.clone();
                        studio.save_prefab_modal = true;
                    }
                }
                if trigger_burst {
                    studio.particle_burst_timer = 1.0;
                    studio.log_info(format!("Triggered particle burst on node #{sel_id}"));
                }
                if let Some(ui_kind) = quick_add_ui {
                    studio.add_node_and_select(ui_kind);
                }
            });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_identity_section(
    ui: &mut egui::Ui,
    split_x: f32,
    node: &mut crate::model::SceneNode,
    filter: &str,
    current_parent_label: &str,
    parent_candidates: &[(u32, String)],
    pending_reparent: &mut Option<u32>,
    open_script: &mut bool,
    open_save_prefab: &mut bool,
) -> EditTrack {
    section_bar(ui, "prop_sec_identity", "Identity", false, |ui| {
        let mut t = EditTrack::default();
        if matches_filter(filter, "Name") {
            kv_row(ui, split_x, "Name", |ui| {
                t.discrete(ui.add(
                    egui::TextEdit::singleline(&mut node.name)
                        .desired_width(ui.available_width().max(48.0))
                        .font(FontId::proportional(10.0)),
                ));
            });
        }
        if matches_filter(filter, "Type") {
            kv_row(ui, split_x, "Type", |ui| {
                ui.add(
                    Label::new(
                        RichText::new(node.kind.display_name())
                            .size(10.0)
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .truncate()
                    .selectable(false),
                );
            });
        }
        if node.kind != NodeKind::Environment && matches_filter(filter, "Parent") {
            kv_row(ui, split_x, "Parent", |ui| {
                let cur_pid = node.parent_id.unwrap_or(0);
                ComboBox::from_id_salt(("node_parent_combo", node.id))
                    .width(ui.available_width().max(48.0))
                    .selected_text(current_parent_label)
                    .show_ui(ui, |ui| {
                        for (cid, cname) in parent_candidates {
                            if ui.selectable_label(cur_pid == *cid, cname).clicked()
                                && cur_pid != *cid
                            {
                                *pending_reparent = Some(*cid);
                            }
                        }
                    });
            });
        }
        if !matches!(node.kind, NodeKind::Environment | NodeKind::ScreenGui) {
            ui.add_space(4.0);
            let btn_w = ((ui.available_width() - 4.0) * 0.5).max(52.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui
                    .add(
                        Button::new(
                            RichText::new(format!("{} Script", icons::FILE_CODE_2))
                                .size(9.5)
                                .color(Palette::TEXT_PRIMARY),
                        )
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(4))
                        .min_size(vec2(btn_w, 22.0)),
                    )
                    .clicked()
                {
                    *open_script = true;
                }
                if ui
                    .add(
                        Button::new(
                            RichText::new(format!("{} Prefab", icons::PACKAGE))
                                .size(9.5)
                                .color(Palette::TEXT_PRIMARY),
                        )
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(4))
                        .min_size(vec2(btn_w, 22.0)),
                    )
                    .clicked()
                {
                    *open_save_prefab = true;
                }
            });
        }
        t
    })
}

fn render_environment_properties(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    split_x: f32,
    filter: &str,
    pending_color_picker: &mut Option<(String, ColorTarget, [f32; 3])>,
) -> EditTrack {
    let mut track = EditTrack::default();
    let env = &mut studio.scene.environment;

    track.merge(section_bar(
        ui,
        "prop_sec_sky",
        "Atmosphere & Sky",
        true,
        |ui| {
            let mut t = EditTrack::default();
            if matches_filter(filter, "Sky Mode") {
                kv_row(ui, split_x, "Sky Mode", |ui| {
                    let sky_label = match env.sky_mode {
                        0 => "Clear",
                        2 => "Studio",
                        _ => "Atmospheric",
                    };
                    ComboBox::from_id_salt("env_sky_mode")
                        .width(ui.available_width().max(48.0))
                        .selected_text(sky_label)
                        .show_ui(ui, |ui| {
                            t.discrete(ui.selectable_value(&mut env.sky_mode, 0, "Clear"));
                            t.discrete(ui.selectable_value(&mut env.sky_mode, 1, "Atmospheric"));
                            t.discrete(ui.selectable_value(&mut env.sky_mode, 2, "Studio"));
                        });
                });
            }
            if matches_filter(filter, "Time") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Time of Day",
                    &mut env.time_of_day,
                    0.0..=24.0,
                    0.05,
                    2,
                    "h",
                ));
            }
            if matches_filter(filter, "Sun Angle") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Sun Angle",
                    &mut env.sun_angle,
                    0.0..=360.0,
                    0.5,
                    1,
                    "°",
                ));
            }
            if matches_filter(filter, "Turbidity") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Turbidity",
                    &mut env.turbidity,
                    1.0..=10.0,
                    0.05,
                    2,
                    "",
                ));
            }
            if matches_filter(filter, "Atmosphere") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Atmosphere",
                    &mut env.atmosphere,
                    0.0..=1.0,
                    0.01,
                    2,
                    "",
                ));
            }
            if matches_filter(filter, "GI") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "GI Intensity",
                    &mut env.gi_intensity,
                    0.0..=4.0,
                    0.02,
                    2,
                    "",
                ));
            }
            if matches_filter(filter, "Sky Exposure") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Sky Exposure",
                    &mut env.exposure,
                    0.1..=4.0,
                    0.02,
                    2,
                    "",
                ));
            }
            t
        },
    ));

    track.merge(section_bar(ui, "prop_sec_fog", "Fog", true, |ui| {
        let mut t = EditTrack::default();
        if matches_filter(filter, "Enabled") || matches_filter(filter, "Fog") {
            if kv_checkbox_row(ui, split_x, "Fog Enabled", &mut env.fog_enabled) {
                t.mark_discrete();
            }
        }
        if env.fog_enabled {
            if matches_filter(filter, "Color") || matches_filter(filter, "Fog") {
                if kv_color_row(ui, split_x, "Fog Color", env.fog_color) {
                    *pending_color_picker = Some((
                        "Fog Color".to_string(),
                        ColorTarget::EnvFogColor,
                        env.fog_color,
                    ));
                }
            }
            if matches_filter(filter, "Density") || matches_filter(filter, "Fog") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Fog Density",
                    &mut env.fog_density,
                    0.001..=0.20,
                    0.001,
                    3,
                    "",
                ));
            }
        }
        t
    }));

    let pp = &mut studio.scene.post_process;
    track.merge(section_bar(
        ui,
        "prop_sec_postfx",
        "Post-Process",
        true,
        |ui| {
            let mut t = EditTrack::default();
            if matches_filter(filter, "Tonemap") {
                kv_row(ui, split_x, "Tonemap", |ui| {
                    let tm_label = match pp.tonemap_mode {
                        1 => "ACES",
                        2 => "Reinhard",
                        3 => "Linear",
                        _ => "AgX",
                    };
                    ComboBox::from_id_salt("pp_tonemap")
                        .width(ui.available_width().max(48.0))
                        .selected_text(tm_label)
                        .show_ui(ui, |ui| {
                            t.discrete(ui.selectable_value(&mut pp.tonemap_mode, 0, "AgX"));
                            t.discrete(ui.selectable_value(&mut pp.tonemap_mode, 1, "ACES"));
                            t.discrete(ui.selectable_value(&mut pp.tonemap_mode, 2, "Reinhard"));
                            t.discrete(ui.selectable_value(&mut pp.tonemap_mode, 3, "Linear"));
                        });
                });
            }
            if matches_filter(filter, "Exposure") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Exposure",
                    &mut pp.exposure,
                    0.1..=3.0,
                    0.02,
                    2,
                    "",
                ));
            }
            if matches_filter(filter, "Contrast") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Contrast",
                    &mut pp.contrast,
                    0.4..=2.0,
                    0.02,
                    2,
                    "",
                ));
            }
            if matches_filter(filter, "Saturation") {
                t.merge(kv_drag_row(
                    ui,
                    split_x,
                    "Saturation",
                    &mut pp.saturation,
                    0.0..=2.5,
                    0.02,
                    2,
                    "",
                ));
            }
            ui.add_space(4.0);
            let popup_id = ui.make_persistent_id("bbe_add_post_fx_popup");
            let btn_resp = ui.add_sized(
                vec2(ui.available_width(), 22.0),
                Button::new(
                    RichText::new(format!("{}  Add Post FX", icons::PLUS))
                        .size(10.0)
                        .color(Palette::TEXT_PRIMARY),
                )
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(4)),
            );
            if btn_resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup_id));
            }
            egui::popup_below_widget(
                ui,
                popup_id,
                &btn_resp,
                PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_min_width(156.0);
                    if ui.button("Bloom").clicked() {
                        pp.bloom_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Vignette").clicked() {
                        pp.vignette_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Ambient Occlusion").clicked() {
                        pp.ao_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Chromatic Aberration").clicked() {
                        pp.chroma_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Film Grain").clicked() {
                        pp.grain_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Depth of Field").clicked() {
                        pp.dof_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Color Grading").clicked() {
                        pp.color_grading_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Motion Blur").clicked() {
                        pp.motion_blur_enabled = true;
                        t.mark_discrete();
                    }
                    if ui.button("Sharpen").clicked() {
                        pp.sharpen_enabled = true;
                        t.mark_discrete();
                    }
                },
            );
            t.merge(render_fx_cards(pp, ui, split_x, filter));
            t
        },
    ));

    track
}

fn render_fx_cards(
    pp: &mut PostProcessSettings,
    ui: &mut egui::Ui,
    split_x: f32,
    filter: &str,
) -> EditTrack {
    let mut track = EditTrack::default();
    if pp.bloom_enabled && matches_filter(filter, "Bloom") {
        track.merge(fx_card(ui, "Bloom", &mut pp.bloom_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_slider(
                ui,
                split_x,
                "Intensity",
                &mut pp.bloom_intensity,
                0.0..=2.0,
            ));
            t.merge(fx_slider(
                ui,
                split_x,
                "Threshold",
                &mut pp.bloom_threshold,
                0.1..=4.0,
            ));
            t
        }));
    }
    if pp.vignette_enabled && matches_filter(filter, "Vignette") {
        track.merge(fx_card(ui, "Vignette", &mut pp.vignette_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_slider(
                ui,
                split_x,
                "Intensity",
                &mut pp.vignette_intensity,
                0.0..=1.0,
            ));
            t.merge(fx_slider(
                ui,
                split_x,
                "Smooth",
                &mut pp.vignette_smoothness,
                0.05..=1.0,
            ));
            t
        }));
    }
    if pp.ao_enabled
        && (matches_filter(filter, "Ambient Occlusion") || matches_filter(filter, "AO"))
    {
        track.merge(fx_card(
            ui,
            "Ambient Occlusion",
            &mut pp.ao_enabled,
            |ui| fx_slider(ui, split_x, "Intensity", &mut pp.ao_intensity, 0.0..=2.0),
        ));
    }
    if pp.chroma_enabled && matches_filter(filter, "Chromatic Aberration") {
        track.merge(fx_card(
            ui,
            "Chromatic Aberration",
            &mut pp.chroma_enabled,
            |ui| fx_slider(ui, split_x, "Intensity", &mut pp.chroma_intensity, 0.0..=1.0),
        ));
    }
    if pp.grain_enabled && matches_filter(filter, "Film Grain") {
        track.merge(fx_card(ui, "Film Grain", &mut pp.grain_enabled, |ui| {
            fx_slider(ui, split_x, "Intensity", &mut pp.grain_intensity, 0.0..=1.0)
        }));
    }
    if pp.dof_enabled
        && (matches_filter(filter, "Depth of Field") || matches_filter(filter, "DoF"))
    {
        track.merge(fx_card(ui, "Depth of Field", &mut pp.dof_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_slider(
                ui,
                split_x,
                "Focus",
                &mut pp.dof_focus_dist,
                0.2..=100.0,
            ));
            t.merge(fx_slider(
                ui,
                split_x,
                "Aperture",
                &mut pp.dof_aperture,
                0.0..=2.0,
            ));
            t
        }));
    }
    if pp.color_grading_enabled && matches_filter(filter, "Color Grading") {
        track.merge(fx_card(
            ui,
            "Color Grading",
            &mut pp.color_grading_enabled,
            |ui| {
                let mut t = EditTrack::default();
                t.merge(fx_slider(ui, split_x, "Temp", &mut pp.temperature, -1.0..=1.0));
                t.merge(fx_slider(ui, split_x, "Tint", &mut pp.tint, -1.0..=1.0));
                t
            },
        ));
    }
    if pp.motion_blur_enabled && matches_filter(filter, "Motion Blur") {
        track.merge(fx_card(
            ui,
            "Motion Blur",
            &mut pp.motion_blur_enabled,
            |ui| {
                let mut t = EditTrack::default();
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Intensity",
                    &mut pp.motion_blur_intensity,
                    0.0..=1.0,
                ));
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Shutter",
                    &mut pp.motion_blur_shutter,
                    0.05..=1.0,
                ));
                t
            },
        ));
    }
    if pp.sharpen_enabled && matches_filter(filter, "Sharpen") {
        track.merge(fx_card(ui, "Sharpen", &mut pp.sharpen_enabled, |ui| {
            fx_slider(
                ui,
                split_x,
                "Strength",
                &mut pp.sharpen_strength,
                0.0..=1.0,
            )
        }));
    }
    track
}

fn matches_filter(filter: &str, key: &str) -> bool {
    filter.is_empty() || key.to_ascii_lowercase().contains(filter)
}

fn section_bar(
    ui: &mut egui::Ui,
    id_str: &str,
    title: &str,
    default_open: bool,
    body: impl FnOnce(&mut egui::Ui) -> EditTrack,
) -> EditTrack {
    let state_id = Id::new(("bbe_prop_sec", id_str));
    let mut is_open = ui
        .ctx()
        .data_mut(|d| *d.get_temp_mut_or(state_id, default_open));

    let arrow = if is_open {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };

    let avail_w = ui.available_width().max(40.0);
    let (hdr_rect, hdr_resp) = ui.allocate_exact_size(vec2(avail_w, 22.0), Sense::click());
    let hdr_fill = if hdr_resp.hovered() {
        Palette::BG_HOVER
    } else {
        Palette::BG_SURFACE
    };
    ui.painter()
        .rect_filled(hdr_rect, CornerRadius::same(4), hdr_fill);
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(hdr_rect.shrink2(vec2(6.0, 0.0))))
        .text(
            pos2(hdr_rect.left() + 6.0, hdr_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{arrow}  {title}"),
            FontId::proportional(10.0),
            Palette::TEXT_PRIMARY,
        );

    if hdr_resp.clicked() {
        is_open = !is_open;
        ui.ctx().data_mut(|d| d.insert_temp(state_id, is_open));
    }

    let mut track = EditTrack::default();
    if is_open {
        ui.add_space(2.0);
        track.merge(body(ui));
        ui.add_space(4.0);
    } else {
        ui.add_space(3.0);
    }
    track
}

fn kv_row(ui: &mut egui::Ui, split_x: f32, key: &str, value_ui: impl FnOnce(&mut egui::Ui)) {
    inspector_kv_row(ui, split_x, key, value_ui);
}

#[allow(clippy::too_many_arguments)]
fn kv_drag_row(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    speed: f32,
    decimals: usize,
    suffix: &str,
) -> EditTrack {
    let mut track = EditTrack::default();
    kv_row(ui, split_x, key, |ui| {
        let mut dv = DragValue::new(val)
            .range(range)
            .speed(speed)
            .fixed_decimals(decimals);
        if !suffix.is_empty() {
            dv = dv.suffix(suffix);
        }
        track.drag(ui.add_sized(vec2(ui.available_width().max(44.0), 19.0), dv));
    });
    track
}

fn kv_drag_i32_row(ui: &mut egui::Ui, split_x: f32, key: &str, val: &mut i32) -> EditTrack {
    let mut track = EditTrack::default();
    kv_row(ui, split_x, key, |ui| {
        track.drag(ui.add_sized(
            vec2(ui.available_width().max(44.0), 19.0),
            DragValue::new(val),
        ));
    });
    track
}

fn kv_checkbox_row(ui: &mut egui::Ui, split_x: f32, key: &str, value: &mut bool) -> bool {
    inspector_checkbox_row(ui, split_x, key, value)
}

fn kv_color_row(ui: &mut egui::Ui, split_x: f32, key: &str, rgb: [f32; 3]) -> bool {
    let mut clicked = false;
    let col = rgb_to_color32(rgb);
    let label = format!("{}, {}, {}", col.r(), col.g(), col.b());
    kv_row(ui, split_x, key, |ui| {
        let w = ui.available_width().max(44.0);
        let (r, resp) = ui.allocate_exact_size(vec2(w, 19.0), Sense::click());
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        painter.rect_filled(r, CornerRadius::same(4), Palette::BG_INPUT);
        painter.rect_stroke(
            r,
            CornerRadius::same(4),
            Stroke::new(
                1.0_f32,
                if resp.hovered() {
                    Palette::BORDER_BRIGHT
                } else {
                    Palette::BORDER
                },
            ),
            egui::StrokeKind::Inside,
        );
        let sw = Rect::from_min_size(pos2(r.left() + 4.0, r.center().y - 5.5), vec2(11.0, 11.0));
        painter.rect_filled(sw, CornerRadius::same(2), col);
        painter.rect_stroke(
            sw,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
            egui::StrokeKind::Inside,
        );
        painter.text(
            pos2(sw.right() + 6.0, r.center().y),
            Align2::LEFT_CENTER,
            &label,
            FontId::proportional(10.0),
            Palette::TEXT_PRIMARY,
        );
        if resp.on_hover_text("Click to open HSV Color Wheel").clicked() {
            clicked = true;
        }
    });
    clicked
}

fn axis_drag_cell(
    ui: &mut egui::Ui,
    cell_rect: Rect,
    val: &mut f32,
    speed: f32,
    accent: Color32,
) -> EditTrack {
    let mut track = EditTrack::default();
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(cell_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(cell_rect);
            apply_input_visuals(ui);
            track.drag(ui.add_sized(
                cell_rect.size(),
                DragValue::new(val).speed(speed).fixed_decimals(1),
            ));
        },
    );
    let bar_r = Rect::from_min_size(
        pos2(cell_rect.left(), cell_rect.top() + 1.0),
        vec2(3.0, (cell_rect.height() - 2.0).max(4.0)),
    );
    ui.painter().rect_filled(
        bar_r,
        CornerRadius {
            nw: 3,
            sw: 3,
            ne: 0,
            se: 0,
        },
        accent,
    );
    track
}

fn kv_vec3_row(
    ui: &mut egui::Ui,
    split_x: f32,
    label: &str,
    v: &mut [f32; 3],
    speed: f32,
) -> EditTrack {
    let mut track = EditTrack::default();
    let avail = ui.available_width().max(90.0);
    let row_left = ui.max_rect().left();
    let est_right_w = (row_left + avail - split_x).max(0.0);
    if est_right_w < 102.0 {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                Label::new(
                    RichText::new(label)
                        .size(10.0)
                        .color(Palette::TEXT_SECONDARY),
                )
                .truncate()
                .selectable(false),
            );
            let (full_r, _) =
                ui.allocate_exact_size(vec2(ui.available_width().max(90.0), 19.0), Sense::hover());
            let gap = 3.0_f32;
            let col_w = ((full_r.width() - gap * 2.0) / 3.0).max(26.0);
            for (idx, accent) in [Palette::AXIS_X, Palette::AXIS_Y, Palette::AXIS_Z]
                .into_iter()
                .enumerate()
            {
                let x = full_r.left() + idx as f32 * (col_w + gap);
                let cr = Rect::from_min_size(pos2(x, full_r.top()), vec2(col_w, full_r.height()));
                track.merge(axis_drag_cell(ui, cr, &mut v[idx], speed, accent));
            }
        });
        let sep = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [pos2(sep.left(), sep.top()), pos2(sep.right(), sep.top())],
            Stroke::new(1.0_f32, Palette::ROW_SEP),
        );
    } else {
        let right_rect = alloc_inspector_row(ui, split_x, 22.0, label);
        let inner = right_rect.shrink2(vec2(0.0, 1.5));
        let gap = 3.0_f32;
        let col_w = ((inner.width() - gap * 2.0) / 3.0).max(26.0);
        for (idx, accent) in [Palette::AXIS_X, Palette::AXIS_Y, Palette::AXIS_Z]
            .into_iter()
            .enumerate()
        {
            let x = inner.left() + idx as f32 * (col_w + gap);
            let cr = Rect::from_min_size(pos2(x, inner.top()), vec2(col_w, inner.height()));
            track.merge(axis_drag_cell(ui, cr, &mut v[idx], speed, accent));
        }
    }
    track
}

fn kv_vec2_row(
    ui: &mut egui::Ui,
    split_x: f32,
    label: &str,
    v: &mut [f32; 2],
    speed: f32,
) -> EditTrack {
    let mut track = EditTrack::default();
    let avail = ui.available_width().max(90.0);
    let row_left = ui.max_rect().left();
    let est_right_w = (row_left + avail - split_x).max(0.0);
    if est_right_w < 72.0 {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                Label::new(
                    RichText::new(label)
                        .size(10.0)
                        .color(Palette::TEXT_SECONDARY),
                )
                .truncate()
                .selectable(false),
            );
            let (full_r, _) =
                ui.allocate_exact_size(vec2(ui.available_width().max(64.0), 19.0), Sense::hover());
            let gap = 3.0_f32;
            let col_w = ((full_r.width() - gap) / 2.0).max(28.0);
            for (idx, accent) in [Palette::AXIS_X, Palette::AXIS_Y].into_iter().enumerate() {
                let x = full_r.left() + idx as f32 * (col_w + gap);
                let cr = Rect::from_min_size(pos2(x, full_r.top()), vec2(col_w, full_r.height()));
                track.merge(axis_drag_cell(ui, cr, &mut v[idx], speed, accent));
            }
        });
        let sep = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [pos2(sep.left(), sep.top()), pos2(sep.right(), sep.top())],
            Stroke::new(1.0_f32, Palette::ROW_SEP),
        );
    } else {
        let right_rect = alloc_inspector_row(ui, split_x, 22.0, label);
        let inner = right_rect.shrink2(vec2(0.0, 1.5));
        let gap = 3.0_f32;
        let col_w = ((inner.width() - gap) / 2.0).max(28.0);
        for (idx, accent) in [Palette::AXIS_X, Palette::AXIS_Y].into_iter().enumerate() {
            let x = inner.left() + idx as f32 * (col_w + gap);
            let cr = Rect::from_min_size(pos2(x, inner.top()), vec2(col_w, inner.height()));
            track.merge(axis_drag_cell(ui, cr, &mut v[idx], speed, accent));
        }
    }
    track
}

fn fx_card(
    ui: &mut egui::Ui,
    title: &str,
    enabled: &mut bool,
    body: impl FnOnce(&mut egui::Ui) -> EditTrack,
) -> EditTrack {
    let mut track = EditTrack::default();
    ui.add_space(3.0);
    Frame::new()
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_max_width(ui.available_width());
            ui.horizontal(|ui| {
                let title_w = (ui.available_width() - 20.0).max(40.0);
                ui.allocate_ui_with_layout(
                    vec2(title_w, 16.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(title)
                                    .size(10.0)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new(icons::X)
                                    .size(10.0)
                                    .color(Palette::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Disable Effect")
                        .clicked()
                    {
                        *enabled = false;
                        track.mark_discrete();
                    }
                });
            });
            ui.add_space(2.0);
            track.merge(body(ui));
        });
    track
}

fn fx_slider(
    ui: &mut egui::Ui,
    split_x: f32,
    label: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> EditTrack {
    let mut track = EditTrack::default();
    let right_rect = alloc_inspector_row(ui, split_x, 22.0, label);
    let inner = right_rect.shrink2(vec2(0.0, 1.5));
    let val_w = 46.0_f32.min((inner.width() * 0.42).max(34.0));
    let gap = 4.0_f32;
    let slider_w = (inner.width() - val_w - gap).max(20.0);

    let slider_rect = Rect::from_min_size(inner.min, vec2(slider_w, inner.height()));
    let dv_rect = Rect::from_min_size(
        pos2(inner.right() - val_w, inner.top()),
        vec2(val_w, inner.height()),
    );

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(slider_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(slider_rect);
            apply_input_visuals(ui);
            ui.spacing_mut().slider_width = slider_w;
            track.drag(ui.add(Slider::new(val, range.clone()).show_value(false)));
        },
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(dv_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(dv_rect);
            apply_input_visuals(ui);
            track.drag(ui.add_sized(
                dv_rect.size(),
                DragValue::new(val).range(range).speed(0.01).fixed_decimals(2),
            ));
        },
    );
    track
}
