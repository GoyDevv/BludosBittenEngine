use crate::icons;
use crate::model::{GizmoMode, NodeKind, UiControlProps};
use crate::studio::{BbeStudioUi, StudioAction, UiDragMode, UiDragState, UiResizeCorner};
use crate::theme::Palette;
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Id, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Vec2, pos2, vec2,
};
use std::f32::consts::{FRAC_PI_2, PI};

fn capsule_fill() -> Color32 {
    Color32::from_rgba_unmultiplied(24, 26, 30, 224)
}

fn capsule_border() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 24)
}

fn capsule_active_fill() -> Color32 {
    Color32::from_rgba_unmultiplied(236, 238, 242, 34)
}

fn capsule_active_border() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 44)
}

fn capsule_hover_fill() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 18)
}

fn capsule_divider() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 22)
}

fn capsule_danger_hover() -> Color32 {
    Color32::from_rgba_unmultiplied(235, 87, 87, 36)
}

fn icon_disabled() -> Color32 {
    Color32::from_rgba_unmultiplied(0x88, 0x8D, 0x99, 100)
}

const ICON_ACTIVE: Color32 = Color32::WHITE;
const ICON_INACTIVE: Color32 = Color32::from_rgb(0xC4, 0xC8, 0xD2);
const CAMERA_LOCK_ID: &str = "bbe_camera_focus_lock";
const CAMERA_LOCK_TRACK_ID: &str = "bbe_camera_focus_lock_track";

pub fn camera_focus_lock_enabled(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new(CAMERA_LOCK_ID)).unwrap_or(false))
}

pub fn set_camera_focus_lock(ctx: &egui::Context, enabled: bool) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::new(CAMERA_LOCK_ID), enabled);
        if !enabled {
            d.remove::<(u32, [u32; 3])>(Id::new(CAMERA_LOCK_TRACK_ID));
        }
    });
}

fn selected_node_pos_bits(studio: &BbeStudioUi, id: u32) -> Option<[u32; 3]> {
    studio.scene.node_by_id(id)?;
    let pos = studio.scene.world_transform(id).position;
    Some([pos[0].to_bits(), pos[1].to_bits(), pos[2].to_bits()])
}

pub fn ui_control_rect(viewport: Rect, props: &UiControlProps) -> Rect {
    let w_pct = props.width_pct.clamp(4.0, 100.0);
    let h_pct = props.height_pct.clamp(3.0, 100.0);
    let x_pct = props.offset_x_pct.clamp(0.0, (100.0 - w_pct).max(0.0));
    let y_pct = props.offset_y_pct.clamp(0.0, (100.0 - h_pct).max(0.0));
    let w = (viewport.width() * (w_pct / 100.0)).max(16.0);
    let h = (viewport.height() * (h_pct / 100.0)).max(16.0);
    let x = (viewport.left() + viewport.width() * (x_pct / 100.0))
        .clamp(viewport.min.x, (viewport.max.x - w).max(viewport.min.x));
    let y = (viewport.top() + viewport.height() * (y_pct / 100.0))
        .clamp(viewport.min.y, (viewport.max.y - h).max(viewport.min.y));
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

pub fn gizmo_toolbar_rect(vp_rect: Rect) -> Rect {
    if vp_rect.height() < 284.0 {
        Rect::from_min_size(
            pos2(vp_rect.left() + 8.0, vp_rect.top() + 8.0),
            vec2(276.0, 36.0),
        )
    } else {
        Rect::from_min_size(
            pos2(vp_rect.left() + 8.0, vp_rect.top() + 8.0),
            vec2(36.0, 276.0),
        )
    }
}

pub fn bottom_action_pill_rect(vp_rect: Rect) -> Rect {
    let pill_w = 128.0_f32.min((vp_rect.width() - 16.0).max(96.0));
    let pill_h = 38.0;
    let x = vp_rect.center().x - pill_w * 0.5;
    let y = (vp_rect.bottom() - pill_h - 14.0).max(vp_rect.top() + 4.0);
    Rect::from_min_size(pos2(x, y), vec2(pill_w, pill_h))
}

pub fn view_mode_bar_rect(vp_rect: Rect) -> Rect {
    let bar_w = 172.0_f32.min((vp_rect.width() - 56.0).max(120.0));
    let bar_h = 30.0;
    let bar_x = (vp_rect.right() - bar_w - 8.0).max(vp_rect.left() + 48.0);
    Rect::from_min_size(pos2(bar_x, vp_rect.top() + 8.0), vec2(bar_w, bar_h))
}

pub fn orientation_cube_rect(vp_rect: Rect) -> Rect {
    let cube_size = 68.0;
    let show_bar = vp_rect.width() >= 220.0 && vp_rect.height() >= 52.0;
    let cube_y = if show_bar {
        vp_rect.top() + 44.0
    } else {
        vp_rect.top() + 8.0
    };
    Rect::from_min_size(
        pos2(
            (vp_rect.right() - cube_size - 8.0).max(vp_rect.left() + 4.0),
            cube_y.min((vp_rect.bottom() - cube_size - 4.0).max(vp_rect.top())),
        ),
        vec2(cube_size, cube_size),
    )
}

fn capsule_frame(margin: Margin) -> Frame {
    Frame::new()
        .fill(capsule_fill())
        .stroke(Stroke::new(1.0_f32, capsule_border()))
        .corner_radius(CornerRadius::same(22))
        .inner_margin(margin)
}

fn draw_capsule_icon_button(
    ui: &mut egui::Ui,
    size: Vec2,
    icon: &str,
    font_size: f32,
    active: bool,
    enabled: bool,
    danger_hover: bool,
    tip: &str,
) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && resp.hovered();
    if active && enabled {
        ui.painter()
            .rect_filled(r, CornerRadius::same(14), capsule_active_fill());
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(14),
            Stroke::new(1.0_f32, capsule_active_border()),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        let fill = if danger_hover {
            capsule_danger_hover()
        } else {
            capsule_hover_fill()
        };
        ui.painter().rect_filled(r, CornerRadius::same(14), fill);
    }
    let icon_color = if !enabled {
        icon_disabled()
    } else if active {
        ICON_ACTIVE
    } else if hovered && danger_hover {
        Palette::DANGER
    } else if hovered {
        ICON_ACTIVE
    } else {
        ICON_INACTIVE
    };
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(font_size),
        icon_color,
    );
    resp.on_hover_text(tip).clicked() && enabled
}

