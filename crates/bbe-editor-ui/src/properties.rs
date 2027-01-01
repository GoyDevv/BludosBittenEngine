use crate::color_picker::{ColorTarget, rgb_to_color32};
use crate::icons;
use crate::model::{
    AnimationClipEntry, AreaLightShape, BodyType3D, CharacterColliderShape, ColliderShapeKind, CsgOperation, CullMode, Joint3DKind,
    MaterialProps, NodeKind, OccluderShapeKind, PostProcessSettings, ShadingMode, TextureChannel,
    TextureFilterMode, TextureWrapMode,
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
    active: bool,
}

impl EditTrack {
    fn merge(&mut self, other: Self) {
        self.changed |= other.changed;
        self.record_undo |= other.record_undo;
        self.active |= other.active;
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
        if resp.dragged() || resp.has_focus() || resp.changed() {
            self.active = true;
        }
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
                let single_sel_id = if studio.scene.selected_ids.len() <= 1 {
                    studio
                        .selected_node_id
                        .filter(|id| studio.scene.node_by_id(*id).is_some())
                } else {
                    None
                };
                let can_add_component = single_sel_id
                    .and_then(|id| studio.scene.node_by_id(id))
                    .is_some_and(|n| !matches!(n.kind, NodeKind::Environment | NodeKind::Script));
                let mut toggle_comp: Option<&'static str> = None;

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let plus_reserve = if can_add_component { 28.0 } else { 0.0 };
                    let filter_w = (ui.available_width() - plus_reserve).max(60.0);
                    Frame::new()
                        .fill(Palette::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(7, 3))
                        .show(ui, |ui| {
                            ui.set_width((filter_w - 16.0).max(40.0));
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
                                        .desired_width((ui.available_width() - reserve).max(36.0)),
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

                    if can_add_component {
                        let popup_id = ui.make_persistent_id("bbe_add_component_popup");
                        let btn_resp = ui
                            .add_sized(
                                vec2(22.0, 22.0),
                                Button::new(
                                    RichText::new(icons::PLUS)
                                        .size(12.0)
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                                .corner_radius(CornerRadius::same(5)),
                            )
                            .on_hover_text("Add Component");
                        if btn_resp.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(popup_id));
                        }
                        if let Some(sid) = single_sel_id {
                            let (has_anim, is_anim_node, has_cb, is_cb_node, has_col, has_phys, has_audio_l) = studio
                                .scene
                                .node_by_id(sid)
                                .map(|n| {
                                    (
                                        n.has_animation_player || n.kind == NodeKind::AnimationPlayer,
                                        n.kind == NodeKind::AnimationPlayer,
                                        n.is_character_body(),
                                        n.kind == NodeKind::CharacterBody3D,
                                        n.collider.enabled && n.collider.shape != ColliderShapeKind::None,
                                        n.physics.enabled,
                                        n.audio_listener.active,
                                    )
                                })
                                .unwrap_or((false, false, false, false, false, false, false));
                            egui::popup_below_widget(
                                ui,
                                popup_id,
                                &btn_resp,
                                PopupCloseBehavior::CloseOnClick,
                                |ui| {
                                    ui.set_min_width(168.0);
                                    ui.label(
                                        RichText::new("Components")
                                            .size(9.5)
                                            .strong()
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    ui.add_space(2.0);
                                    let anim_lbl = if has_anim {
                                        format!("{}  Animation Player", icons::CHECK)
                                    } else {
                                        format!("{}  Animation Player", icons::CLAPPERBOARD)
                                    };
                                    if ui
                                        .add_enabled(
                                            !is_anim_node,
                                            Button::new(
                                                RichText::new(anim_lbl)
                                                    .size(10.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        toggle_comp = Some("animation_player");
                                    }
                                    let cb_lbl = if has_cb {
                                        format!("{}  Character Body 3D", icons::CHECK)
                                    } else {
                                        format!("{}  Character Body 3D", icons::USER)
                                    };
                                    if ui
                                        .add_enabled(
                                            !is_cb_node,
                                            Button::new(
                                                RichText::new(cb_lbl)
                                                    .size(10.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        toggle_comp = Some("character_body");
                                    }
                                    let col_lbl = if has_cb {
                                        format!("{}  Collider (CharacterBody)", icons::BOX)
                                    } else if has_col {
                                        format!("{}  Collider", icons::CHECK)
                                    } else {
                                        format!("{}  Collider", icons::BOX)
                                    };
                                    if ui
                                        .add_enabled(
                                            !has_cb,
                                            Button::new(
                                                RichText::new(col_lbl)
                                                    .size(10.5)
                                                    .color(if has_cb {
                                                        Palette::TEXT_MUTED
                                                    } else {
                                                        Palette::TEXT_PRIMARY
                                                    }),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        toggle_comp = Some("collider");
                                    }
                                    let phys_lbl = if has_cb {
                                        format!("{}  Physics Body (CharacterBody)", icons::ACTIVITY)
                                    } else if has_phys {
                                        format!("{}  Physics Body", icons::CHECK)
                                    } else {
                                        format!("{}  Physics Body", icons::ACTIVITY)
                                    };
                                    if ui
                                        .add_enabled(
                                            !has_cb,
                                            Button::new(
                                                RichText::new(phys_lbl)
                                                    .size(10.5)
                                                    .color(if has_cb {
                                                        Palette::TEXT_MUTED
                                                    } else {
                                                        Palette::TEXT_PRIMARY
                                                    }),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        toggle_comp = Some("physics");
                                    }
                                    let aud_lbl = if has_audio_l {
                                        format!("{}  Audio Listener", icons::CHECK)
                                    } else {
                                        format!("{}  Audio Listener", icons::VOLUME_2)
                                    };
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(aud_lbl)
                                                    .size(10.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        toggle_comp = Some("audio_listener");
                                    }
                                    let has_script = studio
                                        .scene
                                        .node_by_id(sid)
                                        .map(|n| n.script_path.is_some() || !n.script_source.trim().is_empty())
                                        .unwrap_or(false);
                                    let scr_lbl = if has_script {
                                        format!("{}  Script (.bb)", icons::CHECK)
                                    } else {
                                        format!("{}  Script (.bb)", icons::FILE_CODE_2)
                                    };
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(scr_lbl)
                                                    .size(10.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        toggle_comp = Some("script");
                                    }
                                },
                            );
                        }
                    }
                });

                if let (Some(comp), Some(sid)) = (toggle_comp, single_sel_id) {
                    if comp != "script" {
                        studio.push_undo();
                    }
                    match comp {
                        "animation_player" => {
                            let new_id = studio.scene.generate_unique_anim_id();
                            if let Some(n) = studio.scene.node_by_id_mut(sid) {
                                n.has_animation_player = !n.has_animation_player;
                                if n.has_animation_player && n.animation_player.clips.is_empty() {
                                    let mut clip = AnimationClipEntry::new_empty(new_id, "Idle");
                                    clip.duration_secs = clip.frame_count as f32 / (clip.fps.max(1) as f32);
                                    n.animation_player.active_clip = clip.name.clone();
                                    n.animation_player.clips.push(clip);
                                }
                                let state = if n.has_animation_player { "Attached" } else { "Removed" };
                                let nname = n.name.clone();
                                studio.log_info(format!("{state} Animation Player on '{nname}'"));
                            }
                        }
                        "script" => {
                            let existing_path = studio
                                .scene
                                .node_by_id(sid)
                                .and_then(|n| n.script_path.clone());
                            if let Some(rel) = existing_path {
                                studio.open_script_file(&rel);
                                studio.script_mode_active = true;
                                studio.top_ribbon_tab = 3;
                            } else {
                                studio.create_and_attach_script_for_node(sid);
                            }
                        }
                        "character_body" => {
                            if let Some(n) = studio.scene.node_by_id_mut(sid) {
                                let next = !n.has_character_body;
                                n.set_character_body_enabled(next);
                                let state = if n.is_character_body() {
                                    "Attached Character Body 3D (generic collider disabled)"
                                } else {
                                    "Removed Character Body 3D"
                                };
                                let nname = n.name.clone();
                                studio.log_info(format!("{state} on '{nname}'"));
                            }
                        }
                        "collider" => {
                            if let Some(n) = studio.scene.node_by_id_mut(sid) {
                                let currently_on =
                                    n.collider.enabled && n.collider.shape != ColliderShapeKind::None;
                                if currently_on {
                                    n.collider.enabled = false;
                                } else {
                                    n.collider.enabled = true;
                                    if n.collider.shape == ColliderShapeKind::None {
                                        n.collider.shape = match n.kind {
                                            NodeKind::Sphere => ColliderShapeKind::Sphere,
                                            NodeKind::Capsule => ColliderShapeKind::Capsule,
                                            NodeKind::Cylinder => ColliderShapeKind::Cylinder,
                                            NodeKind::Plane => ColliderShapeKind::Plane,
                                            NodeKind::Mesh3D | NodeKind::Node3D => ColliderShapeKind::Model,
                                            _ => ColliderShapeKind::Box,
                                        };
                                    }
                                }
                            }
                        }
                        "physics" => {
                            if let Some(n) = studio.scene.node_by_id_mut(sid) {
                                n.physics.enabled = !n.physics.enabled;
                                if n.physics.enabled && !n.collider.enabled {
                                    n.collider.enabled = true;
                                    if n.collider.shape == ColliderShapeKind::None {
                                        n.collider.shape = ColliderShapeKind::Box;
                                    }
                                }
                            }
                        }
                        "audio_listener" => {
                            if let Some(n) = studio.scene.node_by_id_mut(sid) {
                                n.audio_listener.active = !n.audio_listener.active;
                            }
                        }
                        _ => {}
                    }
                    studio.dirty = true;
                    studio.bump_scene_revision();
                }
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

                let physics_layer_names = studio.project_settings.normalized_layer_names();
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
                let mut pending_color_picker: Option<(String, ColorTarget, [f32; 3])> = None;
                let mut pending_reparent: Option<u32> = None;
                let mut pending_attach_bone: Option<(u32, bool)> = None;
                let mut pending_detach_bone = false;
                let mut pending_csg_bake: Option<(u32, Option<CsgOperation>)> = None;
                let csg_child_count: usize = studio
                    .scene
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.parent_id == Some(sel_id)
                            && n.kind.is_3d_mesh()
                            && n.mesh.csg_op != CsgOperation::None
                    })
                    .count();
                let mut activate_camera_id: Option<u32> = None;
                let mut add_anim_clip = false;
                let mut delete_anim_clip_id: Option<String> = None;
                let mut open_animator_mode: Option<bool> = None;
                let mut wind_scale_editing_now = false;
                let mut replay_smoke_form: Option<u32> = None;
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
                let current_parent_bone: Option<(u32, String)> = studio
                    .scene
                    .node_by_id(sel_id)
                    .and_then(|n| n.parent_id)
                    .and_then(|pid| studio.scene.node_by_id(pid))
                    .filter(|p| p.kind == NodeKind::Bone3D)
                    .map(|p| (p.id, p.name.clone()));
                let bone_candidates: Vec<(u32, String)> =
                    if kind.is_3d() && !matches!(kind, NodeKind::Environment | NodeKind::Bone3D) {
                        studio
                            .scene
                            .nodes
                            .iter()
                            .filter(|n| {
                                n.kind == NodeKind::Bone3D && studio.scene.can_reparent(sel_id, n.id)
                            })
                            .map(|n| (n.id, n.name.clone()))
                            .collect()
                    } else {
                        Vec::new()
                    };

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
                                            let editable_vars = bbe_bb::extract_editable_script_vars(&node.script_source);
                                            if !editable_vars.is_empty() {
                                                ui.add_space(6.0);
                                                ui.label(
                                                    RichText::new("Editable Variables (mut)")
                                                        .size(10.0)
                                                        .strong()
                                                        .color(Palette::TEXT_MUTED),
                                                );
                                                for ev in &editable_vars {
                                                    let cur_str = node
                                                        .custom_properties
                                                        .get(&ev.name)
                                                        .cloned()
                                                        .unwrap_or_else(|| ev.default_value.clone());
                                                    match ev.kind {
                                                        bbe_bb::EditableVarKind::Number => {
                                                            let mut num = cur_str.parse::<f32>().unwrap_or(0.0);
                                                            let range = match &ev.hint {
                                                                Some(bbe_bb::ExportHint::Range { min, max }) => {
                                                                    (*min as f32)..=(*max as f32)
                                                                }
                                                                _ => -10000.0..=10000.0,
                                                            };
                                                            if let Some(bbe_bb::ExportHint::Enum(names)) = &ev.hint {
                                                                let mut idx = num.round() as usize;
                                                                kv_row(ui, split_x, &ev.name, |ui| {
                                                                    egui::ComboBox::from_id_salt(format!("bb_enum_{}", ev.name))
                                                                        .selected_text(names.get(idx).cloned().unwrap_or_else(|| format!("{idx}")))
                                                                        .show_ui(ui, |ui| {
                                                                            for (i, name) in names.iter().enumerate() {
                                                                                if ui.selectable_label(idx == i, name).clicked() {
                                                                                    idx = i;
                                                                                    node.custom_properties.insert(ev.name.clone(), format!("{i}"));
                                                                                    t.mark_discrete();
                                                                                }
                                                                            }
                                                                        });
                                                                });
                                                            } else {
                                                                let dr = kv_drag_row(ui, split_x, &ev.name, &mut num, range, 0.1, 2, "");
                                                                if dr.changed {
                                                                    node.custom_properties.insert(ev.name.clone(), format!("{num:.3}"));
                                                                }
                                                                t.merge(dr);
                                                            }
                                                        }
                                                        bbe_bb::EditableVarKind::Bool => {
                                                            let mut bv = cur_str == "true";
                                                            if kv_checkbox_row(ui, split_x, &ev.name, &mut bv) {
                                                                node.custom_properties.insert(ev.name.clone(), if bv { "true".to_string() } else { "false".to_string() });
                                                                t.mark_discrete();
                                                            }
                                                        }
                                                        bbe_bb::EditableVarKind::Text => {
                                                            let mut tv = cur_str;
                                                            kv_row(ui, split_x, &ev.name, |ui| {
                                                                let r = ui.add(egui::TextEdit::singleline(&mut tv).desired_width(ui.available_width().max(40.0)));
                                                                if r.changed() {
                                                                    node.custom_properties.insert(ev.name.clone(), tv.clone());
                                                                    t.mark_discrete();
                                                                }
                                                            });
                                                        }
                                                    }
                                                }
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
                            NodeKind::Gui => {
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_gui_root",
                                        "GUI Container",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            if kv_checkbox_row(ui, split_x, "Visible", &mut node.visible) {
                                                t.mark_discrete();
                                            }
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new("All UI elements live under this GUI node. Select any UI node to open UI Mode.")
                                                    .size(9.5)
                                                    .color(Palette::TEXT_MUTED),
                                            );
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
                            NodeKind::UiFrame
                            | NodeKind::UiTextView
                            | NodeKind::UiTextButton
                            | NodeKind::UiJoyStick
                            | NodeKind::UiImageView
                            | NodeKind::UiImageButton
                            | NodeKind::UiProgressBar
                            | NodeKind::UiSlider
                            | NodeKind::UiToggle
                            | NodeKind::UiPanel => {
                                let ui_kind = kind;
                                let project_root = studio.project_root_dir.clone();
                                let anim_preview_running = studio.ui_anim_preview_active;
                                let mut toggle_anim_preview = false;
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_ui_layout",
                                        "UI Layout",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            kv_row(ui, split_x, "Anchor Preset", |ui| {
                                                egui::Grid::new(("ui_anchor_grid", sel_id))
                                                    .spacing(vec2(3.0, 3.0))
                                                    .show(ui, |ui| {
                                                        for (idx, preset) in crate::model::UiAnchor::ALL.iter().enumerate() {
                                                            let [ax, ay] = preset.normalized_origin();
                                                            let active = (node.ui.anchor_x - ax).abs() < 0.02
                                                                && (node.ui.anchor_y - ay).abs() < 0.02;
                                                            let btn = Button::new(
                                                                RichText::new(if active { "●" } else { "·" })
                                                                    .size(10.0)
                                                                    .color(if active { Color32::WHITE } else { Palette::TEXT_MUTED }),
                                                            )
                                                            .fill(if active { Palette::ACCENT } else { Palette::BG_SURFACE })
                                                            .corner_radius(CornerRadius::same(3))
                                                            .min_size(vec2(20.0, 18.0));
                                                            if ui.add(btn).on_hover_text(preset.label()).clicked() {
                                                                node.ui.anchor_x = ax;
                                                                node.ui.anchor_y = ay;
                                                                node.ui.pivot_x = ax;
                                                                node.ui.pivot_y = ay;
                                                                t.mark_discrete();
                                                            }
                                                            if idx % 3 == 2 {
                                                                ui.end_row();
                                                            }
                                                        }
                                                    });
                                            });
                                            kv_row(ui, split_x, "Anchor X / Y", |ui| {
                                                ui.horizontal(|ui| {
                                                    let rx = ui.add(egui::DragValue::new(&mut node.ui.anchor_x).speed(0.01).range(0.0..=1.0).prefix("X: "));
                                                    let ry = ui.add(egui::DragValue::new(&mut node.ui.anchor_y).speed(0.01).range(0.0..=1.0).prefix("Y: "));
                                                    if rx.changed() || ry.changed() { t.mark_discrete(); }
                                                });
                                            });
                                            kv_row(ui, split_x, "Pivot X / Y", |ui| {
                                                ui.horizontal(|ui| {
                                                    let rx = ui.add(egui::DragValue::new(&mut node.ui.pivot_x).speed(0.01).range(0.0..=1.0).prefix("X: "));
                                                    let ry = ui.add(egui::DragValue::new(&mut node.ui.pivot_y).speed(0.01).range(0.0..=1.0).prefix("Y: "));
                                                    if rx.changed() || ry.changed() { t.mark_discrete(); }
                                                });
                                            });
                                            kv_row(ui, split_x, "Offset X / Y", |ui| {
                                                ui.horizontal(|ui| {
                                                    let rx = ui.add(egui::DragValue::new(&mut node.ui.pos_x).speed(1.0).prefix("X: "));
                                                    let ry = ui.add(egui::DragValue::new(&mut node.ui.pos_y).speed(1.0).prefix("Y: "));
                                                    if rx.changed() || ry.changed() { t.mark_discrete(); }
                                                });
                                            });
                                            kv_row(ui, split_x, "Width / Height", |ui| {
                                                ui.horizontal(|ui| {
                                                    let rw = ui.add(egui::DragValue::new(&mut node.ui.width).speed(1.0).range(16.0..=2560.0).prefix("W: "));
                                                    let rh = ui.add(egui::DragValue::new(&mut node.ui.height).speed(1.0).range(16.0..=1440.0).prefix("H: "));
                                                    if rw.changed() || rh.changed() { t.mark_discrete(); }
                                                });
                                            });
                                            kv_row(ui, split_x, "Rotation (deg)", |ui| {
                                                if ui.add(egui::DragValue::new(&mut node.ui.rotation_deg).speed(1.0).range(-360.0..=360.0)).changed() {
                                                    t.mark_discrete();
                                                }
                                            });
                                            kv_row(ui, split_x, "Z-Index", |ui| {
                                                if ui.add(egui::DragValue::new(&mut node.ui.z_index).speed(1)).changed() {
                                                    t.mark_discrete();
                                                }
                                            });
                                            kv_row(ui, split_x, "Padding (T/R/B/L)", |ui| {
                                                ui.horizontal(|ui| {
                                                    for i in 0..4 {
                                                        if ui.add(egui::DragValue::new(&mut node.ui.padding[i]).speed(0.5).range(0.0..=128.0)).changed() {
                                                            t.mark_discrete();
                                                        }
                                                    }
                                                });
                                            });
                                            t
                                        },
                                    ));
                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_ui_style",
                                        "UI Style & Stroke",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            kv_row(ui, split_x, "Opacity", |ui| {
                                                if ui.add(egui::Slider::new(&mut node.ui.opacity, 0.0..=1.0)).changed() {
                                                    t.mark_discrete();
                                                }
                                            });
                                            kv_row(ui, split_x, "Background Color", |ui| {
                                                if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.bg_color).changed() {
                                                    t.mark_discrete();
                                                }
                                            });
                                            kv_row(ui, split_x, "Corner Radius", |ui| {
                                                if ui.add(egui::DragValue::new(&mut node.ui.corner_radius).speed(0.5).range(0.0..=128.0)).changed() {
                                                    t.mark_discrete();
                                                }
                                            });
                                            kv_row(ui, split_x, "Stroke Width", |ui| {
                                                if ui.add(egui::DragValue::new(&mut node.ui.stroke_width).speed(0.2).range(0.0..=24.0)).changed() {
                                                    t.mark_discrete();
                                                }
                                            });
                                            kv_row(ui, split_x, "Stroke Color", |ui| {
                                                if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.stroke_color).changed() {
                                                    t.mark_discrete();
                                                }
                                            });
                                            if kv_checkbox_row(ui, split_x, "Clip Children", &mut node.ui.clip_children) {
                                                t.mark_discrete();
                                            }
                                            if kv_checkbox_row(ui, split_x, "Interactive", &mut node.ui.interactive) {
                                                t.mark_discrete();
                                            }
                                            if kv_checkbox_row(ui, split_x, "Pass-Through", &mut node.ui.pass_through) {
                                                t.mark_discrete();
                                            }
                                            t
                                        },
                                    ));
                                    if matches!(ui_kind, NodeKind::UiTextView | NodeKind::UiTextButton | NodeKind::UiImageButton | NodeKind::UiToggle | NodeKind::UiPanel) {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_ui_text",
                                            "Text",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                kv_row(ui, split_x, "Text", |ui| {
                                                    if ui.text_edit_singleline(&mut node.ui.text).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Text Color", |ui| {
                                                    if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.text_color).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Font Size", |ui| {
                                                    if ui.add(egui::DragValue::new(&mut node.ui.font_size).speed(0.5).range(8.0..=96.0)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Alignment", |ui| {
                                                    ui.horizontal(|ui| {
                                                        for (a_idx, a_lbl) in [(0u8, "Left"), (1, "Center"), (2, "Right")] {
                                                            if ui.selectable_label(node.ui.text_align == a_idx, a_lbl).clicked() {
                                                                node.ui.text_align = a_idx;
                                                                t.mark_discrete();
                                                            }
                                                        }
                                                    });
                                                });
                                                t
                                            },
                                        ));
                                    }
                                    if matches!(ui_kind, NodeKind::UiImageView | NodeKind::UiImageButton) {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_ui_image",
                                            "Image",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                // Live PNG thumbnail preview + filename & dimensions badge
                                                let cur_path = node.ui.image_path.clone().unwrap_or_default();
                                                let preview_tex = if !cur_path.trim().is_empty() {
                                                    crate::ui_mode::load_ui_image_texture_in_project(
                                                        ui.ctx(),
                                                        &cur_path,
                                                        project_root.as_deref(),
                                                    )
                                                } else {
                                                    None
                                                };
                                                Frame::new()
                                                    .fill(Color32::from_rgb(16, 18, 24))
                                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                    .corner_radius(CornerRadius::same(6))
                                                    .inner_margin(Margin::same(6))
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            let thumb_sz = vec2(56.0, 56.0);
                                                            let (thumb_rect, _) = ui.allocate_exact_size(thumb_sz, Sense::hover());
                                                            let p = ui.painter_at(thumb_rect);
                                                            // Checkerboard backdrop for transparent PNGs
                                                            let cell = 8.0_f32;
                                                            let cols = (thumb_rect.width() / cell).ceil() as i32;
                                                            let rows = (thumb_rect.height() / cell).ceil() as i32;
                                                            for ry in 0..rows {
                                                                for rx in 0..cols {
                                                                    let c = if (rx + ry) % 2 == 0 {
                                                                        Color32::from_rgb(38, 42, 52)
                                                                    } else {
                                                                        Color32::from_rgb(26, 29, 36)
                                                                    };
                                                                    let cr = Rect::from_min_size(
                                                                        pos2(thumb_rect.left() + rx as f32 * cell, thumb_rect.top() + ry as f32 * cell),
                                                                        vec2(cell, cell),
                                                                    ).intersect(thumb_rect);
                                                                    p.rect_filled(cr, CornerRadius::ZERO, c);
                                                                }
                                                            }
                                                            if let Some(ref tex) = preview_tex {
                                                                let [tw, th] = tex.size();
                                                                let asp = (tw.max(1) as f32) / (th.max(1) as f32);
                                                                let draw_sz = if asp >= 1.0 {
                                                                    vec2(thumb_rect.width(), thumb_rect.width() / asp)
                                                                } else {
                                                                    vec2(thumb_rect.height() * asp, thumb_rect.height())
                                                                };
                                                                let draw_r = Rect::from_center_size(thumb_rect.center(), draw_sz);
                                                                p.image(
                                                                    tex.id(),
                                                                    draw_r,
                                                                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                                                    Color32::WHITE,
                                                                );
                                                            } else {
                                                                p.text(
                                                                    thumb_rect.center(),
                                                                    Align2::CENTER_CENTER,
                                                                    icons::IMAGE,
                                                                    FontId::proportional(20.0),
                                                                    Palette::TEXT_MUTED,
                                                                );
                                                            }
                                                            p.rect_stroke(thumb_rect, CornerRadius::same(4), Stroke::new(1.0_f32, Palette::BORDER), egui::StrokeKind::Inside);

                                                            ui.vertical(|ui| {
                                                                let fname = cur_path
                                                                    .rsplit(|c| c == '/' || c == '\\')
                                                                    .next()
                                                                    .filter(|s| !s.is_empty())
                                                                    .unwrap_or("No PNG selected");
                                                                ui.label(
                                                                    RichText::new(fname)
                                                                        .size(11.0)
                                                                        .strong()
                                                                        .color(if preview_tex.is_some() {
                                                                            Color32::WHITE
                                                                        } else {
                                                                            Palette::TEXT_MUTED
                                                                        }),
                                                                );
                                                                if let Some(ref tex) = preview_tex {
                                                                    let [tw, th] = tex.size();
                                                                    ui.label(
                                                                        RichText::new(format!("{tw} × {th} px  ·  PNG/Image loaded"))
                                                                            .size(9.5)
                                                                            .color(Palette::SUCCESS),
                                                                    );
                                                                } else if !cur_path.trim().is_empty() {
                                                                    ui.label(
                                                                        RichText::new("Image file not found on disk")
                                                                            .size(9.5)
                                                                            .color(Palette::WARNING),
                                                                    );
                                                                } else {
                                                                    ui.label(
                                                                        RichText::new("Pick a project PNG below")
                                                                            .size(9.5)
                                                                            .color(Palette::TEXT_MUTED),
                                                                    );
                                                                }
                                                            });
                                                        });
                                                    });

                                                kv_row(ui, split_x, "Project PNG", |ui| {
                                                    ui.horizontal(|ui| {
                                                        let selected_lbl = if cur_path.trim().is_empty() {
                                                            "Choose PNG...".to_string()
                                                        } else {
                                                            cur_path
                                                                .rsplit(|c| c == '/' || c == '\\')
                                                                .next()
                                                                .unwrap_or(&cur_path)
                                                                .to_string()
                                                        };
                                                        egui::ComboBox::from_id_salt(("ui_img_picker", sel_id))
                                                            .selected_text(selected_lbl)
                                                            .width((ui.available_width() - 32.0).max(90.0))
                                                            .show_ui(ui, |ui| {
                                                                if ui.selectable_label(node.ui.image_path.is_none(), "(None)").clicked() {
                                                                    node.ui.image_path = None;
                                                                    t.mark_discrete();
                                                                }
                                                                for tex_path in available_textures {
                                                                    let is_sel = node.ui.image_path.as_deref() == Some(tex_path.as_str());
                                                                    if ui.selectable_label(is_sel, tex_path).clicked() {
                                                                        node.ui.image_path = Some(tex_path.clone());
                                                                        crate::ui_mode::invalidate_ui_image_cache_in_project(ui.ctx(), tex_path, project_root.as_deref());
                                                                        t.mark_discrete();
                                                                    }
                                                                }
                                                            });
                                                        if !cur_path.is_empty()
                                                            && ui
                                                                .small_button(icons::X)
                                                                .on_hover_text("Clear Image")
                                                                .clicked()
                                                        {
                                                            node.ui.image_path = None;
                                                            t.mark_discrete();
                                                        }
                                                    });
                                                });

                                                let mut path_buf = node.ui.image_path.clone().unwrap_or_default();
                                                kv_row(ui, split_x, "Image Path", |ui| {
                                                    if ui.text_edit_singleline(&mut path_buf).changed() {
                                                        crate::ui_mode::invalidate_ui_image_cache_in_project(
                                                            ui.ctx(),
                                                            &path_buf,
                                                            project_root.as_deref(),
                                                        );
                                                        node.ui.image_path = if path_buf.trim().is_empty() {
                                                            None
                                                        } else {
                                                            Some(path_buf)
                                                        };
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Fit Mode", |ui| {
                                                    ui.horizontal(|ui| {
                                                        for (fit_idx, fit_lbl) in [(0u8, "Stretch"), (1, "Contain"), (2, "Cover")] {
                                                            if ui.selectable_label(node.ui.image_fit == fit_idx, fit_lbl).clicked() {
                                                                node.ui.image_fit = fit_idx;
                                                                t.mark_discrete();
                                                            }
                                                        }
                                                    });
                                                });
                                                kv_row(ui, split_x, "Image Tint", |ui| {
                                                    if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.image_tint).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                if ui_kind == NodeKind::UiImageButton {
                                                    kv_row(ui, split_x, "Hover Tint", |ui| {
                                                        if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.hover_tint).changed() {
                                                            t.mark_discrete();
                                                        }
                                                    });
                                                    kv_row(ui, split_x, "Pressed Tint", |ui| {
                                                        if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.pressed_tint).changed() {
                                                            t.mark_discrete();
                                                        }
                                                    });
                                                }
                                                t
                                            },
                                        ));
                                    }
                                    if ui_kind == NodeKind::UiJoyStick {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_ui_joystick",
                                            "JoyStick",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                kv_row(ui, split_x, "Outer Radius", |ui| {
                                                    if ui.add(egui::DragValue::new(&mut node.ui.joystick_outer_radius).speed(1.0).range(24.0..=240.0)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Knob Radius", |ui| {
                                                    if ui.add(egui::DragValue::new(&mut node.ui.joystick_knob_radius).speed(1.0).range(10.0..=120.0)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Deadzone", |ui| {
                                                    if ui.add(egui::Slider::new(&mut node.ui.joystick_deadzone, 0.0..=0.45)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Knob Color", |ui| {
                                                    if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.joystick_knob_color).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                t
                                            },
                                        ));
                                    }
                                    if ui_kind == NodeKind::UiProgressBar {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_ui_progress",
                                            "Progress Bar",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                kv_row(ui, split_x, "Progress", |ui| {
                                                    if ui.add(egui::Slider::new(&mut node.ui.progress, 0.0..=1.0)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Fill Color", |ui| {
                                                    if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.fill_color).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                if kv_checkbox_row(ui, split_x, "Show % Label", &mut node.ui.show_value_text) {
                                                    t.mark_discrete();
                                                }
                                                t
                                            },
                                        ));
                                    }
                                    if ui_kind == NodeKind::UiSlider {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_ui_slider",
                                            "Slider",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                kv_row(ui, split_x, "Min / Max", |ui| {
                                                    ui.horizontal(|ui| {
                                                        let rmin = ui.add(egui::DragValue::new(&mut node.ui.min_value).speed(0.1).prefix("Min: "));
                                                        let rmax = ui.add(egui::DragValue::new(&mut node.ui.max_value).speed(0.1).prefix("Max: "));
                                                        if rmin.changed() || rmax.changed() {
                                                            if node.ui.max_value <= node.ui.min_value + 0.001 {
                                                                node.ui.max_value = node.ui.min_value + 0.001;
                                                            }
                                                            node.ui.progress = node.ui.progress.clamp(node.ui.min_value, node.ui.max_value);
                                                            t.mark_discrete();
                                                        }
                                                    });
                                                });
                                                let lo = node.ui.min_value;
                                                let hi = node.ui.max_value.max(lo + 0.001);
                                                kv_row(ui, split_x, "Value", |ui| {
                                                    if ui.add(egui::Slider::new(&mut node.ui.progress, lo..=hi)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Fill Color", |ui| {
                                                    if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.fill_color).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                if kv_checkbox_row(ui, split_x, "Show Value", &mut node.ui.show_value_text) {
                                                    t.mark_discrete();
                                                }
                                                t
                                            },
                                        ));
                                    }
                                    if ui_kind == NodeKind::UiToggle {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_ui_toggle",
                                            "Toggle",
                                            true,
                                            |ui| {
                                                let mut t = EditTrack::default();
                                                if kv_checkbox_row(ui, split_x, "Checked", &mut node.ui.checked) {
                                                    t.mark_discrete();
                                                }
                                                kv_row(ui, split_x, "Active Color", |ui| {
                                                    if ui.color_edit_button_rgba_unmultiplied(&mut node.ui.fill_color).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                t
                                            },
                                        ));
                                    }
                                    track.merge(section_bar(
                                        ui,
                                        "prop_sec_ui_animation",
                                        "UI Animation",
                                        true,
                                        |ui| {
                                            let mut t = EditTrack::default();
                                            kv_row(ui, split_x, "Preset", |ui| {
                                                egui::ComboBox::from_id_salt(("ui_anim_kind", sel_id))
                                                    .selected_text(node.ui.animation.kind.display_name())
                                                    .width(ui.available_width().max(100.0))
                                                    .show_ui(ui, |ui| {
                                                        for &ak in crate::model::UiAnimKind::all() {
                                                            if ui.selectable_label(node.ui.animation.kind == ak, ak.display_name()).clicked() {
                                                                node.ui.animation.kind = ak;
                                                                t.mark_discrete();
                                                            }
                                                        }
                                                    });
                                            });
                                            if node.ui.animation.kind != crate::model::UiAnimKind::None {
                                                kv_row(ui, split_x, "Duration (s)", |ui| {
                                                    if ui.add(egui::DragValue::new(&mut node.ui.animation.duration).speed(0.05).range(0.05..=20.0)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Delay (s)", |ui| {
                                                    if ui.add(egui::DragValue::new(&mut node.ui.animation.delay).speed(0.05).range(0.0..=10.0)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Intensity", |ui| {
                                                    if ui.add(egui::Slider::new(&mut node.ui.animation.intensity, 0.1..=3.0)).changed() {
                                                        t.mark_discrete();
                                                    }
                                                });
                                                kv_row(ui, split_x, "Easing", |ui| {
                                                    let ease_names = ["Linear", "Ease In", "Ease Out", "Ease In-Out", "Bounce"];
                                                    let cur_e = ease_names.get(node.ui.animation.ease as usize).copied().unwrap_or("Ease In-Out");
                                                    egui::ComboBox::from_id_salt(("ui_anim_ease", sel_id))
                                                        .selected_text(cur_e)
                                                        .width(ui.available_width().max(100.0))
                                                        .show_ui(ui, |ui| {
                                                            for (idx, lbl) in ease_names.iter().enumerate() {
                                                                if ui.selectable_label(node.ui.animation.ease == idx as u8, *lbl).clicked() {
                                                                    node.ui.animation.ease = idx as u8;
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                });
                                                if kv_checkbox_row(ui, split_x, "Loop", &mut node.ui.animation.looping) {
                                                    t.mark_discrete();
                                                }
                                                if kv_checkbox_row(ui, split_x, "Auto-Play", &mut node.ui.animation.auto_play) {
                                                    t.mark_discrete();
                                                }
                                                kv_row(ui, split_x, "Preview", |ui| {
                                                    let lbl = if anim_preview_running {
                                                        format!("{} Stop Preview", icons::SQUARE)
                                                    } else {
                                                        format!("{} Preview Anim", icons::PLAY)
                                                    };
                                                    if ui
                                                        .add(
                                                            Button::new(
                                                                RichText::new(lbl).size(10.5).color(if anim_preview_running {
                                                                    Palette::DANGER
                                                                } else {
                                                                    Palette::SUCCESS
                                                                }),
                                                            )
                                                            .min_size(vec2(110.0, 22.0)),
                                                        )
                                                        .clicked()
                                                    {
                                                        toggle_anim_preview = true;
                                                    }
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
                                if toggle_anim_preview {
                                    studio.ui_anim_preview_active = !studio.ui_anim_preview_active;
                                    studio.ui_anim_preview_time = 0.0;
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
                                                if matches_filter(&filter, "Velocity") {
                                                    t.merge(kv_vec2_row(
                                                        ui,
                                                        split_x,
                                                        "Velocity",
                                                        &mut node.node_2d.velocity,
                                                        0.5,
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
                                            if matches_filter(&filter, "Origin") {
                                                t.merge(kv_vec2_row(
                                                    ui,
                                                    split_x,
                                                    "Origin",
                                                    &mut node.tilemap_2d.origin,
                                                    1.0,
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
                                let cam_preview_snapshot = if kind == NodeKind::Camera {
                                    let cam_wt = studio.scene.world_transform(sel_id);
                                    let mut objs: Vec<([f32; 3], [f32; 3], Color32, bool)> = Vec::new();
                                    for sn in &studio.scene.nodes {
                                        if sn.id == sel_id || !sn.visible {
                                            continue;
                                        }
                                        if sn.kind.is_3d_mesh()
                                            || matches!(
                                                sn.kind,
                                                NodeKind::PointLight
                                                    | NodeKind::SpotLight
                                                    | NodeKind::DirectionalLight
                                                    | NodeKind::TriggerZone
                                                    | NodeKind::ParticleEmitter
                                            )
                                        {
                                            let wt = studio.scene.world_transform(sn.id);
                                            let is_light = matches!(
                                                sn.kind,
                                                NodeKind::PointLight
                                                    | NodeKind::SpotLight
                                                    | NodeKind::DirectionalLight
                                            );
                                            let c = if is_light {
                                                let col = sn.light.color;
                                                Color32::from_rgb(
                                                    (col[0].clamp(0.0, 1.0) * 255.0) as u8,
                                                    (col[1].clamp(0.0, 1.0) * 255.0) as u8,
                                                    (col[2].clamp(0.0, 1.0) * 255.0) as u8,
                                                )
                                            } else if sn.kind == NodeKind::TriggerZone {
                                                Color32::from_rgb(80, 220, 140)
                                            } else {
                                                let col = sn.material.base_color;
                                                Color32::from_rgb(
                                                    (col[0].clamp(0.0, 1.0) * 255.0) as u8,
                                                    (col[1].clamp(0.0, 1.0) * 255.0) as u8,
                                                    (col[2].clamp(0.0, 1.0) * 255.0) as u8,
                                                )
                                            };
                                            let is_sphere = is_light
                                                || matches!(sn.kind, NodeKind::Sphere | NodeKind::Capsule);
                                            objs.push((wt.position, wt.scale, c, is_sphere));
                                        }
                                    }
                                    Some((cam_wt.position, cam_wt.rotation_deg, objs))
                                } else {
                                    None
                                };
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
                                                        0.0..=100.0,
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
                                                let depth_filter_hit = !filter.is_empty()
                                                    && (matches_filter(&filter, "Surface Depth")
                                                        || matches_filter(&filter, "Surface Preset")
                                                        || matches_filter(&filter, "Clearcoat")
                                                        || matches_filter(&filter, "Subsurface")
                                                        || matches_filter(&filter, "Transmission")
                                                        || matches_filter(&filter, "Anisotropy")
                                                        || matches_filter(&filter, "Wind Sway")
                                                        || matches_filter(&filter, "Foliage")
                                                        || matches_filter(&filter, "Detail")
                                                        || matches_filter(&filter, "Glass"));
                                                if filter.is_empty() || depth_filter_hit {
                                                    let depth_active = node.material.clearcoat > 1e-4
                                                        || node.material.subsurface > 1e-4
                                                        || node.material.transmission > 1e-4
                                                        || node.material.anisotropy.abs() > 1e-4
                                                        || node.material.foliage_wind_sway > 1e-4
                                                        || node.material.detail_strength > 1e-4;
                                                    egui::CollapsingHeader::new("Surface Depth")
                                                        .id_salt(("mat_surface_depth", sel_id))
                                                        .default_open(depth_active || depth_filter_hit)
                                                        .show(ui, |ui| {
                                                            kv_row(ui, split_x, "Preset", |ui| {
                                                                ui.horizontal_wrapped(|ui| {
                                                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                                                    for preset in crate::model::PbrSurfacePreset::ALL {
                                                                        if ui.small_button(preset.label()).clicked() {
                                                                            node.material.apply_surface_preset(preset);
                                                                            t.mark_discrete();
                                                                        }
                                                                    }
                                                                });
                                                            });
                                                            t.merge(fx_slider(ui, split_x, "Clearcoat", &mut node.material.clearcoat, 0.0..=1.0));
                                                            if node.material.clearcoat > 0.001 {
                                                                t.merge(fx_slider(ui, split_x, "Coat Roughness", &mut node.material.clearcoat_roughness, 0.04..=1.0));
                                                            }
                                                            t.merge(fx_slider(ui, split_x, "Subsurface", &mut node.material.subsurface, 0.0..=1.0));
                                                            t.merge(fx_slider(ui, split_x, "Transmission", &mut node.material.transmission, 0.0..=1.0));
                                                            t.merge(fx_slider(ui, split_x, "Anisotropy", &mut node.material.anisotropy, -1.0..=1.0));
                                                            t.merge(fx_slider(ui, split_x, "Wind Sway", &mut node.material.foliage_wind_sway, 0.0..=2.0));
                                                            t.merge(fx_slider(ui, split_x, "Detail Strength", &mut node.material.detail_strength, 0.0..=1.0));
                                                            if node.material.detail_strength > 0.001 {
                                                                t.merge(kv_drag_row(ui, split_x, "Detail Scale", &mut node.material.detail_scale, 1.0..=64.0, 0.5, 1, ""));
                                                            }
                                                        });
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
                                                if kind == NodeKind::WindZone3D && sc.active {
                                                    wind_scale_editing_now = true;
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
                                                if matches_filter(&filter, "Skeleton ID") {
                                                    kv_row(ui, split_x, "Skeleton ID", |ui| {
                                                        let mut val = node.mesh.skeleton_id.unwrap_or(0);
                                                        let resp = ui.add(
                                                            egui::DragValue::new(&mut val)
                                                                .speed(1.0)
                                                                .range(0..=u32::MAX),
                                                        );
                                                        if resp.changed() {
                                                            node.mesh.skeleton_id =
                                                                if val == 0 { None } else { Some(val) };
                                                            t.mark_discrete();
                                                        }
                                                    });
                                                }
                                                if matches_filter(&filter, "Skin Index") {
                                                    kv_row(ui, split_x, "Skin Index", |ui| {
                                                        let mut val = node
                                                            .mesh
                                                            .skin_index
                                                            .map(|v| v as i32)
                                                            .unwrap_or(-1);
                                                        let resp = ui.add(
                                                            egui::DragValue::new(&mut val)
                                                                .speed(1.0)
                                                                .range(-1..=1024),
                                                        );
                                                        if resp.changed() {
                                                            node.mesh.skin_index =
                                                                if val < 0 { None } else { Some(val as usize) };
                                                            t.mark_discrete();
                                                        }
                                                    });
                                                }
                                                if matches_filter(&filter, "CSG")
                                                    || matches_filter(&filter, "Union")
                                                    || matches_filter(&filter, "Subtract")
                                                    || matches_filter(&filter, "Intersect")
                                                    || matches_filter(&filter, "Bake")
                                                {
                                                    kv_row(ui, split_x, "CSG Operation", |ui| {
                                                        ComboBox::from_id_salt(("mesh_csg_op", sel_id))
                                                            .selected_text(node.mesh.csg_op.display_name())
                                                            .width(ui.available_width().max(80.0))
                                                            .show_ui(ui, |ui| {
                                                                for op in CsgOperation::ALL {
                                                                    if ui
                                                                        .selectable_value(
                                                                            &mut node.mesh.csg_op,
                                                                            op,
                                                                            op.display_name(),
                                                                        )
                                                                        .changed()
                                                                    {
                                                                        t.mark_discrete();
                                                                    }
                                                                }
                                                            });
                                                    });
                                                    kv_row(ui, split_x, "CSG Bake", |ui| {
                                                        let label = if csg_child_count > 0 {
                                                            format!("Bake Standalone ({csg_child_count} CSG)")
                                                        } else {
                                                            "Bake CSG to Mesh".to_string()
                                                        };
                                                        let btn = ui.add_enabled(
                                                            csg_child_count > 0,
                                                            Button::new(
                                                                RichText::new(label)
                                                                    .size(9.5)
                                                                    .color(if csg_child_count > 0 {
                                                                        Palette::BG_DEEP
                                                                    } else {
                                                                        Palette::TEXT_MUTED
                                                                    }),
                                                            )
                                                            .fill(if csg_child_count > 0 {
                                                                Palette::TEXT_PRIMARY
                                                            } else {
                                                                Palette::BG_SURFACE
                                                            })
                                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                            .corner_radius(CornerRadius::same(4)),
                                                        );
                                                        if btn
                                                            .on_hover_text(
                                                                "Parent child meshes with CSG Operation (Union/Subtract/Intersect) under this mesh, then bake into a standalone .obj object.",
                                                            )
                                                            .clicked()
                                                        {
                                                            pending_csg_bake = Some((sel_id, None));
                                                        }
                                                    });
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

                                    if (kind.is_3d_mesh() || kind == NodeKind::Node3D) && !node.is_character_body() {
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
                                                if matches_filter(&filter, "Weight") || matches_filter(&filter, "Mass") {
                                                    t.merge(kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Weight (kg)",
                                                        &mut node.physics.mass,
                                                        0.05..=2000.0,
                                                        0.1,
                                                        2,
                                                        "kg",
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
                                                if matches_filter(&filter, "Material Preset")
                                                    || matches_filter(&filter, "Friction")
                                                    || matches_filter(&filter, "Ice")
                                                    || matches_filter(&filter, "Rubber")
                                                {
                                                    kv_row(ui, split_x, "Mat Preset", |ui| {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 3.0;
                                                            for (lbl, fric, rest) in [
                                                                ("Ice", 0.04f32, 0.05f32),
                                                                ("Rubber", 0.95, 0.82),
                                                                ("Wood", 0.48, 0.15),
                                                                ("Metal", 0.32, 0.25),
                                                                ("Concrete", 0.78, 0.05),
                                                                ("Mud", 0.92, 0.0),
                                                            ] {
                                                                if ui
                                                                    .add(
                                                                        egui::Button::new(
                                                                            egui::RichText::new(lbl)
                                                                                .size(9.5),
                                                                        )
                                                                        .min_size(egui::vec2(0.0, 17.0)),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    node.collider.friction = fric;
                                                                    node.physics.restitution = rest;
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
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
                                                if matches_filter(&filter, "Can Sleep") {
                                                    if kv_checkbox_row(
                                                        ui,
                                                        split_x,
                                                        "Can Sleep",
                                                        &mut node.physics.can_sleep,
                                                    ) {
                                                        t.mark_discrete();
                                                    }
                                                }
                                                if matches_filter(&filter, "Dominance") {
                                                    let mut dom = node.physics.dominance_group as f32;
                                                    let dt = kv_drag_row(
                                                        ui,
                                                        split_x,
                                                        "Dominance",
                                                        &mut dom,
                                                        -127.0..=127.0,
                                                        1.0,
                                                        0,
                                                        "",
                                                    );
                                                    node.physics.dominance_group =
                                                        dom.round().clamp(-127.0, 127.0) as i8;
                                                    t.merge(dt);
                                                }
                                                if matches_filter(&filter, "Initial Linear Velocity")
                                                    || matches_filter(&filter, "Velocity")
                                                {
                                                    t.merge(kv_vec3_row(
                                                        ui,
                                                        split_x,
                                                        "Init Linear Vel",
                                                        &mut node.physics.initial_linear_velocity,
                                                        0.1,
                                                    ));
                                                }
                                                if matches_filter(&filter, "Initial Angular Velocity")
                                                    || matches_filter(&filter, "Velocity")
                                                {
                                                    t.merge(kv_vec3_row(
                                                        ui,
                                                        split_x,
                                                        "Init Angular Vel",
                                                        &mut node.physics.initial_angular_velocity,
                                                        0.1,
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
                                                    if node.collider.enabled
                                                        && node.collider.shape
                                                            != ColliderShapeKind::None
                                                    {
                                                        kv_row(ui, split_x, "Selection Outline", |ui| {
                                                            ui.label(
                                                                RichText::new("Active (Green)")
                                                                    .size(9.5)
                                                                    .color(Color32::from_rgb(
                                                                        86, 224, 132,
                                                                    )),
                                                            );
                                                        });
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
                                                    let cur_layer = node.collider.collision_layer.clamp(1, 32);
                                                    let cur_label = if (1..=(physics_layer_names.len() as u32)).contains(&cur_layer) {
                                                        format!("{}: {}", cur_layer, physics_layer_names[(cur_layer - 1) as usize])
                                                    } else {
                                                        format!("Layer {}", cur_layer)
                                                    };
                                                    kv_row(ui, split_x, "Collision Layer", |ui| {
                                                        let avail = ui.available_width().max(64.0);
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 3.0;
                                                            ComboBox::from_id_salt(("collider_layer_combo", sel_id))
                                                                .width((avail - 34.0).max(48.0))
                                                                .selected_text(cur_label)
                                                                .show_ui(ui, |ui| {
                                                                    for (idx, lname) in physics_layer_names.iter().enumerate() {
                                                                        let num = (idx + 1) as u32;
                                                                        if ui
                                                                            .selectable_value(
                                                                                &mut node.collider.collision_layer,
                                                                                num,
                                                                                format!("{}: {}", num, lname),
                                                                            )
                                                                            .changed()
                                                                        {
                                                                            t.mark_discrete();
                                                                        }
                                                                    }
                                                                });
                                                            t.drag(ui.add_sized(
                                                                vec2(30.0, 19.0),
                                                                DragValue::new(
                                                                    &mut node.collider.collision_layer,
                                                                )
                                                                .range(1..=32),
                                                            ));
                                                        });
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
                                                if let Some((cam_pos, cam_rot_deg, ref preview_objs)) = cam_preview_snapshot {
                                                    render_camera3d_perspective_preview(
                                                        ui,
                                                        cam_pos,
                                                        cam_rot_deg,
                                                        &node.camera,
                                                        preview_objs,
                                                    );
                                                    ui.add_space(4.0);
                                                }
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
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                            if ui
                                                                .selectable_label(
                                                                    !node.camera.orthographic,
                                                                    "Perspective",
                                                                )
                                                                .clicked()
                                                                && node.camera.orthographic
                                                            {
                                                                node.camera.orthographic = false;
                                                                t.mark_discrete();
                                                            }
                                                            if ui
                                                                .selectable_label(
                                                                    node.camera.orthographic,
                                                                    "Orthographic",
                                                                )
                                                                .clicked()
                                                                && !node.camera.orthographic
                                                            {
                                                                node.camera.orthographic = true;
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
                                                if matches_filter(&filter, "End Color")
                                                    || matches_filter(&filter, "Color")
                                                {
                                                    let end_rgb = [
                                                        node.particles.end_color[0],
                                                        node.particles.end_color[1],
                                                        node.particles.end_color[2],
                                                    ];
                                                    if kv_color_row(ui, split_x, "End Color", end_rgb) {
                                                        pending_color_picker = Some((
                                                            "Particle End Color".to_string(),
                                                            ColorTarget::NodeParticleEndColor(sel_id),
                                                            end_rgb,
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
                                                if matches_filter(&filter, "Preset")
                                                    || matches_filter(&filter, "Fire")
                                                    || matches_filter(&filter, "Smoke")
                                                    || matches_filter(&filter, "Sparks")
                                                {
                                                    kv_row(ui, split_x, "Presets", |ui| {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 3.0;
                                                            for preset in crate::model::ParticlePreset::all() {
                                                                if ui
                                                                    .add(
                                                                        egui::Button::new(
                                                                            egui::RichText::new(preset.label())
                                                                                .size(9.5),
                                                                        )
                                                                        .min_size(egui::vec2(0.0, 17.0)),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    node.particles.apply_preset(preset);
                                                                    t.mark_discrete();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }
                                                if matches_filter(&filter, "Shape") {
                                                    kv_row(ui, split_x, "Shape", |ui| {
                                                        let shape_label =
                                                            match node.particles.emitter_shape {
                                                                1 => "Sphere",
                                                                2 => "Box",
                                                                3 => "Cone",
                                                                4 => "Ring",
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
                                                                (4u8, "Ring"),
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
                                                let forces_active = node.particles.drag > 0.001
                                                    || node.particles.turbulence > 0.001
                                                    || node.particles.collision_bounce > 0.001
                                                    || node.particles.spin_speed_deg.abs() > 0.1
                                                    || !filter.is_empty();
                                                egui::CollapsingHeader::new(
                                                    egui::RichText::new("Simulation & Forces")
                                                        .size(10.0)
                                                        .strong(),
                                                )
                                                .id_salt(("vfx_forces", sel_id))
                                                .default_open(forces_active)
                                                .show(ui, |ui| {
                                                    if matches_filter(&filter, "Shape Radius")
                                                        || matches_filter(&filter, "Radius")
                                                    {
                                                        t.merge(kv_drag_row(
                                                            ui,
                                                            split_x,
                                                            "Shape Radius",
                                                            &mut node.particles.shape_radius,
                                                            0.05..=25.0,
                                                            0.05,
                                                            2,
                                                            "m",
                                                        ));
                                                    }
                                                    if matches_filter(&filter, "Drag") {
                                                        t.merge(kv_drag_row(
                                                            ui,
                                                            split_x,
                                                            "Drag",
                                                            &mut node.particles.drag,
                                                            0.0..=10.0,
                                                            0.05,
                                                            2,
                                                            "",
                                                        ));
                                                    }
                                                    if matches_filter(&filter, "Turbulence") {
                                                        t.merge(kv_drag_row(
                                                            ui,
                                                            split_x,
                                                            "Turbulence",
                                                            &mut node.particles.turbulence,
                                                            0.0..=12.0,
                                                            0.05,
                                                            2,
                                                            "",
                                                        ));
                                                    }
                                                    if matches_filter(&filter, "Wind Influence")
                                                        || matches_filter(&filter, "Wind")
                                                    {
                                                        t.merge(fx_slider(
                                                            ui,
                                                            split_x,
                                                            "Wind Influence",
                                                            &mut node.particles.wind_influence,
                                                            0.0..=3.0,
                                                        ));
                                                    }
                                                    if matches_filter(&filter, "Spin Speed")
                                                        || matches_filter(&filter, "Spin")
                                                    {
                                                        t.merge(kv_drag_row(
                                                            ui,
                                                            split_x,
                                                            "Spin Speed",
                                                            &mut node.particles.spin_speed_deg,
                                                            -720.0..=720.0,
                                                            5.0,
                                                            0,
                                                            "°/s",
                                                        ));
                                                    }
                                                    if matches_filter(&filter, "Ground Bounce")
                                                        || matches_filter(&filter, "Bounce")
                                                    {
                                                        t.merge(fx_slider(
                                                            ui,
                                                            split_x,
                                                            "Ground Bounce",
                                                            &mut node.particles.collision_bounce,
                                                            0.0..=1.0,
                                                        ));
                                                    }
                                                    if matches_filter(&filter, "End Size Scale")
                                                        || matches_filter(&filter, "Size")
                                                    {
                                                        t.merge(fx_slider(
                                                            ui,
                                                            split_x,
                                                            "End Size Scale",
                                                            &mut node.particles.end_size_scale,
                                                            0.05..=4.0,
                                                        ));
                                                    }
                                                });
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

                                    track.merge(render_extended_3d_node_sections(
                                        ui,
                                        split_x,
                                        sel_id,
                                        node,
                                        &filter,
                                        &mut pending_color_picker,
                                        &mut replay_smoke_form,
                                    ));

                                    if node.is_character_body() {
                                        track.merge(render_character_body_section(
                                            ui,
                                            split_x,
                                            sel_id,
                                            node,
                                            &filter,
                                        ));
                                    }

                                    if node.has_animation_player
                                        || kind == NodeKind::AnimationPlayer
                                    {
                                        track.merge(render_animation_player_component_section(
                                            ui,
                                            split_x,
                                            sel_id,
                                            node,
                                            &filter,
                                            &mut add_anim_clip,
                                            &mut delete_anim_clip_id,
                                            &mut open_animator_mode,
                                        ));
                                    }

                                    if !bone_candidates.is_empty()
                                        && (filter.is_empty()
                                            || matches_filter(&filter, "Attach Bone")
                                            || matches_filter(&filter, "Bone Attachment"))
                                    {
                                        track.merge(section_bar(
                                            ui,
                                            "prop_sec_bone_attach",
                                            "Bone Attachment",
                                            current_parent_bone.is_some(),
                                            |ui| {
                                                let t = EditTrack::default();
                                                let selected_bone_key =
                                                    Id::new(("bbe_attach_bone_pick", sel_id));
                                                let mut picked_bone = ui.ctx().data(|d| {
                                                    d.get_temp::<u32>(selected_bone_key)
                                                });
                                                if picked_bone.is_none_or(|bid| {
                                                    !bone_candidates.iter().any(|(id, _)| *id == bid)
                                                }) {
                                                    picked_bone = current_parent_bone
                                                        .as_ref()
                                                        .map(|(id, _)| *id)
                                                        .or_else(|| {
                                                            bone_candidates.first().map(|(id, _)| *id)
                                                        });
                                                }
                                                let picked_name = picked_bone
                                                    .and_then(|bid| {
                                                        bone_candidates
                                                            .iter()
                                                            .find(|(id, _)| *id == bid)
                                                            .map(|(_, nm)| nm.as_str())
                                                    })
                                                    .unwrap_or("Select bone...");
                                                kv_row(ui, split_x, "Target Bone", |ui| {
                                                    ComboBox::from_id_salt((
                                                        "node_attach_bone_combo",
                                                        sel_id,
                                                    ))
                                                    .width(ui.available_width().max(48.0))
                                                    .truncate()
                                                    .selected_text(picked_name)
                                                    .show_ui(ui, |ui| {
                                                        for (bid, bname) in &bone_candidates {
                                                            if ui
                                                                .selectable_label(
                                                                    picked_bone == Some(*bid),
                                                                    bname,
                                                                )
                                                                .clicked()
                                                            {
                                                                picked_bone = Some(*bid);
                                                            }
                                                        }
                                                    });
                                                });
                                                if let Some(bid) = picked_bone {
                                                    ui.ctx().data_mut(|d| {
                                                        d.insert_temp(selected_bone_key, bid);
                                                    });
                                                    ui.add_space(3.0);
                                                    let has_detach = current_parent_bone.is_some();
                                                    let cols = if has_detach { 3.0 } else { 2.0 };
                                                    let btn_w = ((ui.available_width()
                                                        - 4.0 * (cols - 1.0))
                                                        / cols)
                                                        .max(44.0);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 4.0;
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new("Keep World")
                                                                        .size(9.5)
                                                                        .color(
                                                                            Palette::TEXT_PRIMARY,
                                                                        ),
                                                                )
                                                                .fill(Palette::BG_SURFACE)
                                                                .stroke(Stroke::new(
                                                                    1.0_f32,
                                                                    Palette::BORDER,
                                                                ))
                                                                .corner_radius(CornerRadius::same(4))
                                                                .min_size(vec2(btn_w, 22.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            pending_attach_bone = Some((bid, false));
                                                        }
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new("Snap Bone")
                                                                        .size(9.5)
                                                                        .color(
                                                                            Palette::TEXT_PRIMARY,
                                                                        ),
                                                                )
                                                                .fill(Palette::BG_SURFACE)
                                                                .stroke(Stroke::new(
                                                                    1.0_f32,
                                                                    Palette::BORDER,
                                                                ))
                                                                .corner_radius(CornerRadius::same(4))
                                                                .min_size(vec2(btn_w, 22.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            pending_attach_bone = Some((bid, true));
                                                        }
                                                        if has_detach
                                                            && ui
                                                                .add(
                                                                    Button::new(
                                                                        RichText::new("Detach")
                                                                            .size(9.5)
                                                                            .color(
                                                                                Palette::TEXT_SECONDARY,
                                                                            ),
                                                                    )
                                                                    .fill(Palette::BG_SURFACE)
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        Palette::BORDER,
                                                                    ))
                                                                    .corner_radius(
                                                                        CornerRadius::same(4),
                                                                    )
                                                                    .min_size(vec2(btn_w, 22.0)),
                                                                )
                                                                .clicked()
                                                        {
                                                            pending_detach_bone = true;
                                                        }
                                                    });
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
                if let Some((bone_id, snap_to_bone)) = pending_attach_bone {
                    studio.push_undo();
                    if studio
                        .scene
                        .attach_node_to_bone(sel_id, bone_id, snap_to_bone)
                    {
                        studio.expand_ancestors(sel_id);
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        let mode = if snap_to_bone { "snapped" } else { "kept world" };
                        studio.log_info(format!("Attached node #{sel_id} to bone #{bone_id} ({mode})"));
                    }
                }
                if pending_detach_bone {
                    if let Some(env_id) = studio
                        .scene
                        .nodes
                        .iter()
                        .find(|n| n.kind == NodeKind::Environment)
                        .map(|n| n.id)
                    {
                        studio.push_undo();
                        if studio.scene.reparent_node(sel_id, env_id) {
                            studio.expand_ancestors(sel_id);
                            studio.dirty = true;
                            studio.bump_scene_revision();
                            studio.log_info(format!("Detached node #{sel_id} from bone"));
                        }
                    }
                }
                if let Some((target_id, forced_op)) = pending_csg_bake {
                    if let Err(err) = studio.apply_csg_and_bake(target_id, forced_op) {
                        studio.log_warn(format!("CSG Bake: {err}"));
                    }
                }
                if let Some((title, target, rgb)) = pending_color_picker {
                    studio.open_color_picker(title, target, rgb);
                }
                if open_script {
                    let sp = studio.scene.node_by_id(sel_id).and_then(|n| n.script_path.clone());
                    if let Some(rel) = sp {
                        studio.open_script_file(&rel);
                    } else {
                        studio.active_script_tab = ScriptTab::Node(sel_id);
                        studio.refresh_syntax_check();
                    }
                    studio.script_mode_active = true;
                    studio.top_ribbon_tab = 3;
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
                if add_anim_clip {
                    studio.push_undo();
                    let new_id = studio.scene.generate_unique_anim_id();
                    if let Some(n) = studio.scene.node_by_id_mut(sel_id) {
                        let idx = n.animation_player.clips.len() + 1;
                        let name = format!("Clip_{idx}");
                        let mut clip = AnimationClipEntry::new_empty(new_id.clone(), &name);
                        clip.duration_secs = clip.frame_count as f32 / (clip.fps.max(1) as f32);
                        n.animation_player.active_clip = clip.name.clone();
                        n.animation_player.clips.push(clip);
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        studio.log_info(format!("Created animation '{name}' ({new_id})"));
                    }
                }
                if let Some(del_id) = delete_anim_clip_id {
                    studio.push_undo();
                    if let Some(n) = studio.scene.node_by_id_mut(sel_id) {
                        let removed_name = n
                            .animation_player
                            .clips
                            .iter()
                            .find(|c| c.id == del_id)
                            .map(|c| c.name.clone());
                        n.animation_player.clips.retain(|c| c.id != del_id);
                        if removed_name.as_deref() == Some(n.animation_player.active_clip.as_str()) {
                            n.animation_player.active_clip = n
                                .animation_player
                                .clips
                                .first()
                                .map(|c| c.name.clone())
                                .unwrap_or_default();
                        }
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        studio.log_info(format!(
                            "Deleted animation clip ({del_id}); ID permanently retired"
                        ));
                    }
                }
                studio.wind_scale_editing = wind_scale_editing_now;
                if let Some(sid) = replay_smoke_form {
                    studio.smoke_replay_form_id = Some(sid);
                }
                if let Some(split_mode) = open_animator_mode {
                    if split_mode {
                        studio.animator_split_mode = true;
                        studio.animator_fullscreen = false;
                    } else {
                        studio.bottom_expanded = true;
                        studio.bottom_tab = BottomTab::Animator;
                    }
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


fn render_extended_3d_node_sections(
    ui: &mut egui::Ui,
    split_x: f32,
    sel_id: u32,
    node: &mut crate::model::SceneNode,
    filter: &str,
    pending_color_picker: &mut Option<(String, ColorTarget, [f32; 3])>,
    replay_smoke_form: &mut Option<u32>,
) -> EditTrack {
    let mut track = EditTrack::default();
    match node.kind {
        NodeKind::Skeleton3D => {
            track.merge(section_bar(ui, "prop_sec_skeleton3d", "Skeleton3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Skin Name") {
                    kv_row(ui, split_x, "Skin Name", |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut node.skeleton.skin_name)
                                .desired_width(ui.available_width().max(48.0)),
                        );
                        if resp.changed() {
                            t.mark_discrete();
                        }
                    });
                }
                if matches_filter(filter, "Root Bone") {
                    kv_row(ui, split_x, "Root Bone", |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut node.skeleton.root_bone_name)
                                .desired_width(ui.available_width().max(48.0)),
                        );
                        if resp.changed() {
                            t.mark_discrete();
                        }
                    });
                }
                if matches_filter(filter, "Bone Count") {
                    kv_row(ui, split_x, "Bone Count", |ui| {
                        ui.label(
                            RichText::new(format!("{}", node.skeleton.bone_count))
                                .size(11.0)
                                .color(Palette::TEXT_SECONDARY),
                        );
                    });
                }
                if matches_filter(filter, "Show Bones") {
                    if kv_checkbox_row(ui, split_x, "Show Bones", &mut node.skeleton.show_bones) {
                        t.mark_discrete();
                    }
                }
                t
            }));
        }
        NodeKind::Bone3D => {
            track.merge(section_bar(ui, "prop_sec_bone3d", "Bone3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Bone Index") {
                    kv_row(ui, split_x, "Bone Index", |ui| {
                        ui.label(
                            RichText::new(format!("{}", node.bone.bone_index))
                                .size(11.0)
                                .color(Palette::TEXT_SECONDARY),
                        );
                    });
                }
                if matches_filter(filter, "Length") {
                    t.merge(kv_drag_row(ui, split_x, "Length", &mut node.bone.length, 0.01..=10.0, 0.02, 2, "m"));
                }
                if matches_filter(filter, "Bind Position") {
                    t.merge(kv_vec3_row(ui, split_x, "Bind Position", &mut node.bone.bind_position, 0.02));
                }
                if matches_filter(filter, "Bind Rotation") {
                    t.merge(kv_vec3_row(ui, split_x, "Bind Rotation", &mut node.bone.bind_rotation_deg, 0.5));
                }
                if matches_filter(filter, "Bind Scale") {
                    t.merge(kv_vec3_row(ui, split_x, "Bind Scale", &mut node.bone.bind_scale, 0.02));
                }
                if matches_filter(filter, "Parent Bone") {
                    t.merge(kv_drag_i32_row(ui, split_x, "Parent Bone", &mut node.bone.parent_bone_index));
                }
                t
            }));
        }

        NodeKind::CharacterBody3D => {}
        NodeKind::Joint3D => {
            track.merge(section_bar(ui, "prop_sec_joint3d", "Joint 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Joint Type") {
                    kv_row(ui, split_x, "Joint Type", |ui| {
                        ComboBox::from_id_salt(("joint_kind", sel_id))
                            .selected_text(node.joint.joint_kind.label())
                            .width(ui.available_width().max(48.0))
                            .show_ui(ui, |ui| {
                                for jk in [
                                    Joint3DKind::Fixed,
                                    Joint3DKind::Hinge,
                                    Joint3DKind::Ball,
                                    Joint3DKind::Slider,
                                    Joint3DKind::Spring,
                                ] {
                                    if ui.selectable_value(&mut node.joint.joint_kind, jk, jk.label()).changed() {
                                        t.mark_discrete();
                                    }
                                }
                            });
                    });
                }
                if matches_filter(filter, "Axis") {
                    t.merge(kv_vec3_row(ui, split_x, "Axis", &mut node.joint.axis, 0.05));
                }
                if matches_filter(filter, "Use Limits") {
                    if kv_checkbox_row(ui, split_x, "Use Limits", &mut node.joint.use_limits) {
                        t.mark_discrete();
                    }
                }
                if node.joint.use_limits {
                    if matches_filter(filter, "Lower Limit") {
                        t.merge(kv_drag_row(ui, split_x, "Lower Limit", &mut node.joint.lower_limit, -180.0..=180.0, 1.0, 1, ""));
                    }
                    if matches_filter(filter, "Upper Limit") {
                        t.merge(kv_drag_row(ui, split_x, "Upper Limit", &mut node.joint.upper_limit, -180.0..=180.0, 1.0, 1, ""));
                    }
                }
                if matches_filter(filter, "Stiffness") {
                    t.merge(kv_drag_row(ui, split_x, "Stiffness", &mut node.joint.stiffness, 0.0..=10000.0, 5.0, 1, ""));
                }
                if matches_filter(filter, "Damping") {
                    t.merge(kv_drag_row(ui, split_x, "Damping", &mut node.joint.damping, 0.0..=1000.0, 1.0, 1, ""));
                }
                if matches_filter(filter, "Breakable") {
                    if kv_checkbox_row(ui, split_x, "Breakable", &mut node.joint.breakable) {
                        t.mark_discrete();
                    }
                }
                if matches_filter(filter, "Break Force") {
                    t.merge(kv_drag_row(ui, split_x, "Break Force", &mut node.joint.break_force, 0.0..=100000.0, 5.0, 1, "N"));
                }
                if matches_filter(filter, "Connected Node") {
                    kv_row(ui, split_x, "Connected Node", |ui| {
                        let mut val = node.joint.connected_node_id.unwrap_or(0);
                        let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0).range(0..=u32::MAX));
                        if resp.changed() {
                            node.joint.connected_node_id = if val == 0 { None } else { Some(val) };
                            t.mark_discrete();
                        }
                    });
                }
                t
            }));
        }
        NodeKind::SpawnPoint => {
            track.merge(section_bar(ui, "prop_sec_spawn_point", "Spawn Point", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Enabled") {
                    if kv_checkbox_row(ui, split_x, "Enabled", &mut node.spawn_point.enabled) {
                        t.mark_discrete();
                    }
                }
                if matches_filter(filter, "Spawn Radius") {
                    t.merge(kv_drag_row(ui, split_x, "Spawn Radius", &mut node.spawn_point.spawn_radius, 0.0..=25.0, 0.1, 2, "m"));
                }
                if matches_filter(filter, "Facing Yaw") {
                    t.merge(kv_drag_row(ui, split_x, "Facing Yaw", &mut node.spawn_point.facing_yaw_deg, -180.0..=180.0, 1.0, 1, "°"));
                }
                if matches_filter(filter, "Team ID") {
                    kv_row(ui, split_x, "Team ID", |ui| {
                        let resp = ui.add(egui::DragValue::new(&mut node.spawn_point.team_id).speed(1.0).range(0..=255));
                        if resp.changed() {
                            t.mark_discrete();
                        }
                    });
                }
                t
            }));
        }
        NodeKind::NavigationRegion3D => {
            track.merge(section_bar(ui, "prop_sec_nav_region", "Navigation Region 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Bounds Size") {
                    t.merge(kv_vec3_row(ui, split_x, "Bounds Size", &mut node.navigation_region.bounds_size, 0.5));
                }
                if matches_filter(filter, "Agent Radius") {
                    t.merge(kv_drag_row(ui, split_x, "Agent Radius", &mut node.navigation_region.agent_radius, 0.1..=5.0, 0.05, 2, "m"));
                }
                if matches_filter(filter, "Agent Height") {
                    t.merge(kv_drag_row(ui, split_x, "Agent Height", &mut node.navigation_region.agent_height, 0.4..=6.0, 0.05, 2, "m"));
                }
                if matches_filter(filter, "Max Slope") {
                    t.merge(kv_drag_row(ui, split_x, "Max Slope", &mut node.navigation_region.max_slope_deg, 5.0..=75.0, 1.0, 0, "°"));
                }
                if matches_filter(filter, "Max Climb") {
                    t.merge(kv_drag_row(ui, split_x, "Max Climb", &mut node.navigation_region.max_climb, 0.05..=5.0, 0.05, 2, "m"));
                }
                if matches_filter(filter, "Cell Size") {
                    t.merge(kv_drag_row(ui, split_x, "Cell Size", &mut node.navigation_region.cell_size, 0.05..=2.0, 0.02, 2, "m"));
                }
                if matches_filter(filter, "Auto Bake") {
                    if kv_checkbox_row(ui, split_x, "Auto Bake", &mut node.navigation_region.auto_bake) {
                        t.mark_discrete();
                    }
                }
                t
            }));
        }
        NodeKind::AudioListener3D => {
            track.merge(section_bar(ui, "prop_sec_audio_listener", "Audio Listener 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Active") {
                    if kv_checkbox_row(ui, split_x, "Active", &mut node.audio_listener.active) {
                        t.mark_discrete();
                    }
                }
                if matches_filter(filter, "Master Gain") {
                    t.merge(kv_drag_row(ui, split_x, "Master Gain", &mut node.audio_listener.master_gain, 0.0..=2.0, 0.02, 2, ""));
                }
                if matches_filter(filter, "Doppler Scale") {
                    t.merge(kv_drag_row(ui, split_x, "Doppler Scale", &mut node.audio_listener.doppler_scale, 0.0..=5.0, 0.05, 2, ""));
                }
                t
            }));
        }
        NodeKind::Billboard3D => {
            track.merge(section_bar(ui, "prop_sec_billboard3d", "Billboard 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Text") {
                    kv_row(ui, split_x, "Text", |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut node.billboard.text)
                                .desired_width(ui.available_width().max(48.0)),
                        );
                        if resp.changed() {
                            t.mark_discrete();
                        }
                    });
                }
                if matches_filter(filter, "Font Size") {
                    t.merge(kv_drag_row(ui, split_x, "Font Size", &mut node.billboard.font_size, 6.0..=128.0, 0.5, 1, "pt"));
                }
                if matches_filter(filter, "Face Camera") {
                    if kv_checkbox_row(ui, split_x, "Face Camera", &mut node.billboard.face_camera) {
                        t.mark_discrete();
                    }
                }
                if matches_filter(filter, "Fixed Screen Size") {
                    if kv_checkbox_row(ui, split_x, "Fixed Screen Size", &mut node.billboard.fixed_screen_size) {
                        t.mark_discrete();
                    }
                }
                if matches_filter(filter, "Max Distance") {
                    t.merge(kv_drag_row(ui, split_x, "Max Distance", &mut node.billboard.max_distance, 1.0..=500.0, 1.0, 0, "m"));
                }
                t
            }));
        }
        NodeKind::WaterVolume3D => {
            track.merge(section_bar(ui, "prop_sec_water3d", "Water Volume 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Size") {
                    t.merge(kv_vec3_row(ui, split_x, "Size", &mut node.water_volume.size, 0.25));
                }
                if matches_filter(filter, "Clarity") {
                    t.merge(kv_drag_row(ui, split_x, "Clarity", &mut node.water_volume.clarity, 0.0..=1.0, 0.02, 2, ""));
                }
                if matches_filter(filter, "Wave Height") {
                    t.merge(kv_drag_row(ui, split_x, "Wave Height", &mut node.water_volume.wave_height, 0.0..=3.0, 0.02, 2, "m"));
                }
                if matches_filter(filter, "Wave Speed") {
                    t.merge(kv_drag_row(ui, split_x, "Wave Speed", &mut node.water_volume.wave_speed, 0.0..=10.0, 0.05, 2, "x"));
                }
                if matches_filter(filter, "Buoyancy") {
                    t.merge(kv_drag_row(ui, split_x, "Buoyancy", &mut node.water_volume.buoyancy_density, 0.0..=5.0, 0.05, 2, ""));
                }
                if matches_filter(filter, "Shallow Color") {
                    kv_row(ui, split_x, "Shallow Color", |ui| {
                        if ui.color_edit_button_rgb(&mut node.water_volume.shallow_color).changed() {
                            t.mark_discrete();
                        }
                    });
                }
                if matches_filter(filter, "Deep Color") {
                    kv_row(ui, split_x, "Deep Color", |ui| {
                        if ui.color_edit_button_rgb(&mut node.water_volume.deep_color).changed() {
                            t.mark_discrete();
                        }
                    });
                }
                t
            }));
        }
        NodeKind::Spline3D => {
            track.merge(section_bar(ui, "prop_sec_spline3d", "Spline 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Closed") {
                    if kv_checkbox_row(ui, split_x, "Closed", &mut node.spline.closed) {
                        t.mark_discrete();
                    }
                }
                if matches_filter(filter, "Tension") {
                    t.merge(kv_drag_row(ui, split_x, "Tension", &mut node.spline.tension, 0.0..=1.0, 0.02, 2, ""));
                }
                if matches_filter(filter, "Subdivisions") {
                    kv_row(ui, split_x, "Subdivisions", |ui| {
                        let resp = ui.add(egui::DragValue::new(&mut node.spline.subdivisions).speed(1.0).range(1..=128));
                        if resp.changed() {
                            t.mark_discrete();
                        }
                    });
                }
                if matches_filter(filter, "Control Points") {
                    kv_row(ui, split_x, "Control Points", |ui| {
                        ui.label(
                            RichText::new(format!("{}", node.spline.points.len()))
                                .size(11.0)
                                .color(Palette::TEXT_SECONDARY),
                        );
                    });
                }
                t
            }));
        }
        NodeKind::FogVolume3D => {
            track.merge(section_bar(ui, "prop_sec_fog_volume", "Fog Volume 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Extents") {
                    t.merge(kv_vec3_row(ui, split_x, "Extents", &mut node.fog_volume.extents, 0.25));
                }
                if matches_filter(filter, "Density") {
                    t.merge(kv_drag_row(ui, split_x, "Density", &mut node.fog_volume.density, 0.0..=5.0, 0.02, 2, ""));
                }
                if matches_filter(filter, "Edge Fade") {
                    t.merge(kv_drag_row(ui, split_x, "Edge Fade", &mut node.fog_volume.edge_fade, 0.0..=1.0, 0.02, 2, ""));
                }
                t
            }));
        }
        NodeKind::VolumetricCloud3D => {
            track.merge(section_bar(ui, "prop_sec_vol_cloud3d", "Volumetric Smoke / Cloud", true, |ui| {
                let mut t = EditTrack::default();
                let sec_hit = matches_filter(filter, "Volumetric")
                    || matches_filter(filter, "Smoke")
                    || matches_filter(filter, "Cloud");
                if sec_hit || matches_filter(filter, "Preset") {
                    kv_row(ui, split_x, "Preset", |ui| {
                        let preset_label = match node.volumetric_cloud.preset {
                            0 => "Tactical Smoke",
                            1 => "Fluffy Cloud",
                            2 => "Room Smoke",
                            3 => "Toxic Cloud",
                            4 => "Steam Vent",
                            _ => "Custom",
                        };
                        let mut chosen = node.volumetric_cloud.preset.min(5);
                        ComboBox::from_id_salt(("vol_cloud_preset", sel_id))
                            .width(ui.available_width().max(48.0))
                            .selected_text(preset_label)
                            .show_ui(ui, |ui| {
                                for (idx, label) in [
                                    (0_u32, "Tactical Smoke"),
                                    (1_u32, "Fluffy Cloud"),
                                    (2_u32, "Room Smoke"),
                                    (3_u32, "Toxic Cloud"),
                                    (4_u32, "Steam Vent"),
                                    (5_u32, "Custom"),
                                ] {
                                    if ui.selectable_value(&mut chosen, idx, label).changed() {
                                        node.volumetric_cloud.apply_preset(chosen);
                                        t.mark_discrete();
                                    }
                                }
                            });
                    });
                }
                if sec_hit || matches_filter(filter, "Shape") {
                    kv_row(ui, split_x, "Shape", |ui| {
                        let shape_label = if node.volumetric_cloud.shape == 0 {
                            "Plume / Puff"
                        } else {
                            "Room / Box"
                        };
                        let mut chosen = node.volumetric_cloud.shape.min(1);
                        ComboBox::from_id_salt(("vol_cloud_shape", sel_id))
                            .width(ui.available_width().max(48.0))
                            .selected_text(shape_label)
                            .show_ui(ui, |ui| {
                                for (idx, label) in [(0_u32, "Plume / Puff"), (1_u32, "Room / Box")] {
                                    if ui.selectable_value(&mut chosen, idx, label).changed() {
                                        node.volumetric_cloud.shape = chosen;
                                        node.volumetric_cloud.preset = 5;
                                        t.mark_discrete();
                                    }
                                }
                            });
                    });
                }
                if sec_hit || matches_filter(filter, "Extents") {
                    let before = node.volumetric_cloud.extents;
                    t.merge(kv_vec3_row(ui, split_x, "Extents", &mut node.volumetric_cloud.extents, 0.2));
                    if node.volumetric_cloud.extents != before {
                        node.volumetric_cloud.preset = 5;
                    }
                }
                if sec_hit || matches_filter(filter, "Density") {
                    let before = node.volumetric_cloud.density;
                    t.merge(kv_drag_row(ui, split_x, "Density", &mut node.volumetric_cloud.density, 0.05..=6.0, 0.05, 2, ""));
                    if (node.volumetric_cloud.density - before).abs() > 1e-6 {
                        node.volumetric_cloud.preset = 5;
                    }
                }
                if sec_hit || matches_filter(filter, "Coverage") {
                    let before = node.volumetric_cloud.coverage;
                    t.merge(kv_drag_row(ui, split_x, "Coverage", &mut node.volumetric_cloud.coverage, 0.05..=0.98, 0.01, 2, ""));
                    if (node.volumetric_cloud.coverage - before).abs() > 1e-6 {
                        node.volumetric_cloud.preset = 5;
                    }
                }
                if sec_hit || matches_filter(filter, "Billow Scale") {
                    let before = node.volumetric_cloud.scale;
                    t.merge(kv_drag_row(ui, split_x, "Billow Scale", &mut node.volumetric_cloud.scale, 0.05..=1.5, 0.01, 2, ""));
                    if (node.volumetric_cloud.scale - before).abs() > 1e-6 {
                        node.volumetric_cloud.preset = 5;
                    }
                }
                if sec_hit || matches_filter(filter, "Edge Softness") {
                    let before = node.volumetric_cloud.edge_softness;
                    t.merge(kv_drag_row(ui, split_x, "Edge Softness", &mut node.volumetric_cloud.edge_softness, 0.05..=0.95, 0.02, 2, ""));
                    if (node.volumetric_cloud.edge_softness - before).abs() > 1e-6 {
                        node.volumetric_cloud.preset = 5;
                    }
                }
                if sec_hit || matches_filter(filter, "Swirl Speed") {
                    let before = node.volumetric_cloud.swirl_speed;
                    t.merge(kv_drag_row(ui, split_x, "Swirl Speed", &mut node.volumetric_cloud.swirl_speed, 0.0..=8.0, 0.05, 2, ""));
                    if (node.volumetric_cloud.swirl_speed - before).abs() > 1e-6 {
                        node.volumetric_cloud.preset = 5;
                    }
                }
                if sec_hit || matches_filter(filter, "Object Reaction") {
                    let before = node.volumetric_cloud.object_interaction;
                    t.merge(kv_drag_row(ui, split_x, "Object Reaction", &mut node.volumetric_cloud.object_interaction, 0.0..=2.0, 0.05, 2, ""));
                    if (node.volumetric_cloud.object_interaction - before).abs() > 1e-6 {
                        node.volumetric_cloud.preset = 5;
                    }
                }
                if sec_hit || matches_filter(filter, "Form") {
                    t.merge(kv_drag_row(ui, split_x, "Form Time", &mut node.volumetric_cloud.form_duration, 0.0..=6.0, 0.1, 2, "s"));
                    kv_row(ui, split_x, "Forming", |ui| {
                        let btn = egui::Button::new(
                            egui::RichText::new("Replay Form").size(10.0),
                        )
                        .min_size(egui::vec2(0.0, 19.0));
                        if ui.add(btn).clicked() {
                            *replay_smoke_form = Some(sel_id);
                        }
                    });
                }
                if sec_hit || matches_filter(filter, "Color") {
                    if kv_color_row(ui, split_x, "Color", node.volumetric_cloud.color) {
                        *pending_color_picker = Some((
                            "Volumetric Smoke Color".to_string(),
                            ColorTarget::NodeVolumetricCloudColor(sel_id),
                            node.volumetric_cloud.color,
                        ));
                    }
                }
                t
            }));
        }
        NodeKind::Occluder3D => {
            track.merge(section_bar(ui, "prop_sec_occluder3d", "Occluder 3D", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Shape") {
                    kv_row(ui, split_x, "Shape", |ui| {
                        ComboBox::from_id_salt(("occluder_shape", sel_id))
                            .selected_text(node.occluder.shape.label())
                            .width(ui.available_width().max(48.0))
                            .show_ui(ui, |ui| {
                                for sh in [
                                    OccluderShapeKind::Box,
                                    OccluderShapeKind::Quad,
                                    OccluderShapeKind::Sphere,
                                    OccluderShapeKind::Mesh,
                                ] {
                                    if ui.selectable_value(&mut node.occluder.shape, sh, sh.label()).changed() {
                                        t.mark_discrete();
                                    }
                                }
                            });
                    });
                }
                if matches_filter(filter, "Extents") {
                    t.merge(kv_vec3_row(ui, split_x, "Extents", &mut node.occluder.extents, 0.1));
                }
                if matches_filter(filter, "Double Sided") {
                    if kv_checkbox_row(ui, split_x, "Double Sided", &mut node.occluder.double_sided) {
                        t.mark_discrete();
                    }
                }
                t
            }));
        }
        NodeKind::WindZone3D => {
            track.merge(section_bar(ui, "prop_sec_wind_zone", "Wind Zone 3D", true, |ui| {
                let mut t = EditTrack::default();
                let wz_hit = matches_filter(filter, "Wind") || matches_filter(filter, "Fan");
                if wz_hit || matches_filter(filter, "Fan Box") || matches_filter(filter, "Range") {
                    if kv_checkbox_row(ui, split_x, "Fan Box (Scale)", &mut node.wind_zone.box_range) {
                        t.mark_discrete();
                    }
                    if node.wind_zone.box_range {
                        kv_row(ui, split_x, "Box Size", |ui| {
                            ui.label(
                                RichText::new("Edit with Scale tool or Transform Scale")
                                    .size(9.5)
                                    .color(Palette::TEXT_MUTED),
                            );
                        });
                    } else {
                        if kv_checkbox_row(ui, split_x, "Directional", &mut node.wind_zone.directional) {
                            t.mark_discrete();
                        }
                        t.merge(kv_drag_row(ui, split_x, "Range", &mut node.wind_zone.radius, 0.5..=200.0, 0.5, 1, "m"));
                    }
                }
                if wz_hit
                    || matches_filter(filter, "Direction")
                    || matches_filter(filter, "Front")
                    || matches_filter(filter, "Back")
                    || matches_filter(filter, "Left")
                    || matches_filter(filter, "Right")
                    || matches_filter(filter, "Top")
                    || matches_filter(filter, "Bottom")
                {
                    kv_row(ui, split_x, "Blow Toward", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            ui.spacing_mut().item_spacing.y = 3.0;
                            let cur = node.wind_zone.direction;
                            for (lbl, dir) in [
                                ("Front", [0.0f32, 0.0, 1.0]),
                                ("Back", [0.0, 0.0, -1.0]),
                                ("Left", [-1.0, 0.0, 0.0]),
                                ("Right", [1.0, 0.0, 0.0]),
                                ("Top", [0.0, 1.0, 0.0]),
                                ("Bottom", [0.0, -1.0, 0.0]),
                            ] {
                                let active = (cur[0] - dir[0]).abs() < 0.05
                                    && (cur[1] - dir[1]).abs() < 0.05
                                    && (cur[2] - dir[2]).abs() < 0.05;
                                let mut btn = egui::Button::new(
                                    egui::RichText::new(lbl).size(9.5),
                                )
                                .min_size(egui::vec2(0.0, 18.0));
                                if active {
                                    btn = btn.fill(Palette::ACCENT.gamma_multiply(0.35));
                                }
                                if ui.add(btn).clicked() {
                                    node.wind_zone.direction = dir;
                                    node.wind_zone.directional = true;
                                    t.mark_discrete();
                                }
                            }
                        });
                    });
                    t.merge(kv_vec3_row(ui, split_x, "Direction", &mut node.wind_zone.direction, 0.05));
                }
                if wz_hit || matches_filter(filter, "Force") || matches_filter(filter, "Strength") {
                    t.merge(kv_drag_row(ui, split_x, "Force", &mut node.wind_zone.strength, 0.0..=80.0, 0.25, 1, "m/s"));
                }
                if wz_hit || matches_filter(filter, "Turbulence") {
                    t.merge(kv_drag_row(ui, split_x, "Turbulence", &mut node.wind_zone.turbulence, 0.0..=5.0, 0.05, 2, ""));
                }
                if wz_hit || matches_filter(filter, "Gust Frequency") {
                    t.merge(kv_drag_row(ui, split_x, "Gust Frequency", &mut node.wind_zone.gust_frequency, 0.0..=10.0, 0.05, 2, "Hz"));
                }
                if wz_hit || matches_filter(filter, "Smoke Carve") || matches_filter(filter, "Hole") {
                    t.merge(kv_drag_row(ui, split_x, "Smoke Carve", &mut node.wind_zone.carve_strength, 0.0..=2.5, 0.05, 2, ""));
                }
                if wz_hit || matches_filter(filter, "Affects") {
                    kv_row(ui, split_x, "Affects", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if ui.checkbox(&mut node.wind_zone.affects_smoke, "Smoke").changed() {
                                t.mark_discrete();
                            }
                            if ui.checkbox(&mut node.wind_zone.affects_particles, "Particles").changed() {
                                t.mark_discrete();
                            }
                            if ui.checkbox(&mut node.wind_zone.affects_physics, "Physics").changed() {
                                t.mark_discrete();
                            }
                        });
                    });
                }
                t
            }));
        }
        NodeKind::AreaLight => {
            track.merge(section_bar(ui, "prop_sec_area_light", "Area Light", true, |ui| {
                let mut t = EditTrack::default();
                if matches_filter(filter, "Shape") {
                    kv_row(ui, split_x, "Shape", |ui| {
                        ComboBox::from_id_salt(("area_light_shape", sel_id))
                            .selected_text(node.area_light.shape.label())
                            .width(ui.available_width().max(48.0))
                            .show_ui(ui, |ui| {
                                for sh in [
                                    AreaLightShape::Rectangle,
                                    AreaLightShape::Disk,
                                    AreaLightShape::Tube,
                                ] {
                                    if ui.selectable_value(&mut node.area_light.shape, sh, sh.label()).changed() {
                                        t.mark_discrete();
                                    }
                                }
                            });
                    });
                }
                if matches_filter(filter, "Width") {
                    t.merge(kv_drag_row(ui, split_x, "Width", &mut node.area_light.width, 0.1..=50.0, 0.1, 2, "m"));
                }
                if matches_filter(filter, "Height") {
                    t.merge(kv_drag_row(ui, split_x, "Height", &mut node.area_light.height, 0.1..=50.0, 0.1, 2, "m"));
                }
                if matches_filter(filter, "Two Sided") {
                    if kv_checkbox_row(ui, split_x, "Two Sided", &mut node.area_light.two_sided) {
                        t.mark_discrete();
                    }
                }
                if matches_filter(filter, "Specular Scale") {
                    t.merge(kv_drag_row(ui, split_x, "Specular Scale", &mut node.area_light.specular_scale, 0.0..=4.0, 0.05, 2, ""));
                }
                t
            }));
        }
        _ => {}
    }
    track
}


#[allow(clippy::too_many_arguments)]
fn render_character_body_section(
    ui: &mut egui::Ui,
    split_x: f32,
    sel_id: u32,
    node: &mut crate::model::SceneNode,
    filter: &str,
) -> EditTrack {
    section_bar(ui, "prop_sec_char_body", "Character Body 3D", true, |ui| {
        let mut t = EditTrack::default();
        if matches_filter(filter, "Collider Shape") || matches_filter(filter, "Character Collider") {
            kv_row(ui, split_x, "Collider Shape", |ui| {
                ComboBox::from_id_salt(("char_collider_shape", sel_id))
                    .selected_text(node.character_body.collider_shape.label())
                    .width(ui.available_width().max(48.0))
                    .show_ui(ui, |ui| {
                        for sh in [
                            CharacterColliderShape::Capsule,
                            CharacterColliderShape::Sphere,
                            CharacterColliderShape::Cylinder,
                        ] {
                            if ui
                                .selectable_value(
                                    &mut node.character_body.collider_shape,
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
        if matches_filter(filter, "Collider Radius") || matches_filter(filter, "Capsule Radius") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Collider Radius",
                &mut node.character_body.capsule_radius,
                0.1..=2.5,
                0.02,
                2,
                "m",
            ));
        }
        if node.character_body.collider_shape != CharacterColliderShape::Sphere
            && (matches_filter(filter, "Collider Height") || matches_filter(filter, "Capsule Height"))
        {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Collider Height",
                &mut node.character_body.capsule_height,
                0.4..=5.0,
                0.05,
                2,
                "m",
            ));
        }
        if matches_filter(filter, "Collider Offset") {
            t.merge(kv_vec3_row(
                ui,
                split_x,
                "Collider Offset",
                &mut node.character_body.collider_offset,
                0.02,
            ));
        }
        if matches_filter(filter, "Move Speed") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Move Speed",
                &mut node.character_body.move_speed,
                0.5..=50.0,
                0.2,
                1,
                "m/s",
            ));
        }
        if matches_filter(filter, "Sprint Multiplier") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Sprint Multiplier",
                &mut node.character_body.sprint_multiplier,
                1.0..=4.0,
                0.05,
                2,
                "x",
            ));
        }
        if matches_filter(filter, "Jump Velocity") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Jump Velocity",
                &mut node.character_body.jump_velocity,
                0.0..=30.0,
                0.2,
                1,
                "m/s",
            ));
        }
        if matches_filter(filter, "Gravity Scale") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Gravity Scale",
                &mut node.character_body.gravity_scale,
                -5.0..=5.0,
                0.05,
                2,
                "x",
            ));
        }
        if matches_filter(filter, "Push Force") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Push Force",
                &mut node.character_body.push_force,
                0.0..=50.0,
                0.25,
                2,
                "N",
            ));
        }
        if matches_filter(filter, "Max Slope") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Max Slope",
                &mut node.character_body.max_slope_deg,
                5.0..=80.0,
                1.0,
                0,
                "°",
            ));
        }
        if matches_filter(filter, "Step Height") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Step Height",
                &mut node.character_body.step_height,
                0.0..=1.5,
                0.02,
                2,
                "m",
            ));
        }
        if matches_filter(filter, "Ground Snap") {
            if kv_checkbox_row(
                ui,
                split_x,
                "Ground Snap",
                &mut node.character_body.ground_snap,
            ) {
                t.mark_discrete();
            }
        }
        t
    })
}

