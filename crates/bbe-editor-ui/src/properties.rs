use crate::color_picker::{ColorTarget, rgb_to_color32};
use crate::icons;
use crate::model::{
    BodyType3D, ColliderShapeKind, CullMode, MaterialProps, NodeKind, PostProcessSettings,
    ShadingMode, TextureChannel, TextureFilterMode, TextureWrapMode, UiAnchor,
};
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

    fn text_edit(&mut self, ui: &egui::Ui, resp: egui::Response) -> bool {
        let state_id = resp.id.with("bbe_text_undo_armed");
        let armed = ui.ctx().data_mut(|d| *d.get_temp_mut_or(state_id, false));
        if !resp.has_focus() && !resp.changed() {
            if armed {
                ui.ctx().data_mut(|d| d.insert_temp(state_id, false));
            }
            return false;
        }
        if resp.changed() {
            self.changed = true;
            if !armed {
                self.record_undo = true;
                ui.ctx().data_mut(|d| d.insert_temp(state_id, true));
            }
            true
        } else {
            false
        }
    }

    fn inline_color(&mut self, ui: &egui::Ui, resp: egui::Response) -> bool {
        let state_id = resp.id.with("bbe_color_undo_armed");
        let armed = ui.ctx().data_mut(|d| *d.get_temp_mut_or(state_id, false));
        if resp.changed() {
            self.changed = true;
            if !armed {
                self.record_undo = true;
                ui.ctx().data_mut(|d| d.insert_temp(state_id, true));
            }
            true
        } else {
            if armed && !ui.input(|i| i.pointer.any_down()) {
                ui.ctx().data_mut(|d| d.insert_temp(state_id, false));
            }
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
    let clip_w = (ui.clip_rect().right() - panel_left).max(90.0);
    let panel_w = ui.available_width().min(clip_w).max(90.0);
    panel_left + (panel_w * 0.40).clamp(64.0, 114.0)
}

pub fn alloc_inspector_row(ui: &mut egui::Ui, split_x: f32, height: f32, key: &str) -> Rect {
    let clip_w = (ui.clip_rect().right() - ui.cursor().left()).max(90.0);
    let avail_w = ui.available_width().min(clip_w).max(90.0);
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
    let compact = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(Id::new("bbe_compact_inspector")).unwrap_or(false));
    let row_h = if compact { 18.0 } else { 22.0 };
    let pad_y = if compact { 0.5 } else { 1.0 };
    let right_rect = alloc_inspector_row(ui, split_x, row_h, key);
    let inner = right_rect.shrink2(vec2(0.0, pad_y));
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

#[allow(dead_code)]
pub fn render_properties_card(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    render_properties_card_with_assets(studio, ui, rect, &[]);
}

#[allow(dead_code)]
pub fn render_properties_panel_with_assets(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    available_textures: &[String],
) {
    render_properties_card_with_assets(studio, ui, rect, available_textures);
}

pub fn render_properties_card_with_assets(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    available_textures: &[String],
) {
    render_properties_card_with_all_assets(studio, ui, rect, available_textures, &[], &[]);
}

pub fn render_properties_card_with_all_assets(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    available_textures: &[String],
    available_meshes: &[String],
    available_audio: &[String],
) {
    let compact = studio.settings.compact_inspector;
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::new("bbe_compact_inspector"), compact));
    let pad = if compact { 5i8 } else { 8i8 };
    let pad_f = (pad as f32) * 2.0;

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(pad))
            .show(ui, |ui| {
                if compact {
                    ui.spacing_mut().item_spacing.y = 3.5;
                } else {
                    ui.spacing_mut().item_spacing.y = 5.0;
                }
                ui.set_min_size(vec2(
                    (rect.width() - pad_f).max(40.0),
                    (rect.height() - pad_f).max(40.0),
                ));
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
                let filter_active = !studio.properties_filter.trim().is_empty();
                ui.ctx().data_mut(|d| {
                    d.insert_temp(Id::new("bbe_properties_filter_active"), filter_active)
                });
                ui.add_space(6.0);

                let valid_multi_ids: Vec<u32> = studio
                    .scene
                    .selected_ids
                    .iter()
                    .copied()
                    .filter(|id| studio.scene.node_by_id(*id).is_some())
                    .collect();
                if valid_multi_ids.len() > 1 {
                    render_multi_select_properties(
                        studio,
                        ui,
                        rect,
                        &valid_multi_ids,
                        available_textures,
                    );
                    return;
                }

                let Some(sel_id) = studio
                    .selected_node_id
                    .filter(|id| studio.scene.node_by_id(*id).is_some())
                    .or_else(|| valid_multi_ids.first().copied())
                else {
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
                let pre_edit_snapshot = if should_capture_pre_edit_snapshot(ui, rect) {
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
                let mut activate_camera_id: Option<u32> = None;
                let identity_open = !filter.is_empty()
                    || ui.ctx().data(|d| {
                        d.get_temp::<bool>(Id::new(("bbe_prop_sec", "prop_sec_identity")))
                            .unwrap_or(false)
                    });
                let parent_candidates: Vec<(u32, String)> =
                    if kind != NodeKind::Environment && identity_open {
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
                        ui.spacing_mut().item_spacing.y = if compact { 3.5 } else { 5.0 };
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
                                                    let resp = ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut node.ui.text,
                                                        )
                                                        .desired_width(
                                                            ui.available_width().max(48.0),
                                                        )
                                                        .font(FontId::proportional(10.0)),
                                                    );
                                                    t.text_edit(ui, resp);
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
                                                    let resp = ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut node.ui.action_id,
                                                        )
                                                        .desired_width(
                                                            ui.available_width().max(48.0),
                                                        )
                                                        .font(FontId::proportional(10.0)),
                                                    );
                                                    t.text_edit(ui, resp);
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
                                let has_mesh_children = studio
                                    .scene
                                    .nodes
                                    .iter()
                                    .any(|n| n.parent_id == Some(sel_id) && n.kind.is_3d_mesh());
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
                                                if matches_filter(&filter, "Emission Color")
                                                    || matches_filter(&filter, "Emissive")
                                                {
                                                    t.merge(kv_inline_color_row(
                                                        ui,
                                                        split_x,
                                                        "Emission Color",
                                                        &mut node.material.emission_color,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Emission Strength")
                                                    || matches_filter(&filter, "Emissive")
                                                {
                                                    let estr_track = fx_slider(
                                                        ui,
                                                        split_x,
                                                        "Emission Strength",
                                                        &mut node.material.emission_strength,
                                                        0.0..=10.0,
                                                    );
                                                    if estr_track.changed {
                                                        node.material.emissive =
                                                            node.material.emission_strength;
                                                        if node.material.emission_strength > 0.0
                                                            && node.material.emission_color
                                                                == [0.0, 0.0, 0.0]
                                                        {
                                                            node.material.emission_color =
                                                                [1.0, 1.0, 1.0];
                                                        }
                                                    }
                                                    t.merge(estr_track);
                                                }
                                                if matches_filter(&filter, "Opacity")
                                                    || matches_filter(&filter, "Alpha")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Opacity",
                                                        &mut node.material.opacity,
                                                        0.0..=1.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Alpha Mode")
                                                    || matches_filter(&filter, "Alpha")
                                                {
                                                    kv_row(ui, split_x, "Alpha Mode", |ui| {
                                                        let alpha_label = match node.material.alpha_mode {
                                                            1 => "Mask",
                                                            2 => "Blend",
                                                            _ => "Opaque",
                                                        };
                                                        ComboBox::from_id_salt((
                                                            "mat_alpha_mode",
                                                            sel_id,
                                                        ))
                                                        .selected_text(alpha_label)
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for (mode, lbl) in [
                                                                (0u8, "Opaque"),
                                                                (1u8, "Mask"),
                                                                (2u8, "Blend"),
                                                            ] {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node.material.alpha_mode,
                                                                        mode,
                                                                        lbl,
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if node.material.alpha_mode == 1
                                                    && (matches_filter(&filter, "Alpha Cutoff")
                                                        || matches_filter(&filter, "Alpha"))
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Alpha Cutoff",
                                                        &mut node.material.alpha_cutoff,
                                                        0.0..=1.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Albedo Map")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Albedo Map",
                                                        ("tex_albedo", sel_id),
                                                        &mut node.material.albedo_texture,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear texture",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Emission Map")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Emission Map",
                                                        ("tex_emission", sel_id),
                                                        &mut node.material.emission_texture,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear texture",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Normal Map")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Normal Map",
                                                        ("tex_normal", sel_id),
                                                        &mut node.material.normal_texture,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear texture",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Normal Scale")
                                                    || matches_filter(&filter, "Normal")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Normal Scale",
                                                        &mut node.material.normal_scale,
                                                        0.0..=4.0,
                                                        0.05,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "ORM Map")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "ORM Map",
                                                        ("tex_orm", sel_id),
                                                        &mut node.material.orm_texture,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear texture",
                                                    ));
                                                }
                                                if node.material.orm_texture.is_some()
                                                    && (matches_filter(&filter, "Packed ORM AO")
                                                        || matches_filter(&filter, "ORM")
                                                        || matches_filter(&filter, "AO")
                                                        || matches_filter(&filter, "Occlusion"))
                                                {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Packed ORM AO",
                                                        &mut node.material.has_packed_ao,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "AO Map")
                                                    || matches_filter(&filter, "Occlusion")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "AO Map",
                                                        ("tex_ao", sel_id),
                                                        &mut node.material.ao_map,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear texture",
                                                    ));
                                                }
                                                if matches_filter(&filter, "AO Strength")
                                                    || matches_filter(&filter, "Occlusion")
                                                {
                                                    t.merge(fx_slider(
                                                        ui,
                                                        split_x,
                                                        "AO Strength",
                                                        &mut node.material.ao_strength,
                                                        0.0..=1.0,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Metallic Map")
                                                    || matches_filter(&filter, "Metallic")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Metallic Map",
                                                        ("tex_metallic", sel_id),
                                                        &mut node.material.metallic_map,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear texture",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Metallic Channel")
                                                    || matches_filter(&filter, "Metallic")
                                                {
                                                    kv_row(ui, split_x, "Metallic Channel", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "mat_metallic_ch",
                                                            sel_id,
                                                        ))
                                                        .selected_text(
                                                            node.material.metallic_channel.label(),
                                                        )
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for ch in TextureChannel::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .material
                                                                            .metallic_channel,
                                                                        ch,
                                                                        ch.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Roughness Map")
                                                    || matches_filter(&filter, "Roughness")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Roughness Map",
                                                        ("tex_roughness", sel_id),
                                                        &mut node.material.roughness_map,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear texture",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Roughness Channel")
                                                    || matches_filter(&filter, "Roughness")
                                                {
                                                    kv_row(ui, split_x, "Roughness Channel", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "mat_roughness_ch",
                                                            sel_id,
                                                        ))
                                                        .selected_text(
                                                            node.material.roughness_channel.label(),
                                                        )
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for ch in TextureChannel::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .material
                                                                            .roughness_channel,
                                                                        ch,
                                                                        ch.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Specular") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Specular",
                                                        &mut node.material.specular,
                                                        0.0..=1.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Shading Mode")
                                                    || matches_filter(&filter, "Unshaded")
                                                {
                                                    kv_row(ui, split_x, "Shading Mode", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "mat_shading_mode",
                                                            sel_id,
                                                        ))
                                                        .selected_text(
                                                            node.material.shading_mode.label(),
                                                        )
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for sm in ShadingMode::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .material
                                                                            .shading_mode,
                                                                        sm,
                                                                        sm.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Cull Mode")
                                                    || matches_filter(&filter, "Double Sided")
                                                {
                                                    kv_row(ui, split_x, "Cull Mode", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "mat_cull_mode",
                                                            sel_id,
                                                        ))
                                                        .selected_text(
                                                            node.material.cull_mode.label(),
                                                        )
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for cm in CullMode::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .material
                                                                            .cull_mode,
                                                                        cm,
                                                                        cm.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    let ds = node.material.cull_mode
                                                                        == CullMode::Disabled;
                                                                    node.material.double_sided = ds;
                                                                    node.mesh.double_sided = ds;
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Vertex Color as Albedo")
                                                    || matches_filter(&filter, "Vertex Color")
                                                {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Vertex Color as Albedo",
                                                        &mut node
                                                            .material
                                                            .vertex_color_use_as_albedo,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "UV Scale")
                                                    || matches_filter(&filter, "UV")
                                                {
                                                    t.merge(kv_vec2_row(
                                                        ui,
                                                        split_x,
                                                        "UV Scale",
                                                        &mut node.material.uv_scale,
                                                        0.05,
                                                    ));
                                                }
                                                if matches_filter(&filter, "UV Offset")
                                                    || matches_filter(&filter, "UV")
                                                {
                                                    t.merge(kv_vec2_row(
                                                        ui,
                                                        split_x,
                                                        "UV Offset",
                                                        &mut node.material.uv_offset,
                                                        0.02,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Texture Repeat")
                                                    || matches_filter(&filter, "Wrap")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    kv_row(ui, split_x, "Texture Repeat", |ui| {
                                                        let mut wrap = node.material.texture_wrap_u;
                                                        ComboBox::from_id_salt((
                                                            "mat_tex_repeat",
                                                            sel_id,
                                                        ))
                                                        .selected_text(wrap.label())
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for wm in TextureWrapMode::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut wrap,
                                                                        wm,
                                                                        wm.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    node.material.texture_wrap_u =
                                                                        wrap;
                                                                    node.material.texture_wrap_v =
                                                                        wrap;
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Texture Filter")
                                                    || matches_filter(&filter, "Filter")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    kv_row(ui, split_x, "Texture Filter", |ui| {
                                                        ComboBox::from_id_salt((
                                                            "mat_tex_filter",
                                                            sel_id,
                                                        ))
                                                        .selected_text(
                                                            node.material.texture_filter.label(),
                                                        )
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for fm in TextureFilterMode::ALL {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .material
                                                                            .texture_filter,
                                                                        fm,
                                                                        fm.label(),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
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
                                                let prev_scale = node.transform.scale;
                                                let sc = kv_vec3_row(
                                                    ui,
                                                    split_x,
                                                    "Scale",
                                                    &mut node.transform.scale,
                                                    0.05,
                                                );
                                                if sc.changed {
                                                    if node.transform.uniform_scale {
                                                        let mut changed_idx = 0usize;
                                                        let mut max_delta = -1.0_f32;
                                                        for i in 0..3 {
                                                            let d = (node.transform.scale[i]
                                                                - prev_scale[i])
                                                                .abs();
                                                            if d > max_delta {
                                                                max_delta = d;
                                                                changed_idx = i;
                                                            }
                                                        }
                                                        let new_val =
                                                            node.transform.scale[changed_idx];
                                                        let old_val = prev_scale[changed_idx];
                                                        if old_val.abs() > 1e-4 {
                                                            let ratio = new_val / old_val;
                                                            for j in 0..3 {
                                                                if j != changed_idx {
                                                                    node.transform.scale[j] =
                                                                        prev_scale[j] * ratio;
                                                                }
                                                            }
                                                        } else {
                                                            node.transform.scale =
                                                                [new_val, new_val, new_val];
                                                        }
                                                    }
                                                    for c in &mut node.transform.scale {
                                                        sanitize_scale_component(c);
                                                    }
                                                }
                                                t.merge(sc);
                                            }
                                            if matches_filter(&filter, "Lock Scale")
                                                || matches_filter(&filter, "Uniform Scale")
                                                || matches_filter(&filter, "Scale")
                                            {
                                                if kv_checkbox_row(
                                                    ui,
                                                    split_x,
                                                    "Lock Scale",
                                                    &mut node.transform.uniform_scale,
                                                ) {
                                                    t.mark_discrete();
                                                }
                                            }
                                            if matches_filter(&filter, "Reset Transform")
                                                || matches_filter(&filter, "Transform")
                                            {
                                                ui.add_space(3.0);
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new(format!(
                                                                "{} Reset Transform",
                                                                icons::ROTATE_CCW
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
                                                        .min_size(vec2(
                                                            ui.available_width(),
                                                            20.0,
                                                        )),
                                                    )
                                                    .clicked()
                                                {
                                                    node.transform.position = [0.0, 0.0, 0.0];
                                                    node.transform.rotation_deg = [0.0, 0.0, 0.0];
                                                    node.transform.scale = [1.0, 1.0, 1.0];
                                                    t.mark_discrete();
                                                }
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
                                                                NodeKind::Mesh3D,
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
                                                                            NodeKind::Mesh3D => ColliderShapeKind::Model,
                                                                            _ => node.collider.shape,
                                                                        };
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Mesh")
                                                    || matches_filter(&filter, "Model")
                                                    || matches_filter(&filter, "Asset")
                                                    || matches_filter(&filter, "File")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Mesh Asset",
                                                        ("mesh_asset_slot", sel_id),
                                                        &mut node.mesh.mesh_path,
                                                        available_meshes,
                                                        "No 3D models",
                                                        "Clear mesh",
                                                    ));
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
                                                t
                                            },
                                        ));
                                    }

                                    if kind.is_3d_mesh() {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_geometry",
                                            "Geometry",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Material Override")
                                                    || matches_filter(&filter, "Override")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    kv_row(ui, split_x, "Material Override", |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                            let active = node.geometry.material_override.is_some();
                                                            let label = if active { "Active" } else { "None" };
                                                            let fill = if active {
                                                                Palette::TEXT_PRIMARY
                                                            } else {
                                                                Palette::BG_SURFACE
                                                            };
                                                            let fg = if active {
                                                                Palette::BG_DEEP
                                                            } else {
                                                                Palette::TEXT_MUTED
                                                            };
                                                            if ui
                                                                .add(
                                                                    Button::new(
                                                                        RichText::new(label)
                                                                            .size(9.5)
                                                                            .color(fg),
                                                                    )
                                                                    .fill(fill)
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        Palette::BORDER,
                                                                    ))
                                                                    .corner_radius(
                                                                        CornerRadius::same(4),
                                                                    ),
                                                                )
                                                                .clicked()
                                                            {
                                                                if active {
                                                                    node.geometry.material_override = None;
                                                                } else {
                                                                    node.geometry.material_override =
                                                                        Some(MaterialProps::default());
                                                                }
                                                                t.mark_discrete();
                                                            }
                                                        });
                                                    });
                                                    if let Some(ref mut ov) =
                                                        node.geometry.material_override
                                                    {
                                                        ui.indent(("geom_mat_ov", sel_id), |ui| {
                                                            t.merge(render_inline_material_editor(
                                                                ui,
                                                                split_x,
                                                                "mat_override",
                                                                sel_id,
                                                                ov,
                                                                available_textures,
                                                            ));
                                                        });
                                                    }
                                                }
                                                if matches_filter(&filter, "Material Overlay")
                                                    || matches_filter(&filter, "Overlay")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    kv_row(ui, split_x, "Material Overlay", |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                            let active = node.geometry.material_overlay.is_some();
                                                            let label = if active { "Active" } else { "None" };
                                                            let fill = if active {
                                                                Palette::TEXT_PRIMARY
                                                            } else {
                                                                Palette::BG_SURFACE
                                                            };
                                                            let fg = if active {
                                                                Palette::BG_DEEP
                                                            } else {
                                                                Palette::TEXT_MUTED
                                                            };
                                                            if ui
                                                                .add(
                                                                    Button::new(
                                                                        RichText::new(label)
                                                                            .size(9.5)
                                                                            .color(fg),
                                                                    )
                                                                    .fill(fill)
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        Palette::BORDER,
                                                                    ))
                                                                    .corner_radius(
                                                                        CornerRadius::same(4),
                                                                    ),
                                                                )
                                                                .clicked()
                                                            {
                                                                if active {
                                                                    node.geometry.material_overlay = None;
                                                                } else {
                                                                    node.geometry.material_overlay =
                                                                        Some(default_overlay_material());
                                                                }
                                                                t.mark_discrete();
                                                            }
                                                        });
                                                    });
                                                    if let Some(ref mut ov) =
                                                        node.geometry.material_overlay
                                                    {
                                                        ui.indent(("geom_mat_ol", sel_id), |ui| {
                                                            t.merge(render_inline_material_editor(
                                                                ui,
                                                                split_x,
                                                                "mat_overlay",
                                                                sel_id,
                                                                ov,
                                                                available_textures,
                                                            ));
                                                        });
                                                    }
                                                }
                                                if matches_filter(&filter, "Transparency")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    t.merge(fx_slider(
                                                        ui,
                                                        split_x,
                                                        "Transparency",
                                                        &mut node.geometry.transparency,
                                                        0.0..=1.0,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Visibility Range Begin")
                                                    || matches_filter(&filter, "Visibility")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Visibility Range Begin",
                                                        &mut node.geometry.visibility_range_begin,
                                                        0.0..=10000.0,
                                                        0.25,
                                                        2,
                                                        " m",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Visibility Range End")
                                                    || matches_filter(&filter, "Visibility")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Visibility Range End",
                                                        &mut node.geometry.visibility_range_end,
                                                        0.0..=10000.0,
                                                        0.25,
                                                        2,
                                                        " m",
                                                    ));
                                                }
                                                if matches_filter(&filter, "LOD Bias")
                                                    || matches_filter(&filter, "LOD")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "LOD Bias",
                                                        &mut node.geometry.lod_bias,
                                                        0.01..=16.0,
                                                        0.05,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Extra Cull Margin")
                                                    || matches_filter(&filter, "Cull")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Extra Cull Margin",
                                                        &mut node.geometry.extra_cull_margin,
                                                        0.0..=16384.0,
                                                        0.1,
                                                        2,
                                                        " m",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Render Layers")
                                                    || matches_filter(&filter, "Layers")
                                                    || matches_filter(&filter, "Geometry")
                                                {
                                                    t.merge(render_layer_mask_grid(
                                                        ui,
                                                        split_x,
                                                        "Render Layers",
                                                        ("geom_render_layers", sel_id),
                                                        &mut node.geometry.render_layers,
                                                    ));
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind.is_3d_mesh() || kind == NodeKind::Node3D {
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
                                                if matches_filter(&filter, "Body Type")
                                                    || matches_filter(&filter, "Static")
                                                    || matches_filter(&filter, "Dynamic")
                                                    || matches_filter(&filter, "Kinematic")
                                                {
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
                                                if matches_filter(&filter, "Freeze Position")
                                                    || matches_filter(&filter, "Freeze")
                                                {
                                                    t.merge(kv_axis_toggle_row(
                                                        ui,
                                                        split_x,
                                                        "Freeze Position",
                                                        ("phys_freeze_pos", sel_id),
                                                        &mut node.physics.freeze_position,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Freeze Rotation")
                                                    || matches_filter(&filter, "Freeze")
                                                {
                                                    t.merge(kv_axis_toggle_row(
                                                        ui,
                                                        split_x,
                                                        "Freeze Rotation",
                                                        ("phys_freeze_rot", sel_id),
                                                        &mut node.physics.freeze_rotation,
                                                    ));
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
                                                            let sz = kv_vec3_row(
                                                                ui,
                                                                split_x,
                                                                "Size",
                                                                &mut node.collider.size,
                                                                0.05,
                                                            );
                                                            if sz.changed {
                                                                for c in &mut node.collider.size {
                                                                    if !c.is_finite() || *c < 0.01 {
                                                                        *c = 0.01;
                                                                    }
                                                                }
                                                            }
                                                            t.merge(sz);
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
                                                    ColliderShapeKind::Model => {
                                                        if matches_filter(&filter, "Mode")
                                                            || matches_filter(&filter, "Model")
                                                            || matches_filter(&filter, "Collision")
                                                        {
                                                            let mode_label = if kind == NodeKind::Node3D
                                                                || has_mesh_children
                                                            {
                                                                "Compound Model (Multi-Part)"
                                                            } else if node.physics.enabled
                                                                && !node.physics.is_static
                                                                && node.physics.body_type
                                                                    != BodyType3D::Static
                                                            {
                                                                "Convex Hull (Dynamic)"
                                                            } else {
                                                                "Concave TriMesh (Static)"
                                                            };
                                                            kv_row(ui, split_x, "Mode", |ui| {
                                                                Frame::new()
                                                                    .fill(Palette::BG_SURFACE)
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        Palette::BORDER_BRIGHT,
                                                                    ))
                                                                    .corner_radius(
                                                                        CornerRadius::same(4),
                                                                    )
                                                                    .inner_margin(
                                                                        Margin::symmetric(6, 1),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.add(
                                                                            Label::new(
                                                                                RichText::new(
                                                                                    mode_label,
                                                                                )
                                                                                .size(9.5)
                                                                                .color(
                                                                                    Palette::TEXT_PRIMARY,
                                                                                ),
                                                                            )
                                                                            .truncate()
                                                                            .selectable(false),
                                                                        );
                                                                    });
                                                            });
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
                                                if matches_filter(&filter, "Collision Mask")
                                                    || matches_filter(&filter, "Mask")
                                                {
                                                    t.merge(render_layer_mask_grid(
                                                        ui,
                                                        split_x,
                                                        "Collision Mask",
                                                        ("collider_collision_mask", sel_id),
                                                        &mut node.collider.collision_mask,
                                                    ));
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
                                                if !kind.is_directional_light()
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
                                                if kind.is_spot_light()
                                                    && matches_filter(&filter, "Spot Angle")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Spot Angle",
                                                        &mut node.light.spot_angle_deg,
                                                        5.0..=85.0,
                                                        0.5,
                                                        1,
                                                        "°",
                                                    ));
                                                }
                                                if kind != NodeKind::SunLight
                                                    && (matches_filter(&filter, "Light Mode")
                                                        || matches_filter(&filter, "Lite"))
                                                {
                                                    kv_row(ui, split_x, "Light Mode", |ui| {
                                                        let mode_label = if node.light.is_lite {
                                                            "Lite (7x Fast)"
                                                        } else {
                                                            "Full PBR"
                                                        };
                                                        ComboBox::from_id_salt((
                                                            "light_mode_combo",
                                                            sel_id,
                                                        ))
                                                        .width(ui.available_width())
                                                        .selected_text(mode_label)
                                                        .show_ui(ui, |ui| {
                                                            if ui
                                                                .selectable_label(
                                                                    !node.light.is_lite,
                                                                    "Full PBR",
                                                                )
                                                                .clicked()
                                                                && node.light.is_lite
                                                            {
                                                                node.light.is_lite = false;
                                                                t.mark_discrete();
                                                            }
                                                            if ui
                                                                .selectable_label(
                                                                    node.light.is_lite,
                                                                    "Lite (7x Fast)",
                                                                )
                                                                .clicked()
                                                                && !node.light.is_lite
                                                            {
                                                                node.light.is_lite = true;
                                                                t.mark_discrete();
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Cast Shadows")
                                                    || matches_filter(&filter, "Shadows")
                                                {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Cast Shadows",
                                                        &mut node.light.cast_shadows,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Shadow Bias")
                                                    || matches_filter(&filter, "Shadows")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Shadow Bias",
                                                        &mut node.light.shadow_bias,
                                                        0.0001..=0.02,
                                                        0.0001,
                                                        4,
                                                        "",
                                                    ));
                                                }
                                                let shadow_dist_label = if kind.is_directional_light() {
                                                    "Shadow Distance"
                                                } else {
                                                    "Shadow Range"
                                                };
                                                if matches_filter(&filter, shadow_dist_label)
                                                    || matches_filter(&filter, "Shadow Distance")
                                                    || matches_filter(&filter, "Shadow Range")
                                                    || matches_filter(&filter, "Shadows")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        shadow_dist_label,
                                                        &mut node.light.shadow_distance,
                                                        4.0..=200.0,
                                                        1.0,
                                                        1,
                                                        "m",
                                                    ));
                                                }
                                                if !kind.is_directional_light()
                                                    && node.light.cast_shadows
                                                    && (matches_filter(&filter, "Shadow Resolution")
                                                        || matches_filter(&filter, "Shadows"))
                                                {
                                                    kv_row(ui, split_x, "Shadow Resolution", |ui| {
                                                        let res_label =
                                                            format!("{}", node.light.shadow_resolution);
                                                        ComboBox::from_id_salt((
                                                            "light_shadow_res_combo",
                                                            sel_id,
                                                        ))
                                                        .width(ui.available_width())
                                                        .selected_text(res_label)
                                                        .show_ui(ui, |ui| {
                                                            for res in [256u16, 512, 1024] {
                                                                if ui
                                                                    .selectable_label(
                                                                        node.light.shadow_resolution == res,
                                                                        format!("{res}"),
                                                                    )
                                                                    .clicked()
                                                                    && node.light.shadow_resolution != res
                                                                {
                                                                    node.light.shadow_resolution = res;
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind == NodeKind::Camera {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_cam",
                                            "Camera3D",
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
                                                        if node.camera.is_active {
                                                            activate_camera_id = Some(sel_id);
                                                        }
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Projection")
                                                    || matches_filter(&filter, "Orthographic")
                                                    || matches_filter(&filter, "Perspective")
                                                {
                                                    kv_row(ui, split_x, "Projection", |ui| {
                                                        let proj_label = if node.camera.orthographic {
                                                            "Orthographic"
                                                        } else {
                                                            "Perspective"
                                                        };
                                                        ComboBox::from_id_salt((
                                                            "cam_projection",
                                                            sel_id,
                                                        ))
                                                        .selected_text(proj_label)
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            if ui
                                                                .selectable_value(
                                                                    &mut node.camera.orthographic,
                                                                    false,
                                                                    "Perspective",
                                                                )
                                                                .changed()
                                                            {
                                                                t.mark_discrete();
                                                            }
                                                            if ui
                                                                .selectable_value(
                                                                    &mut node.camera.orthographic,
                                                                    true,
                                                                    "Orthographic",
                                                                )
                                                                .changed()
                                                            {
                                                                t.mark_discrete();
                                                            }
                                                        });
                                                    });
                                                }
                                                if node.camera.orthographic {
                                                    if matches_filter(&filter, "Ortho Size")
                                                        || matches_filter(&filter, "Size")
                                                    {
                                                        t.merge(kv_drag_row(
                                                            ui,
                                                            split_x,
                                                            "Ortho Size",
                                                            &mut node.camera.ortho_size,
                                                            0.1..=200.0,
                                                            0.1,
                                                            2,
                                                            "",
                                                        ));
                                                    }
                                                } else if matches_filter(&filter, "FOV") {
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
                                                    let nr = kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Near Clip",
                                                        &mut node.camera.near_clip,
                                                        0.01..=10.0,
                                                        0.01,
                                                        2,
                                                        "",
                                                    );
                                                    if nr.changed
                                                        && node.camera.near_clip
                                                            >= node.camera.far_clip - 0.1
                                                    {
                                                        node.camera.far_clip =
                                                            (node.camera.near_clip + 0.1)
                                                                .min(5000.0);
                                                    }
                                                    t.merge(nr);
                                                }
                                                if matches_filter(&filter, "Far") {
                                                    let fr = kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Far Clip",
                                                        &mut node.camera.far_clip,
                                                        0.5..=5000.0,
                                                        5.0,
                                                        1,
                                                        "",
                                                    );
                                                    if fr.changed
                                                        && node.camera.far_clip
                                                            <= node.camera.near_clip + 0.1
                                                    {
                                                        node.camera.far_clip =
                                                            node.camera.near_clip + 0.1;
                                                    }
                                                    t.merge(fr);
                                                }
                                                if matches_filter(&filter, "Clear Color")
                                                    || matches_filter(&filter, "Color")
                                                {
                                                    t.merge(kv_inline_color_row(
                                                        ui,
                                                        split_x,
                                                        "Clear Color",
                                                        &mut node.camera.clear_color,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Priority") {
                                                    t.merge(kv_drag_i32_row(
                                                        ui,
                                                        split_x,
                                                        "Priority",
                                                        &mut node.camera.priority,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Cull Mask")
                                                    || matches_filter(&filter, "Layers")
                                                {
                                                    t.merge(render_layer_mask_grid(
                                                        ui,
                                                        split_x,
                                                        "Cull Mask",
                                                        ("cam_cull_mask", sel_id),
                                                        &mut node.camera.cull_mask,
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
                                                    let ex = kv_vec3_row(
                                                        ui,
                                                        split_x,
                                                        "Extents",
                                                        &mut node.trigger.half_extents,
                                                        0.05,
                                                    );
                                                    if ex.changed {
                                                        for c in &mut node.trigger.half_extents {
                                                            if !c.is_finite() || *c < 0.05 {
                                                                *c = 0.05;
                                                            }
                                                        }
                                                    }
                                                    t.merge(ex);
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
                                                if matches_filter(&filter, "Clip")
                                                    || matches_filter(&filter, "Audio")
                                                {
                                                    let mut clip_opt = if node.audio.clip_name.is_empty() {
                                                        None
                                                    } else {
                                                        Some(node.audio.clip_name.clone())
                                                    };
                                                    let slot_track = kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Audio File",
                                                        ("audio_clip_slot", sel_id),
                                                        &mut clip_opt,
                                                        available_audio,
                                                        "No audio files",
                                                        "Clear audio",
                                                    );
                                                    if slot_track.changed {
                                                        node.audio.clip_name =
                                                            clip_opt.unwrap_or_default();
                                                    }
                                                    t.merge(slot_track);
                                                    kv_row(ui, split_x, "Clip", |ui| {
                                                        let resp = ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut node.audio.clip_name,
                                                            )
                                                            .desired_width(
                                                                ui.available_width().max(48.0),
                                                            )
                                                            .font(FontId::proportional(10.0)),
                                                        );
                                                        t.text_edit(ui, resp);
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
                                                if matches_filter(&filter, "Pitch") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Pitch",
                                                        &mut node.audio.pitch,
                                                        0.25..=4.0,
                                                        0.02,
                                                        2,
                                                        "x",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Play on Start")
                                                    || matches_filter(&filter, "Auto")
                                                {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Play on Start",
                                                        &mut node.audio.play_on_start,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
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
                                                if matches_filter(&filter, "Spatial Blend")
                                                    || matches_filter(&filter, "Spatial")
                                                {
                                                    t.merge(fx_slider(
                                                        ui,
                                                        split_x,
                                                        "Spatial Blend",
                                                        &mut node.audio.spatial_blend,
                                                        0.0..=1.0,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Min Distance")
                                                    || matches_filter(&filter, "Distance")
                                                {
                                                    let md = kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Min Distance",
                                                        &mut node.audio.min_distance,
                                                        0.1..=100.0,
                                                        0.1,
                                                        1,
                                                        "m",
                                                    );
                                                    if md.changed
                                                        && node.audio.min_distance
                                                            > node.audio.max_distance
                                                    {
                                                        node.audio.max_distance =
                                                            node.audio.min_distance;
                                                    }
                                                    t.merge(md);
                                                }
                                                if matches_filter(&filter, "Max Distance")
                                                    || matches_filter(&filter, "Distance")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Max Distance",
                                                        &mut node.audio.max_distance,
                                                        1.0..=250.0,
                                                        0.5,
                                                        1,
                                                        "m",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Rolloff") {
                                                    kv_row(ui, split_x, "Rolloff", |ui| {
                                                        let rolloff_label =
                                                            match node.audio.rolloff_mode {
                                                                1 => "Linear",
                                                                2 => "Inverse",
                                                                _ => "Logarithmic",
                                                            };
                                                        ComboBox::from_id_salt((
                                                            "audio_rolloff_mode",
                                                            sel_id,
                                                        ))
                                                        .selected_text(rolloff_label)
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for (val, lbl) in [
                                                                (0u8, "Logarithmic"),
                                                                (1u8, "Linear"),
                                                                (2u8, "Inverse"),
                                                            ] {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node.audio.rolloff_mode,
                                                                        val,
                                                                        lbl,
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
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
                                                if matches_filter(&filter, "Speed") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Speed",
                                                        &mut node.particles.speed,
                                                        0.0..=100.0,
                                                        0.1,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Size") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Size",
                                                        &mut node.particles.size,
                                                        0.01..=20.0,
                                                        0.02,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Spread") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Spread",
                                                        &mut node.particles.spread_deg,
                                                        0.0..=180.0,
                                                        1.0,
                                                        1,
                                                        "°",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Gravity") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Gravity",
                                                        &mut node.particles.gravity,
                                                        -50.0..=50.0,
                                                        0.2,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Burst") {
                                                    t.merge(kv_drag_u32_row(
                                                        ui,
                                                        split_x,
                                                        "Burst Count",
                                                        &mut node.particles.burst_count,
                                                        1..=500,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Shape") {
                                                    kv_row(ui, split_x, "Shape", |ui| {
                                                        let shape_label =
                                                            match node.particles.emitter_shape {
                                                                1 => "Sphere",
                                                                2 => "Box",
                                                                3 => "Cone",
                                                                _ => "Point",
                                                            };
                                                        ComboBox::from_id_salt((
                                                            "vfx_emitter_shape",
                                                            sel_id,
                                                        ))
                                                        .selected_text(shape_label)
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for (val, lbl) in [
                                                                (0u8, "Point"),
                                                                (1u8, "Sphere"),
                                                                (2u8, "Box"),
                                                                (3u8, "Cone"),
                                                            ] {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .particles
                                                                            .emitter_shape,
                                                                        val,
                                                                        lbl,
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Local Space") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Local Space",
                                                        &mut node.particles.local_space,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Blend Mode")
                                                    || matches_filter(&filter, "Blend")
                                                {
                                                    kv_row(ui, split_x, "Blend Mode", |ui| {
                                                        let blend_label =
                                                            match node.particles.blend_mode {
                                                                1 => "Additive",
                                                                _ => "Alpha",
                                                            };
                                                        ComboBox::from_id_salt((
                                                            "vfx_blend_mode",
                                                            sel_id,
                                                        ))
                                                        .selected_text(blend_label)
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for (val, lbl) in [
                                                                (0u8, "Alpha"),
                                                                (1u8, "Additive"),
                                                            ] {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .particles
                                                                            .blend_mode,
                                                                        val,
                                                                        lbl,
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Max Particles")
                                                    || matches_filter(&filter, "Particles")
                                                {
                                                    t.merge(kv_drag_u32_row(
                                                        ui,
                                                        split_x,
                                                        "Max Particles",
                                                        &mut node.particles.max_particles,
                                                        1..=10000,
                                                    ));
                                                }
                                                t.merge(section_bar(
                                                    ui,
                                                    "prop_sec_vfx_flipbook",
                                                    "Flipbook",
                                                    true,
                                                    |ui| {
                                                        let mut ft = EditTrack::default();
                                                        if matches_filter(&filter, "Flipbook Enable")
                                                        {
                                                            if kv_checkbox_row(
                                                                ui,
                                                                split_x,
                                                                "Enable",
                                                                &mut node
                                                                    .particles
                                                                    .flipbook_enabled,
                                                            ) {
                                                                ft.mark_discrete();
                                                            }
                                                        }
                                                        if matches_filter(
                                                            &filter,
                                                            "Flipbook Texture",
                                                        ) {
                                                            ft.merge(kv_asset_slot_row(
                                                                ui,
                                                                split_x,
                                                                "Texture",
                                                                ("flipbook_tex", sel_id),
                                                                &mut node
                                                                    .particles
                                                                    .flipbook_texture,
                                                                available_textures,
                                                                "No textures",
                                                                "Clear texture",
                                                            ));
                                                        }
                                                        if matches_filter(
                                                            &filter,
                                                            "Flipbook Columns",
                                                        ) {
                                                            ft.merge(kv_drag_u32_row(
                                                                ui,
                                                                split_x,
                                                                "Columns",
                                                                &mut node
                                                                    .particles
                                                                    .flipbook_columns,
                                                                1..=16,
                                                            ));
                                                        }
                                                        if matches_filter(&filter, "Flipbook Rows")
                                                        {
                                                            ft.merge(kv_drag_u32_row(
                                                                ui,
                                                                split_x,
                                                                "Rows",
                                                                &mut node.particles.flipbook_rows,
                                                                1..=16,
                                                            ));
                                                        }
                                                        if matches_filter(&filter, "Flipbook FPS") {
                                                            ft.merge(kv_drag_row(
                                                                ui,
                                                                split_x,
                                                                "FPS",
                                                                &mut node.particles.flipbook_fps,
                                                                1.0..=120.0,
                                                                0.5,
                                                                1,
                                                                "",
                                                            ));
                                                        }
                                                        if matches_filter(&filter, "Flipbook Loop")
                                                        {
                                                            if kv_checkbox_row(
                                                                ui,
                                                                split_x,
                                                                "Loop",
                                                                &mut node.particles.flipbook_loop,
                                                            ) {
                                                                ft.mark_discrete();
                                                            }
                                                        }
                                                        ft
                                                    },
                                                ));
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

                                    if kind == NodeKind::Decal {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_decal",
                                            "Decal",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Albedo Map")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Albedo Map",
                                                        ("decal_albedo_map", sel_id),
                                                        &mut node.decal.albedo_map,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear albedo map",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Normal Map")
                                                    || matches_filter(&filter, "Texture")
                                                {
                                                    t.merge(kv_asset_slot_row(
                                                        ui,
                                                        split_x,
                                                        "Normal Map",
                                                        ("decal_normal_map", sel_id),
                                                        &mut node.decal.normal_map,
                                                        available_textures,
                                                        "No textures",
                                                        "Clear normal map",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Color") {
                                                    t.merge(kv_inline_color_row(
                                                        ui,
                                                        split_x,
                                                        "Color",
                                                        &mut node.decal.color,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Opacity") {
                                                    t.merge(fx_slider(
                                                        ui,
                                                        split_x,
                                                        "Opacity",
                                                        &mut node.decal.opacity,
                                                        0.0..=1.0,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Size") {
                                                    let sz = kv_vec3_row(
                                                        ui,
                                                        split_x,
                                                        "Size",
                                                        &mut node.decal.size,
                                                        0.05,
                                                    );
                                                    if sz.changed {
                                                        for c in &mut node.decal.size {
                                                            if !c.is_finite() || *c < 0.01 {
                                                                *c = 0.01;
                                                            }
                                                        }
                                                    }
                                                    t.merge(sz);
                                                }
                                                if matches_filter(&filter, "Fade Angle")
                                                    || matches_filter(&filter, "Angle")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Fade Angle",
                                                        &mut node.decal.fade_angle_deg,
                                                        0.0..=90.0,
                                                        0.5,
                                                        1,
                                                        "°",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Cull Mask")
                                                    || matches_filter(&filter, "Layers")
                                                {
                                                    t.merge(render_layer_mask_grid(
                                                        ui,
                                                        split_x,
                                                        "Cull Mask",
                                                        ("decal_cull_mask", sel_id),
                                                        &mut node.decal.cull_mask,
                                                    ));
                                                }
                                                t
                                            },
                                        ));
                                    }

                                    if kind == NodeKind::ReflectionProbe {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_reflection_probe",
                                            "Reflection Probe",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if matches_filter(&filter, "Box Size")
                                                    || matches_filter(&filter, "Size")
                                                {
                                                    let bs = kv_vec3_row(
                                                        ui,
                                                        split_x,
                                                        "Box Size",
                                                        &mut node.reflection_probe.box_size,
                                                        0.1,
                                                    );
                                                    if bs.changed {
                                                        for c in
                                                            &mut node.reflection_probe.box_size
                                                        {
                                                            if !c.is_finite() || *c < 0.1 {
                                                                *c = 0.1;
                                                            }
                                                        }
                                                    }
                                                    t.merge(bs);
                                                }
                                                if matches_filter(&filter, "Intensity") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Intensity",
                                                        &mut node.reflection_probe.intensity,
                                                        0.0..=8.0,
                                                        0.05,
                                                        2,
                                                        "",
                                                    ));
                                                }
                                                if matches_filter(&filter, "Box Projection") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Box Projection",
                                                        &mut node.reflection_probe.box_projection,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Interior") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Interior",
                                                        &mut node.reflection_probe.interior,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Update Mode") {
                                                    kv_row(ui, split_x, "Update Mode", |ui| {
                                                        let mode_label = match node
                                                            .reflection_probe
                                                            .update_mode
                                                        {
                                                            1 => "Realtime",
                                                            _ => "Once",
                                                        };
                                                        ComboBox::from_id_salt((
                                                            "probe_update_mode",
                                                            sel_id,
                                                        ))
                                                        .selected_text(mode_label)
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for (val, lbl) in [
                                                                (0u8, "Once"),
                                                                (1u8, "Realtime"),
                                                            ] {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .reflection_probe
                                                                            .update_mode,
                                                                        val,
                                                                        lbl,
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Resolution") {
                                                    kv_row(ui, split_x, "Resolution", |ui| {
                                                        let res_label = format!(
                                                            "{}",
                                                            node.reflection_probe.resolution
                                                        );
                                                        ComboBox::from_id_salt((
                                                            "probe_resolution",
                                                            sel_id,
                                                        ))
                                                        .selected_text(res_label)
                                                        .width(ui.available_width().max(48.0))
                                                        .show_ui(ui, |ui| {
                                                            for res in [128u16, 256u16, 512u16] {
                                                                if ui
                                                                    .selectable_value(
                                                                        &mut node
                                                                            .reflection_probe
                                                                            .resolution,
                                                                        res,
                                                                        format!("{res}"),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Blend Distance")
                                                    || matches_filter(&filter, "Blend")
                                                {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Blend Distance",
                                                        &mut node.reflection_probe.blend_distance,
                                                        0.0..=20.0,
                                                        0.05,
                                                        2,
                                                        "m",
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
                        }
                    });

                if track.record_undo {
                    if let Some(snap) = pre_edit_snapshot {
                        studio.undo_stack.push(snap);
                    }
                }
                if track.changed {
                    studio.dirty = true;
                    studio.bump_scene_revision();
                }
                if let Some(active_cam) = activate_camera_id {
                    for n in &mut studio.scene.nodes {
                        if n.kind == NodeKind::Camera && n.id != active_cam {
                            n.camera.is_active = false;
                        }
                    }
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
fn render_custom_properties_section(
    ui: &mut egui::Ui,
    split_x: f32,
    node: &mut crate::model::SceneNode,
    filter: &str,
) -> EditTrack {
    let default_open = !node.custom_properties.is_empty();
    let title = if node.custom_properties.is_empty() {
        "Custom Properties".to_string()
    } else {
        format!("Custom Properties ({})", node.custom_properties.len())
    };
    section_bar(ui, "prop_sec_custom_props", &title, default_open, |ui| {
        let mut t = EditTrack::default();
        let keys: Vec<String> = node.custom_properties.keys().cloned().collect();
        let mut delete_key: Option<String> = None;
        for key in &keys {
            if !matches_filter(filter, key) && !matches_filter(filter, "Custom Properties") {
                continue;
            }
            if let Some(val) = node.custom_properties.get_mut(key) {
                kv_row(ui, split_x, key, |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let del_w = 18.0;
                    let edit_w = (ui.available_width() - del_w - 3.0).max(36.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(val)
                            .desired_width(edit_w)
                            .font(FontId::proportional(10.0)),
                    );
                    t.text_edit(ui, resp);
                    if ui
                        .add_sized(
                            vec2(16.0, 18.0),
                            Button::new(
                                RichText::new(icons::X)
                                    .size(10.0)
                                    .color(Palette::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Delete property")
                        .clicked()
                    {
                        delete_key = Some(key.clone());
                    }
                });
            }
        }
        if let Some(k) = delete_key {
            node.custom_properties.remove(&k);
            t.mark_discrete();
        }

        let draft_id = Id::new(("bbe_custom_prop_draft", node.id));
        let (mut draft_k, mut draft_v) = ui
            .ctx()
            .data_mut(|d| d.get_temp_mut_or_default::<(String, String)>(draft_id).clone());

        ui.add_space(3.0);
        ui.horizontal(|ui| {
            apply_input_visuals(ui);
            ui.spacing_mut().item_spacing.x = 4.0;
            let btn_w = 24.0;
            let avail = (ui.available_width() - btn_w - 8.0).max(72.0);
            let k_w = (avail * 0.44).max(34.0);
            let v_w = (avail - k_w).max(34.0);
            ui.add(
                egui::TextEdit::singleline(&mut draft_k)
                    .hint_text("Key")
                    .desired_width(k_w)
                    .font(FontId::proportional(9.5)),
            );
            ui.add(
                egui::TextEdit::singleline(&mut draft_v)
                    .hint_text("Value")
                    .desired_width(v_w)
                    .font(FontId::proportional(9.5)),
            );
            let can_add = !draft_k.trim().is_empty();
            if ui
                .add_enabled(
                    can_add,
                    Button::new(
                        RichText::new(icons::PLUS)
                            .size(10.5)
                            .color(if can_add {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_MUTED
                            }),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(btn_w, 20.0)),
                )
                .on_hover_text("Add Property")
                .clicked()
            {
                let trimmed = draft_k.trim().to_string();
                if !trimmed.is_empty() {
                    node.custom_properties.insert(trimmed, draft_v.clone());
                    draft_k.clear();
                    draft_v.clear();
                    t.mark_discrete();
                }
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(draft_id, (draft_k, draft_v)));
        t
    })
}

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
    let mut total = render_custom_properties_section(ui, split_x, node, filter);
    total.merge(section_bar(ui, "prop_sec_identity", "Identity", false, |ui| {
        let mut t = EditTrack::default();
        if matches_filter(filter, "Name") {
            kv_row(ui, split_x, "Name", |ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut node.name)
                        .desired_width(ui.available_width().max(48.0))
                        .font(FontId::proportional(10.0)),
                );
                t.text_edit(ui, resp);
            });
        }
        if !matches!(node.kind, NodeKind::Environment | NodeKind::Script)
            && matches_filter(filter, "Visible")
        {
            if kv_checkbox_row(ui, split_x, "Visible", &mut node.visible) {
                t.mark_discrete();
            }
        }
        if node.kind != NodeKind::Environment && matches_filter(filter, "Locked") {
            if kv_checkbox_row(ui, split_x, "Locked", &mut node.locked) {
                t.mark_discrete();
            }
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
                    .truncate()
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
    }));
    total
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

    let vol_matches = matches_filter(filter, "Volumetric Fog")
        || matches_filter(filter, "God Rays")
        || matches_filter(filter, "Enable Volumetric")
        || matches_filter(filter, "Preset")
        || matches_filter(filter, "Resolution")
        || matches_filter(filter, "Density")
        || matches_filter(filter, "Shaft Intensity")
        || matches_filter(filter, "Anisotropy")
        || matches_filter(filter, "Max Distance")
        || matches_filter(filter, "Height Falloff")
        || matches_filter(filter, "Fog Color");

    if vol_matches {
        track.merge(section_bar(
            ui,
            "prop_sec_volumetric_fog",
            "Volumetric Fog",
            true,
            |ui| {
                let mut t = EditTrack::default();
                let vol_section_hit = matches_filter(filter, "Volumetric Fog")
                    || matches_filter(filter, "God Rays");

                if vol_section_hit || matches_filter(filter, "Enable Volumetric") {
                    if kv_checkbox_row(
                        ui,
                        split_x,
                        "Enable Volumetric",
                        &mut env.volumetric_fog.enabled,
                    ) {
                        t.mark_discrete();
                    }
                }

                if env.volumetric_fog.enabled {
                    if vol_section_hit || matches_filter(filter, "Preset") {
                        kv_row(ui, split_x, "Preset", |ui| {
                            let preset_label = match env.volumetric_fog.preset {
                                0 => "Performance",
                                1 => "Balanced",
                                2 => "High",
                                3 => "Ultra",
                                _ => "Custom",
                            };
                            let mut chosen = env.volumetric_fog.preset.min(4);
                            ComboBox::from_id_salt("env_vol_fog_preset")
                                .width(ui.available_width().max(48.0))
                                .selected_text(preset_label)
                                .show_ui(ui, |ui| {
                                    for (idx, label) in [
                                        (0_u32, "Performance"),
                                        (1_u32, "Balanced"),
                                        (2_u32, "High"),
                                        (3_u32, "Ultra"),
                                        (4_u32, "Custom"),
                                    ] {
                                        if ui.selectable_value(&mut chosen, idx, label).changed() {
                                            env.volumetric_fog.apply_preset(chosen);
                                            t.mark_discrete();
                                        }
                                    }
                                });
                        });
                    }

                    if vol_section_hit || matches_filter(filter, "Resolution") {
                        kv_row(ui, split_x, "Resolution", |ui| {
                            let res_text = match env.volumetric_fog.preset {
                                0 => "1/4 Res · 12 steps",
                                1 => "1/2 Res · 16 steps",
                                2 => "1/2 Res · 24 steps",
                                3 => "1/2 Res · 32 steps",
                                _ => "1/2 Res · 20 steps",
                            };
                            ui.add(
                                Label::new(
                                    RichText::new(res_text)
                                        .size(10.0)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .truncate()
                                .selectable(false),
                            );
                        });
                    }

                    if vol_section_hit || matches_filter(filter, "Density") {
                        let before = env.volumetric_fog.density;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Density",
                            &mut env.volumetric_fog.density,
                            0.002..=0.25,
                            0.002,
                            3,
                            "",
                        ));
                        if (env.volumetric_fog.density - before).abs() > 1e-6 {
                            env.volumetric_fog.preset = 4;
                        }
                    }

                    if vol_section_hit || matches_filter(filter, "Shaft Intensity") {
                        let before = env.volumetric_fog.shaft_intensity;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Shaft Intensity",
                            &mut env.volumetric_fog.shaft_intensity,
                            0.1..=4.0,
                            0.05,
                            2,
                            "",
                        ));
                        if (env.volumetric_fog.shaft_intensity - before).abs() > 1e-6 {
                            env.volumetric_fog.preset = 4;
                        }
                    }

                    if vol_section_hit || matches_filter(filter, "Anisotropy") {
                        let before = env.volumetric_fog.anisotropy;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Anisotropy",
                            &mut env.volumetric_fog.anisotropy,
                            0.0..=0.90,
                            0.02,
                            2,
                            "",
                        ));
                        if (env.volumetric_fog.anisotropy - before).abs() > 1e-6 {
                            env.volumetric_fog.preset = 4;
                        }
                    }

                    if vol_section_hit || matches_filter(filter, "Max Distance") {
                        let before = env.volumetric_fog.max_distance;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Max Distance",
                            &mut env.volumetric_fog.max_distance,
                            6.0..=150.0,
                            1.0,
                            0,
                            "m",
                        ));
                        if (env.volumetric_fog.max_distance - before).abs() > 1e-6 {
                            env.volumetric_fog.preset = 4;
                        }
                    }

                    if vol_section_hit || matches_filter(filter, "Height Falloff") {
                        let before = env.volumetric_fog.height_falloff;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Height Falloff",
                            &mut env.volumetric_fog.height_falloff,
                            0.0..=1.0,
                            0.01,
                            2,
                            "",
                        ));
                        if (env.volumetric_fog.height_falloff - before).abs() > 1e-6 {
                            env.volumetric_fog.preset = 4;
                        }
                    }

                    if vol_section_hit || matches_filter(filter, "Fog Color") {
                        if kv_color_row(ui, split_x, "Fog Color", env.volumetric_fog.color) {
                            *pending_color_picker = Some((
                                "Volumetric Fog Color".to_string(),
                                ColorTarget::EnvVolumetricFogColor,
                                env.volumetric_fog.color,
                            ));
                        }
                    }
                }
                t
            },
        ));
    }

    let sdfgi_matches = matches_filter(filter, "SDFGI")
        || matches_filter(filter, "Global Illumination")
        || matches_filter(filter, "Enable GI")
        || matches_filter(filter, "Preset")
        || matches_filter(filter, "Super Light")
        || matches_filter(filter, "Ultra")
        || matches_filter(filter, "High Definition")
        || matches_filter(filter, "Device Eater")
        || matches_filter(filter, "VRAM")
        || matches_filter(filter, "Bounce Intensity")
        || matches_filter(filter, "Contact AO")
        || matches_filter(filter, "Bounces")
        || matches_filter(filter, "Voxel Grid")
        || matches_filter(filter, "Probe Density")
        || matches_filter(filter, "Glossy Reflections")
        || matches_filter(filter, "Glossy GI")
        || matches_filter(filter, "Roughness Cutoff")
        || matches_filter(filter, "Glossy Cutoff")
        || matches_filter(filter, "Volume Extent")
        || matches_filter(filter, "Dynamic Debounce")
        || matches_filter(filter, "Update Delay")
        || matches_filter(filter, "Rays")
        || matches_filter(filter, "Normal Bias")
        || matches_filter(filter, "View Bias")
        || matches_filter(filter, "Bleed")
        || matches_filter(filter, "Sky Bounce")
        || matches_filter(filter, "Emissive")
        || matches_filter(filter, "Relocation")
        || matches_filter(filter, "Glossy Steps");

    if sdfgi_matches {
        track.merge(section_bar(
            ui,
            "prop_sec_sdfgi",
            "Global Illumination (GI)",
            true,
            |ui| {
                let mut t = EditTrack::default();
                let sdfgi_section_hit = matches_filter(filter, "SDFGI")
                    || matches_filter(filter, "Global Illumination");

                if sdfgi_section_hit || matches_filter(filter, "Enable GI") {
                    if kv_checkbox_row(ui, split_x, "Enable GI", &mut env.sdfgi.enabled) {
                        t.mark_discrete();
                    }
                }

                if env.sdfgi.enabled {
                    if sdfgi_section_hit
                        || matches_filter(filter, "Preset")
                        || matches_filter(filter, "Super Light")
                        || matches_filter(filter, "Ultra")
                        || matches_filter(filter, "High Definition")
                        || matches_filter(filter, "Device Eater")
                    {
                        kv_row(ui, split_x, "Preset", |ui| {
                            let preset_label = match env.sdfgi.preset {
                                0 => "Super Light",
                                1 => "Light",
                                2 => "Low",
                                3 => "Medium",
                                4 => "High",
                                5 => "Ultra",
                                6 => "High Definition",
                                7 => "Device Eater",
                                _ => "Custom",
                            };
                            let mut chosen = env.sdfgi.preset.min(8);
                            ComboBox::from_id_salt("env_sdfgi_preset")
                                .width(ui.available_width().max(48.0))
                                .selected_text(preset_label)
                                .show_ui(ui, |ui| {
                                    for (idx, label) in [
                                        (0_u32, "Super Light"),
                                        (1_u32, "Light"),
                                        (2_u32, "Low"),
                                        (3_u32, "Medium"),
                                        (4_u32, "High"),
                                        (5_u32, "Ultra"),
                                        (6_u32, "High Definition"),
                                        (7_u32, "Device Eater"),
                                        (8_u32, "Custom"),
                                    ] {
                                        if ui.selectable_value(&mut chosen, idx, label).changed() {
                                            env.sdfgi.apply_preset(chosen);
                                            t.mark_discrete();
                                        }
                                    }
                                });
                        });
                    }

                    if sdfgi_section_hit || matches_filter(filter, "VRAM") {
                        kv_row(ui, split_x, "Est. VRAM", |ui| {
                            let vram_kb = env.sdfgi.estimated_vram_kb();
                            let vram_text = if vram_kb < 1024.0 {
                                format!("{vram_kb:.0} KB")
                            } else {
                                format!("{:.2} MB", vram_kb / 1024.0)
                            };
                            ui.add(
                                Label::new(
                                    RichText::new(vram_text)
                                        .size(10.0)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .truncate()
                                .selectable(false),
                            );
                        });
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Bounce Intensity") {
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Bounce Intensity",
                            &mut env.sdfgi.intensity,
                            0.0..=5.0,
                            0.05,
                            2,
                            "",
                        ));
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Contact AO") {
                        let edit = kv_drag_row(
                            ui,
                            split_x,
                            "Contact AO",
                            &mut env.sdfgi.ao_strength,
                            0.0..=1.5,
                            0.02,
                            2,
                            "",
                        );
                        if edit.changed {
                            env.sdfgi.preset = 8;
                        }
                        t.merge(edit);
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Bounces") {
                        kv_row(ui, split_x, "Bounces", |ui| {
                            let bounces_label = format!("{}", env.sdfgi.bounces);
                            ComboBox::from_id_salt("env_sdfgi_bounces")
                                .width(ui.available_width().max(48.0))
                                .selected_text(bounces_label)
                                .show_ui(ui, |ui| {
                                    for b in [1_u32, 2, 3, 4] {
                                        if t.discrete(ui.selectable_value(
                                            &mut env.sdfgi.bounces,
                                            b,
                                            format!("{b}"),
                                        )) {
                                            env.sdfgi.preset = 8;
                                        }
                                    }
                                });
                        });
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Rays") {
                        kv_row(ui, split_x, "Rays Per Probe", |ui| {
                            let rays_label = format!("{}", env.sdfgi.rays_per_probe);
                            ComboBox::from_id_salt("env_sdfgi_rays_per_probe")
                                .width(ui.available_width().max(48.0))
                                .selected_text(rays_label)
                                .show_ui(ui, |ui| {
                                    for r in [16_u32, 24, 32, 40, 48, 64, 80, 112, 160, 256] {
                                        if t.discrete(ui.selectable_value(
                                            &mut env.sdfgi.rays_per_probe,
                                            r,
                                            format!("{r}"),
                                        )) {
                                            env.sdfgi.preset = 8;
                                        }
                                    }
                                });
                        });
                    }

                    if sdfgi_section_hit
                        || matches_filter(filter, "Voxel Grid")
                        || matches_filter(filter, "Super Light")
                        || matches_filter(filter, "Ultra")
                        || matches_filter(filter, "High Definition")
                        || matches_filter(filter, "Device Eater")
                    {
                        kv_row(ui, split_x, "Voxel Grid", |ui| {
                            let voxel_label = match env.sdfgi.voxel_resolution {
                                16 => "16 (Super Light)".to_string(),
                                24 => "24 (Light)".to_string(),
                                32 => "32 (Low)".to_string(),
                                40 => "40 (Medium)".to_string(),
                                48 => "48 (High)".to_string(),
                                64 => "64 (Ultra)".to_string(),
                                80 => "80 (High Definition)".to_string(),
                                96 => "96 (Device Eater)".to_string(),
                                other => format!("{other}"),
                            };
                            ComboBox::from_id_salt("env_sdfgi_voxel_grid")
                                .width(ui.available_width().max(48.0))
                                .selected_text(voxel_label)
                                .show_ui(ui, |ui| {
                                    for (res, label) in [
                                        (16_u32, "16 (Super Light)"),
                                        (24_u32, "24 (Light)"),
                                        (32_u32, "32 (Low)"),
                                        (40_u32, "40 (Medium)"),
                                        (48_u32, "48 (High)"),
                                        (64_u32, "64 (Ultra)"),
                                        (80_u32, "80 (High Definition)"),
                                        (96_u32, "96 (Device Eater)"),
                                        (128_u32, "128 (Extreme)"),
                                    ] {
                                        if t.discrete(ui.selectable_value(
                                            &mut env.sdfgi.voxel_resolution,
                                            res,
                                            label,
                                        )) {
                                            env.sdfgi.preset = 8;
                                        }
                                    }
                                });
                        });
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Probe Density") {
                        kv_row(ui, split_x, "Probe Density", |ui| {
                            let probe_label = format!("{}", env.sdfgi.probe_density);
                            ComboBox::from_id_salt("env_sdfgi_probe_density")
                                .width(ui.available_width().max(48.0))
                                .selected_text(probe_label)
                                .show_ui(ui, |ui| {
                                    for p in [4_u32, 6, 8, 10, 12, 16, 20, 24] {
                                        if t.discrete(ui.selectable_value(
                                            &mut env.sdfgi.probe_density,
                                            p,
                                            format!("{p}"),
                                        )) {
                                            env.sdfgi.preset = 8;
                                        }
                                    }
                                });
                        });
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Glossy Reflections") || matches_filter(filter, "Glossy GI") {
                        if kv_checkbox_row(
                            ui,
                            split_x,
                            "Glossy GI",
                            &mut env.sdfgi.glossy_reflections,
                        ) {
                            env.sdfgi.preset = 8;
                            t.mark_discrete();
                        }
                    }

                    if env.sdfgi.glossy_reflections
                        && (sdfgi_section_hit || matches_filter(filter, "Roughness Cutoff") || matches_filter(filter, "Glossy Cutoff"))
                    {
                        let edit = kv_drag_row(
                            ui,
                            split_x,
                            "Glossy Cutoff",
                            &mut env.sdfgi.roughness_cutoff,
                            0.10..=0.90,
                            0.02,
                            2,
                            "",
                        );
                        if edit.changed {
                            env.sdfgi.preset = 8;
                        }
                        t.merge(edit);
                    }

                    if env.sdfgi.glossy_reflections
                        && (sdfgi_section_hit || matches_filter(filter, "Glossy Steps"))
                    {
                        kv_row(ui, split_x, "Glossy Steps", |ui| {
                            let steps_label = format!("{}", env.sdfgi.glossy_steps);
                            ComboBox::from_id_salt("env_sdfgi_glossy_steps")
                                .width(ui.available_width().max(48.0))
                                .selected_text(steps_label)
                                .show_ui(ui, |ui| {
                                    for s in [2_u32, 4, 6, 8, 10, 12, 16] {
                                        if t.discrete(ui.selectable_value(
                                            &mut env.sdfgi.glossy_steps,
                                            s,
                                            format!("{s}"),
                                        )) {
                                            env.sdfgi.preset = 8;
                                        }
                                    }
                                });
                        });
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Sky Bounce") {
                        let edit = kv_drag_row(
                            ui,
                            split_x,
                            "Sky Bounce",
                            &mut env.sdfgi.sky_bounce,
                            0.0..=3.0,
                            0.05,
                            2,
                            "",
                        );
                        if edit.changed {
                            env.sdfgi.preset = 8;
                        }
                        t.merge(edit);
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Emissive") {
                        let edit = kv_drag_row(
                            ui,
                            split_x,
                            "Emissive Boost",
                            &mut env.sdfgi.emissive_boost,
                            0.0..=5.0,
                            0.05,
                            2,
                            "",
                        );
                        if edit.changed {
                            env.sdfgi.preset = 8;
                        }
                        t.merge(edit);
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Normal Bias") {
                        let edit = kv_drag_row(
                            ui,
                            split_x,
                            "Normal Bias",
                            &mut env.sdfgi.normal_bias,
                            0.0..=1.0,
                            0.02,
                            2,
                            "",
                        );
                        if edit.changed {
                            env.sdfgi.preset = 8;
                        }
                        t.merge(edit);
                    }

                    if sdfgi_section_hit || matches_filter(filter, "View Bias") {
                        let edit = kv_drag_row(
                            ui,
                            split_x,
                            "View Bias",
                            &mut env.sdfgi.view_bias,
                            0.0..=1.0,
                            0.02,
                            2,
                            "",
                        );
                        if edit.changed {
                            env.sdfgi.preset = 8;
                        }
                        t.merge(edit);
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Bleed") {
                        let edit = kv_drag_row(
                            ui,
                            split_x,
                            "Bleed Reduction",
                            &mut env.sdfgi.bleed_reduction,
                            0.0..=1.0,
                            0.02,
                            2,
                            "",
                        );
                        if edit.changed {
                            env.sdfgi.preset = 8;
                        }
                        t.merge(edit);
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Relocation") {
                        if kv_checkbox_row(
                            ui,
                            split_x,
                            "Probe Relocation",
                            &mut env.sdfgi.probe_relocation,
                        ) {
                            env.sdfgi.preset = 8;
                            t.mark_discrete();
                        }
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Volume Extent") {
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Volume Extent",
                            &mut env.sdfgi.volume_extent,
                            6.0..=80.0,
                            0.5,
                            1,
                            "m",
                        ));
                    }

                    if sdfgi_section_hit || matches_filter(filter, "Dynamic Debounce") || matches_filter(filter, "Update Delay") {
                        kv_row(ui, split_x, "Update Delay", |ui| {
                            let debounce_label = format!("{} ms", env.sdfgi.update_interval_ms);
                            ComboBox::from_id_salt("env_sdfgi_debounce")
                                .width(ui.available_width().max(48.0))
                                .selected_text(debounce_label)
                                .show_ui(ui, |ui| {
                                    for ms in [16_u32, 33, 50, 66, 80, 120, 160, 200, 250, 350, 500] {
                                        if t.discrete(ui.selectable_value(
                                            &mut env.sdfgi.update_interval_ms,
                                            ms,
                                            format!("{ms} ms"),
                                        )) {
                                            env.sdfgi.preset = 8;
                                        }
                                    }
                                });
                        });
                    }
                }
                t
            },
        ));
    }


    let sdf_matches = matches_filter(filter, "SDF")
        || matches_filter(filter, "Signed Distance Field")
        || matches_filter(filter, "Contact AO")
        || matches_filter(filter, "Contact Shadows")
        || matches_filter(filter, "Glossy")
        || matches_filter(filter, "Trace Steps");

    if sdf_matches {
        track.merge(section_bar(
            ui,
            "prop_sec_sdf",
            "Signed Distance Field (SDF)",
            true,
            |ui| {
                let mut t = EditTrack::default();
                let sdf_section_hit = matches_filter(filter, "SDF")
                    || matches_filter(filter, "Signed Distance Field");

                if sdf_section_hit || matches_filter(filter, "Enable SDF") {
                    if kv_checkbox_row(ui, split_x, "Enable SDF", &mut env.sdf.enabled) {
                        t.mark_discrete();
                    }
                }

                if env.sdf.enabled {
                    if sdf_section_hit || matches_filter(filter, "VRAM") {
                        kv_row(ui, split_x, "Est. VRAM", |ui| {
                            let vram_kb = env.sdf.estimated_vram_kb();
                            let label = if vram_kb >= 1024 {
                                format!("{:.2} MB", vram_kb as f32 / 1024.0)
                            } else {
                                format!("{vram_kb} KB")
                            };
                            ui.label(
                                RichText::new(label)
                                    .size(12.0)
                                    .color(Color32::from_rgb(160, 175, 195)),
                            );
                        });
                    }

                    if sdf_section_hit || matches_filter(filter, "Resolution") {
                        kv_row(ui, split_x, "SDF Grid", |ui| {
                            let res_label = format!("{}", env.sdf.resolution);
                            ComboBox::from_id_salt("env_sdf_resolution")
                                .width(ui.available_width().max(48.0))
                                .selected_text(res_label)
                                .show_ui(ui, |ui| {
                                    for res in [16_u32, 24, 32, 48, 64] {
                                        t.discrete(ui.selectable_value(
                                            &mut env.sdf.resolution,
                                            res,
                                            format!("{res}"),
                                        ));
                                    }
                                });
                        });
                    }

                    if sdf_section_hit || matches_filter(filter, "Contact AO") {
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Contact AO",
                            &mut env.sdf.ao_strength,
                            0.0..=1.5,
                            0.02,
                            2,
                            "",
                        ));
                    }

                    if sdf_section_hit || matches_filter(filter, "Contact Shadows") {
                        if kv_checkbox_row(
                            ui,
                            split_x,
                            "Contact Shadows",
                            &mut env.sdf.contact_shadows,
                        ) {
                            t.mark_discrete();
                        }
                    }

                    if env.sdf.contact_shadows
                        && (sdf_section_hit || matches_filter(filter, "Shadow Strength"))
                    {
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Shadow Strength",
                            &mut env.sdf.contact_shadow_strength,
                            0.0..=1.0,
                            0.02,
                            2,
                            "",
                        ));
                    }

                    if sdf_section_hit || matches_filter(filter, "Glossy") {
                        if kv_checkbox_row(
                            ui,
                            split_x,
                            "SDF Reflections",
                            &mut env.sdf.glossy_reflections,
                        ) {
                            t.mark_discrete();
                        }
                    }

                    if env.sdf.glossy_reflections
                        && (sdf_section_hit || matches_filter(filter, "Roughness Cutoff"))
                    {
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Glossy Cutoff",
                            &mut env.sdf.roughness_cutoff,
                            0.10..=0.90,
                            0.02,
                            2,
                            "",
                        ));
                    }

                    if env.sdf.glossy_reflections
                        && (sdf_section_hit || matches_filter(filter, "Trace Steps"))
                    {
                        kv_row(ui, split_x, "Trace Steps", |ui| {
                            let step_label = format!("{}", env.sdf.trace_steps);
                            ComboBox::from_id_salt("env_sdf_trace_steps")
                                .width(ui.available_width().max(48.0))
                                .selected_text(step_label)
                                .show_ui(ui, |ui| {
                                    for steps in [4_u32, 8, 12, 16, 24] {
                                        t.discrete(ui.selectable_value(
                                            &mut env.sdf.trace_steps,
                                            steps,
                                            format!("{steps}"),
                                        ));
                                    }
                                });
                        });
                    }
                }
                t
            },
        ));
    }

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
                        4 => "Khronos PBR Neutral",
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
                            t.discrete(ui.selectable_value(
                                &mut pp.tonemap_mode,
                                4,
                                "Khronos PBR Neutral",
                            ));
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

fn should_capture_pre_edit_snapshot(ui: &egui::Ui, panel_rect: Rect) -> bool {
    let popup_open = ui.ctx().memory(|m| m.any_popup_open());
    let has_focus = ui.ctx().memory(|m| m.focused().is_some());
    ui.ctx().input(|i| {
        let pointer_active =
            i.pointer.any_pressed() || i.pointer.any_released() || i.pointer.any_down();
        let pointer_in_panel = i
            .pointer
            .interact_pos()
            .or_else(|| i.pointer.hover_pos())
            .or_else(|| i.pointer.press_origin())
            .is_some_and(|p| panel_rect.contains(p));
        let has_key_event = i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Text(_)
                    | egui::Event::Key { .. }
                    | egui::Event::Paste(_)
                    | egui::Event::Cut
                    | egui::Event::Ime(_)
            )
        });
        (pointer_active && (pointer_in_panel || popup_open)) || (has_focus && has_key_event)
    })
}

fn section_bar(
    ui: &mut egui::Ui,
    id_str: &str,
    title: &str,
    default_open: bool,
    body: impl FnOnce(&mut egui::Ui) -> EditTrack,
) -> EditTrack {
    let state_id = Id::new(("bbe_prop_sec", id_str));
    let filter_active = ui.ctx().data(|d| {
        d.get_temp::<bool>(Id::new("bbe_properties_filter_active"))
            .unwrap_or(false)
    });
    let mut stored_open = ui
        .ctx()
        .data_mut(|d| *d.get_temp_mut_or(state_id, default_open));
    let mut is_open = stored_open || filter_active;

    let arrow = if is_open {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };

    let compact = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(Id::new("bbe_compact_inspector")).unwrap_or(false));
    let avail_w = ui.available_width().max(40.0);
    let hdr_h = if compact { 19.0 } else { 22.0 };
    let (hdr_rect, hdr_resp) = ui.allocate_exact_size(vec2(avail_w, hdr_h), Sense::click());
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

    if hdr_resp.clicked() && !filter_active {
        stored_open = !stored_open;
        is_open = stored_open;
        ui.ctx().data_mut(|d| d.insert_temp(state_id, stored_open));
    }

    let mut track = EditTrack::default();
    if is_open {
        ui.add_space(if compact { 1.0 } else { 2.0 });
        track.merge(body(ui));
        ui.add_space(if compact { 2.0 } else { 4.0 });
    } else {
        ui.add_space(if compact { 1.5 } else { 3.0 });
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

fn kv_drag_u32_row(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    val: &mut u32,
    range: std::ops::RangeInclusive<u32>,
) -> EditTrack {
    let mut track = EditTrack::default();
    kv_row(ui, split_x, key, |ui| {
        track.drag(ui.add_sized(
            vec2(ui.available_width().max(44.0), 19.0),
            DragValue::new(val).range(range).speed(0.25),
        ));
    });
    track
}

fn kv_checkbox_row(ui: &mut egui::Ui, split_x: f32, key: &str, value: &mut bool) -> bool {
    inspector_checkbox_row(ui, split_x, key, value)
}

fn kv_checkbox_row_mixed(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    value: &mut bool,
    is_mixed: bool,
) -> bool {
    let label = if is_mixed {
        format!("{key} —")
    } else {
        key.to_string()
    };
    inspector_checkbox_row(ui, split_x, &label, value)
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

fn sanitize_scale_component(c: &mut f32) {
    if !c.is_finite() {
        *c = 1.0;
    } else if c.abs() < 1e-4 {
        *c = if *c < 0.0 { -1e-4 } else { 1e-4 };
    }
}

fn axis_drag_cell(
    ui: &mut egui::Ui,
    cell_rect: Rect,
    val: &mut f32,
    speed: f32,
    accent: Color32,
) -> EditTrack {
    let mut track = EditTrack::default();
    let abs_v = val.abs();
    let eff_speed = if abs_v > 0.0 && abs_v < 0.1 {
        (speed * 0.15).clamp(0.0005, 0.005)
    } else {
        (speed * 0.35).clamp(0.002, 0.15)
    };
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(cell_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(cell_rect);
            apply_input_visuals(ui);
            let drag = DragValue::new(val)
                .speed(eff_speed)
                .min_decimals(1)
                .max_decimals(3);
            track.drag(ui.add_sized(cell_rect.size(), drag));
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

fn render_multi_select_properties(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    panel_rect: Rect,
    selected_ids: &[u32],
    available_textures: &[String],
) {
    let mut clear_requested = false;
    Frame::new()
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(
                    Label::new(
                        RichText::new(format!("{} Nodes Selected", selected_ids.len()))
                            .size(10.5)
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
                                RichText::new("Clear")
                                    .size(9.5)
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_INPUT)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(vec2(38.0, 18.0)),
                        )
                        .clicked()
                    {
                        clear_requested = true;
                    }
                });
            });
        });

    if clear_requested {
        studio.scene.clear_multi_select();
        studio.explorer_state.multi_selected_ids.clear();
        studio.explorer_state.multi_select_mode = false;
        if studio
            .selected_node_id
            .is_none_or(|id| studio.scene.node_by_id(id).is_none())
        {
            studio.selected_node_id = selected_ids.first().copied();
        }
        ui.ctx().request_repaint();
        return;
    }

    ui.add_space(4.0);
    let filter = studio.properties_filter.trim().to_ascii_lowercase();
    let pre_edit_snapshot = if should_capture_pre_edit_snapshot(ui, panel_rect) {
        Some(studio.scene.clone())
    } else {
        None
    };

    let tf_ids: Vec<u32> = selected_ids
        .iter()
        .copied()
        .filter(|id| {
            studio.scene.node_by_id(*id).is_some_and(|n| {
                !matches!(
                    n.kind,
                    NodeKind::Environment | NodeKind::ScreenGui | NodeKind::Script
                ) && !n.kind.is_ui()
                    && !n.kind.is_2d()
            })
        })
        .collect();
    let mesh_ids: Vec<u32> = selected_ids
        .iter()
        .copied()
        .filter(|id| {
            studio
                .scene
                .node_by_id(*id)
                .is_some_and(|n| n.kind.is_3d_mesh())
        })
        .collect();

    let mut track = EditTrack::default();
    ScrollArea::vertical()
        .id_salt("bbe_properties_multi_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let split_x = compute_inspector_split_x(ui);

            let light_ids: Vec<u32> = selected_ids
                .iter()
                .copied()
                .filter(|id| {
                    studio
                        .scene
                        .node_by_id(*id)
                        .is_some_and(|n| n.kind.is_light())
                })
                .collect();

            track.merge(section_bar(
                ui,
                "prop_sec_multi_vis",
                "Visibility & State",
                true,
                |ui| {
                    let mut t = EditTrack::default();
                    if matches_filter(&filter, "Visible") {
                        let all_vis = selected_ids
                            .iter()
                            .all(|id| studio.scene.node_by_id(*id).is_some_and(|n| n.visible));
                        let any_vis = selected_ids
                            .iter()
                            .any(|id| studio.scene.node_by_id(*id).is_some_and(|n| n.visible));
                        let mut vis = all_vis;
                        if kv_checkbox_row_mixed(ui, split_x, "Visible", &mut vis, any_vis && !all_vis) {
                            for id in selected_ids {
                                if let Some(node) = studio.scene.node_by_id_mut(*id) {
                                    node.visible = vis;
                                }
                            }
                            t.mark_discrete();
                        }
                    }
                    if matches_filter(&filter, "Locked") {
                        let lockable: Vec<u32> = selected_ids
                            .iter()
                            .copied()
                            .filter(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.kind != NodeKind::Environment)
                            })
                            .collect();
                        if !lockable.is_empty() {
                            let all_locked = lockable
                                .iter()
                                .all(|id| studio.scene.node_by_id(*id).is_some_and(|n| n.locked));
                            let any_locked = lockable
                                .iter()
                                .any(|id| studio.scene.node_by_id(*id).is_some_and(|n| n.locked));
                            let mut locked = all_locked;
                            if kv_checkbox_row_mixed(
                                ui,
                                split_x,
                                "Locked",
                                &mut locked,
                                any_locked && !all_locked,
                            ) {
                                for id in &lockable {
                                    if let Some(node) = studio.scene.node_by_id_mut(*id) {
                                        node.locked = locked;
                                    }
                                }
                                t.mark_discrete();
                            }
                        }
                    }
                    t
                },
            ));

            if !tf_ids.is_empty() {
                track.merge(section_bar(
                    ui,
                    "prop_sec_multi_tf",
                    "Transform",
                    true,
                    |ui| {
                        let mut t = EditTrack::default();
                        let count = tf_ids.len() as f32;
                        let mut avg_pos = [0.0_f32; 3];
                        let mut avg_rot = [0.0_f32; 3];
                        let mut avg_scale = [0.0_f32; 3];
                        for id in &tf_ids {
                            if let Some(n) = studio.scene.node_by_id(*id) {
                                for i in 0..3 {
                                    avg_pos[i] += n.transform.position[i];
                                    avg_rot[i] += n.transform.rotation_deg[i];
                                    avg_scale[i] += n.transform.scale[i];
                                }
                            }
                        }
                        for i in 0..3 {
                            avg_pos[i] /= count;
                            avg_rot[i] /= count;
                            avg_scale[i] /= count;
                        }

                        if matches_filter(&filter, "Position") {
                            let mut pos = avg_pos;
                            let res = kv_vec3_row(ui, split_x, "Position", &mut pos, 0.05);
                            if res.changed {
                                let delta = [
                                    pos[0] - avg_pos[0],
                                    pos[1] - avg_pos[1],
                                    pos[2] - avg_pos[2],
                                ];
                                for id in &tf_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        for i in 0..3 {
                                            n.transform.position[i] += delta[i];
                                        }
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Rotation") {
                            let mut rot = avg_rot;
                            let res = kv_vec3_row(ui, split_x, "Rotation", &mut rot, 1.0);
                            if res.changed {
                                let delta = [
                                    rot[0] - avg_rot[0],
                                    rot[1] - avg_rot[1],
                                    rot[2] - avg_rot[2],
                                ];
                                for id in &tf_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        for i in 0..3 {
                                            n.transform.rotation_deg[i] += delta[i];
                                        }
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Scale") {
                            let mut scale = avg_scale;
                            let res = kv_vec3_row(ui, split_x, "Scale", &mut scale, 0.05);
                            if res.changed {
                                let delta = [
                                    scale[0] - avg_scale[0],
                                    scale[1] - avg_scale[1],
                                    scale[2] - avg_scale[2],
                                ];
                                for id in &tf_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        for i in 0..3 {
                                            n.transform.scale[i] += delta[i];
                                            sanitize_scale_component(&mut n.transform.scale[i]);
                                        }
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        t
                    },
                ));
            }

            if !mesh_ids.is_empty() {
                track.merge(section_bar(
                    ui,
                    "prop_sec_multi_mat",
                    "Material",
                    true,
                    |ui| {
                        let mut t = EditTrack::default();
                        let first_mat = studio
                            .scene
                            .node_by_id(mesh_ids[0])
                            .map(|n| n.material.clone())
                            .unwrap_or_default();

                        if matches_filter(&filter, "Color") || matches_filter(&filter, "Albedo") {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (0..3).any(|c| {
                                        (n.material.base_color[c] - first_mat.base_color[c]).abs()
                                            > 1e-4
                                    })
                                })
                            });
                            let label = if mixed { "Color —" } else { "Color" };
                            let mut col = first_mat.base_color;
                            let res = kv_inline_color_row(ui, split_x, label, &mut col);
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.base_color = col;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Metallic") {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (n.material.metallic - first_mat.metallic).abs() > 1e-4
                                })
                            });
                            let label = if mixed { "Metallic —" } else { "Metallic" };
                            let mut val = first_mat.metallic;
                            let res = kv_drag_row(
                                ui,
                                split_x,
                                label,
                                &mut val,
                                0.0..=1.0,
                                0.01,
                                2,
                                "",
                            );
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.metallic = val;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Roughness") {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (n.material.roughness - first_mat.roughness).abs() > 1e-4
                                })
                            });
                            let label = if mixed { "Roughness —" } else { "Roughness" };
                            let mut val = first_mat.roughness;
                            let res = kv_drag_row(
                                ui,
                                split_x,
                                label,
                                &mut val,
                                0.04..=1.0,
                                0.01,
                                2,
                                "",
                            );
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.roughness = val;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Emission Color")
                            || matches_filter(&filter, "Emissive")
                        {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (0..3).any(|c| {
                                        (n.material.emission_color[c]
                                            - first_mat.emission_color[c])
                                            .abs()
                                            > 1e-4
                                    })
                                })
                            });
                            let label = if mixed {
                                "Emission Color —"
                            } else {
                                "Emission Color"
                            };
                            let mut ecol = first_mat.emission_color;
                            let res = kv_inline_color_row(ui, split_x, label, &mut ecol);
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.emission_color = ecol;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Emission Strength")
                            || matches_filter(&filter, "Emissive")
                        {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (n.material.emission_strength - first_mat.emission_strength)
                                        .abs()
                                        > 1e-4
                                })
                            });
                            let label = if mixed {
                                "Emission Strength —"
                            } else {
                                "Emission Strength"
                            };
                            let mut estr = first_mat.emission_strength;
                            let res = fx_slider(ui, split_x, label, &mut estr, 0.0..=10.0);
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.emission_strength = estr;
                                        n.material.emissive = estr;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Albedo Map")
                            || matches_filter(&filter, "Texture")
                        {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    n.material.albedo_texture != first_mat.albedo_texture
                                })
                            });
                            let label = if mixed { "Albedo Map —" } else { "Albedo Map" };
                            let mut slot = first_mat.albedo_texture.clone();
                            let res = kv_asset_slot_row(
                                ui,
                                split_x,
                                label,
                                "multi_tex_albedo",
                                &mut slot,
                                available_textures,
                                "No textures",
                                "Clear texture",
                            );
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.albedo_texture = slot.clone();
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Emission Map")
                            || matches_filter(&filter, "Texture")
                        {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    n.material.emission_texture != first_mat.emission_texture
                                })
                            });
                            let label = if mixed {
                                "Emission Map —"
                            } else {
                                "Emission Map"
                            };
                            let mut slot = first_mat.emission_texture.clone();
                            let res = kv_asset_slot_row(
                                ui,
                                split_x,
                                label,
                                "multi_tex_emission",
                                &mut slot,
                                available_textures,
                                "No textures",
                                "Clear texture",
                            );
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.emission_texture = slot.clone();
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Normal Map")
                            || matches_filter(&filter, "Texture")
                        {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    n.material.normal_texture != first_mat.normal_texture
                                })
                            });
                            let label = if mixed { "Normal Map —" } else { "Normal Map" };
                            let mut slot = first_mat.normal_texture.clone();
                            let res = kv_asset_slot_row(
                                ui,
                                split_x,
                                label,
                                "multi_tex_normal",
                                &mut slot,
                                available_textures,
                                "No textures",
                                "Clear texture",
                            );
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.normal_texture = slot.clone();
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "ORM Map") || matches_filter(&filter, "Texture")
                        {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    n.material.orm_texture != first_mat.orm_texture
                                })
                            });
                            let label = if mixed { "ORM Map —" } else { "ORM Map" };
                            let mut slot = first_mat.orm_texture.clone();
                            let res = kv_asset_slot_row(
                                ui,
                                split_x,
                                label,
                                "multi_tex_orm",
                                &mut slot,
                                available_textures,
                                "No textures",
                                "Clear texture",
                            );
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.material.orm_texture = slot.clone();
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        t
                    },
                ));

                track.merge(section_bar(
                    ui,
                    "prop_sec_multi_phys",
                    "Physics / Collider",
                    true,
                    |ui| {
                        let mut t = EditTrack::default();
                        let first_phys = studio
                            .scene
                            .node_by_id(mesh_ids[0])
                            .map(|n| (n.physics.clone(), n.collider.friction))
                            .unwrap_or_default();
                        if matches_filter(&filter, "RigidBody") || matches_filter(&filter, "Physics")
                        {
                            let all_rb = mesh_ids.iter().all(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.physics.enabled)
                            });
                            let any_rb = mesh_ids.iter().any(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.physics.enabled)
                            });
                            let mut rb_enabled = all_rb;
                            if kv_checkbox_row_mixed(
                                ui,
                                split_x,
                                "RigidBody",
                                &mut rb_enabled,
                                any_rb && !all_rb,
                            ) {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.physics.enabled = rb_enabled;
                                    }
                                }
                                t.mark_discrete();
                            }
                        }
                        if matches_filter(&filter, "Body Type")
                            || matches_filter(&filter, "Static")
                            || matches_filter(&filter, "Dynamic")
                            || matches_filter(&filter, "Kinematic")
                        {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.physics.body_type != first_phys.0.body_type)
                            });
                            let selected_label = if mixed {
                                "Mixed"
                            } else {
                                first_phys.0.body_type.label()
                            };
                            let mut chosen: Option<BodyType3D> = None;
                            kv_row(ui, split_x, "Body Type", |ui| {
                                ComboBox::from_id_salt("multi_phys_body_type")
                                    .selected_text(selected_label)
                                    .width(ui.available_width().max(48.0))
                                    .show_ui(ui, |ui| {
                                        for bt in BodyType3D::ALL {
                                            let is_sel = !mixed && first_phys.0.body_type == bt;
                                            if ui.selectable_label(is_sel, bt.label()).clicked() {
                                                chosen = Some(bt);
                                            }
                                        }
                                    });
                            });
                            if let Some(bt) = chosen {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.physics.body_type = bt;
                                        n.physics.is_static = bt == BodyType3D::Static;
                                    }
                                }
                                t.mark_discrete();
                            }
                        }
                        if matches_filter(&filter, "Mass") {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| (n.physics.mass - first_phys.0.mass).abs() > 1e-4)
                            });
                            let label = if mixed { "Mass —" } else { "Mass" };
                            let mut val = first_phys.0.mass;
                            let res = kv_drag_row(ui, split_x, label, &mut val, 0.05..=500.0, 0.1, 2, "");
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.physics.mass = val;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Gravity Scale") {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (n.physics.gravity_scale - first_phys.0.gravity_scale).abs() > 1e-4
                                })
                            });
                            let label = if mixed { "Gravity —" } else { "Gravity Scale" };
                            let mut val = first_phys.0.gravity_scale;
                            let res = kv_drag_row(ui, split_x, label, &mut val, -5.0..=5.0, 0.05, 2, "");
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.physics.gravity_scale = val;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Restitution") {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (n.physics.restitution - first_phys.0.restitution).abs() > 1e-4
                                })
                            });
                            let label = if mixed { "Restitution —" } else { "Restitution" };
                            let mut val = first_phys.0.restitution;
                            let res = kv_drag_row(ui, split_x, label, &mut val, 0.0..=1.0, 0.01, 2, "");
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.physics.restitution = val;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Friction") {
                            let mixed = mesh_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (n.collider.friction - first_phys.1).abs() > 1e-4
                                })
                            });
                            let label = if mixed { "Friction —" } else { "Friction" };
                            let mut val = first_phys.1;
                            let res = kv_drag_row(ui, split_x, label, &mut val, 0.0..=2.0, 0.02, 2, "");
                            if res.changed {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.collider.friction = val;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Collider") {
                            let all_col = mesh_ids.iter().all(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.collider.enabled)
                            });
                            let any_col = mesh_ids.iter().any(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.collider.enabled)
                            });
                            let mut col_enabled = all_col;
                            if kv_checkbox_row_mixed(
                                ui,
                                split_x,
                                "Collider",
                                &mut col_enabled,
                                any_col && !all_col,
                            ) {
                                for id in &mesh_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.collider.enabled = col_enabled;
                                    }
                                }
                                t.mark_discrete();
                            }
                        }
                        t
                    },
                ));
            }

            if !light_ids.is_empty() {
                track.merge(section_bar(
                    ui,
                    "prop_sec_multi_light",
                    "Light",
                    true,
                    |ui| {
                        let mut t = EditTrack::default();
                        let first_light = studio
                            .scene
                            .node_by_id(light_ids[0])
                            .map(|n| n.light.clone())
                            .unwrap_or_default();
                        if matches_filter(&filter, "Enabled") {
                            let all_en = light_ids.iter().all(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.light.enabled)
                            });
                            let any_en = light_ids.iter().any(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.light.enabled)
                            });
                            let mut en = all_en;
                            if kv_checkbox_row_mixed(
                                ui,
                                split_x,
                                "Enabled",
                                &mut en,
                                any_en && !all_en,
                            ) {
                                for id in &light_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.light.enabled = en;
                                    }
                                }
                                t.mark_discrete();
                            }
                        }
                        if matches_filter(&filter, "Intensity") {
                            let mixed = light_ids.iter().any(|id| {
                                studio.scene.node_by_id(*id).is_some_and(|n| {
                                    (n.light.intensity - first_light.intensity).abs() > 1e-4
                                })
                            });
                            let label = if mixed { "Intensity —" } else { "Intensity" };
                            let mut val = first_light.intensity;
                            let res = kv_drag_row(ui, split_x, label, &mut val, 0.0..=32.0, 0.05, 2, "");
                            if res.changed {
                                for id in &light_ids {
                                    if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                        n.light.intensity = val;
                                    }
                                }
                            }
                            t.merge(res);
                        }
                        if matches_filter(&filter, "Range") {
                            let ranged: Vec<u32> = light_ids
                                .iter()
                                .copied()
                                .filter(|id| {
                                    studio
                                        .scene
                                        .node_by_id(*id)
                                        .is_some_and(|n| !n.kind.is_directional_light())
                                })
                                .collect();
                            if !ranged.is_empty() {
                                let base_r = studio
                                    .scene
                                    .node_by_id(ranged[0])
                                    .map(|n| n.light.range)
                                    .unwrap_or(12.0);
                                let mixed = ranged.iter().any(|id| {
                                    studio
                                        .scene
                                        .node_by_id(*id)
                                        .is_some_and(|n| (n.light.range - base_r).abs() > 1e-4)
                                });
                                let label = if mixed { "Range —" } else { "Range" };
                                let mut val = base_r;
                                let res = kv_drag_row(ui, split_x, label, &mut val, 0.5..=200.0, 0.2, 1, "");
                                if res.changed {
                                    for id in &ranged {
                                        if let Some(n) = studio.scene.node_by_id_mut(*id) {
                                            n.light.range = val;
                                        }
                                    }
                                }
                                t.merge(res);
                            }
                        }
                        t
                    },
                ));
            }
        });

    if track.record_undo {
        if let Some(snap) = pre_edit_snapshot {
            studio.undo_stack.push(snap);
        }
    }
    if track.changed {
        studio.dirty = true;
        studio.bump_scene_revision();
    }
}