pub fn render_3d_viewport_overlay(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    fps: f32,
    backend_label: &str,
    camera_yaw: f32,
    camera_pitch: f32,
    actions: &mut Vec<StudioAction>,
) {
    let bg_resp = ui.interact(vp_rect, Id::new("bbe_3d_vp_interact"), Sense::click_and_drag());
    let mut overlay_consumed = false;

    if studio.ui_overlay_enabled {
        render_screen_gui_overlay(studio, ui, vp_rect, false, actions);
    }

    let vp_border = Color32::from_rgb(0x28, 0x2B, 0x34);
    ui.painter().rect_stroke(
        vp_rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, vp_border),
        egui::StrokeKind::Inside,
    );

    let selected_is_env = studio
        .selected_node_id
        .and_then(|id| studio.scene.node_by_id(id))
        .is_some_and(|n| n.kind == NodeKind::Environment);
    let selected_is_locked = studio
        .selected_node_id
        .and_then(|id| studio.scene.node_by_id(id))
        .is_some_and(|n| n.locked);
    let has_selection = studio.selected_node_id.is_some() && !selected_is_env;
    if !has_selection {
        set_camera_focus_lock(ui.ctx(), false);
        studio.camera_locked_to_selection = false;
    } else if !studio.camera_locked_to_selection && camera_focus_lock_enabled(ui.ctx()) {
        set_camera_focus_lock(ui.ctx(), false);
    }
    let mut camera_locked = has_selection && camera_focus_lock_enabled(ui.ctx());
    let mut focus_emitted = false;

    let short_vp = vp_rect.height() < 284.0;
    let tool_rect = gizmo_toolbar_rect(vp_rect);
    let tool_block = ui.interact(
        tool_rect.intersect(vp_rect),
        Id::new("bbe_gizmo_strip_block"),
        Sense::click_and_drag(),
    );
    if tool_block.hovered() || tool_block.dragged() || tool_block.clicked() {
        overlay_consumed = true;
    }

    ui.scope_builder(egui::UiBuilder::new().max_rect(tool_rect), |ui| {
        ui.shrink_clip_rect(vp_rect);
        capsule_frame(Margin::same(4)).show(ui, |ui| {
            let btn_sz = vec2(28.0, 28.0);
            let render_tools = |ui: &mut egui::Ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (mode, icon, tip) in [
                    (GizmoMode::Select, icons::MOUSE_POINTER_2, "Select (Q)"),
                    (GizmoMode::Move, icons::MOVE, "Move (W)"),
                    (GizmoMode::Rotate, icons::ROTATE_CW, "Rotate (E)"),
                    (GizmoMode::Scale, icons::MAXIMIZE_2, "Scale (R)"),
                ] {
                    if draw_capsule_icon_button(
                        ui,
                        btn_sz,
                        icon,
                        13.5,
                        studio.gizmo_mode == mode,
                        true,
                        false,
                        tip,
                    ) {
                        studio.gizmo_mode = mode;
                        studio.bump_scene_revision();
                        overlay_consumed = true;
                    }
                }

                let div_sz = if short_vp {
                    vec2(7.0, 28.0)
                } else {
                    vec2(28.0, 7.0)
                };
                let (div_rect, _) = ui.allocate_exact_size(div_sz, Sense::hover());
                if short_vp {
                    ui.painter().line_segment(
                        [
                            pos2(div_rect.center().x, div_rect.top() + 5.0),
                            pos2(div_rect.center().x, div_rect.bottom() - 5.0),
                        ],
                        Stroke::new(1.0_f32, capsule_divider()),
                    );
                } else {
                    ui.painter().line_segment(
                        [
                            pos2(div_rect.left() + 5.0, div_rect.center().y),
                            pos2(div_rect.right() - 5.0, div_rect.center().y),
                        ],
                        Stroke::new(1.0_f32, capsule_divider()),
                    );
                }

                let (space_icon, space_tip) = if studio.gizmo_space_local {
                    (icons::COMPASS, "Gizmo Space: Local (click for World)")
                } else {
                    (icons::GLOBE, "Gizmo Space: World (click for Local)")
                };
                if draw_capsule_icon_button(
                    ui,
                    btn_sz,
                    space_icon,
                    13.5,
                    studio.gizmo_space_local,
                    true,
                    false,
                    space_tip,
                ) {
                    studio.gizmo_space_local = !studio.gizmo_space_local;
                    studio.bump_scene_revision();
                    overlay_consumed = true;
                }

                if draw_capsule_icon_button(
                    ui,
                    btn_sz,
                    icons::MAGNET,
                    13.5,
                    studio.snap_enabled,
                    true,
                    false,
                    "Toggle Grid Snap",
                ) {
                    studio.snap_enabled = !studio.snap_enabled;
                    studio.settings.snap_transforms = studio.snap_enabled;
                    studio.settings_dirty = true;
                    studio.bump_scene_revision();
                    overlay_consumed = true;
                }

                if draw_capsule_icon_button(
                    ui,
                    btn_sz,
                    icons::SLIDERS_HORIZONTAL,
                    13.0,
                    studio.snap_popover_open,
                    true,
                    false,
                    "Snap Increments",
                ) {
                    studio.snap_popover_open = !studio.snap_popover_open;
                    overlay_consumed = true;
                }

                let lock_tip = if has_selection {
                    if camera_locked {
                        "Unlock Camera Focus"
                    } else {
                        "Focus-Lock Camera to Selection"
                    }
                } else {
                    "Select a node to lock camera focus"
                };
                if draw_capsule_icon_button(
                    ui,
                    btn_sz,
                    icons::CROSSHAIR,
                    13.5,
                    camera_locked,
                    has_selection,
                    false,
                    lock_tip,
                ) {
                    camera_locked = !camera_locked;
                    set_camera_focus_lock(ui.ctx(), camera_locked);
                    studio.camera_locked_to_selection = camera_locked;
                    if camera_locked {
                        if let Some(sel_id) = studio.selected_node_id {
                            actions.push(StudioAction::FocusNode(sel_id));
                            focus_emitted = true;
                            if let Some(bits) = selected_node_pos_bits(studio, sel_id) {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(Id::new(CAMERA_LOCK_TRACK_ID), (sel_id, bits));
                                });
                            }
                        }
                    }
                    overlay_consumed = true;
                }
            };
            if short_vp {
                ui.horizontal(render_tools);
            } else {
                ui.vertical_centered(render_tools);
            }
        });
    });

    let mut snap_pop_rect: Option<Rect> = None;
    if studio.snap_popover_open {
        let pop_pos = if short_vp {
            pos2(tool_rect.left(), tool_rect.bottom() + 6.0)
        } else {
            pos2(tool_rect.right() + 6.0, tool_rect.top() + 120.0)
        };
        let pop_rect = Rect::from_min_size(
            pos2(
                pop_pos.x.min((vp_rect.right() - 186.0).max(vp_rect.left() + 4.0)),
                pop_pos.y.min((vp_rect.bottom() - 126.0).max(vp_rect.top() + 4.0)),
            ),
            vec2(180.0, 118.0),
        );
        let pop_block = ui.interact(
            pop_rect.intersect(vp_rect),
            Id::new("bbe_snap_popover_block"),
            Sense::click_and_drag(),
        );
        if pop_block.hovered() || pop_block.dragged() || pop_block.clicked() {
            overlay_consumed = true;
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(pop_rect), |ui| {
            ui.shrink_clip_rect(vp_rect);
            capsule_frame(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Snap")
                            .size(11.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(RichText::new(icons::X).size(10.0))
                            .clicked()
                        {
                            studio.snap_popover_open = false;
                            overlay_consumed = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Move").size(10.5).color(Palette::TEXT_MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut studio.settings.translate_snap)
                                    .speed(0.05)
                                    .range(0.05..=10.0)
                                    .fixed_decimals(2),
                            )
                            .changed()
                        {
                            studio.settings_dirty = true;
                            studio.bump_scene_revision();
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Rotate").size(10.5).color(Palette::TEXT_MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut studio.settings.rotate_snap_deg)
                                    .speed(1.0)
                                    .range(1.0..=90.0)
                                    .suffix("°")
                                    .fixed_decimals(0),
                            )
                            .changed()
                        {
                            studio.settings_dirty = true;
                            studio.bump_scene_revision();
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Scale").size(10.5).color(Palette::TEXT_MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut studio.settings.scale_snap)
                                    .speed(0.05)
                                    .range(0.05..=5.0)
                                    .fixed_decimals(2),
                            )
                            .changed()
                        {
                            studio.settings_dirty = true;
                            studio.bump_scene_revision();
                        }
                    });
                });
            });
        });
        snap_pop_rect = Some(pop_rect);
    }

    let show_bar = vp_rect.width() >= 220.0 && vp_rect.height() >= 52.0;
    let bar_rect = if show_bar {
        let r = view_mode_bar_rect(vp_rect);
        if render_view_mode_bar(studio, ui, vp_rect, r, actions) {
            overlay_consumed = true;
        }
        Some(r)
    } else {
        None
    };

    let show_cube = studio.settings.show_orientation_cube && vp_rect.height() >= 76.0 && vp_rect.width() >= 76.0;
    let cube_rect = if show_cube {
        let r = orientation_cube_rect(vp_rect);
        if render_orientation_cube(ui, vp_rect, r, camera_yaw, camera_pitch, actions) {
            overlay_consumed = true;
        }
        Some(r)
    } else {
        None
    };

    let show_bottom_pill = vp_rect.width() >= 150.0 && vp_rect.height() >= 100.0;
    let bottom_pill_rect = if show_bottom_pill {
        let r = bottom_action_pill_rect(vp_rect);
        if render_bottom_action_pill(studio, ui, vp_rect, r) {
            overlay_consumed = true;
        }
        Some(r)
    } else {
        None
    };

    if camera_locked {
        if let Some(sel_id) = studio.selected_node_id {
            if let Some(bits) = selected_node_pos_bits(studio, sel_id) {
                let prev = ui
                    .ctx()
                    .data(|d| d.get_temp::<(u32, [u32; 3])>(Id::new(CAMERA_LOCK_TRACK_ID)));
                if prev != Some((sel_id, bits)) {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(Id::new(CAMERA_LOCK_TRACK_ID), (sel_id, bits));
                    });
                    if !focus_emitted {
                        actions.push(StudioAction::FocusNode(sel_id));
                    }
                }
            } else {
                set_camera_focus_lock(ui.ctx(), false);
                studio.camera_locked_to_selection = false;
            }
        } else {
            set_camera_focus_lock(ui.ctx(), false);
            studio.camera_locked_to_selection = false;
        }
    }

    let (press_origin, latest_pos, any_pressed, any_released) = ui.input(|i| {
        (
            i.pointer.press_origin(),
            i.pointer.latest_pos(),
            i.pointer.any_pressed(),
            i.pointer.any_released(),
        )
    });

    let point_on_overlay = |p: Pos2| {
        tool_rect.contains(p)
            || snap_pop_rect.is_some_and(|r| r.contains(p))
            || bar_rect.is_some_and(|r| r.contains(p))
            || cube_rect.is_some_and(|r| r.contains(p))
            || bottom_pill_rect.is_some_and(|r| r.contains(p))
    };

    let press_in_vp_id = Id::new("bbe_vp_press_in_vp");
    if any_pressed {
        let origin_ok = press_origin
            .map_or(false, |p| vp_rect.contains(p) && !point_on_overlay(p))
            && !overlay_consumed;
        ui.ctx()
            .data_mut(|d| d.insert_temp(press_in_vp_id, origin_ok));
    }
    let saved_press_in_vp = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(press_in_vp_id).unwrap_or(false));

    let press_owned_vp = saved_press_in_vp
        && press_origin.map_or(true, |p| vp_rect.contains(p) && !point_on_overlay(p));
    let active_vp_drag = bg_resp.dragged() && press_owned_vp;
    let latest_in_vp = latest_pos.map_or(false, |p| vp_rect.contains(p));
    let latest_on_overlay = latest_pos.is_some_and(point_on_overlay);

    let pointer_free_for_vp = !ui.ctx().is_using_pointer()
        || bg_resp.dragged()
        || bg_resp.is_pointer_button_down_on();

    let blocked_by_ui = studio.any_modal_open()
        || studio.panel_layout.active_splitter.is_some()
        || studio.ui_drag_state.is_none() == false;

    let allow_vp_input = !blocked_by_ui
        && pointer_free_for_vp
        && (active_vp_drag || (!overlay_consumed && !press_origin.is_some_and(point_on_overlay)));

    const SELECT_HOLD_SECS: f64 = 0.28;
    const SELECT_HOLD_DRIFT_PX: f32 = 10.0;
    let (now_secs, primary_down, primary_pressed) = ui.input(|i| {
        (
            i.time,
            i.pointer.primary_down(),
            i.pointer.primary_pressed(),
        )
    });

    if !allow_vp_input {
        studio.gizmo_drag_start = None;
        studio.surface_hold_start_time = None;
        studio.surface_hold_origin = None;
        studio.surface_hold_aborted = false;
        if studio.surface_drag_active {
            actions.push(StudioAction::SurfaceDrag3D {
                nx: 0.0,
                ny: 0.0,
                dx: 0.0,
                dy: 0.0,
                phase: 2,
            });
            studio.surface_drag_active = false;
        }
    } else {
        let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
        if !overlay_consumed
            && !latest_on_overlay
            && bg_resp.hovered()
            && latest_in_vp
            && scroll_y.abs() > 0.1
        {
            actions.push(StudioAction::ZoomCamera(-scroll_y * 0.015));
        }

        if studio.gizmo_mode == GizmoMode::Select {
            if primary_pressed && press_owned_vp {
                if let Some(pos) = press_origin.or(latest_pos) {
                    if vp_rect.contains(pos) && !point_on_overlay(pos) {
                        studio.surface_hold_start_time = Some(now_secs);
                        studio.surface_hold_origin = Some([pos.x, pos.y]);
                        studio.surface_hold_aborted = false;
                    }
                }
            }
            if primary_down
                && press_owned_vp
                && !studio.surface_drag_active
                && !studio.surface_hold_aborted
            {
                if let (Some(t0), Some([ox, oy])) =
                    (studio.surface_hold_start_time, studio.surface_hold_origin)
                {
                    let cur = bg_resp.interact_pointer_pos().or(latest_pos);
                    let drift_sq = cur.map_or(0.0, |p| {
                        let dx = p.x - ox;
                        let dy = p.y - oy;
                        dx * dx + dy * dy
                    });
                    if drift_sq > SELECT_HOLD_DRIFT_PX * SELECT_HOLD_DRIFT_PX {
                        studio.surface_hold_aborted = true;
                        studio.surface_hold_start_time = None;
                        studio.surface_hold_origin = None;
                    } else if now_secs - t0 >= SELECT_HOLD_SECS {
                        let pos = cur.unwrap_or(pos2(ox, oy));
                        if vp_rect.contains(pos) {
                            let nx = (pos.x - vp_rect.left()) / vp_rect.width().max(1.0);
                            let ny = (pos.y - vp_rect.top()) / vp_rect.height().max(1.0);
                            actions.push(StudioAction::SurfaceDrag3D {
                                nx,
                                ny,
                                dx: 0.0,
                                dy: 0.0,
                                phase: 0,
                            });
                            studio.surface_drag_active = true;
                        }
                        studio.surface_hold_start_time = None;
                        studio.surface_hold_origin = None;
                    } else {
                        let rem = (SELECT_HOLD_SECS - (now_secs - t0)).max(0.016);
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs_f64(rem));
                    }
                }
            }
        } else {
            studio.surface_hold_start_time = None;
            studio.surface_hold_origin = None;
            studio.surface_hold_aborted = false;
        }

        if bg_resp.drag_started_by(egui::PointerButton::Primary) {
            if press_owned_vp {
                if let Some(pos) = press_origin.or_else(|| bg_resp.interact_pointer_pos()) {
                    if studio.gizmo_mode == GizmoMode::Select {
                        studio.gizmo_drag_start = None;
                    } else if has_selection && !selected_is_locked {
                        let nx = (pos.x - vp_rect.left()) / vp_rect.width().max(1.0);
                        let ny = (pos.y - vp_rect.top()) / vp_rect.height().max(1.0);
                        studio.gizmo_drag_start = Some([nx, ny]);
                    } else {
                        studio.gizmo_drag_start = None;
                    }
                }
            } else {
                studio.gizmo_drag_start = None;
            }
        }
        if bg_resp.dragged_by(egui::PointerButton::Primary) {
            if press_owned_vp {
                if studio.surface_drag_active {
                    let d = bg_resp.drag_delta();
                    if d.length_sq() > 0.01 {
                        if let Some(pos) = bg_resp.interact_pointer_pos().or(latest_pos) {
                            let nx = (pos.x - vp_rect.left()) / vp_rect.width().max(1.0);
                            let ny = (pos.y - vp_rect.top()) / vp_rect.height().max(1.0);
                            actions.push(StudioAction::SurfaceDrag3D {
                                nx,
                                ny,
                                dx: -d.x * 0.008,
                                dy: -d.y * 0.008,
                                phase: 1,
                            });
                        }
                    }
                } else if let Some([sx, sy]) = studio.gizmo_drag_start {
                    if let Some(pos) = bg_resp.interact_pointer_pos().or(latest_pos) {
                        let ex = (pos.x - vp_rect.left()) / vp_rect.width().max(1.0);
                        let ey = (pos.y - vp_rect.top()) / vp_rect.height().max(1.0);
                        actions.push(StudioAction::DragGizmo3D {
                            start_nx: sx,
                            start_ny: sy,
                            end_nx: ex,
                            end_ny: ey,
                        });
                        studio.gizmo_drag_start = Some([ex, ey]);
                    }
                } else if studio.gizmo_mode != GizmoMode::Select || studio.surface_hold_aborted {
                    let d = bg_resp.drag_delta();
                    if d.length_sq() > 0.01 {
                        actions.push(StudioAction::OrbitCamera(-d.x * 0.008, -d.y * 0.008));
                    }
                }
            } else {
                studio.gizmo_drag_start = None;
                studio.surface_hold_start_time = None;
                studio.surface_hold_origin = None;
                studio.surface_hold_aborted = false;
                if studio.surface_drag_active {
                    actions.push(StudioAction::SurfaceDrag3D {
                        nx: 0.0,
                        ny: 0.0,
                        dx: 0.0,
                        dy: 0.0,
                        phase: 2,
                    });
                    studio.surface_drag_active = false;
                }
            }
        }
        if bg_resp.drag_stopped() || any_released {
            studio.gizmo_drag_start = None;
            studio.surface_hold_start_time = None;
            studio.surface_hold_origin = None;
            studio.surface_hold_aborted = false;
            if studio.surface_drag_active {
                actions.push(StudioAction::SurfaceDrag3D {
                    nx: 0.0,
                    ny: 0.0,
                    dx: 0.0,
                    dy: 0.0,
                    phase: 2,
                });
                studio.surface_drag_active = false;
            }
        }
        if bg_resp.dragged_by(egui::PointerButton::Middle)
            || bg_resp.dragged_by(egui::PointerButton::Secondary)
        {
            if press_owned_vp {
                let d = bg_resp.drag_delta();
                if d.length_sq() > 0.01 {
                    set_camera_focus_lock(ui.ctx(), false);
                    let pan_scale = studio.camera_dist.max(1.0) * 0.0022;
                    actions.push(StudioAction::PanCamera(-d.x * pan_scale, d.y * pan_scale));
                }
            }
        }
        if bg_resp.clicked_by(egui::PointerButton::Primary) && press_owned_vp && !overlay_consumed {
            if let Some(pos) = bg_resp.interact_pointer_pos() {
                if vp_rect.contains(pos) && !point_on_overlay(pos) {
                    let nx = (pos.x - vp_rect.left()) / vp_rect.width().max(1.0);
                    let ny = (pos.y - vp_rect.top()) / vp_rect.height().max(1.0);
                    actions.push(StudioAction::TapPick3D(nx, ny));
                }
            }
        }
    }
    if any_released {
        ui.ctx().data_mut(|d| d.insert_temp(press_in_vp_id, false));
    }

    render_editor_fly_joystick(studio, ui, vp_rect);

    if studio.show_stats {
        render_profiler_card(studio, ui, vp_rect, fps, backend_label);
    }
}