fn render_animation_player_component_section(
    ui: &mut egui::Ui,
    split_x: f32,
    sel_id: u32,
    node: &mut crate::model::SceneNode,
    filter: &str,
    add_anim_clip: &mut bool,
    delete_anim_clip_id: &mut Option<String>,
    open_animator_mode: &mut Option<bool>,
) -> EditTrack {
    let title = format!("Animation Player ({})", node.animation_player.clips.len());
    section_bar(ui, "prop_sec_anim_player", &title, true, |ui| {
        let mut t = EditTrack::default();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui
                .add(
                    Button::new(
                        RichText::new(format!("{} Open BludosMate", icons::CLAPPERBOARD))
                            .size(9.5)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                    .corner_radius(CornerRadius::same(5))
                    .min_size(vec2(0.0, 20.0)),
                )
                .clicked()
            {
                *open_animator_mode = Some(false);
            }
            if ui
                .add(
                    Button::new(
                        RichText::new(format!("{} Split View", icons::COLUMNS_2))
                            .size(9.5)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                    .corner_radius(CornerRadius::same(5))
                    .min_size(vec2(0.0, 20.0)),
                )
                .clicked()
            {
                *open_animator_mode = Some(true);
            }
        });
        ui.add_space(3.0);
        if matches_filter(filter, "Target Skeleton") {
            kv_row(ui, split_x, "Target Skeleton", |ui| {
                let mut val = node.animation_player.target_skeleton_id.unwrap_or(0);
                let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0).range(0..=u32::MAX));
                if resp.changed() {
                    node.animation_player.target_skeleton_id =
                        if val == 0 { None } else { Some(val) };
                    t.mark_discrete();
                }
            });
        }
        if matches_filter(filter, "Active Clip") || matches_filter(filter, "Animation") {
            kv_row(ui, split_x, "Active Clip", |ui| {
                let sel_label = if node.animation_player.active_clip.is_empty() {
                    "(None)"
                } else {
                    node.animation_player.active_clip.as_str()
                };
                ComboBox::from_id_salt(("anim_active_clip", sel_id))
                    .selected_text(sel_label)
                    .width(ui.available_width().max(48.0))
                    .show_ui(ui, |ui| {
                        for clip in &node.animation_player.clips {
                            let lbl = format!("{} ({:.2}s)", clip.name, clip.duration_secs);
                            if ui
                                .selectable_value(
                                    &mut node.animation_player.active_clip,
                                    clip.name.clone(),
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
        if matches_filter(filter, "Autoplay") {
            if kv_checkbox_row(ui, split_x, "Autoplay", &mut node.animation_player.autoplay) {
                t.mark_discrete();
            }
        }
        if matches_filter(filter, "Looping") {
            if kv_checkbox_row(ui, split_x, "Looping", &mut node.animation_player.looping) {
                t.mark_discrete();
            }
        }
        if matches_filter(filter, "Speed Scale") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Speed Scale",
                &mut node.animation_player.speed_scale,
                0.0..=5.0,
                0.05,
                2,
                "x",
            ));
        }
        if matches_filter(filter, "Blend Time") {
            t.merge(kv_drag_row(
                ui,
                split_x,
                "Blend Time",
                &mut node.animation_player.blend_time,
                0.0..=2.0,
                0.02,
                2,
                "s",
            ));
        }
        if matches_filter(filter, "Clips") || matches_filter(filter, "Animation") {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Clips ({})", node.animation_player.clips.len()))
                        .size(9.5)
                        .strong()
                        .color(Palette::TEXT_MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("{} New Clip", icons::PLUS))
                                    .size(9.5)
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(vec2(0.0, 18.0)),
                        )
                        .clicked()
                    {
                        *add_anim_clip = true;
                    }
                });
            });
            ui.add_space(2.0);
            if node.animation_player.clips.is_empty() {
                ui.label(
                    RichText::new("No animation clips yet.")
                        .size(9.5)
                        .color(Palette::TEXT_MUTED),
                );
            } else {
                let mut select_clip: Option<String> = None;
                for clip in &node.animation_player.clips {
                    let is_active = node.animation_player.active_clip == clip.name;
                    let fill = if is_active {
                        Color32::from_rgb(33, 36, 45)
                    } else {
                        Palette::BG_INPUT
                    };
                    let stroke_col = if is_active {
                        Color32::from_rgb(72, 78, 94)
                    } else {
                        Palette::BORDER
                    };
                    Frame::new()
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, stroke_col))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(6, 4))
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 2.0).max(40.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(&clip.name)
                                                .size(10.0)
                                                .color(if is_active {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_SECONDARY
                                                }),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    select_clip = Some(clip.name.clone());
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add_sized(
                                            vec2(16.0, 16.0),
                                            Button::new(
                                                RichText::new(icons::TRASH_2)
                                                    .size(9.5)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("Delete clip (retires ID permanently)")
                                        .clicked()
                                    {
                                        *delete_anim_clip_id = Some(clip.id.clone());
                                    }
                                    let status = if clip.is_temp { "temp" } else { ".anim" };
                                    ui.label(
                                        RichText::new(format!("{}f · {status}", clip.frame_count))
                                            .size(8.5)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                });
                            });
                            if !clip.id.is_empty() {
                                ui.add(
                                    Label::new(
                                        RichText::new(format!("ID: {}", clip.id))
                                            .size(8.5)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .selectable(false),
                                );
                            }
                        });
                    ui.add_space(2.0);
                }
                if let Some(name) = select_clip {
                    node.animation_player.active_clip = name;
                    t.mark_discrete();
                }
            }
        }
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
        if let Some(ref src) = node.prefab_source {
            if matches_filter(filter, "Prefab Source") {
                kv_row(ui, split_x, "Prefab Source", |ui| {
                    ui.add(
                        Label::new(
                            RichText::new(src.as_str())
                                .size(10.0)
                                .color(Palette::TEXT_SECONDARY),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
            }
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
        if node.kind != NodeKind::Environment {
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

    let cloud_matches = matches_filter(filter, "Volumetric Clouds")
        || matches_filter(filter, "Enable Clouds")
        || matches_filter(filter, "Preset")
        || matches_filter(filter, "Coverage")
        || matches_filter(filter, "Density")
        || matches_filter(filter, "Base Altitude")
        || matches_filter(filter, "Thickness")
        || matches_filter(filter, "Cloud Scale")
        || matches_filter(filter, "Wind Speed")
        || matches_filter(filter, "Object Reaction")
        || matches_filter(filter, "Silver Lining")
        || matches_filter(filter, "Cloud Color")
        || matches_filter(filter, "Sun Rays")
        || matches_filter(filter, "God Rays");

    if cloud_matches {
        track.merge(section_bar(
            ui,
            "prop_sec_volumetric_clouds",
            "Volumetric Clouds",
            true,
            |ui| {
                let mut t = EditTrack::default();
                let cloud_section_hit = matches_filter(filter, "Volumetric Clouds")
                    || matches_filter(filter, "Clouds");

                if cloud_section_hit || matches_filter(filter, "Enable Clouds") {
                    if kv_checkbox_row(
                        ui,
                        split_x,
                        "Enable Clouds",
                        &mut env.volumetric_clouds.enabled,
                    ) {
                        t.mark_discrete();
                    }
                }

                if env.volumetric_clouds.enabled {
                    if cloud_section_hit || matches_filter(filter, "Preset") {
                        kv_row(ui, split_x, "Preset", |ui| {
                            let preset_label = match env.volumetric_clouds.preset {
                                0 => "Cumulus",
                                1 => "Low Mist",
                                2 => "Storm",
                                3 => "Sunset Deck",
                                _ => "Custom",
                            };
                            let mut chosen = env.volumetric_clouds.preset.min(4);
                            ComboBox::from_id_salt("env_vol_clouds_preset")
                                .width(ui.available_width().max(48.0))
                                .selected_text(preset_label)
                                .show_ui(ui, |ui| {
                                    for (idx, label) in [
                                        (0_u32, "Cumulus"),
                                        (1_u32, "Low Mist"),
                                        (2_u32, "Storm"),
                                        (3_u32, "Sunset Deck"),
                                        (4_u32, "Custom"),
                                    ] {
                                        if ui.selectable_value(&mut chosen, idx, label).changed() {
                                            env.volumetric_clouds.apply_preset(chosen);
                                            t.mark_discrete();
                                        }
                                    }
                                });
                        });
                    }

                    if cloud_section_hit || matches_filter(filter, "Coverage") {
                        let before = env.volumetric_clouds.coverage;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Coverage",
                            &mut env.volumetric_clouds.coverage,
                            0.05..=0.98,
                            0.01,
                            2,
                            "",
                        ));
                        if (env.volumetric_clouds.coverage - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Density") {
                        let before = env.volumetric_clouds.density;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Density",
                            &mut env.volumetric_clouds.density,
                            0.1..=3.0,
                            0.02,
                            2,
                            "",
                        ));
                        if (env.volumetric_clouds.density - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Base Altitude") {
                        let before = env.volumetric_clouds.base_altitude;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Base Altitude",
                            &mut env.volumetric_clouds.base_altitude,
                            -10.0..=80.0,
                            0.25,
                            1,
                            "m",
                        ));
                        if (env.volumetric_clouds.base_altitude - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Thickness") {
                        let before = env.volumetric_clouds.thickness;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Thickness",
                            &mut env.volumetric_clouds.thickness,
                            2.0..=50.0,
                            0.25,
                            1,
                            "m",
                        ));
                        if (env.volumetric_clouds.thickness - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Cloud Scale") {
                        let before = env.volumetric_clouds.scale;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Cloud Scale",
                            &mut env.volumetric_clouds.scale,
                            0.015..=0.20,
                            0.002,
                            3,
                            "",
                        ));
                        if (env.volumetric_clouds.scale - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Wind Speed") {
                        let before = env.volumetric_clouds.wind_speed;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Wind Speed",
                            &mut env.volumetric_clouds.wind_speed,
                            0.0..=15.0,
                            0.1,
                            1,
                            "m/s",
                        ));
                        if (env.volumetric_clouds.wind_speed - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Object Reaction") {
                        let before = env.volumetric_clouds.object_interaction;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Object Reaction",
                            &mut env.volumetric_clouds.object_interaction,
                            0.0..=2.0,
                            0.05,
                            2,
                            "",
                        ));
                        if (env.volumetric_clouds.object_interaction - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Silver Lining") {
                        let before = env.volumetric_clouds.silver_lining;
                        t.merge(kv_drag_row(
                            ui,
                            split_x,
                            "Silver Lining",
                            &mut env.volumetric_clouds.silver_lining,
                            0.0..=1.5,
                            0.05,
                            2,
                            "",
                        ));
                        if (env.volumetric_clouds.silver_lining - before).abs() > 1e-6 {
                            env.volumetric_clouds.preset = 4;
                        }
                    }

                    if cloud_section_hit || matches_filter(filter, "Cloud Color") {
                        if kv_color_row(ui, split_x, "Cloud Color", env.volumetric_clouds.color) {
                            *pending_color_picker = Some((
                                "Volumetric Cloud Color".to_string(),
                                ColorTarget::EnvVolumetricCloudColor,
                                env.volumetric_clouds.color,
                            ));
                        }
                    }

                    if cloud_section_hit
                        || matches_filter(filter, "Sun Rays")
                        || matches_filter(filter, "God Rays")
                    {
                        if kv_checkbox_row(
                            ui,
                            split_x,
                            "Sun Rays Through Clouds",
                            &mut env.volumetric_fog.cloud_god_rays,
                        ) {
                            if env.volumetric_fog.cloud_god_rays {
                                env.volumetric_clouds.enabled = true;
                            }
                            t.mark_discrete();
                        }
                        if env.volumetric_fog.cloud_god_rays {
                            t.merge(kv_drag_row(
                                ui,
                                split_x,
                                "Sun Ray Strength",
                                &mut env.volumetric_fog.cloud_god_ray_strength,
                                0.0..=2.5,
                                0.05,
                                2,
                                "",
                            ));
                        }
                    }
                }
                t
            },
        ));
    }

    let gi_matches = matches_filter(filter, "Global Illumination")
        || matches_filter(filter, "GI")
        || matches_filter(filter, "Bounce")
        || matches_filter(filter, "Probe")
        || matches_filter(filter, "Sky Strength")
        || matches_filter(filter, "Ambient");
    if gi_matches {
        let env = &mut studio.scene.environment;
        track.merge(section_bar(
            ui,
            "prop_sec_global_illumination",
            "Global Illumination",
            true,
            |ui| {
                let mut t = EditTrack::default();
                let gi = &mut env.global_illumination;
                let gi_hit = matches_filter(filter, "Global Illumination")
                    || matches_filter(filter, "GI");
                if gi_hit || matches_filter(filter, "Enable") {
                    if kv_checkbox_row(ui, split_x, "Enable GI", &mut gi.enabled) {
                        t.mark_discrete();
                    }
                }
                if gi_hit || matches_filter(filter, "Preset") {
                    let cur_preset = gi.detect_preset();
                    kv_row(ui, split_x, "GI Preset", |ui| {
                        ComboBox::from_id_salt("gi_preset_combo")
                            .width(ui.available_width().max(48.0))
                            .selected_text(cur_preset.label())
                            .show_ui(ui, |ui| {
                                for &preset in crate::model::GiPreset::SELECTABLE {
                                    if ui.selectable_label(cur_preset == preset, preset.label()).clicked() {
                                        gi.apply_preset(preset);
                                        t.mark_discrete();
                                    }
                                }
                            });
                    });
                }
                if gi.enabled {
                    if gi_hit || matches_filter(filter, "Intensity") {
                        t.merge(kv_drag_row(ui, split_x, "Intensity", &mut gi.intensity, 0.0..=3.0, 0.05, 2, ""));
                    }
                    if gi_hit || matches_filter(filter, "Bounce Strength") {
                        t.merge(kv_drag_row(ui, split_x, "Bounce Strength", &mut gi.bounce_strength, 0.0..=2.0, 0.05, 2, ""));
                    }
                    if gi_hit || matches_filter(filter, "Multi-Bounce") {
                        if kv_checkbox_row(ui, split_x, "Multi-Bounce", &mut gi.multi_bounce) {
                            t.mark_discrete();
                        }
                    }
                    if gi_hit || matches_filter(filter, "Sky Strength") {
                        t.merge(kv_drag_row(ui, split_x, "Sky Strength", &mut gi.sky_strength, 0.0..=2.5, 0.05, 2, ""));
                    }
                    if gi_hit || matches_filter(filter, "Sun Bounce") {
                        t.merge(kv_drag_row(ui, split_x, "Sun Bounce", &mut gi.sun_bounce, 0.0..=2.5, 0.05, 2, ""));
                    }
                    if gi_hit || matches_filter(filter, "Ground Factor") {
                        t.merge(kv_drag_row(ui, split_x, "Ground Factor", &mut gi.ground_factor, 0.0..=1.5, 0.05, 2, ""));
                    }
                    if gi_hit || matches_filter(filter, "Bounce Albedo") {
                        t.merge(kv_drag_row(ui, split_x, "Bounce Albedo", &mut gi.bounce_albedo, 0.0..=1.0, 0.02, 2, ""));
                    }
                    if gi_hit || matches_filter(filter, "Ambient") {
                        t.merge(kv_drag_row(ui, split_x, "Ambient Fill", &mut gi.ambient, 0.0..=1.5, 0.02, 2, ""));
                    }
                    if gi_hit || matches_filter(filter, "Probe Range") {
                        t.merge(kv_drag_row(ui, split_x, "Probe Range", &mut gi.probe_range, 6.0..=64.0, 0.5, 1, "m"));
                    }
                }
                t
            },
        ));
    }

    let mut open_shader_studio: Option<usize> = None;
    {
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
                            1 => "ACES Filmic",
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
                                t.discrete(ui.selectable_value(&mut pp.tonemap_mode, 1, "ACES Filmic"));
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
                        ui.set_min_width(172.0);
                        if ui.button("Ambient Occlusion (GTAO)").clicked() {
                            pp.ao_enabled = true;
                            t.mark_discrete();
                        }
                        if ui.button("Bloom").clicked() {
                            pp.bloom_enabled = true;
                            t.mark_discrete();
                        }
                        if ui.button("Lens Flares").clicked() {
                            pp.flare_enabled = true;
                            t.mark_discrete();
                        }
                        if ui.button("Auto Exposure").clicked() {
                            pp.auto_exposure_enabled = true;
                            t.mark_discrete();
                        }
                        if ui.button("Lens Distortion").clicked() {
                            pp.lens_distortion_enabled = true;
                            t.mark_discrete();
                        }
                        if ui.button("Vignette").clicked() {
                            pp.vignette_enabled = true;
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
                t.merge(render_fx_cards(pp, ui, split_x, filter, &mut open_shader_studio));
                t
            },
        ));
    }
    if let Some(pass_idx) = open_shader_studio {
        studio.shader_mode_active = true;
        studio.script_mode_active = false;
        studio.ui_mode_active = false;
        studio.top_ribbon_tab = 4;
        if pass_idx < studio.scene.post_process.custom_passes.len() {
            studio.shader_studio.selected_pass = pass_idx;
        }
    }

    track
}