fn short_texture_label(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn kv_inline_color_row(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    rgb: &mut [f32; 3],
) -> EditTrack {
    let mut track = EditTrack::default();
    kv_row(ui, split_x, key, |ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let resp = ui.color_edit_button_rgb(rgb);
        track.inline_color(ui, resp);
        let col = rgb_to_color32(*rgb);
        ui.add(
            Label::new(
                RichText::new(format!("{}, {}, {}", col.r(), col.g(), col.b()))
                    .size(9.5)
                    .color(Palette::TEXT_SECONDARY),
            )
            .truncate()
            .selectable(false),
        );
    });
    track
}

#[allow(clippy::too_many_arguments)]
fn kv_asset_slot_row(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    id_salt: impl std::hash::Hash,
    slot: &mut Option<String>,
    available_assets: &[String],
    empty_label: &str,
    clear_tooltip: &str,
) -> EditTrack {
    let mut track = EditTrack::default();
    kv_row(ui, split_x, key, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let has_val = slot.is_some();
        let clear_w = if has_val { 18.0 } else { 0.0 };
        let combo_w = (ui.available_width() - clear_w - 2.0).max(40.0);
        let selected_label = slot.as_deref().map(short_texture_label).unwrap_or("None");
        ComboBox::from_id_salt(id_salt)
            .width(combo_w)
            .truncate()
            .selected_text(selected_label)
            .show_ui(ui, |ui| {
                if ui.selectable_label(slot.is_none(), "None").clicked() && slot.is_some() {
                    *slot = None;
                    track.mark_discrete();
                }
                for asset in available_assets {
                    let is_cur = slot.as_deref() == Some(asset.as_str());
                    if ui
                        .selectable_label(is_cur, short_texture_label(asset))
                        .clicked()
                        && !is_cur
                    {
                        *slot = Some(asset.clone());
                        track.mark_discrete();
                    }
                }
                if available_assets.is_empty() {
                    ui.label(
                        RichText::new(empty_label)
                            .size(9.5)
                            .color(Palette::TEXT_MUTED),
                    );
                }
            });
        if has_val
            && ui
                .add_sized(
                    vec2(16.0, 18.0),
                    Button::new(
                        RichText::new(icons::X)
                            .size(10.0)
                            .color(Palette::TEXT_MUTED),
                    )
                    .frame(false),
                )
                .on_hover_text(clear_tooltip)
                .clicked()
        {
            *slot = None;
            track.mark_discrete();
        }
    });
    track
}