fn render_editor_fly_joystick(studio: &BbeStudioUi, ui: &egui::Ui, vp_rect: Rect) {
    if studio.playtest_running || vp_rect.width() < 150.0 || vp_rect.height() < 120.0 {
        return;
    }
    let center = pos2(vp_rect.left() + 86.0, vp_rect.bottom() - 52.0);
    if !vp_rect.contains(center) {
        return;
    }
    let painter = ui.painter_at(vp_rect);
    let active = studio.editor_joystick_active;
    let dx = if active { studio.editor_joystick_axis[0].clamp(-1.0, 1.0) } else { 0.0 };
    let dy = if active { studio.editor_joystick_axis[1].clamp(-1.0, 1.0) } else { 0.0 };
    let knob = center + vec2(dx * 22.0, dy * 22.0);
    let ring_alpha = if active { 76 } else { 40 };
    let stroke_alpha = if active { 170 } else { 96 };
    let knob_alpha = if active { 240 } else { 150 };
    painter.circle(
        center,
        36.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, ring_alpha),
        Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(0, 0, 0, stroke_alpha)),
    );
    painter.circle(
        knob,
        15.5,
        Color32::from_rgba_unmultiplied(10, 10, 12, knob_alpha),
        Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 235)),
    );
}

fn render_bottom_action_pill(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    pill_rect: Rect,
) -> bool {
    let mut consumed = false;

    let block = ui.interact(
        pill_rect.intersect(vp_rect),
        Id::new("bbe_bottom_pill_block"),
        Sense::click_and_drag(),
    );
    if block.hovered() || block.dragged() || block.clicked() {
        consumed = true;
    }

    let has_selection = studio.selected_node_id.and_then(|id| studio.scene.node_by_id(id)).is_some_and(|n| n.kind != NodeKind::Environment && !n.locked);

    ui.scope_builder(egui::UiBuilder::new().max_rect(pill_rect), |ui| {
        ui.shrink_clip_rect(vp_rect);
        capsule_frame(Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if draw_capsule_icon_button(
                    ui,
                    vec2(30.0, 30.0),
                    icons::TRASH_2,
                    14.0,
                    false,
                    has_selection,
                    true,
                    if has_selection {
                        "Delete Selected Node (Del)"
                    } else {
                        "Select a node to delete"
                    },
                ) {
                    if let Some(sel_id) = studio.selected_node_id {
                        studio.delete_node_by_id(sel_id);
                        if studio.selected_node_id.is_none() {
                            set_camera_focus_lock(ui.ctx(), false);
                        }
                    }
                    consumed = true;
                }

                let (add_rect, add_resp) = ui.allocate_exact_size(vec2(42.0, 30.0), Sense::click());
                let add_fill = if studio.add_node_popup_open {
                    Color32::WHITE
                } else if add_resp.hovered() {
                    Color32::from_rgb(0xF4, 0xF5, 0xF8)
                } else {
                    Palette::ACCENT
                };
                ui.painter()
                    .rect_filled(add_rect, CornerRadius::same(15), add_fill);
                ui.painter().text(
                    add_rect.center(),
                    Align2::CENTER_CENTER,
                    icons::PLUS,
                    FontId::proportional(15.0),
                    Palette::BG_DEEP,
                );
                if add_resp.on_hover_text("Create New Node").clicked() {
                    studio.open_create_node_modal();
                    consumed = true;
                }

                if draw_capsule_icon_button(
                    ui,
                    vec2(30.0, 30.0),
                    icons::COPY,
                    14.0,
                    false,
                    has_selection,
                    false,
                    if has_selection {
                        "Duplicate Selected Node (Ctrl+D)"
                    } else {
                        "Select a node to duplicate"
                    },
                ) {
                    if let Some(sel_id) = studio.selected_node_id {
                        studio.duplicate_selected_or(sel_id);
                    }
                    consumed = true;
                }
            });
        });
    });

    consumed
}

fn render_view_mode_bar(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    bar_rect: Rect,
    actions: &mut Vec<StudioAction>,
) -> bool {
    let mut consumed = false;

    let block = ui.interact(
        bar_rect.intersect(vp_rect),
        Id::new("bbe_view_mode_bar_block"),
        Sense::hover(),
    );
    if block.hovered() || block.dragged() || block.clicked() {
        consumed = true;
    }

    let focus_target_id = studio
        .selected_node_id
        .filter(|id| {
            studio
                .scene
                .node_by_id(*id)
                .is_some_and(|n| n.kind != NodeKind::Environment)
        })
        .or_else(|| {
            studio
                .scene
                .effective_selected_ids()
                .into_iter()
                .find(|id| {
                    studio
                        .scene
                        .node_by_id(*id)
                        .is_some_and(|n| n.kind != NodeKind::Environment)
                })
        });

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(bar_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
        |ui| {
            ui.shrink_clip_rect(vp_rect);
            capsule_frame(Margin::symmetric(6, 3)).show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let proj_label = if studio.is_ortho { "Ortho" } else { "Persp" };
                    if view_mode_chip(
                        ui,
                        proj_label,
                        42.0,
                        studio.is_ortho,
                        true,
                        "Toggle Orthographic / Perspective",
                    ) {
                        studio.is_ortho = !studio.is_ortho;
                        studio.settings.orthographic = studio.is_ortho;
                        studio.settings_dirty = true;
                        studio.bump_scene_revision();
                        consumed = true;
                    }
                    if view_mode_chip(
                        ui,
                        icons::BOX,
                        24.0,
                        studio.wireframe,
                        true,
                        "Toggle Wireframe",
                    ) {
                        studio.wireframe = !studio.wireframe;
                        studio.settings.wireframe_shading = studio.wireframe;
                        studio.settings_dirty = true;
                        studio.bump_scene_revision();
                        consumed = true;
                    }
                    if view_mode_chip(
                        ui,
                        icons::GRID_3X3,
                        24.0,
                        studio.show_grid,
                        true,
                        "Toggle Grid",
                    ) {
                        studio.show_grid = !studio.show_grid;
                        studio.settings.show_grid = studio.show_grid;
                        studio.settings_dirty = true;
                        studio.bump_scene_revision();
                        consumed = true;
                    }
                    if view_mode_chip(
                        ui,
                        icons::ACTIVITY,
                        24.0,
                        studio.show_stats,
                        true,
                        "Toggle Stats",
                    ) {
                        studio.show_stats = !studio.show_stats;
                        studio.settings.show_fps_overlay = studio.show_stats;
                        studio.settings_dirty = true;
                        consumed = true;
                    }
                    if view_mode_chip(
                        ui,
                        icons::FOCUS,
                        24.0,
                        false,
                        true,
                        if focus_target_id.is_some() {
                            "Focus Selected (F)"
                        } else {
                            "Frame All (F)"
                        },
                    ) {
                        if let Some(sel_id) = focus_target_id {
                            actions.push(StudioAction::FocusNode(sel_id));
                        } else {
                            actions.push(StudioAction::FrameAll);
                        }
                        consumed = true;
                    }
                });
            });
        },
    );

    consumed
}

fn view_mode_chip(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    active: bool,
    enabled: bool,
    tip: &str,
) -> bool {
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (r, resp) = ui.allocate_exact_size(vec2(width, 24.0), sense);
    let hovered = enabled && resp.hovered();
    if active && enabled {
        ui.painter()
            .rect_filled(r, CornerRadius::same(14), capsule_active_fill());
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(14),
            Stroke::new(1.0_f32, capsule_active_border()),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter()
            .rect_filled(r, CornerRadius::same(14), capsule_hover_fill());
    }
    let text_col = if !enabled {
        icon_disabled()
    } else if active || hovered {
        ICON_ACTIVE
    } else {
        ICON_INACTIVE
    };
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        text_col,
    );
    let resp = resp.on_hover_text(tip);
    enabled
        && (resp.clicked()
            || (resp.drag_stopped()
                && ui.input(|i| i.pointer.latest_pos().is_some_and(|p| r.expand(6.0).contains(p)))))
}