fn render_fx_cards(
    pp: &mut PostProcessSettings,
    ui: &mut egui::Ui,
    split_x: f32,
    filter: &str,
    open_shader_studio: &mut Option<usize>,
) -> EditTrack {
    let mut track = EditTrack::default();
    if matches_filter(filter, "Bloom") {
        track.merge(fx_card(ui, "Bloom", &mut pp.bloom_enabled, |ui| {
            let mut t = EditTrack::default();
            kv_row(ui, split_x, "Quality", |ui| {
                let labels = ["Low", "Medium", "High"];
                let cur = (pp.bloom_quality as usize).min(2);
                ComboBox::from_id_salt("pp_bloom_quality_combo")
                    .width(ui.available_width().max(64.0))
                    .selected_text(labels[cur])
                    .show_ui(ui, |ui| {
                        for (idx, lbl) in labels.iter().enumerate() {
                            if ui.selectable_label(cur == idx, *lbl).clicked() {
                                pp.bloom_quality = idx as u8;
                                t.mark_discrete();
                            }
                        }
                    });
            });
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
            t.merge(fx_slider(
                ui,
                split_x,
                "Radius",
                &mut pp.bloom_radius,
                0.5..=2.5,
            ));
            t
        }));
    }
    if pp.flare_enabled && matches_filter(filter, "Lens Flares") {
        track.merge(fx_card(ui, "Lens Flares", &mut pp.flare_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_slider(
                ui,
                split_x,
                "Intensity",
                &mut pp.flare_intensity,
                0.0..=4.0,
            ));
            t.merge(fx_slider(
                ui,
                split_x,
                "Threshold",
                &mut pp.flare_threshold,
                0.1..=8.0,
            ));
            t
        }));
    }
    if matches_filter(filter, "Auto Exposure") {
        track.merge(fx_card(ui, "Auto Exposure", &mut pp.auto_exposure_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_slider(
                ui,
                split_x,
                "Speed",
                &mut pp.auto_exposure_speed,
                0.2..=8.0,
            ));
            t.merge(fx_slider(
                ui,
                split_x,
                "Min EV",
                &mut pp.auto_exposure_min_ev,
                -4.0..=0.0,
            ));
            t.merge(fx_slider(
                ui,
                split_x,
                "Max EV",
                &mut pp.auto_exposure_max_ev,
                0.0..=4.0,
            ));
            t
        }));
    }
    if pp.lens_distortion_enabled
        && (matches_filter(filter, "Lens Distortion") || matches_filter(filter, "Fisheye"))
    {
        track.merge(fx_card(
            ui,
            "Lens Distortion",
            &mut pp.lens_distortion_enabled,
            |ui| {
                fx_slider(
                    ui,
                    split_x,
                    "Distortion",
                    &mut pp.lens_distortion,
                    -1.0..=1.0,
                )
            },
        ));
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
            t.merge(fx_slider(
                ui,
                split_x,
                "Roundness",
                &mut pp.vignette_roundness,
                0.05..=2.0,
            ));
            kv_row(ui, split_x, "Tint", |ui| {
                if ui.color_edit_button_rgb(&mut pp.vignette_color).changed() {
                    t.changed = true;
                    t.record_undo = true;
                }
            });
            t
        }));
    }
    if pp.ao_enabled
        && (matches_filter(filter, "Ambient Occlusion")
            || matches_filter(filter, "AO")
            || matches_filter(filter, "SSAO")
            || matches_filter(filter, "GTAO"))
    {
        track.merge(fx_card(
            ui,
            "Ambient Occlusion (GTAO)",
            &mut pp.ao_enabled,
            |ui| {
                let mut t = EditTrack::default();
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Intensity",
                    &mut pp.ao_intensity,
                    0.0..=2.0,
                ));
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Radius",
                    &mut pp.ao_radius,
                    0.1..=3.0,
                ));
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Bias",
                    &mut pp.ao_bias,
                    0.0..=0.25,
                ));
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Contrast",
                    &mut pp.ao_power,
                    0.25..=4.0,
                ));
                t
            },
        ));
    }
    if pp.chroma_enabled && matches_filter(filter, "Chromatic Aberration") {
        track.merge(fx_card(
            ui,
            "Chromatic Aberration",
            &mut pp.chroma_enabled,
            |ui| {
                let mut t = EditTrack::default();
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Intensity",
                    &mut pp.chroma_intensity,
                    0.0..=1.0,
                ));
                t.merge(fx_slider(
                    ui,
                    split_x,
                    "Start Offset",
                    &mut pp.chroma_start_offset,
                    0.0..=0.95,
                ));
                t
            },
        ));
    }
    if pp.grain_enabled && matches_filter(filter, "Film Grain") {
        track.merge(fx_card(ui, "Film Grain", &mut pp.grain_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_slider(
                ui,
                split_x,
                "Intensity",
                &mut pp.grain_intensity,
                0.0..=1.0,
            ));
            t.merge(fx_slider(
                ui,
                split_x,
                "Size",
                &mut pp.grain_size,
                0.5..=4.0,
            ));
            t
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
            t.merge(fx_slider(
                ui,
                split_x,
                "Max Blur",
                &mut pp.dof_max_blur,
                0.1..=3.0,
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
                t.merge(fx_slider(ui, split_x, "Vibrance", &mut pp.vibrance, -1.0..=1.0));
                t.merge(fx_slider(ui, split_x, "Shadows", &mut pp.grade_shadows, -1.0..=1.0));
                t.merge(fx_slider(ui, split_x, "Midtones", &mut pp.grade_midtones, -1.0..=1.0));
                t.merge(fx_slider(ui, split_x, "Highlights", &mut pp.grade_highlights, -1.0..=1.0));
                kv_row(ui, split_x, "Gamma RGB", |ui| {
                    if ui.color_edit_button_rgb(&mut pp.grade_gamma).changed() {
                        t.changed = true;
                        t.record_undo = true;
                    }
                });
                kv_row(ui, split_x, "Gain RGB", |ui| {
                    if ui.color_edit_button_rgb(&mut pp.grade_gain).changed() {
                        t.changed = true;
                        t.record_undo = true;
                    }
                });
                t.merge(fx_slider(ui, split_x, "Offset R", &mut pp.grade_offset[0], -0.5..=0.5));
                t.merge(fx_slider(ui, split_x, "Offset G", &mut pp.grade_offset[1], -0.5..=0.5));
                t.merge(fx_slider(ui, split_x, "Offset B", &mut pp.grade_offset[2], -0.5..=0.5));
                t
            },
        ));
    }
    if pp.tonemap_mode == 1
        && (matches_filter(filter, "ACES") || matches_filter(filter, "Film") || matches_filter(filter, "Tonemap"))
    {
        ui.add_space(4.0);
        egui::CollapsingHeader::new(
            RichText::new("Film Curve (ACES)")
                .size(11.0)
                .strong()
                .color(Palette::TEXT_PRIMARY),
        )
        .default_open(false)
        .show(ui, |ui| {
            track.merge(fx_slider(ui, split_x, "Slope", &mut pp.aces_slope, 0.2..=2.0));
            track.merge(fx_slider(ui, split_x, "Toe", &mut pp.aces_toe, 0.05..=1.5));
            track.merge(fx_slider(ui, split_x, "Shoulder", &mut pp.aces_shoulder, 0.05..=1.5));
            track.merge(fx_slider(ui, split_x, "Black Clip", &mut pp.aces_black_clip, 0.0..=0.5));
            track.merge(fx_slider(ui, split_x, "White Clip", &mut pp.aces_white_clip, 0.0..=0.5));
        });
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
    if matches_filter(filter, "Custom Shaders") || matches_filter(filter, "WGSL") || matches_filter(filter, "Shader") || matches_filter(filter, "Post") {
        ui.add_space(6.0);
        egui::CollapsingHeader::new(
            RichText::new("Custom Shaders (WGSL & Node Graph)")
                .size(12.0)
                .strong()
                .color(Color32::from_rgb(230, 232, 238)),
        )
        .default_open(!pp.custom_passes.is_empty())
        .show(ui, |ui| {
            let open_btn = ui.add_sized(
                vec2(ui.available_width(), 24.0),
                Button::new(
                    RichText::new("Open Shader Studio")
                        .size(10.5)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(Palette::BG_ACTIVE)
                .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                .corner_radius(CornerRadius::same(4)),
            );
            if open_btn.clicked() {
                *open_shader_studio = Some(0);
            }
            ui.add_space(4.0);
            let mut remove_idx: Option<usize> = None;
            for (idx, pass) in pp.custom_passes.iter_mut().enumerate() {
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgb(18, 20, 26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .corner_radius(5.0)
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut pass.enabled, "").changed() {
                                track.changed = true;
                                track.record_undo = true;
                            }
                            let icon = if pass.use_graph {
                                icons::GIT_BRANCH
                            } else {
                                icons::FILE_CODE_2
                            };
                            let fname = crate::shader_studio::shader_file_display_name(pass);
                            ui.label(
                                RichText::new(format!("{icon}  {fname}"))
                                    .size(10.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button(icons::TRASH_2).clicked() {
                                    remove_idx = Some(idx);
                                }
                                if ui.small_button(format!("{} Edit", icons::CODE_2)).clicked() {
                                    *open_shader_studio = Some(idx);
                                }
                            });
                        });
                        let decls = crate::shader_studio::parse_wgsl_param_decls(&pass.wgsl_code);
                        if !decls.is_empty() {
                            ui.add_space(3.0);
                            for decl in &decls {
                                ui.horizontal(|ui| {
                                    let lbl = decl.label.as_str();
                                    track.merge(fx_slider(
                                        ui,
                                        split_x,
                                        lbl,
                                        &mut pass.params[decl.slot],
                                        decl.min_val..=decl.max_val,
                                    ));
                                });
                            }
                            ui.add_space(2.0);
                            if ui.small_button(format!("{} Reset", icons::REFRESH_CW)).clicked() {
                                for d in &decls {
                                    pass.params[d.slot] = d.default_val;
                                }
                                track.changed = true;
                                track.record_undo = true;
                            }
                        } else {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("No @param variables exposed in this shader.")
                                    .size(9.5)
                                    .color(Palette::TEXT_MUTED),
                            );
                        }
                    });
            }
            if let Some(ri) = remove_idx {
                pp.custom_passes.remove(ri);
                track.changed = true;
                track.record_undo = true;
            }
        });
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
                let title_w = (ui.available_width() - 24.0).max(40.0);
                ui.allocate_ui_with_layout(
                    vec2(title_w, 16.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        if ui.checkbox(enabled, "").changed() {
                            track.mark_discrete();
                        }
                        ui.add(
                            Label::new(
                                RichText::new(title)
                                    .size(10.0)
                                    .strong()
                                    .color(if *enabled {
                                        Palette::TEXT_PRIMARY
                                    } else {
                                        Palette::TEXT_MUTED
                                    }),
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
            if *enabled {
                ui.add_space(2.0);
                track.merge(body(ui));
            }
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
                    NodeKind::Environment | NodeKind::Script
                )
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

    if mesh_ids.len() >= 2 {
        let mut multi_csg_op: Option<CsgOperation> = None;
        Frame::new()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(7, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!("CSG / Union ({} meshes -> Bake Standalone)", mesh_ids.len()))
                        .size(9.5)
                        .strong()
                        .color(Palette::TEXT_PRIMARY),
                );
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (label, op) in [
                        ("Union", CsgOperation::Union),
                        ("Subtract", CsgOperation::Subtract),
                        ("Intersect", CsgOperation::Intersect),
                    ] {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(label)
                                        .size(9.5)
                                        .color(Palette::BG_DEEP),
                                )
                                .fill(Palette::TEXT_PRIMARY)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .clicked()
                        {
                            multi_csg_op = Some(op);
                        }
                    }
                });
            });
        ui.add_space(4.0);
        if let Some(op) = multi_csg_op {
            let primary_id = mesh_ids[0];
            if let Err(err) = studio.apply_csg_and_bake(primary_id, Some(op)) {
                studio.log_warn(format!("CSG {}: {err}", op.display_name()));
            }
            ui.ctx().request_repaint();
            return;
        }
    }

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
                            let res = fx_slider(ui, split_x, label, &mut estr, 0.0..=100.0);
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
    fn environment_inspector_renders_volumetric_fog_without_gi() {
        let (mut studio, dir) = test_studio("env_volumetric_no_gi");
        let env_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Environment)
            .map(|n| n.id)
            .expect("env node");
        studio.selected_node_id = Some(env_id);
        studio.scene.selected_ids = vec![env_id];
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 1600.0))),
            ..Default::default()
        };
        let collect_texts = |out: &egui::FullOutput| -> Vec<String> {
            let mut texts = Vec::new();
            for clipped in &out.shapes {
                fn walk(shape: &egui::Shape, acc: &mut Vec<String>) {
                    match shape {
                        egui::Shape::Text(t) => acc.push(t.galley.text().to_string()),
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
        let out = ctx.run(raw, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 1600.0));
                render_properties_card_with_all_assets(&mut studio, ui, rect, &[], &[], &[]);
            });
        });
        let texts = collect_texts(&out);
        assert!(texts.iter().any(|t| t.contains("Volumetric Fog")));
        assert!(texts.iter().any(|t| t == "Enable Volumetric"));
        assert!(texts.iter().any(|t| t.contains("Post-Process")));
        assert!(!texts.iter().any(|t| t == "GI Intensity"));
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
        0.0..=100.0,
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
    let depth_active = mat.clearcoat > 1e-4
        || mat.subsurface > 1e-4
        || mat.transmission > 1e-4
        || mat.anisotropy.abs() > 1e-4
        || mat.foliage_wind_sway > 1e-4
        || mat.detail_strength > 1e-4;
    egui::CollapsingHeader::new("Surface Depth")
        .id_salt((id_prefix, "surface_depth", sel_id))
        .default_open(depth_active)
        .show(ui, |ui| {
            kv_row(ui, split_x, "Preset", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for preset in crate::model::PbrSurfacePreset::ALL {
                        if ui.small_button(preset.label()).clicked() {
                            mat.apply_surface_preset(preset);
                            t.mark_discrete();
                        }
                    }
                });
            });
            t.merge(fx_slider(ui, split_x, "Clearcoat", &mut mat.clearcoat, 0.0..=1.0));
            if mat.clearcoat > 0.001 {
                t.merge(fx_slider(ui, split_x, "Coat Roughness", &mut mat.clearcoat_roughness, 0.04..=1.0));
            }
            t.merge(fx_slider(ui, split_x, "Subsurface", &mut mat.subsurface, 0.0..=1.0));
            t.merge(fx_slider(ui, split_x, "Transmission", &mut mat.transmission, 0.0..=1.0));
            t.merge(fx_slider(ui, split_x, "Anisotropy", &mut mat.anisotropy, -1.0..=1.0));
            t.merge(fx_slider(ui, split_x, "Wind Sway", &mut mat.foliage_wind_sway, 0.0..=2.0));
            t.merge(fx_slider(ui, split_x, "Detail Strength", &mut mat.detail_strength, 0.0..=1.0));
            if mat.detail_strength > 0.001 {
                t.merge(kv_drag_row(ui, split_x, "Detail Scale", &mut mat.detail_scale, 1.0..=64.0, 0.5, 1, ""));
            }
        });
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