#[cfg(test)]
mod properties_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_studio(tag: &str) -> (BbeStudioUi, std::path::PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("bbe_prop_test_{tag}_{nanos}"));
        let _ = std::fs::create_dir_all(&dir);
        let studio = BbeStudioUi::new(dir.clone());
        (studio, dir)
    }

    #[test]
    fn multi_select_properties_renders_safely_with_mixed_and_stale_ids() {
        let (mut studio, dir) = test_studio("multi_render");
        let env_id = studio.scene.environment_id().expect("env");
        let c1 = studio.scene.add_node(NodeKind::Cube, Some(env_id));
        let c2 = studio.scene.add_node(NodeKind::Sphere, Some(env_id));
        let l1 = studio.scene.add_node(NodeKind::PointLight, Some(env_id));
        studio.scene.selected_ids = vec![c1, c2, l1, 999_999];
        studio.selected_node_id = Some(c1);

        let textures = vec![
            "textures/brick_albedo.png".to_string(),
            "textures/brick_emit.png".to_string(),
        ];
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 700.0)));
        let out = ctx.run(raw, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 640.0));
                render_properties_card_with_assets(&mut studio, ui, rect, &textures);
            });
        });

        let mut texts = Vec::new();
        for clipped in &out.shapes {
            fn walk(shape: &egui::Shape, acc: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(t) => acc.push(t.galley.job.text.clone()),
                    egui::Shape::Vec(v) => {
                        for s in v {
                            walk(s, acc);
                        }
                    }
                    _ => {}
                }
            }
            walk(&clipped.shape, &mut texts);
        }
        assert!(texts.iter().any(|t| t == "3 Nodes Selected"));
        assert!(texts.iter().any(|t| t == "Clear"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_select_material_texture_and_emission_controls_render() {
        let (mut studio, dir) = test_studio("single_tex");
        let env_id = studio.scene.environment_id().expect("env");
        let c1 = studio.scene.add_node(NodeKind::Cube, Some(env_id));
        if let Some(n) = studio.scene.node_by_id_mut(c1) {
            n.material.albedo_texture = Some("textures/wood.png".to_string());
            n.material.emission_color = [1.0, 0.6, 0.2];
            n.material.emission_strength = 3.0;
        }
        studio.selected_node_id = Some(c1);

        let textures = vec![
            "textures/wood.png".to_string(),
            "textures/glow.png".to_string(),
        ];
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 700.0)));
        let _ = ctx.run(raw, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 640.0));
                render_properties_card_with_assets(&mut studio, ui, rect, &textures);
            });
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parity_pass_sections_render_cleanly_for_all_upgraded_node_kinds() {
        let (mut studio, dir) = test_studio("parity_sections");
        let env_id = studio.scene.environment_id().expect("env");
        let decal_id = studio.scene.add_node(NodeKind::Decal, Some(env_id));
        let probe_id = studio.scene.add_node(NodeKind::ReflectionProbe, Some(env_id));
        let cam_id = studio.scene.add_node(NodeKind::Camera, Some(env_id));
        let aud_id = studio.scene.add_node(NodeKind::AudioSource, Some(env_id));
        let vfx_id = studio.scene.add_node(NodeKind::ParticleEmitter, Some(env_id));
        let cube_id = studio.scene.add_node(NodeKind::Cube, Some(env_id));
        if let Some(cam) = studio.scene.node_by_id_mut(cam_id) {
            cam.camera.orthographic = true;
        }

        let textures = vec!["textures/decal.png".to_string()];
        let audio = vec!["audio/hit.wav".to_string()];
        let ctx = egui::Context::default();
        for node_id in [decal_id, probe_id, cam_id, aud_id, vfx_id, cube_id] {
            studio.selected_node_id = Some(node_id);
            studio.scene.selected_ids = vec![node_id];
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 900.0)));
            let _ = ctx.run(raw, |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 860.0));
                    render_properties_card_with_all_assets(
                        &mut studio,
                        ui,
                        rect,
                        &textures,
                        &[],
                        &audio,
                    );
                });
            });
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn environment_inspector_renders_sdfgi_disabled_and_enabled_cleanly() {
        let (mut studio, dir) = test_studio("sdfgi_env");
        let env_id = studio.scene.environment_id().expect("env");
        studio.selected_node_id = Some(env_id);
        studio.scene.selected_ids = vec![env_id];

        let collect_texts = |out: &egui::FullOutput| -> Vec<String> {
            let mut texts = Vec::new();
            for clipped in &out.shapes {
                fn walk(shape: &egui::Shape, acc: &mut Vec<String>) {
                    match shape {
                        egui::Shape::Text(t) => acc.push(t.galley.job.text.clone()),
                        egui::Shape::Vec(v) => {
                            for s in v {
                                walk(s, acc);
                            }
                        }
                        _ => {}
                    }
                }
                walk(&clipped.shape, &mut texts);
            }
            texts
        };

        studio.scene.environment.sdfgi.enabled = false;
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 1200.0)));
        let out_off = ctx.run(raw.clone(), |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 1160.0));
                render_properties_card_with_all_assets(&mut studio, ui, rect, &[], &[], &[]);
            });
        });
        let texts_off = collect_texts(&out_off);
        assert!(texts_off.iter().any(|t| t.contains("Global Illumination (GI)")));
        assert!(texts_off.iter().any(|t| t == "Enable GI"));
        assert!(texts_off.iter().any(|t| t.contains("Volumetric Fog")));
        assert!(texts_off.iter().any(|t| t == "Enable Volumetric"));
        assert!(!texts_off.iter().any(|t| t == "Preset"));

        studio.scene.environment.sdfgi.enabled = true;
        studio.scene.environment.sdfgi.apply_preset(4);
        let out_on = ctx.run(raw, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 1600.0));
                render_properties_card_with_all_assets(&mut studio, ui, rect, &[], &[], &[]);
            });
        });
        let texts_on = collect_texts(&out_on);
        assert!(texts_on.iter().any(|t| t == "Preset"));
        assert!(texts_on.iter().any(|t| t == "High"));
        assert!(texts_on.iter().any(|t| t == "Est. VRAM"));
        assert!(texts_on.iter().any(|t| t == "466 KB"));
        assert!(texts_on.iter().any(|t| t == "Bounce Intensity"));
        assert!(texts_on.iter().any(|t| t == "Contact AO"));
        assert!(texts_on.iter().any(|t| t == "Bounces"));
        assert!(texts_on.iter().any(|t| t == "Rays Per Probe"));
        assert!(texts_on.iter().any(|t| t == "Voxel Grid"));
        assert!(texts_on.iter().any(|t| t == "Probe Density"));
        assert!(texts_on.iter().any(|t| t == "Glossy GI"));
        assert!(texts_on.iter().any(|t| t == "Glossy Cutoff"));
        assert!(texts_on.iter().any(|t| t == "Glossy Steps"));
        assert!(texts_on.iter().any(|t| t == "Sky Bounce"));
        assert!(texts_on.iter().any(|t| t == "Emissive Boost"));
        assert!(texts_on.iter().any(|t| t == "Normal Bias"));
        assert!(texts_on.iter().any(|t| t == "View Bias"));
        assert!(texts_on.iter().any(|t| t == "Bleed Reduction"));
        assert!(texts_on.iter().any(|t| t == "Probe Relocation"));
        assert!(texts_on.iter().any(|t| t == "Volume Extent"));
        assert!(texts_on.iter().any(|t| t == "Update Delay"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn default_overlay_material() -> MaterialProps {
    let mut mat = MaterialProps::default();
    mat.alpha_mode = 2;
    mat.opacity = 0.35;
    mat.shading_mode = ShadingMode::Unshaded;
    mat.emission_strength = 0.4;
    mat.emission_color = [1.0, 1.0, 1.0];
    mat
}

fn kv_axis_toggle_row(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    id_salt: impl std::hash::Hash,
    axes: &mut [bool; 3],
) -> EditTrack {
    let mut track = EditTrack::default();
    ui.push_id(id_salt, |ui| {
        kv_row(ui, split_x, key, |ui| {
            let gap = 4.0_f32;
            let pill_w = ((ui.available_width() - gap * 2.0) / 3.0).clamp(24.0, 44.0);
            ui.spacing_mut().item_spacing.x = gap;
            let specs = [
                ("X", Palette::AXIS_X),
                ("Y", Palette::AXIS_Y),
                ("Z", Palette::AXIS_Z),
            ];
            for (idx, (label, accent)) in specs.into_iter().enumerate() {
                let active = axes[idx];
                let fill = if active { accent } else { Palette::BG_SURFACE };
                let fg = if active {
                    Palette::BG_DEEP
                } else {
                    Palette::TEXT_MUTED
                };
                let stroke = if active {
                    Stroke::NONE
                } else {
                    Stroke::new(1.0_f32, Palette::BORDER)
                };
                if ui
                    .add_sized(
                        vec2(pill_w, 17.0),
                        Button::new(RichText::new(label).size(9.5).strong().color(fg))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(4)),
                    )
                    .clicked()
                {
                    axes[idx] = !axes[idx];
                    track.mark_discrete();
                }
            }
        });
    });
    track
}

fn render_layer_mask_grid(
    ui: &mut egui::Ui,
    split_x: f32,
    key: &str,
    id_salt: impl std::hash::Hash,
    mask: &mut u32,
) -> EditTrack {
    let mut t = EditTrack::default();
    ui.push_id(id_salt, |ui| {
        let right_rect = alloc_inspector_row(ui, split_x, 42.0, key);
        let inner = right_rect.shrink2(vec2(0.0, 2.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::LEFT)),
            |ui| {
                ui.shrink_clip_rect(inner);
                apply_input_visuals(ui);
                let avail_w = ui.available_width().max(118.0);
                let cell_w = ((avail_w - 9.0 * 2.0) / 10.0).clamp(11.0, 18.0);
                let cell_h = 16.0;
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                ui.spacing_mut().button_padding = vec2(0.0, 0.0);
                ui.spacing_mut().interact_size = vec2(cell_w, cell_h);
                for row in 0..2u32 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for col in 0..10u32 {
                            let bit_idx = row * 10 + col;
                            let bit = 1u32 << bit_idx;
                            let active = (*mask & bit) != 0;
                            let fill = if active {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::BG_SURFACE
                            };
                            let fg = if active {
                                Palette::BG_DEEP
                            } else {
                                Palette::TEXT_MUTED
                            };
                            let resp = ui.add_sized(
                                vec2(cell_w, cell_h),
                                Button::new(
                                    RichText::new(format!("{}", bit_idx + 1))
                                        .size(8.0)
                                        .color(fg),
                                )
                                .fill(fill)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(3)),
                            );
                            if resp.clicked() {
                                *mask ^= bit;
                                t.mark_discrete();
                            }
                        }
                    });
                }
            },
        );
    });
    t
}