fn cube_glyph_strokes(ch: u8) -> &'static [&'static [(f32, f32)]] {
    match ch {
        b'A' => &[
            &[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)],
            &[(0.18, 0.36), (0.82, 0.36)],
        ],
        b'B' => &[
            &[
                (0.0, 0.0),
                (0.0, 1.0),
                (0.72, 1.0),
                (0.95, 0.85),
                (0.95, 0.62),
                (0.72, 0.50),
                (0.0, 0.50),
            ],
            &[
                (0.72, 0.50),
                (1.0, 0.38),
                (1.0, 0.14),
                (0.72, 0.0),
                (0.0, 0.0),
            ],
        ],
        b'C' => &[&[
            (1.0, 0.82),
            (0.72, 1.0),
            (0.28, 1.0),
            (0.0, 0.78),
            (0.0, 0.22),
            (0.28, 0.0),
            (0.72, 0.0),
            (1.0, 0.18),
        ]],
        b'E' => &[
            &[(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
            &[(0.0, 0.52), (0.80, 0.52)],
        ],
        b'F' => &[
            &[(1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
            &[(0.0, 0.52), (0.78, 0.52)],
        ],
        b'G' => &[&[
            (1.0, 0.82),
            (0.72, 1.0),
            (0.28, 1.0),
            (0.0, 0.78),
            (0.0, 0.22),
            (0.28, 0.0),
            (0.78, 0.0),
            (1.0, 0.22),
            (1.0, 0.48),
            (0.54, 0.48),
        ]],
        b'H' => &[
            &[(0.0, 0.0), (0.0, 1.0)],
            &[(1.0, 0.0), (1.0, 1.0)],
            &[(0.0, 0.52), (1.0, 0.52)],
        ],
        b'I' => &[
            &[(0.15, 1.0), (0.85, 1.0)],
            &[(0.5, 1.0), (0.5, 0.0)],
            &[(0.15, 0.0), (0.85, 0.0)],
        ],
        b'K' => &[
            &[(0.0, 0.0), (0.0, 1.0)],
            &[(1.0, 1.0), (0.0, 0.46), (1.0, 0.0)],
        ],
        b'L' => &[&[(0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]],
        b'N' => &[&[(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)]],
        b'O' => &[&[
            (0.26, 1.0),
            (0.74, 1.0),
            (1.0, 0.76),
            (1.0, 0.24),
            (0.74, 0.0),
            (0.26, 0.0),
            (0.0, 0.24),
            (0.0, 0.76),
            (0.26, 1.0),
        ]],
        b'P' => &[&[
            (0.0, 0.0),
            (0.0, 1.0),
            (0.74, 1.0),
            (1.0, 0.84),
            (1.0, 0.60),
            (0.74, 0.46),
            (0.0, 0.46),
        ]],
        b'R' => &[
            &[
                (0.0, 0.0),
                (0.0, 1.0),
                (0.74, 1.0),
                (1.0, 0.84),
                (1.0, 0.60),
                (0.74, 0.46),
                (0.0, 0.46),
            ],
            &[(0.55, 0.46), (1.0, 0.0)],
        ],
        b'T' => &[
            &[(0.0, 1.0), (1.0, 1.0)],
            &[(0.5, 1.0), (0.5, 0.0)],
        ],
        _ => &[],
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / len, v[1] / len, v[2] / len]
}

fn quad_area_2d(q: &[Pos2; 4]) -> f32 {
    let mut sum = 0.0_f32;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        sum += a.x * b.y - b.x * a.y;
    }
    sum.abs() * 0.5
}

fn cube_face_label_alpha(nz: f32) -> f32 {
    if nz <= 0.30 {
        0.0
    } else {
        ((nz - 0.30) / 0.25).clamp(0.0, 1.0)
    }
}

fn point_in_convex_quad(p: Pos2, quad: &[Pos2; 4]) -> bool {
    let mut sign = 0.0_f32;
    for i in 0..4 {
        let a = quad[i];
        let b = quad[(i + 1) % 4];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross.abs() > 1e-4 {
            if sign == 0.0 {
                sign = cross.signum();
            } else if cross.signum() != sign {
                return false;
            }
        }
    }
    sign != 0.0
}

fn render_orientation_cube(
    ui: &mut egui::Ui,
    vp_rect: Rect,
    cube_rect: Rect,
    camera_yaw: f32,
    camera_pitch: f32,
    actions: &mut Vec<StudioAction>,
) -> bool {
    let resp = ui.interact(
        cube_rect,
        Id::new("bbe_orientation_cube_hit"),
        Sense::click_and_drag(),
    );

    let (sp, cp) = camera_pitch.sin_cos();
    let (sy, cy) = camera_yaw.sin_cos();
    let basis_b = [cp * sy, sp, cp * cy];
    let basis_r = [cy, 0.0, -sy];
    let basis_u = [-sp * sy, cp, -sp * cy];

    let center = cube_rect.center();
    let d = 4.6_f32;
    let scale = 64.0_f32;
    let project = |p: [f32; 3]| -> (Pos2, f32) {
        let vx = dot3(p, basis_r);
        let vy = dot3(p, basis_u);
        let vz = dot3(p, basis_b);
        let k = scale / (d - vz).max(0.5);
        (pos2(center.x + vx * k, center.y - vy * k), vz)
    };

    let verts: [[f32; 3]; 8] = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ];
    let projected: [(Pos2, f32); 8] = verts.map(project);

    struct CubeFace {
        indices: [usize; 4],
        normal: [f32; 3],
        right_3d: [f32; 3],
        up_3d: [f32; 3],
        label: &'static str,
        snap: (f32, f32),
        opposite_snap: (f32, f32),
    }

    let faces = [
        CubeFace {
            indices: [3, 2, 6, 7],
            normal: [0.0, 1.0, 0.0],
            right_3d: [1.0, 0.0, 0.0],
            up_3d: [0.0, 0.0, -1.0],
            label: "TOP",
            snap: (0.0, 1.553),
            opposite_snap: (0.0, -1.553),
        },
        CubeFace {
            indices: [0, 4, 5, 1],
            normal: [0.0, -1.0, 0.0],
            right_3d: [1.0, 0.0, 0.0],
            up_3d: [0.0, 0.0, 1.0],
            label: "BOT",
            snap: (0.0, -1.553),
            opposite_snap: (0.0, 1.553),
        },
        CubeFace {
            indices: [4, 7, 6, 5],
            normal: [0.0, 0.0, 1.0],
            right_3d: [1.0, 0.0, 0.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "FRONT",
            snap: (0.0, 0.0),
            opposite_snap: (PI, 0.0),
        },
        CubeFace {
            indices: [0, 1, 2, 3],
            normal: [0.0, 0.0, -1.0],
            right_3d: [-1.0, 0.0, 0.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "BACK",
            snap: (PI, 0.0),
            opposite_snap: (0.0, 0.0),
        },
        CubeFace {
            indices: [1, 5, 6, 2],
            normal: [1.0, 0.0, 0.0],
            right_3d: [0.0, 0.0, -1.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "RIGHT",
            snap: (FRAC_PI_2, 0.0),
            opposite_snap: (-FRAC_PI_2, 0.0),
        },
        CubeFace {
            indices: [0, 3, 7, 4],
            normal: [-1.0, 0.0, 0.0],
            right_3d: [0.0, 0.0, 1.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "LEFT",
            snap: (-FRAC_PI_2, 0.0),
            opposite_snap: (FRAC_PI_2, 0.0),
        },
    ];

    struct VisibleFace {
        quad: [Pos2; 4],
        normal: [f32; 3],
        right_3d: [f32; 3],
        up_3d: [f32; 3],
        avg_z: f32,
        facing: f32,
        label: &'static str,
        snap: (f32, f32),
        opposite_snap: (f32, f32),
    }

    let mut visible: Vec<VisibleFace> = Vec::with_capacity(6);
    for f in &faces {
        let facing = dot3(f.normal, basis_b);
        if facing <= 0.02 {
            continue;
        }
        let quad = [
            projected[f.indices[0]].0,
            projected[f.indices[1]].0,
            projected[f.indices[2]].0,
            projected[f.indices[3]].0,
        ];
        if quad_area_2d(&quad) < 4.0 {
            continue;
        }
        let avg_z = (projected[f.indices[0]].1
            + projected[f.indices[1]].1
            + projected[f.indices[2]].1
            + projected[f.indices[3]].1)
            * 0.25;
        visible.push(VisibleFace {
            quad,
            normal: f.normal,
            right_3d: f.right_3d,
            up_3d: f.up_3d,
            avg_z,
            facing,
            label: f.label,
            snap: f.snap,
            opposite_snap: f.opposite_snap,
        });
    }
    visible.sort_by(|a, b| a.avg_z.total_cmp(&b.avg_z));

    let hover_pos = resp.hover_pos();
    let mut hovered_idx: Option<usize> = None;
    if let Some(hp) = hover_pos {
        for (i, vf) in visible.iter().enumerate().rev() {
            if point_in_convex_quad(hp, &vf.quad) {
                hovered_idx = Some(i);
                break;
            }
        }
    }

    let cube_hovered = resp.hovered() || hovered_idx.is_some();
    let cube_clip = cube_rect.expand(4.0).intersect(vp_rect);
    let painter = ui.painter().with_clip_rect(cube_clip);

    painter.circle_filled(
        center,
        33.0,
        Color32::from_rgba_unmultiplied(10, 12, 18, if cube_hovered { 84 } else { 52 }),
    );
    painter.circle_filled(
        center,
        29.5,
        Color32::from_rgba_unmultiplied(15, 18, 26, if cube_hovered { 172 } else { 132 }),
    );
    painter.circle_filled(
        center,
        23.0,
        Color32::from_rgba_unmultiplied(22, 26, 36, if cube_hovered { 116 } else { 78 }),
    );

    let ring_r = 31.0_f32;
    let ring_col = if cube_hovered {
        Color32::from_rgba_unmultiplied(220, 228, 244, 138)
    } else {
        Color32::from_rgba_unmultiplied(176, 188, 210, 48)
    };
    let ring_stroke = Stroke::new(if cube_hovered { 1.2_f32 } else { 0.9_f32 }, ring_col);
    let oct: [Pos2; 8] = std::array::from_fn(|k| {
        let a = (k as f32) * (PI * 0.25) + (PI * 0.125);
        pos2(center.x + a.cos() * ring_r, center.y + a.sin() * ring_r)
    });
    for k in 0..8 {
        painter.line_segment([oct[k], oct[(k + 1) % 8]], ring_stroke);
    }

    let tick_stroke = Stroke::new(
        1.0_f32,
        Color32::from_rgba_unmultiplied(210, 218, 236, if cube_hovered { 140 } else { 64 }),
    );
    painter.line_segment(
        [pos2(center.x + 28.6, center.y), pos2(center.x + 31.8, center.y)],
        tick_stroke,
    );
    painter.line_segment(
        [pos2(center.x - 28.6, center.y), pos2(center.x - 31.8, center.y)],
        tick_stroke,
    );
    painter.line_segment(
        [pos2(center.x, center.y + 28.6), pos2(center.x, center.y + 31.8)],
        tick_stroke,
    );

    let pip_y = center.y - 30.6;
    let pip_col = Color32::from_rgba_unmultiplied(
        0xE8,
        0xEE,
        0xFA,
        if cube_hovered { 238 } else { 176 },
    );
    let fang_left = vec![
        pos2(center.x, pip_y - 3.6),
        pos2(center.x - 3.8, pip_y + 0.4),
        pos2(center.x - 1.1, pip_y + 3.4),
        pos2(center.x, pip_y + 1.0),
    ];
    let fang_right = vec![
        pos2(center.x, pip_y - 3.6),
        pos2(center.x, pip_y + 1.0),
        pos2(center.x + 1.1, pip_y + 3.4),
        pos2(center.x + 3.8, pip_y + 0.4),
    ];
    painter.add(egui::Shape::convex_polygon(fang_left, pip_col, Stroke::NONE));
    painter.add(egui::Shape::convex_polygon(fang_right, pip_col, Stroke::NONE));

    let key_light = normalize3([0.42, 0.78, 0.46]);
    let rim_light = normalize3([-0.55, 0.25, -0.80]);

    for (i, vf) in visible.iter().enumerate() {
        let is_hov = hovered_idx == Some(i);
        let ndotl = dot3(vf.normal, key_light).clamp(-1.0, 1.0) * 0.5 + 0.5;
        let rim = dot3(vf.normal, rim_light).max(0.0);
        let lum = (0.18 + 0.46 * ndotl + 0.30 * vf.facing + 0.08 * rim).clamp(0.0, 1.0);
        let boost = if is_hov { 30.0 } else { 0.0 };
        let r = (20.0 + lum * 56.0 + boost).clamp(0.0, 255.0) as u8;
        let g = (23.0 + lum * 62.0 + boost).clamp(0.0, 255.0) as u8;
        let b = (30.0 + lum * 76.0 + boost).clamp(0.0, 255.0) as u8;
        let fill = Color32::from_rgba_unmultiplied(r, g, b, 240);
        painter.add(egui::Shape::convex_polygon(
            vf.quad.to_vec(),
            fill,
            Stroke::NONE,
        ));

        let edge_col = if is_hov {
            Palette::ACCENT
        } else {
            Color32::from_rgba_unmultiplied(
                212,
                220,
                236,
                (115.0 + vf.facing * 105.0).clamp(0.0, 230.0) as u8,
            )
        };
        let edge_stroke = Stroke::new(if is_hov { 1.35_f32 } else { 1.05_f32 }, edge_col);
        for e in 0..4 {
            painter.line_segment([vf.quad[e], vf.quad[(e + 1) % 4]], edge_stroke);
        }

        if vf.facing > 0.35 {
            let fc = pos2(
                (vf.quad[0].x + vf.quad[1].x + vf.quad[2].x + vf.quad[3].x) * 0.25,
                (vf.quad[0].y + vf.quad[1].y + vf.quad[2].y + vf.quad[3].y) * 0.25,
            );
            let inner: [Pos2; 4] = std::array::from_fn(|k| vf.quad[k] + (fc - vf.quad[k]) * 0.14);
            let chamfer_stroke = Stroke::new(
                0.75_f32,
                Color32::from_rgba_unmultiplied(232, 238, 250, if is_hov { 76 } else { 36 }),
            );
            for e in 0..4 {
                painter.line_segment([inner[e], inner[(e + 1) % 4]], chamfer_stroke);
            }
        }

        if vf.facing > 0.48 {
            let inlay_alpha = (((vf.facing - 0.48) / 0.35).clamp(0.0, 1.0) * 145.0) as u8;
            let inlay_col = Color32::from_rgba_unmultiplied(0xE2, 0xE8, 0xF6, inlay_alpha);
            let diamond_uv = [
                (0.66_f32, 0.76_f32),
                (0.75_f32, 0.66_f32),
                (0.66_f32, 0.56_f32),
                (0.57_f32, 0.66_f32),
            ];
            let dpts: Vec<Pos2> = diamond_uv
                .iter()
                .map(|&(u, v)| {
                    let p3 = [
                        vf.normal[0] * 1.003 + vf.right_3d[0] * u + vf.up_3d[0] * v,
                        vf.normal[1] * 1.003 + vf.right_3d[1] * u + vf.up_3d[1] * v,
                        vf.normal[2] * 1.003 + vf.right_3d[2] * u + vf.up_3d[2] * v,
                    ];
                    project(p3).0
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(dpts, inlay_col, Stroke::NONE));
        }

        let label_alpha_norm = cube_face_label_alpha(vf.facing);
        if label_alpha_norm > 0.0 {
            let alpha = (label_alpha_norm * 248.0) as u8;
            let text_col = Color32::from_rgba_unmultiplied(0xF4, 0xF7, 0xFC, alpha);
            let glyph_stroke = Stroke::new(1.2_f32, text_col);
            let chars = vf.label.as_bytes();
            let count = chars.len() as f32;
            if count > 0.0 {
                let max_span = 1.32_f32;
                let gap_ratio = 0.28_f32;
                let unit_w = (max_span / (count + (count - 1.0) * gap_ratio)).min(0.26_f32);
                let gap = unit_w * gap_ratio;
                let total_w = count * unit_w + (count - 1.0) * gap;
                let start_u = -total_w * 0.5;
                for (ci, &ch) in chars.iter().enumerate() {
                    let cell_u0 = start_u + (ci as f32) * (unit_w + gap);
                    for poly in cube_glyph_strokes(ch) {
                        let pts: Vec<Pos2> = poly
                            .iter()
                            .map(|&(gx, gy)| {
                                let u = cell_u0 + gx * unit_w;
                                let v = -0.22_f32 + gy * 0.44_f32;
                                let p3 = [
                                    vf.normal[0] * 1.002 + vf.right_3d[0] * u + vf.up_3d[0] * v,
                                    vf.normal[1] * 1.002 + vf.right_3d[1] * u + vf.up_3d[1] * v,
                                    vf.normal[2] * 1.002 + vf.right_3d[2] * u + vf.up_3d[2] * v,
                                ];
                                project(p3).0
                            })
                            .collect();
                        for seg in pts.windows(2) {
                            painter.line_segment([seg[0], seg[1]], glyph_stroke);
                        }
                    }
                }
            }
        }
    }

    let mut consumed = resp.hovered() || resp.dragged() || resp.clicked();
    if resp.dragged() {
        let d = resp.drag_delta();
        if d.length_sq() > 0.01 {
            actions.push(StudioAction::OrbitCamera(-d.x * 0.012, -d.y * 0.012));
        }
        consumed = true;
    } else if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            for vf in visible.iter().rev() {
                if point_in_convex_quad(pos, &vf.quad) {
                    let (ty, tp) = if vf.facing > 0.96 {
                        vf.opposite_snap
                    } else {
                        vf.snap
                    };
                    actions.push(StudioAction::SnapCameraView(ty, tp));
                    break;
                }
            }
        }
        consumed = true;
    }

    consumed
}

fn render_profiler_card(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    fps: f32,
    backend_label: &str,
) {
    let card_pos = if vp_rect.height() < 284.0 {
        pos2(vp_rect.left() + 8.0, vp_rect.top() + 50.0)
    } else {
        pos2(vp_rect.left() + 58.0, vp_rect.top() + 8.0)
    };
    let card_w = 210.0_f32.min((vp_rect.width() * 0.36).max(148.0));
    let card_rect = Rect::from_min_size(
        card_pos,
        vec2(card_w + 18.0, (vp_rect.bottom() - card_pos.y - 8.0).max(120.0)),
    )
    .intersect(vp_rect);
    ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.shrink_clip_rect(vp_rect);
            Frame::new()
                .fill(capsule_fill())
                .stroke(Stroke::new(1.0_f32, capsule_border()))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(card_w);
                    ui.set_max_width(card_w);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    let ms = if fps > 0.1 { 1000.0 / fps } else { 0.0 };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{fps:.0} FPS"))
                                .size(12.0)
                                .strong()
                                .color(if fps >= 55.0 {
                                    Palette::SUCCESS
                                } else {
                                    Palette::AMBER
                                }),
                        );
                        ui.label(
                            RichText::new(format!("{ms:.1} ms"))
                                .size(10.5)
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                    ui.label(
                        RichText::new(format!(
                            "{backend_label} • {} nodes",
                            studio.scene.nodes.len()
                        ))
                        .size(10.0)
                        .color(Palette::TEXT_MUTED),
                    );

                    let spark_w = ui.available_width().min(156.0);
                    let (graph_rect, _) = ui.allocate_exact_size(vec2(spark_w, 32.0), Sense::hover());
                    let painter = ui.painter_at(graph_rect);
                    painter.rect_filled(graph_rect, CornerRadius::same(2), Palette::BG_PANEL);
                    let count = studio.fps_history.len();
                    if count >= 2 {
                        let pts: Vec<Pos2> = studio
                            .fps_history
                            .iter()
                            .enumerate()
                            .map(|(i, sample)| {
                                let t = i as f32 / (count - 1) as f32;
                                let norm = (sample / 90.0).clamp(0.0, 1.0);
                                pos2(
                                    graph_rect.left() + t * graph_rect.width(),
                                    graph_rect.bottom() - norm * (graph_rect.height() - 4.0) - 2.0,
                                )
                            })
                            .collect();
                        for pair in pts.windows(2) {
                            painter.line_segment(
                                [pair[0], pair[1]],
                                Stroke::new(1.5_f32, Palette::ACCENT),
                            );
                        }
                    }
                    ui.add_space(4.0);
                    for line in studio.frame_timings.overlay_summary_lines() {
                        ui.label(
                            RichText::new(line)
                                .size(9.5)
                                .monospace()
                                .color(Palette::TEXT_SECONDARY),
                        );
                    }
                    ui.add_space(3.0);
                    if ui.small_button("Export JSON").clicked() {
                        let json = studio.frame_timings.to_json();
                        let out_dir = studio
                            .active_project
                            .as_ref()
                            .map(|name| studio.storage.project_dir(name))
                            .unwrap_or_else(|| studio.storage.root().to_path_buf());
                        let out_path = out_dir.join("perf_timings.json");
                        match bbe_engine::write_atomic_bytes(&out_path, json.as_bytes()) {
                            Ok(()) => studio.log_info(format!("Exported timings to {}", out_path.display())),
                            Err(e) => studio.log_error(format!("Failed exporting timings: {e}")),
                        }
                    }
                });
        });
}

pub fn render_2d_canvas(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    playtest_live: bool,
    actions: &mut Vec<StudioAction>,
) {
    let painter = ui.painter().with_clip_rect(vp_rect);
    painter.rect_filled(vp_rect, CornerRadius::ZERO, Palette::BG_DEEP);

    let zoom = studio.canvas_2d_zoom.clamp(0.25, 4.0);
    let origin = vp_rect.center() + studio.canvas_2d_pan;
    let world_to_screen = |wx: f32, wy: f32| pos2(origin.x + wx * zoom, origin.y + wy * zoom);
    let screen_to_world = |p: Pos2| vec2((p.x - origin.x) / zoom, (p.y - origin.y) / zoom);

    if studio.show_grid {
        let step = 32.0 * zoom;
        if step >= 8.0 {
            let start_x = ((vp_rect.left() - origin.x) / step).floor() as i32;
            let end_x = ((vp_rect.right() - origin.x) / step).ceil() as i32;
            for gx in start_x..=end_x {
                let x = origin.x + gx as f32 * step;
                let col = if gx == 0 {
                    Palette::BORDER_STRONG
                } else {
                    Color32::from_rgb(0x1B, 0x20, 0x2B)
                };
                painter.line_segment([pos2(x, vp_rect.top()), pos2(x, vp_rect.bottom())], Stroke::new(1.0_f32, col));
            }
            let start_y = ((vp_rect.top() - origin.y) / step).floor() as i32;
            let end_y = ((vp_rect.bottom() - origin.y) / step).ceil() as i32;
            for gy in start_y..=end_y {
                let y = origin.y + gy as f32 * step;
                let col = if gy == 0 {
                    Palette::BORDER_STRONG
                } else {
                    Color32::from_rgb(0x1B, 0x20, 0x2B)
                };
                painter.line_segment([pos2(vp_rect.left(), y), pos2(vp_rect.right(), y)], Stroke::new(1.0_f32, col));
            }
        }
    }

    for node in &studio.scene.nodes {
        if !studio.scene.is_effectively_visible(node.id) || node.kind != NodeKind::Tilemap2D {
            continue;
        }
        let ts = node.tilemap_2d.tile_size.max(4.0);
        let fill = rgba_to_color32(node.tilemap_2d.color);
        for &(cx, cy) in &node.tilemap_2d.cells {
            let wx = node.tilemap_2d.origin[0] + cx as f32 * ts;
            let wy = node.tilemap_2d.origin[1] + cy as f32 * ts;
            let r = Rect::from_min_size(world_to_screen(wx, wy), vec2(ts * zoom, ts * zoom));
            painter.rect_filled(r.shrink(1.0), CornerRadius::same(2), fill);
            painter.rect_stroke(
                r.shrink(1.0),
                CornerRadius::same(2),
                Stroke::new(1.0_f32, Palette::BORDER_STRONG),
                egui::StrokeKind::Inside,
            );
        }
    }

    let mut sprite_indices: Vec<usize> = studio
        .scene
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| studio.scene.is_effectively_visible(n.id) && n.kind == NodeKind::Sprite2D)
        .map(|(i, _)| i)
        .collect();
    sprite_indices.sort_by_key(|&i| (studio.scene.nodes[i].node_2d.z_index, i));

    for &idx in &sprite_indices {
        let node = &studio.scene.nodes[idx];
        let mut wx = node.node_2d.position[0];
        let mut wy = node.node_2d.position[1];
        if playtest_live && node.node_2d.physics_enabled && !node.node_2d.is_static {
            wx += studio.joystick_axis[0] * 120.0 * studio.playtest_2d_elapsed.min(0.5);
            let bounce = (studio.playtest_2d_elapsed * 2.4).sin().abs() * 18.0;
            wy -= bounce;
        }
        let center = world_to_screen(wx, wy);
        let sz = vec2(node.node_2d.size[0] * zoom, node.node_2d.size[1] * zoom);
        let rect = Rect::from_center_size(center, sz);
        let fill_color = rgba_to_color32(node.node_2d.color);
        let is_sel = !playtest_live && studio.selected_node_id == Some(node.id);
        let stroke = Stroke::new(
            if is_sel { 2.0_f32 } else { 1.0_f32 },
            if is_sel { Palette::ACCENT } else { Palette::BORDER },
        );
        let label_top = if node.node_2d.rotation_deg.abs() > 0.01 {
            let (sin_a, cos_a) = node.node_2d.rotation_deg.to_radians().sin_cos();
            let hw = sz.x * 0.5;
            let hh = sz.y * 0.5;
            let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
            let pts: Vec<Pos2> = corners
                .iter()
                .map(|&(lx, ly)| {
                    pos2(
                        center.x + lx * cos_a - ly * sin_a,
                        center.y + lx * sin_a + ly * cos_a,
                    )
                })
                .collect();
            let min_y = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            painter.add(egui::Shape::convex_polygon(pts, fill_color, stroke));
            min_y
        } else {
            painter.rect_filled(rect, CornerRadius::same(3), fill_color);
            painter.rect_stroke(
                rect,
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Outside,
            );
            rect.top()
        };
        if !playtest_live {
            painter.text(
                pos2(center.x, label_top - 8.0),
                Align2::CENTER_BOTTOM,
                &node.name,
                FontId::proportional(10.5),
                Palette::TEXT_PRIMARY,
            );
        }
    }

    if !playtest_live {
        for node in &studio.scene.nodes {
            if !studio.scene.is_effectively_visible(node.id) || node.kind != NodeKind::Camera2D {
                continue;
            }
            let center = world_to_screen(node.node_2d.position[0], node.node_2d.position[1]);
            let cam_z = node.node_2d.camera_zoom.max(0.25);
            let sz = vec2(320.0 * zoom / cam_z, 180.0 * zoom / cam_z);
            let rect = Rect::from_center_size(center, sz);
            painter.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(1.5_f32, Palette::ACCENT),
                egui::StrokeKind::Outside,
            );
            painter.text(
                pos2(rect.left() + 4.0, rect.top() + 4.0),
                Align2::LEFT_TOP,
                &node.name,
                FontId::proportional(10.0),
                Palette::ACCENT,
            );
        }

        let resp = ui.interact(vp_rect, Id::new("bbe_2d_canvas_interact"), Sense::click_and_drag());
        let allow_2d_input = !studio.any_modal_open() && studio.panel_layout.active_splitter.is_none();
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if allow_2d_input && resp.hovered() && scroll.abs() > 0.1 {
            studio.canvas_2d_zoom = (studio.canvas_2d_zoom * (1.0 + scroll * 0.0015)).clamp(0.25, 4.0);
        }
        if allow_2d_input && (resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary)) {
            studio.canvas_2d_pan += resp.drag_delta();
        }

        let selected_is_tilemap = studio
            .selected_node_id
            .and_then(|id| studio.scene.node_by_id(id))
            .is_some_and(|n| n.kind == NodeKind::Tilemap2D);

        if allow_2d_input
            && selected_is_tilemap
            && studio.ui_drag_state.is_none()
            && (resp.clicked_by(egui::PointerButton::Primary)
                || resp.dragged_by(egui::PointerButton::Primary))
        {
            if resp.clicked_by(egui::PointerButton::Primary)
                || resp.drag_started_by(egui::PointerButton::Primary)
            {
                studio.push_undo();
            }
            if let Some(pos) = resp.interact_pointer_pos() {
                let w = screen_to_world(pos);
                let erase = studio.tilemap_erase_mode;
                if let Some(sel_id) = studio.selected_node_id {
                    if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                        let ts = node.tilemap_2d.tile_size.max(4.0);
                        let cx = ((w.x - node.tilemap_2d.origin[0]) / ts).floor() as i32;
                        let cy = ((w.y - node.tilemap_2d.origin[1]) / ts).floor() as i32;
                        if erase {
                            let before = node.tilemap_2d.cells.len();
                            node.tilemap_2d.cells.retain(|&c| c != (cx, cy));
                            if node.tilemap_2d.cells.len() != before {
                                studio.dirty = true;
                            }
                        } else if !node.tilemap_2d.cells.contains(&(cx, cy)) {
                            node.tilemap_2d.cells.push((cx, cy));
                            studio.dirty = true;
                        }
                    }
                }
            }
        } else if allow_2d_input && resp.dragged_by(egui::PointerButton::Primary) && studio.ui_drag_state.is_none() {
            let is_drag_start = resp.drag_started_by(egui::PointerButton::Primary);
            let is_movable_2d = studio
                .selected_node_id
                .and_then(|id| studio.scene.node_by_id(id))
                .is_some_and(|n| !n.locked && matches!(n.kind, NodeKind::Sprite2D | NodeKind::Camera2D));
            if is_drag_start && is_movable_2d {
                studio.push_undo();
            }
            let delta = resp.drag_delta() / zoom;
            let moved_sprite = studio
                .selected_node_id
                .and_then(|id| studio.scene.node_by_id_mut(id))
                .filter(|n| !n.locked && matches!(n.kind, NodeKind::Sprite2D | NodeKind::Camera2D))
                .map(|n| {
                    n.node_2d.position[0] += delta.x;
                    n.node_2d.position[1] += delta.y;
                })
                .is_some();
            if moved_sprite {
                studio.dirty = true;
            } else {
                studio.canvas_2d_pan += resp.drag_delta();
            }
        } else if allow_2d_input && resp.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let w = screen_to_world(pos);
                let mut picked = None;
                for &idx in sprite_indices.iter().rev() {
                    let node = &studio.scene.nodes[idx];
                    let hw = node.node_2d.size[0] * 0.5;
                    let hh = node.node_2d.size[1] * 0.5;
                    if (w.x - node.node_2d.position[0]).abs() <= hw
                        && (w.y - node.node_2d.position[1]).abs() <= hh
                    {
                        picked = Some(node.id);
                        break;
                    }
                }
                if let Some(id) = picked {
                    studio.selected_node_id = Some(id);
                }
            }
        }

        if studio.ui_overlay_enabled {
            render_screen_gui_overlay(studio, ui, vp_rect, false, actions);
        }
    } else {
        render_screen_gui_overlay(studio, ui, vp_rect, true, actions);
    }
}