/// Real-time 16:9 Camera3D Perspective/Orthographic viewfinder preview inside the Properties panel.
fn render_camera3d_perspective_preview(
    ui: &mut egui::Ui,
    cam_pos: [f32; 3],
    cam_rot_deg: [f32; 3],
    cam: &crate::model::CameraProps,
    scene_objs: &[([f32; 3], [f32; 3], Color32, bool)],
) {
    let avail_w = ui.available_width().max(140.0);
    let preview_h = (avail_w * 9.0 / 16.0).clamp(96.0, 152.0);
    let (rect, _) = ui.allocate_exact_size(vec2(avail_w, preview_h), Sense::hover());
    let p = ui.painter_at(rect);

    // Background clear color
    let bg = Color32::from_rgb(
        (cam.clear_color[0].clamp(0.0, 1.0) * 255.0) as u8,
        (cam.clear_color[1].clamp(0.0, 1.0) * 255.0) as u8,
        (cam.clear_color[2].clamp(0.0, 1.0) * 255.0) as u8,
    );
    p.rect_filled(rect, CornerRadius::same(6), bg);

    // Build camera basis (YXZ Euler, right-handed, looking down -Z) matching PlaytestCameraOverride
    let pitch = cam_rot_deg[0].to_radians();
    let yaw = cam_rot_deg[1].to_radians();
    let roll = cam_rot_deg[2].to_radians();
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let (sr, cr) = roll.sin_cos();
    // R = Ry(yaw) * Rx(pitch) * Rz(roll)
    let right = [
        cy * cr + sy * sp * sr,
        cp * sr,
        -sy * cr + cy * sp * sr,
    ];
    let up = [
        -cy * sr + sy * sp * cr,
        cp * cr,
        sy * sr + cy * sp * cr,
    ];
    let forward = [
        -sy * cp,
        sp,
        -cy * cp,
    ];

    let aspect = (rect.width() / rect.height().max(1.0)).max(0.2);
    let near = cam.near_clip.clamp(0.01, 10.0);
    let far = cam.far_clip.clamp(0.5, 5000.0).max(near + 0.1);
    let tan_half_fov = (cam.fov_deg.clamp(20.0, 120.0).to_radians() * 0.5).tan().max(0.05);
    let ortho_half_h = cam.ortho_size.clamp(0.1, 200.0);
    let ortho_half_w = ortho_half_h * aspect;

    let to_cam = |w: [f32; 3]| -> [f32; 3] {
        let d = [w[0] - cam_pos[0], w[1] - cam_pos[1], w[2] - cam_pos[2]];
        let cx = d[0] * right[0] + d[1] * right[1] + d[2] * right[2];
        let cy_v = d[0] * up[0] + d[1] * up[1] + d[2] * up[2];
        let cz = d[0] * forward[0] + d[1] * forward[1] + d[2] * forward[2];
        [cx, cy_v, cz]
    };

    let project_cam = |c: [f32; 3]| -> Option<egui::Pos2> {
        if c[2] < near || c[2] > far {
            return None;
        }
        let (ndc_x, ndc_y) = if cam.orthographic {
            (c[0] / ortho_half_w, c[1] / ortho_half_h)
        } else {
            let denom_y = c[2] * tan_half_fov;
            let denom_x = denom_y * aspect;
            (c[0] / denom_x, c[1] / denom_y)
        };
        let sx = rect.center().x + ndc_x * (rect.width() * 0.5);
        let sy_p = rect.center().y - ndc_y * (rect.height() * 0.5);
        Some(pos2(sx, sy_p))
    };

    // Subtle ground horizon tint when horizon is visible
    let horizon_y = rect.center().y + (forward[1] / tan_half_fov) * (rect.height() * 0.5);
    if horizon_y < rect.bottom() {
        let ground_top = horizon_y.clamp(rect.top(), rect.bottom());
        let ground_rect = Rect::from_min_max(pos2(rect.left(), ground_top), rect.max);
        p.rect_filled(
            ground_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(12, 16, 22, 72),
        );
    }

    // Draw world Y=0 ground grid lines
    let grid_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(140, 170, 210, 42));
    let axis_x_stroke = Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(239, 68, 68, 120));
    let axis_z_stroke = Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(59, 130, 246, 120));
    let draw_clipped_seg = |a_w: [f32; 3], b_w: [f32; 3], stroke: Stroke| {
        let mut a = to_cam(a_w);
        let mut b = to_cam(b_w);
        if a[2] < near && b[2] < near {
            return;
        }
        if a[2] < near {
            let t = (near - a[2]) / (b[2] - a[2]).max(1e-5);
            a = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, near];
        } else if b[2] < near {
            let t = (near - b[2]) / (a[2] - b[2]).max(1e-5);
            b = [b[0] + (a[0] - b[0]) * t, b[1] + (a[1] - b[1]) * t, near];
        }
        if let (Some(pa), Some(pb)) = (project_cam(a), project_cam(b)) {
            p.line_segment([pa, pb], stroke);
        }
    };
    let grid_extent = 12;
    let step = 2.0_f32;
    for i in -6..=6 {
        let v = i as f32 * step;
        let st_x = if i == 0 { axis_x_stroke } else { grid_stroke };
        let st_z = if i == 0 { axis_z_stroke } else { grid_stroke };
        draw_clipped_seg([-(grid_extent as f32), 0.0, v], [grid_extent as f32, 0.0, v], st_x);
        draw_clipped_seg([v, 0.0, -(grid_extent as f32)], [v, 0.0, grid_extent as f32], st_z);
    }

    // Sort 3D scene objects back-to-front by camera depth and project wireframe/shaded bounds
    let mut sorted: Vec<(f32, [f32; 3], [f32; 3], Color32, bool)> = scene_objs
        .iter()
        .filter_map(|&(pos, scl, col, is_sph)| {
            let c = to_cam(pos);
            if c[2] >= near * 0.5 && c[2] <= far {
                Some((c[2], pos, scl, col, is_sph))
            } else {
                None
            }
        })
        .collect();
    sorted.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    const BOX_EDGES: [(usize, usize); 12] = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];

    for (depth, pos, scl, col, is_sphere) in sorted {
        let hx = (scl[0].abs() * 0.5).max(0.15);
        let hy = (scl[1].abs() * 0.5).max(0.15);
        let hz = (scl[2].abs() * 0.5).max(0.15);
        if is_sphere {
            if let Some(center_2d) = project_cam(to_cam(pos)) {
                let rad_world = hx.max(hy).max(hz);
                let rad_px = if cam.orthographic {
                    (rad_world / ortho_half_h) * (rect.height() * 0.5)
                } else {
                    (rad_world / (depth.max(near) * tan_half_fov)) * (rect.height() * 0.5)
                }
                .clamp(2.5, rect.height() * 0.45);
                let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 150);
                p.circle_filled(center_2d, rad_px, fill);
                p.circle_stroke(center_2d, rad_px, Stroke::new(1.1_f32, col));
            }
        } else {
            let corners = [
                [pos[0] - hx, pos[1] - hy, pos[2] - hz],
                [pos[0] + hx, pos[1] - hy, pos[2] - hz],
                [pos[0] + hx, pos[1] + hy, pos[2] - hz],
                [pos[0] - hx, pos[1] + hy, pos[2] - hz],
                [pos[0] - hx, pos[1] - hy, pos[2] + hz],
                [pos[0] + hx, pos[1] - hy, pos[2] + hz],
                [pos[0] + hx, pos[1] + hy, pos[2] + hz],
                [pos[0] - hx, pos[1] + hy, pos[2] + hz],
            ];
            let proj_pts: [Option<egui::Pos2>; 8] = std::array::from_fn(|i| project_cam(to_cam(corners[i])));
            let mut min_x = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            let mut valid = 0usize;
            for pt in proj_pts.iter().flatten() {
                min_x = min_x.min(pt.x);
                max_x = max_x.max(pt.x);
                min_y = min_y.min(pt.y);
                max_y = max_y.max(pt.y);
                valid += 1;
            }
            if valid >= 3 {
                let bb = Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y));
                p.rect_filled(
                    bb,
                    CornerRadius::same(2),
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 72),
                );
            }
            let edge_stroke = Stroke::new(1.1_f32, col);
            for (i0, i1) in BOX_EDGES {
                if let (Some(a), Some(b)) = (proj_pts[i0], proj_pts[i1]) {
                    p.line_segment([a, b], edge_stroke);
                }
            }
        }
    }

    // Rule-of-thirds faint viewfinder guides
    let guide_col = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
    for frac in [1.0 / 3.0, 2.0 / 3.0] {
        let gx = rect.left() + rect.width() * frac;
        let gy = rect.top() + rect.height() * frac;
        p.line_segment([pos2(gx, rect.top()), pos2(gx, rect.bottom())], Stroke::new(0.8_f32, guide_col));
        p.line_segment([pos2(rect.left(), gy), pos2(rect.right(), gy)], Stroke::new(0.8_f32, guide_col));
    }

    // Top-left projection badge & top-right Active badge
    let mode_lbl = if cam.orthographic {
        format!("ORTHO  {:.1}", cam.ortho_size)
    } else {
        format!("PERSP  {:.0}°", cam.fov_deg)
    };
    let badge_r = Rect::from_min_size(pos2(rect.left() + 6.0, rect.top() + 5.0), vec2(84.0, 16.0));
    p.rect_filled(badge_r, CornerRadius::same(4), Color32::from_rgba_unmultiplied(10, 12, 18, 195));
    p.text(
        badge_r.center(),
        Align2::CENTER_CENTER,
        mode_lbl,
        FontId::monospace(9.0),
        Color32::from_rgb(220, 232, 248),
    );
    if cam.is_active {
        let act_r = Rect::from_min_size(pos2(rect.right() - 54.0, rect.top() + 5.0), vec2(48.0, 16.0));
        p.rect_filled(act_r, CornerRadius::same(4), Color32::from_rgba_unmultiplied(16, 185, 129, 210));
        p.text(
            act_r.center(),
            Align2::CENTER_CENTER,
            "ACTIVE",
            FontId::monospace(8.5),
            Color32::BLACK,
        );
    }

    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0_f32, Palette::BORDER_BRIGHT), egui::StrokeKind::Inside);
}