fn render_inline_material_editor(
    ui: &mut egui::Ui,
    split_x: f32,
    id_prefix: &str,
    sel_id: u32,
    mat: &mut MaterialProps,
    available_textures: &[String],
) -> EditTrack {
    let mut t = EditTrack::default();
    t.merge(kv_inline_color_row(ui, split_x, "Base Color", &mut mat.base_color));
    t.merge(kv_drag_row(
        ui,
        split_x,
        "Roughness",
        &mut mat.roughness,
        0.04..=1.0,
        0.01,
        2,
        "",
    ));
    t.merge(kv_drag_row(
        ui,
        split_x,
        "Metallic",
        &mut mat.metallic,
        0.0..=1.0,
        0.01,
        2,
        "",
    ));
    t.merge(kv_inline_color_row(
        ui,
        split_x,
        "Emission Color",
        &mut mat.emission_color,
    ));
    let estr = fx_slider(
        ui,
        split_x,
        "Emission Strength",
        &mut mat.emission_strength,
        0.0..=10.0,
    );
    if estr.changed {
        mat.emissive = mat.emission_strength;
        if mat.emission_strength > 0.0 && mat.emission_color == [0.0, 0.0, 0.0] {
            mat.emission_color = [1.0, 1.0, 1.0];
        }
    }
    t.merge(estr);
    t.merge(kv_drag_row(
        ui,
        split_x,
        "Opacity",
        &mut mat.opacity,
        0.0..=1.0,
        0.01,
        2,
        "",
    ));
    kv_row(ui, split_x, "Alpha Mode", |ui| {
        let alpha_label = match mat.alpha_mode {
            1 => "Mask",
            2 => "Blend",
            _ => "Opaque",
        };
        ComboBox::from_id_salt((id_prefix, "alpha_mode", sel_id))
            .selected_text(alpha_label)
            .width(ui.available_width().max(48.0))
            .show_ui(ui, |ui| {
                for (mode, lbl) in [(0u8, "Opaque"), (1u8, "Mask"), (2u8, "Blend")] {
                    if ui.selectable_value(&mut mat.alpha_mode, mode, lbl).changed() {
                        t.mark_discrete();
                    }
                }
            });
    });
    if mat.alpha_mode == 1 {
        t.merge(kv_drag_row(
            ui,
            split_x,
            "Alpha Cutoff",
            &mut mat.alpha_cutoff,
            0.0..=1.0,
            0.01,
            2,
            "",
        ));
    }
    kv_row(ui, split_x, "Shading Mode", |ui| {
        ComboBox::from_id_salt((id_prefix, "shading_mode", sel_id))
            .selected_text(mat.shading_mode.label())
            .width(ui.available_width().max(48.0))
            .show_ui(ui, |ui| {
                for sm in ShadingMode::ALL {
                    if ui
                        .selectable_value(&mut mat.shading_mode, sm, sm.label())
                        .changed()
                    {
                        t.mark_discrete();
                    }
                }
            });
    });
    kv_row(ui, split_x, "Cull Mode", |ui| {
        ComboBox::from_id_salt((id_prefix, "cull_mode", sel_id))
            .selected_text(mat.cull_mode.label())
            .width(ui.available_width().max(48.0))
            .show_ui(ui, |ui| {
                for cm in CullMode::ALL {
                    if ui
                        .selectable_value(&mut mat.cull_mode, cm, cm.label())
                        .changed()
                    {
                        mat.double_sided = mat.cull_mode == CullMode::Disabled;
                        t.mark_discrete();
                    }
                }
            });
    });
    t.merge(kv_drag_row(
        ui,
        split_x,
        "Specular",
        &mut mat.specular,
        0.0..=1.0,
        0.01,
        2,
        "",
    ));
    t.merge(kv_asset_slot_row(
        ui,
        split_x,
        "Albedo Map",
        (id_prefix, "albedo", sel_id),
        &mut mat.albedo_texture,
        available_textures,
        "No textures",
        "Clear texture",
    ));
    t.merge(kv_asset_slot_row(
        ui,
        split_x,
        "Emission Map",
        (id_prefix, "emission", sel_id),
        &mut mat.emission_texture,
        available_textures,
        "No textures",
        "Clear texture",
    ));
    t.merge(kv_asset_slot_row(
        ui,
        split_x,
        "Normal Map",
        (id_prefix, "normal", sel_id),
        &mut mat.normal_texture,
        available_textures,
        "No textures",
        "Clear texture",
    ));
    t.merge(kv_drag_row(
        ui,
        split_x,
        "Normal Scale",
        &mut mat.normal_scale,
        0.0..=4.0,
        0.05,
        2,
        "",
    ));
    t.merge(kv_asset_slot_row(
        ui,
        split_x,
        "ORM Map",
        (id_prefix, "orm", sel_id),
        &mut mat.orm_texture,
        available_textures,
        "No textures",
        "Clear texture",
    ));
    t.merge(kv_asset_slot_row(
        ui,
        split_x,
        "AO Map",
        (id_prefix, "ao", sel_id),
        &mut mat.ao_map,
        available_textures,
        "No textures",
        "Clear texture",
    ));
    t.merge(fx_slider(
        ui,
        split_x,
        "AO Strength",
        &mut mat.ao_strength,
        0.0..=1.0,
    ));
    t.merge(kv_asset_slot_row(
        ui,
        split_x,
        "Metallic Map",
        (id_prefix, "metallic", sel_id),
        &mut mat.metallic_map,
        available_textures,
        "No textures",
        "Clear texture",
    ));
    t.merge(kv_asset_slot_row(
        ui,
        split_x,
        "Roughness Map",
        (id_prefix, "roughness", sel_id),
        &mut mat.roughness_map,
        available_textures,
        "No textures",
        "Clear texture",
    ));
    t.merge(kv_vec2_row(
        ui,
        split_x,
        "UV Scale",
        &mut mat.uv_scale,
        0.05,
    ));
    t.merge(kv_vec2_row(
        ui,
        split_x,
        "UV Offset",
        &mut mat.uv_offset,
        0.02,
    ));
    if kv_checkbox_row(
        ui,
        split_x,
        "Vertex Color As Albedo",
        &mut mat.vertex_color_use_as_albedo,
    ) {
        t.mark_discrete();
    }
    t
}

#[cfg(test)]
mod tests {
    use super::sanitize_scale_component;

    #[test]
    fn scale_sanitize_allows_small_and_negative_prevents_zero() {
        let mut small = 0.004_f32;
        sanitize_scale_component(&mut small);
        assert!((small - 0.004).abs() < 1e-6);

        let mut neg = -1.5_f32;
        sanitize_scale_component(&mut neg);
        assert!((neg - (-1.5)).abs() < 1e-6);

        let mut neg_small = -0.0005_f32;
        sanitize_scale_component(&mut neg_small);
        assert!((neg_small - (-0.0005)).abs() < 1e-7);

        let mut zero = 0.0_f32;
        sanitize_scale_component(&mut zero);
        assert!((zero - 1e-4).abs() < 1e-7);

        let mut tiny_neg = -1e-6_f32;
        sanitize_scale_component(&mut tiny_neg);
        assert!((tiny_neg - (-1e-4)).abs() < 1e-7);

        let mut nan = f32::NAN;
        sanitize_scale_component(&mut nan);
        assert!((nan - 1.0).abs() < 1e-6);
    }
}