pub fn render_screen_gui_overlay(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    interactive_playtest: bool,
    actions: &mut Vec<StudioAction>,
) {
    if vp_rect.width() < 4.0 || vp_rect.height() < 4.0 {
        return;
    }

    let ui_node_ids: Vec<u32> = studio
        .scene
        .nodes
        .iter()
        .filter(|n| studio.scene.is_effectively_visible(n.id) && n.kind.is_ui())
        .map(|n| n.id)
        .collect();

    if ui_node_ids.is_empty() {
        return;
    }

    let painter = ui.painter().with_clip_rect(vp_rect);
    let mut show_center_x_guide = false;
    let mut show_center_y_guide = false;

    for node_id in ui_node_ids {
        let Some((kind, mut props)) = studio
            .scene
            .node_by_id(node_id)
            .map(|n| (n.kind, n.ui.clone()))
        else {
            continue;
        };
        props.clamp_to_viewport();
        let rect = ui_control_rect(vp_rect, &props);
        let fill = rgba_to_color32(props.color);
        let alpha_factor = props.color[3].clamp(0.0, 1.0);

        match kind {
            NodeKind::UiPanel => {
                painter.rect_filled(rect, CornerRadius::same(4), fill);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0_f32, Palette::BORDER_STRONG),
                    egui::StrokeKind::Inside,
                );
                if !props.text.is_empty() {
                    painter.text(
                        pos2(rect.left() + 8.0, rect.top() + 6.0),
                        Align2::LEFT_TOP,
                        &props.text,
                        FontId::proportional(12.0),
                        Palette::TEXT_PRIMARY,
                    );
                }
            }
            NodeKind::UiLabel => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &props.text,
                    FontId::proportional(14.0),
                    fill,
                );
            }
            NodeKind::UiButton => {
                let pressed = interactive_playtest && studio.pressed_ui_buttons.contains(&node_id);
                let btn_fill = if pressed {
                    Color32::from_rgba_unmultiplied(
                        Palette::ACCENT.r(),
                        Palette::ACCENT.g(),
                        Palette::ACCENT.b(),
                        (alpha_factor * 255.0).round() as u8,
                    )
                } else {
                    fill
                };
                painter.rect_filled(rect, CornerRadius::same(5), btn_fill);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(5),
                    Stroke::new(
                        1.0_f32,
                        Color32::from_white_alpha((80.0 * alpha_factor).round() as u8),
                    ),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &props.text,
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
            }
            NodeKind::UiProgressBar => {
                painter.rect_filled(
                    rect,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(
                        0x11,
                        0x13,
                        0x18,
                        (210.0 * alpha_factor).round() as u8,
                    ),
                );
                let frac = props.value.clamp(0.0, 1.0);
                let bar_w = rect.width() * frac;
                let fill_rect = Rect::from_min_size(rect.min, vec2(bar_w, rect.height()));
                painter.rect_filled(fill_rect, CornerRadius::same(3), fill);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(3),
                    Stroke::new(1.0_f32, Palette::BORDER_STRONG),
                    egui::StrokeKind::Inside,
                );
                if !props.text.is_empty() {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        format!("{} {}%", props.text, (frac * 100.0).round() as i32),
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                }
            }
            NodeKind::UiJoystick => {
                let radius = (rect.width().min(rect.height()) * 0.45).max(16.0);
                let center = rect.center();
                let bg_alpha = (165.0 * alpha_factor).round() as u8;
                painter.circle(
                    center,
                    radius,
                    Color32::from_rgba_unmultiplied(0x17, 0x1A, 0x22, bg_alpha),
                    Stroke::new(1.5_f32, fill),
                );
                let knob_offset = if interactive_playtest {
                    vec2(
                        studio.joystick_axis[0] * radius * 0.55,
                        studio.joystick_axis[1] * radius * 0.55,
                    )
                } else {
                    Vec2::ZERO
                };
                painter.circle_filled(center + knob_offset, radius * 0.38, fill);
            }
            _ => {}
        }

        if interactive_playtest {
            if !studio.playtest_paused {
                match kind {
                    NodeKind::UiButton => {
                        let resp = ui.interact(
                            rect,
                            Id::new(("bbe_play_ui_btn", node_id)),
                            Sense::click_and_drag(),
                        );
                        let is_down = resp.is_pointer_button_down_on() || resp.clicked();
                        let was_down = studio.pressed_ui_buttons.contains(&node_id);
                        if is_down != was_down {
                            if is_down {
                                studio.pressed_ui_buttons.insert(node_id);
                            } else {
                                studio.pressed_ui_buttons.remove(&node_id);
                            }
                            actions.push(StudioAction::UiButtonState(node_id, is_down));
                        }
                    }
                    NodeKind::UiJoystick => {
                        let resp = ui.interact(
                            rect,
                            Id::new(("bbe_play_ui_joy", node_id)),
                            Sense::drag(),
                        );
                        let radius = (rect.width().min(rect.height()) * 0.45).max(16.0);
                        if resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let d = pos - rect.center();
                                let len = d.length().max(1e-4);
                                let clamped = if len > radius { d * (radius / len) } else { d };
                                let ax = (clamped.x / radius).clamp(-1.0, 1.0);
                                let ay = (clamped.y / radius).clamp(-1.0, 1.0);
                                studio.joystick_axis = [ax, ay];
                                actions.push(StudioAction::UiInputAxis(ax, ay));
                            }
                        } else if resp.drag_stopped() {
                            studio.joystick_axis = [0.0, 0.0];
                            actions.push(StudioAction::UiInputAxis(0.0, 0.0));
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }

        let is_selected = studio.selected_node_id == Some(node_id);
        let drag_resp = ui.interact(
            rect,
            Id::new(("bbe_edit_ui_ctrl", node_id)),
            Sense::click_and_drag(),
        );
        if drag_resp.clicked() || drag_resp.drag_started() {
            studio.selected_node_id = Some(node_id);
        }
        if drag_resp.drag_started() {
            if let Some(start_pos) = drag_resp.interact_pointer_pos() {
                studio.push_undo();
                studio.ui_drag_state = Some(UiDragState {
                    node_id,
                    mode: UiDragMode::Move,
                    start_pointer: start_pos,
                    start_offset_pct: [props.offset_x_pct, props.offset_y_pct],
                    start_size_pct: [props.width_pct, props.height_pct],
                });
            }
        }

        if is_selected {
            painter.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(1.5_f32, Palette::ACCENT),
                egui::StrokeKind::Outside,
            );
            let corners = [
                (UiResizeCorner::TopLeft, rect.left_top()),
                (UiResizeCorner::TopRight, rect.right_top()),
                (UiResizeCorner::BottomLeft, rect.left_bottom()),
                (UiResizeCorner::BottomRight, rect.right_bottom()),
            ];
            for (corner, corner_pos) in corners {
                let handle_rect = Rect::from_center_size(corner_pos, vec2(10.0, 10.0));
                painter.rect_filled(handle_rect, CornerRadius::same(2), Palette::ACCENT);
                painter.rect_stroke(
                    handle_rect,
                    CornerRadius::same(2),
                    Stroke::new(1.0_f32, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
                let h_resp = ui.interact(
                    Rect::from_center_size(corner_pos, vec2(28.0, 28.0)),
                    Id::new(("bbe_ui_handle", node_id, corner as u8)),
                    Sense::drag(),
                );
                if h_resp.drag_started() {
                    if let Some(start_pos) = h_resp.interact_pointer_pos() {
                        studio.push_undo();
                        studio.ui_drag_state = Some(UiDragState {
                            node_id,
                            mode: UiDragMode::Resize(corner),
                            start_pointer: start_pos,
                            start_offset_pct: [props.offset_x_pct, props.offset_y_pct],
                            start_size_pct: [props.width_pct, props.height_pct],
                        });
                    }
                }
            }
        }
    }

    if !interactive_playtest {
        let pointer_down = ui.input(|i| i.pointer.primary_down());
        let pointer_pos = ui.input(|i| i.pointer.interact_pos());

        if let Some(drag) = studio.ui_drag_state {
            if !pointer_down {
                studio.ui_drag_state = None;
            } else if let Some(cur) = pointer_pos {
                let dx_pct = ((cur.x - drag.start_pointer.x) / vp_rect.width().max(1.0)) * 100.0;
                let dy_pct = ((cur.y - drag.start_pointer.y) / vp_rect.height().max(1.0)) * 100.0;
                if let Some(node) = studio.scene.node_by_id_mut(drag.node_id) {
                    match drag.mode {
                        UiDragMode::Move => {
                            let w = node.ui.width_pct.clamp(4.0, 100.0);
                            let h = node.ui.height_pct.clamp(3.0, 100.0);
                            let max_x = (100.0 - w).max(0.0);
                            let max_y = (100.0 - h).max(0.0);
                            let mut nx = (drag.start_offset_pct[0] + dx_pct).clamp(0.0, max_x);
                            let mut ny = (drag.start_offset_pct[1] + dy_pct).clamp(0.0, max_y);

                            let cx = nx + w * 0.5;
                            let cy = ny + h * 0.5;
                            if (cx - 50.0).abs() <= 1.5 {
                                nx = (50.0 - w * 0.5).clamp(0.0, max_x);
                                show_center_x_guide = true;
                            }
                            if (cy - 50.0).abs() <= 1.5 {
                                ny = (50.0 - h * 0.5).clamp(0.0, max_y);
                                show_center_y_guide = true;
                            }
                            node.ui.offset_x_pct = nx;
                            node.ui.offset_y_pct = ny;
                            node.ui.clamp_to_viewport();
                        }
                        UiDragMode::Resize(corner) => {
                            let sx = drag.start_offset_pct[0];
                            let sy = drag.start_offset_pct[1];
                            let sw = drag.start_size_pct[0];
                            let sh = drag.start_size_pct[1];
                            let (x, y, w, h) = match corner {
                                UiResizeCorner::BottomRight => (
                                    sx,
                                    sy,
                                    (sw + dx_pct).clamp(4.0, 100.0 - sx),
                                    (sh + dy_pct).clamp(3.0, 100.0 - sy),
                                ),
                                UiResizeCorner::TopRight => {
                                    let clamped_dy = dy_pct.clamp(-sy, sh - 3.0);
                                    (
                                        sx,
                                        sy + clamped_dy,
                                        (sw + dx_pct).clamp(4.0, 100.0 - sx),
                                        sh - clamped_dy,
                                    )
                                }
                                UiResizeCorner::BottomLeft => {
                                    let clamped_dx = dx_pct.clamp(-sx, sw - 4.0);
                                    (
                                        sx + clamped_dx,
                                        sy,
                                        sw - clamped_dx,
                                        (sh + dy_pct).clamp(3.0, 100.0 - sy),
                                    )
                                }
                                UiResizeCorner::TopLeft => {
                                    let clamped_dx = dx_pct.clamp(-sx, sw - 4.0);
                                    let clamped_dy = dy_pct.clamp(-sy, sh - 3.0);
                                    (
                                        sx + clamped_dx,
                                        sy + clamped_dy,
                                        sw - clamped_dx,
                                        sh - clamped_dy,
                                    )
                                }
                            };
                            node.ui.offset_x_pct = x;
                            node.ui.offset_y_pct = y;
                            node.ui.width_pct = w;
                            node.ui.height_pct = h;
                            node.ui.clamp_to_viewport();
                        }
                    }
                    studio.dirty = true;
                }
            }
        }

        if show_center_x_guide {
            let cx = vp_rect.center().x;
            painter.line_segment(
                [pos2(cx, vp_rect.top()), pos2(cx, vp_rect.bottom())],
                Stroke::new(1.0_f32, Palette::ACCENT),
            );
        }
        if show_center_y_guide {
            let cy = vp_rect.center().y;
            painter.line_segment(
                [pos2(vp_rect.left(), cy), pos2(vp_rect.right(), cy)],
                Stroke::new(1.0_f32, Palette::ACCENT),
            );
        }
    }
}

fn rgba_to_color32(c: [f32; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        (c[3].clamp(0.0, 1.0) * 255.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static VP_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = VP_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("bbe_vp_test_{tag}_{}_{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn run_vp_frame(
        studio: &mut BbeStudioUi,
        ctx: &egui::Context,
        vp_rect: Rect,
        events: Vec<egui::Event>,
    ) -> (Vec<StudioAction>, egui::FullOutput) {
        run_vp_frame_at(studio, ctx, vp_rect, events, None)
    }

    fn run_vp_frame_at(
        studio: &mut BbeStudioUi,
        ctx: &egui::Context,
        vp_rect: Rect,
        events: Vec<egui::Event>,
        time: Option<f64>,
    ) -> (Vec<StudioAction>, egui::FullOutput) {
        let mut actions = Vec::new();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            events,
            time,
            ..Default::default()
        };
        let full = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_3d_viewport_overlay(
                    studio,
                    ui,
                    vp_rect,
                    60.0,
                    "Vulkan",
                    0.0,
                    0.0,
                    &mut actions,
                );
            });
        });
        (actions, full)
    }

    fn find_glyph_center(
        shapes: &[egui::epaint::ClippedShape],
        needle: &str,
        within: Rect,
    ) -> Option<Pos2> {
        for cs in shapes {
            if let egui::epaint::Shape::Text(ts) = &cs.shape {
                if ts.galley.text() == needle {
                    let r = Rect::from_min_size(ts.pos, ts.galley.size());
                    if within.intersects(r) {
                        return Some(r.center());
                    }
                }
            }
        }
        None
    }

    fn click_vp(
        studio: &mut BbeStudioUi,
        ctx: &egui::Context,
        vp_rect: Rect,
        pt: Pos2,
    ) -> Vec<StudioAction> {
        let _ = run_vp_frame(studio, ctx, vp_rect, vec![egui::Event::PointerMoved(pt)]);
        let _ = run_vp_frame(
            studio,
            ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(pt),
                egui::Event::PointerButton {
                    pos: pt,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (actions, _) = run_vp_frame(
            studio,
            ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(pt),
                egui::Event::PointerButton {
                    pos: pt,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        actions
    }

    #[test]
    fn bottom_pill_is_centered_near_bottom_and_clear_of_other_bars() {
        let vp = Rect::from_min_size(pos2(200.0, 40.0), vec2(640.0, 400.0));
        let pill = bottom_action_pill_rect(vp);
        let left = gizmo_toolbar_rect(vp);
        let bar = view_mode_bar_rect(vp);
        let cube = orientation_cube_rect(vp);
        assert!((pill.center().x - vp.center().x).abs() < 0.5);
        assert!((pill.bottom() - (vp.bottom() - 14.0)).abs() < 0.5);
        assert!(!pill.intersects(left));
        assert!(!pill.intersects(bar));
        assert!(!pill.intersects(cube));
    }

    #[test]
    fn bottom_pill_add_duplicate_delete_and_camera_focus_lock_work() {
        let root = temp_dir("pill_and_lock");
        let mut studio = BbeStudioUi::new(root.clone());
        let cube_id = studio.add_node_and_select(NodeKind::Cube);
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(100.0, 40.0), vec2(800.0, 520.0));

        let (_, full) = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());
        let tool_rect = gizmo_toolbar_rect(vp_rect);
        let pill_rect = bottom_action_pill_rect(vp_rect);
        let bar_rect = view_mode_bar_rect(vp_rect);

        let focus_pt = find_glyph_center(&full.shapes, icons::FOCUS, bar_rect)
            .expect("focus button in top-right capsule");
        let focus_actions = click_vp(&mut studio, &ctx, vp_rect, focus_pt);
        assert!(focus_actions.contains(&StudioAction::FocusNode(cube_id)));

        let lock_pt = find_glyph_center(&full.shapes, icons::CROSSHAIR, tool_rect)
            .expect("focus-lock button in left capsule");
        assert!(!camera_focus_lock_enabled(&ctx));
        let lock_actions = click_vp(&mut studio, &ctx, vp_rect, lock_pt);
        assert!(camera_focus_lock_enabled(&ctx));
        assert!(lock_actions.contains(&StudioAction::FocusNode(cube_id)));

        if let Some(n) = studio.scene.node_by_id_mut(cube_id) {
            n.transform.position[0] += 2.0;
        }
        let (follow_actions, _) = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());
        assert!(follow_actions.contains(&StudioAction::FocusNode(cube_id)));

        studio.selected_node_id = None;
        let _ = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());
        assert!(!camera_focus_lock_enabled(&ctx));

        let add_pt = find_glyph_center(&full.shapes, icons::PLUS, pill_rect)
            .expect("add button in bottom pill");
        let add_actions = click_vp(&mut studio, &ctx, vp_rect, add_pt);
        assert!(studio.add_node_popup_open);
        assert!(!add_actions.iter().any(|a| matches!(a, StudioAction::TapPick3D(_, _))));
        studio.add_node_popup_open = false;

        studio.selected_node_id = Some(cube_id);
        let count_before_dup = studio.scene.nodes.len();
        let dup_pt = find_glyph_center(&full.shapes, icons::COPY, pill_rect)
            .expect("duplicate button in bottom pill");
        let _ = click_vp(&mut studio, &ctx, vp_rect, dup_pt);
        assert_eq!(studio.scene.nodes.len(), count_before_dup + 1);
        let dup_id = studio.selected_node_id.expect("duplicated node selected");
        assert_ne!(dup_id, cube_id);

        let del_pt = find_glyph_center(&full.shapes, icons::TRASH_2, pill_rect)
            .expect("delete button in bottom pill");
        let _ = click_vp(&mut studio, &ctx, vp_rect, del_pt);
        assert_eq!(studio.scene.nodes.len(), count_before_dup);
        assert!(studio.scene.node_by_id(dup_id).is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cube_edge_on_label_culling_and_degenerate_quad_area() {
        assert_eq!(cube_face_label_alpha(-0.5), 0.0);
        assert_eq!(cube_face_label_alpha(0.0), 0.0);
        assert_eq!(cube_face_label_alpha(0.30), 0.0);
        let mid = cube_face_label_alpha(0.425);
        assert!((mid - 0.5).abs() < 1e-4);
        assert_eq!(cube_face_label_alpha(0.55), 1.0);
        assert_eq!(cube_face_label_alpha(1.0), 1.0);

        let degenerate = [
            pos2(100.0, 100.0),
            pos2(140.0, 100.0),
            pos2(140.0, 100.05),
            pos2(100.0, 100.05),
        ];
        assert!(quad_area_2d(&degenerate) < 4.0);

        let valid = [
            pos2(0.0, 0.0),
            pos2(20.0, 0.0),
            pos2(20.0, 20.0),
            pos2(0.0, 20.0),
        ];
        assert!((quad_area_2d(&valid) - 400.0).abs() < 1e-3);
    }

    #[test]
    fn orientation_cube_shapes_stay_clipped_within_expanded_cube_rect() {
        let root = temp_dir("cube_clip");
        let mut studio = BbeStudioUi::new(root.clone());
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(100.0, 40.0), vec2(800.0, 520.0));
        let cube_rect = orientation_cube_rect(vp_rect);
        let expected_clip = cube_rect.expand(4.0).intersect(vp_rect);

        let mut actions = Vec::new();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            ..Default::default()
        };
        let full = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_3d_viewport_overlay(
                    &mut studio,
                    ui,
                    vp_rect,
                    60.0,
                    "Vulkan",
                    0.78,
                    0.025,
                    &mut actions,
                );
            });
        });

        let cube_clipped_count = full
            .shapes
            .iter()
            .filter(|cs| {
                (cs.clip_rect.min.x - expected_clip.min.x).abs() < 0.5
                    && (cs.clip_rect.max.x - expected_clip.max.x).abs() < 0.5
                    && (cs.clip_rect.min.y - expected_clip.min.y).abs() < 0.5
                    && (cs.clip_rect.max.y - expected_clip.max.y).abs() < 0.5
            })
            .count();
        assert!(cube_clipped_count > 0);
        let _ = std::fs::remove_dir_all(&root);
    }


    #[test]
    fn viewport_containment_blocks_out_of_bounds_and_emits_raw_deltas() {
        let root = temp_dir("containment_raw_deltas");
        let mut studio = BbeStudioUi::new(root.clone());
        studio.settings.orbit_sensitivity = 3.0;
        studio.settings.invert_orbit_y = true;
        studio.settings.pan_sensitivity = 2.5;
        studio.settings.zoom_sensitivity = 3.5;
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(260.0, 44.0), vec2(600.0, 460.0));

        let _ = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());

        let outside_start = pos2(950.0, 260.0);
        let outside_end = pos2(1040.0, 310.0);
        let outside_click = click_vp(&mut studio, &ctx, vp_rect, outside_start);
        assert!(outside_click.is_empty());

        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(outside_start),
                egui::Event::PointerButton {
                    pos: outside_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (outside_drag, _) = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(outside_end)],
        );
        assert!(outside_drag.is_empty());
        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerButton {
                pos: outside_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );

        let inside_pt = vp_rect.center();
        let inside_click = click_vp(&mut studio, &ctx, vp_rect, inside_pt);
        let picked = inside_click.iter().find_map(|a| match *a {
            StudioAction::TapPick3D(nx, ny) => Some((nx, ny)),
            _ => None,
        });
        let (nx, ny) = picked.expect("in-bounds tap emits TapPick3D");
        assert!((nx - 0.5).abs() < 1e-3);
        assert!((ny - 0.5).abs() < 1e-3);

        let drag_start = pos2(vp_rect.center().x - 20.0, vp_rect.center().y - 10.0);
        let drag_end = pos2(drag_start.x + 25.0, drag_start.y + 15.0);
        let _ = run_vp_frame(&mut studio, &ctx, vp_rect, vec![egui::Event::PointerMoved(drag_start)]);
        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(drag_start),
                egui::Event::PointerButton {
                    pos: drag_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (drag_actions, _) = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(drag_end)],
        );
        let delta = drag_actions.iter().find_map(|a| match *a {
            StudioAction::OrbitCamera(dx, dy) => Some((dx, dy)),
            StudioAction::SurfaceDrag3D {
                dx, dy, phase: 1, ..
            } => Some((dx, dy)),
            _ => None,
        });
        let (dx, dy) = delta.expect("in-bounds drag emits raw delta");
        assert!((dx - (-25.0 * 0.008)).abs() < 1e-4);
        assert!((dy - (-15.0 * 0.008)).abs() < 1e-4);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn viewport_drag_survives_crossing_toolbar_and_leaving_vp_rect() {
        let root = temp_dir("drag_across_overlay_and_outside");
        let mut studio = BbeStudioUi::new(root.clone());
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(260.0, 44.0), vec2(600.0, 460.0));
        let _ = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());

        let start = vp_rect.center();
        let over_toolbar = pos2(vp_rect.left() + 26.0, vp_rect.top() + 90.0);
        let outside_right = pos2(vp_rect.right() + 140.0, vp_rect.center().y + 30.0);
        let outside_further = pos2(vp_rect.right() + 210.0, vp_rect.center().y + 50.0);

        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (a1, _) = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(over_toolbar)],
        );
        let is_primary_drag = |a: &StudioAction| {
            matches!(
                a,
                StudioAction::OrbitCamera(_, _)
                    | StudioAction::SurfaceDrag3D { phase: 1, .. }
            )
        };
        assert!(
            a1.iter().any(is_primary_drag),
            "drag must continue when crossing left gizmo toolbar"
        );
        let (a2, _) = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(outside_right)],
        );
        assert!(
            a2.iter().any(is_primary_drag),
            "drag must continue when moving outside vp_rect"
        );
        let (a3, _) = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(outside_further)],
        );
        assert!(
            a3.iter().any(is_primary_drag),
            "drag must keep emitting actions outside vp_rect until release"
        );
        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerButton {
                pos: outside_further,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );

        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (pan_out, _) = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(outside_right)],
        );
        assert!(
            pan_out.iter().any(|a| matches!(a, StudioAction::PanCamera(_, _))),
            "pan drag must continue outside vp_rect"
        );
        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerButton {
                pos: outside_right,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );

        let _ = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(over_toolbar),
                egui::Event::PointerButton {
                    pos: over_toolbar,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (from_overlay, _) = run_vp_frame(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(start)],
        );
        assert!(
            !from_overlay.iter().any(|a| matches!(
                a,
                StudioAction::OrbitCamera(_, _) | StudioAction::SurfaceDrag3D { .. }
            )),
            "drag starting on overlay must not orbit or surface drag"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn select_mode_surface_drag_3d_lifecycle() {
        let root = temp_dir("select_surface_drag_lifecycle");
        let mut studio = BbeStudioUi::new(root.clone());
        studio.gizmo_mode = GizmoMode::Select;
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(260.0, 44.0), vec2(600.0, 460.0));
        let _ = run_vp_frame_at(&mut studio, &ctx, vp_rect, Vec::new(), Some(0.0));

        let start = vp_rect.center();
        let moved = pos2(start.x + 30.0, start.y - 20.0);

        let _ = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            Some(1.0),
        );
        let (swipe_actions, _) = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(moved)],
            Some(1.05),
        );
        assert!(!studio.surface_drag_active);
        assert!(swipe_actions
            .iter()
            .any(|a| matches!(a, StudioAction::OrbitCamera(_, _))));
        assert!(!swipe_actions
            .iter()
            .any(|a| matches!(a, StudioAction::SurfaceDrag3D { .. })));
        let _ = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerButton {
                pos: moved,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            Some(1.10),
        );

        let _ = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            Some(2.0),
        );
        let (hold_actions, _) = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            Vec::new(),
            Some(2.35),
        );
        assert!(studio.surface_drag_active);
        let p0 = hold_actions.iter().find_map(|a| match *a {
            StudioAction::SurfaceDrag3D { nx, ny, dx, dy, phase: 0 } => Some((nx, ny, dx, dy)),
            _ => None,
        });
        let (nx0, ny0, dx0, dy0) = p0.expect("phase 0 SurfaceDrag3D emitted after hold");
        assert!((nx0 - 0.5).abs() < 1e-3);
        assert!((ny0 - 0.5).abs() < 1e-3);
        assert!(dx0.abs() < 1e-6 && dy0.abs() < 1e-6);

        let (move_actions, _) = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerMoved(moved)],
            Some(2.40),
        );
        let p1 = move_actions.iter().find_map(|a| match *a {
            StudioAction::SurfaceDrag3D { nx, ny, dx, dy, phase: 1 } => Some((nx, ny, dx, dy)),
            _ => None,
        });
        let (nx1, ny1, dx1, dy1) = p1.expect("phase 1 SurfaceDrag3D emitted");
        assert!((nx1 - (0.5 + 30.0 / 600.0)).abs() < 1e-3);
        assert!((ny1 - (0.5 - 20.0 / 460.0)).abs() < 1e-3);
        assert!((dx1 - (-30.0 * 0.008)).abs() < 1e-4);
        assert!((dy1 - (20.0 * 0.008)).abs() < 1e-4);
        assert!(!move_actions.iter().any(|a| matches!(a, StudioAction::OrbitCamera(_, _))));

        let (end_actions, _) = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            vec![egui::Event::PointerButton {
                pos: moved,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            Some(2.45),
        );
        assert!(!studio.surface_drag_active);
        assert!(end_actions.iter().any(|a| matches!(
            a,
            StudioAction::SurfaceDrag3D { phase: 2, .. }
        )));

        let _ = run_vp_frame_at(
            &mut studio,
            &ctx,
            vp_rect,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            Some(3.0),
        );
        let _ = run_vp_frame_at(&mut studio, &ctx, vp_rect, Vec::new(), Some(3.35));
        assert!(studio.surface_drag_active);
        studio.settings_modal = true;
        let (cancel_actions, _) = run_vp_frame_at(&mut studio, &ctx, vp_rect, Vec::new(), Some(3.40));
        assert!(!studio.surface_drag_active);
        assert!(cancel_actions.iter().any(|a| matches!(
            a,
            StudioAction::SurfaceDrag3D { phase: 2, .. }
        )));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn view_mode_toggles_sync_settings_and_mark_dirty() {
        let root = temp_dir("view_mode_settings_sync");
        let mut studio = BbeStudioUi::new(root.clone());
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(100.0, 40.0), vec2(800.0, 520.0));
        let bar_rect = view_mode_bar_rect(vp_rect);
        let (_, full) = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());

        let initial_grid = studio.show_grid;
        studio.settings_dirty = false;
        let grid_pt = find_glyph_center(&full.shapes, icons::GRID_3X3, bar_rect)
            .expect("grid toggle in view mode bar");
        let _ = click_vp(&mut studio, &ctx, vp_rect, grid_pt);
        assert_eq!(studio.show_grid, !initial_grid);
        assert_eq!(studio.settings.show_grid, studio.show_grid);
        assert!(studio.settings_dirty);

        let initial_stats = studio.show_stats;
        studio.settings_dirty = false;
        let stats_pt = find_glyph_center(&full.shapes, icons::ACTIVITY, bar_rect)
            .expect("stats toggle in view mode bar");
        let _ = click_vp(&mut studio, &ctx, vp_rect, stats_pt);
        assert_eq!(studio.show_stats, !initial_stats);
        assert_eq!(studio.settings.show_fps_overlay, studio.show_stats);
        assert!(studio.settings_dirty);

        let initial_wire = studio.wireframe;
        studio.settings_dirty = false;
        let wire_pt = find_glyph_center(&full.shapes, icons::BOX, bar_rect)
            .expect("wireframe toggle in view mode bar");
        let _ = click_vp(&mut studio, &ctx, vp_rect, wire_pt);
        assert_eq!(studio.wireframe, !initial_wire);
        assert_eq!(studio.settings.wireframe_shading, studio.wireframe);
        assert!(studio.settings_dirty);

        let initial_ortho = studio.is_ortho;
        let proj_label = if initial_ortho { "Ortho" } else { "Persp" };
        studio.settings_dirty = false;
        let ortho_pt = find_glyph_center(&full.shapes, proj_label, bar_rect)
            .expect("ortho toggle in view mode bar");
        let _ = click_vp(&mut studio, &ctx, vp_rect, ortho_pt);
        assert_eq!(studio.is_ortho, !initial_ortho);
        assert_eq!(studio.settings.orthographic, studio.is_ortho);
        assert!(studio.settings_dirty);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn camera_lock_temp_clears_when_studio_flag_resets() {
        let root = temp_dir("camera_lock_reset_sync");
        let mut studio = BbeStudioUi::new(root.clone());
        let cube_id = studio.add_node_and_select(NodeKind::Cube);
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(100.0, 40.0), vec2(800.0, 520.0));
        let tool_rect = gizmo_toolbar_rect(vp_rect);
        let (_, full) = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());

        let lock_pt = find_glyph_center(&full.shapes, icons::CROSSHAIR, tool_rect)
            .expect("focus-lock button in left capsule");
        let _ = click_vp(&mut studio, &ctx, vp_rect, lock_pt);
        assert!(camera_focus_lock_enabled(&ctx));
        assert!(studio.camera_locked_to_selection);

        studio.camera_locked_to_selection = false;
        studio.selected_node_id = Some(cube_id);
        let _ = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());
        assert!(!camera_focus_lock_enabled(&ctx));
        assert!(!studio.camera_locked_to_selection);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn focus_selected_emits_focus_node_for_non_primitives_and_multi_select() {
        let root = temp_dir("focus_non_primitives_multi");
        let mut studio = BbeStudioUi::new(root.clone());
        let ctx = egui::Context::default();
        let vp_rect = Rect::from_min_size(pos2(100.0, 40.0), vec2(800.0, 520.0));
        let bar_rect = view_mode_bar_rect(vp_rect);

        let skel_id = studio.add_node_and_select(NodeKind::Skeleton3D);
        let (_, full) = run_vp_frame(&mut studio, &ctx, vp_rect, Vec::new());
        let focus_pt = find_glyph_center(&full.shapes, icons::FOCUS, bar_rect)
            .expect("focus button in top-right capsule");
        let skel_actions = click_vp(&mut studio, &ctx, vp_rect, focus_pt);
        assert!(skel_actions.contains(&StudioAction::FocusNode(skel_id)));

        let bone_id = studio.add_node_and_select(NodeKind::Bone3D);
        let bone_actions = click_vp(&mut studio, &ctx, vp_rect, focus_pt);
        assert!(bone_actions.contains(&StudioAction::FocusNode(bone_id)));

        let sprite_id = studio.add_node_and_select(NodeKind::Sprite2D);
        let sprite_actions = click_vp(&mut studio, &ctx, vp_rect, focus_pt);
        assert!(sprite_actions.contains(&StudioAction::FocusNode(sprite_id)));

        studio.selected_node_id = None;
        studio.scene.selected_id = None;
        studio.scene.selected_ids = vec![skel_id, bone_id];
        let multi_actions = click_vp(&mut studio, &ctx, vp_rect, focus_pt);
        assert!(multi_actions.contains(&StudioAction::FocusNode(skel_id)));

        let _ = std::fs::remove_dir_all(&root);
    }
}
