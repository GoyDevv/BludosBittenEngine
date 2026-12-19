use crate::icons;
use crate::model::NodeKind;
use crate::studio::{BbeStudioUi, StudioAction};
use crate::theme::Palette;
use egui::{
    Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, UiBuilder, pos2, vec2,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UiGizmoMode {
    Select,
    Move,
    Resize,
}

fn rgba_to_color32(rgba: [f32; 4], opacity: f32) -> Color32 {
    let r = (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (rgba[3].clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn compute_canvas_rect(outer: Rect) -> Rect {
    let pad = 18.0;
    let avail_w = (outer.width() - pad * 2.0).max(120.0);
    let avail_h = (outer.height() - pad * 2.0).max(80.0);
    let target_aspect = 16.0 / 9.0;
    let (cw, ch) = if avail_w / avail_h > target_aspect {
        (avail_h * target_aspect, avail_h)
    } else {
        (avail_w, avail_w / target_aspect)
    };
    Rect::from_center_size(outer.center(), vec2(cw, ch))
}

fn ui_node_screen_rect(
    canvas: Rect,
    anchor_x: f32,
    anchor_y: f32,
    pos_x: f32,
    pos_y: f32,
    width: f32,
    height: f32,
) -> Rect {
    let sx = canvas.width() / 1280.0;
    let sy = canvas.height() / 720.0;
    let cx = canvas.left() + anchor_x.clamp(0.0, 1.0) * canvas.width() + pos_x * sx;
    let cy = canvas.top() + anchor_y.clamp(0.0, 1.0) * canvas.height() + pos_y * sy;
    let w = (width.max(16.0)) * sx;
    let h = (height.max(16.0)) * sy;
    Rect::from_center_size(pos2(cx, cy), vec2(w, h))
}

fn paint_ui_element(
    painter: &egui::Painter,
    node_kind: NodeKind,
    rect: Rect,
    ui_props: &crate::model::UiElementProps,
    knob_offset: [f32; 2],
    pressed: bool,
    scale_factor: f32,
) {
    let op = ui_props.opacity.clamp(0.0, 1.0);
    let mut bg = rgba_to_color32(ui_props.bg_color, op);
    if pressed {
        bg = Color32::from_rgba_unmultiplied(
            bg.r().saturating_sub(28),
            bg.g().saturating_sub(28),
            bg.b().saturating_sub(28),
            bg.a(),
        );
    }
    let stroke_col = rgba_to_color32(ui_props.stroke_color, op);
    let stroke_w = (ui_props.stroke_width.max(0.0) * scale_factor).clamp(0.0, 12.0);
    let cr = ((ui_props.corner_radius.max(0.0) * scale_factor).round() as u8).min(64);
    let stroke = if stroke_w > 0.05 {
        Stroke::new(stroke_w, stroke_col)
    } else {
        Stroke::NONE
    };

    match node_kind {
        NodeKind::UiJoyStick => {
            let center = rect.center();
            let outer_r = (rect.width().min(rect.height()) * 0.5).max(16.0);
            let knob_ratio = (ui_props.joystick_knob_radius / ui_props.joystick_outer_radius.max(1.0))
                .clamp(0.2, 0.7);
            let knob_r = (outer_r * knob_ratio).max(8.0);
            let ring_fill = Color32::from_rgba_unmultiplied(
                bg.r(),
                bg.g(),
                bg.b(),
                ((f32::from(bg.a()) * 0.28).round() as u8).max(24),
            );
            painter.circle_filled(center, outer_r, ring_fill);
            painter.circle_stroke(
                center,
                outer_r,
                Stroke::new((stroke_w.max(1.8)).min(6.0), bg),
            );
            let max_travel = (outer_r - knob_r * 0.65).max(4.0);
            let knob_center = pos2(
                center.x + knob_offset[0].clamp(-1.0, 1.0) * max_travel,
                center.y + knob_offset[1].clamp(-1.0, 1.0) * max_travel,
            );
            let knob_col = rgba_to_color32(ui_props.joystick_knob_color, op);
            painter.circle_filled(knob_center, knob_r, knob_col);
            painter.circle_stroke(
                knob_center,
                knob_r,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 70)),
            );
        }
        NodeKind::UiFrame => {
            painter.rect_filled(rect, CornerRadius::same(cr), bg);
            if stroke_w > 0.05 {
                painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
            }
        }
        NodeKind::UiTextView | NodeKind::UiTextButton => {
            painter.rect_filled(rect, CornerRadius::same(cr), bg);
            if stroke_w > 0.05 {
                painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
            }
            let text_col = rgba_to_color32(ui_props.text_color, op);
            let fsize = (ui_props.font_size.max(8.0) * scale_factor).clamp(8.0, 64.0);
            let align = match ui_props.text_align {
                0 => Align2::LEFT_CENTER,
                2 => Align2::RIGHT_CENTER,
                _ => Align2::CENTER_CENTER,
            };
            let pad_x = ui_props.padding[3].max(6.0) * scale_factor;
            let text_pos = match ui_props.text_align {
                0 => pos2(rect.left() + pad_x, rect.center().y),
                2 => pos2(rect.right() - pad_x, rect.center().y),
                _ => rect.center(),
            };
            painter.text(
                text_pos,
                align,
                &ui_props.text,
                FontId::proportional(fsize),
                text_col,
            );
        }
        NodeKind::UiImageView | NodeKind::UiImageButton => {
            let tint = rgba_to_color32(ui_props.image_tint, op);
            let fill = if bg.a() > 0 { bg } else { tint };
            painter.rect_filled(rect, CornerRadius::same(cr), fill);
            if stroke_w > 0.05 {
                painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
            }
            let icon_glyph = if node_kind == NodeKind::UiImageButton {
                icons::IMAGE
            } else {
                icons::IMAGE
            };
            let label = ui_props
                .image_path
                .as_deref()
                .and_then(|p| p.rsplit('/').next())
                .unwrap_or(if node_kind == NodeKind::UiImageButton {
                    "ImageButton"
                } else {
                    "ImageView"
                });
            let text_col = rgba_to_color32(ui_props.text_color, op);
            let fsize = (12.0 * scale_factor).clamp(8.0, 22.0);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("{icon_glyph} {label}"),
                FontId::proportional(fsize),
                text_col,
            );
        }
        _ => {}
    }
}

pub fn render_ui_mode_canvas(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, Palette::BG_DEEP);

        let toolbar_h = 34.0;
        let toolbar_rect = Rect::from_min_size(rect.min, vec2(rect.width(), toolbar_h));
        let canvas_outer = Rect::from_min_max(pos2(rect.left(), rect.top() + toolbar_h), rect.max);

        ui.scope_builder(UiBuilder::new().max_rect(toolbar_rect), |ui| {
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(toolbar_rect.width() - 16.0, toolbar_h - 8.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.label(
                            RichText::new(format!("{} UI Mode", icons::LAYOUT_GRID))
                                .size(11.0)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.separator();

                        for (mode, lbl) in [
                            (UiGizmoMode::Select, "Select"),
                            (UiGizmoMode::Move, "Move"),
                            (UiGizmoMode::Resize, "Resize"),
                        ] {
                            let active = studio.ui_gizmo_mode == mode;
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(lbl).size(10.0).color(if active {
                                            Color32::WHITE
                                        } else {
                                            Palette::TEXT_MUTED
                                        }),
                                    )
                                    .fill(if active {
                                        Palette::ACCENT
                                    } else {
                                        Palette::BG_SURFACE
                                    })
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                studio.ui_gizmo_mode = mode;
                            }
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new(if studio.ui_snap_grid {
                                        "Snap: ON"
                                    } else {
                                        "Snap: OFF"
                                    })
                                    .size(9.5)
                                    .color(if studio.ui_snap_grid {
                                        Color32::WHITE
                                    } else {
                                        Palette::TEXT_MUTED
                                    }),
                                )
                                .fill(if studio.ui_snap_grid {
                                    Palette::BG_ACTIVE
                                } else {
                                    Palette::BG_SURFACE
                                })
                                .corner_radius(CornerRadius::same(4))
                                .min_size(vec2(0.0, 22.0)),
                            )
                            .clicked()
                        {
                            studio.ui_snap_grid = !studio.ui_snap_grid;
                        }

                        ui.separator();

                        for (kind, lbl) in [
                            (NodeKind::UiFrame, "+ Frame"),
                            (NodeKind::UiTextView, "+ Text"),
                            (NodeKind::UiTextButton, "+ Button"),
                            (NodeKind::UiJoyStick, "+ JoyStick"),
                            (NodeKind::UiImageView, "+ Image"),
                            (NodeKind::UiImageButton, "+ ImgBtn"),
                        ] {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(lbl)
                                            .size(9.5)
                                            .color(Palette::TEXT_PRIMARY),
                                    )
                                    .fill(Palette::BG_SURFACE)
                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                studio.add_ui_element_auto_parent(kind);
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(icons::X)
                                            .size(11.0)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .fill(Palette::BG_SURFACE)
                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(22.0, 22.0)),
                                )
                                .on_hover_text("Return to 3D Viewport")
                                .clicked()
                            {
                                studio.ui_mode_active = false;
                                if studio.top_ribbon_tab == 2 {
                                    studio.top_ribbon_tab = 0;
                                }
                            }
                        });
                    });
                });
        });

        let canvas = compute_canvas_rect(canvas_outer);
        let painter = ui.painter_at(canvas_outer);
        painter.rect_filled(canvas, CornerRadius::same(6), Color32::from_rgb(20, 22, 28));
        painter.rect_stroke(
            canvas,
            CornerRadius::same(6),
            Stroke::new(1.5_f32, Palette::BORDER_BRIGHT),
            StrokeKind::Outside,
        );

        let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
        let cols = 16;
        let rows = 9;
        for i in 1..cols {
            let x = canvas.left() + (i as f32 / cols as f32) * canvas.width();
            painter.line_segment([pos2(x, canvas.top()), pos2(x, canvas.bottom())], Stroke::new(1.0_f32, grid_col));
        }
        for j in 1..rows {
            let y = canvas.top() + (j as f32 / rows as f32) * canvas.height();
            painter.line_segment([pos2(canvas.left(), y), pos2(canvas.right(), y)], Stroke::new(1.0_f32, grid_col));
        }

        let mut ui_nodes: Vec<(u32, NodeKind, crate::model::UiElementProps)> = studio
            .scene
            .nodes
            .iter()
            .filter(|n| n.kind.is_ui_element() && studio.scene.is_effectively_visible(n.id))
            .map(|n| (n.id, n.kind, n.ui.clone()))
            .collect();
        ui_nodes.sort_by_key(|(_, _, u)| u.z_index);

        let scale_factor = (canvas.width() / 1280.0).clamp(0.25, 2.0);
        let sx = canvas.width() / 1280.0;
        let sy = canvas.height() / 720.0;

        let mut clicked_id: Option<u32> = None;
        let mut move_delta: Option<(u32, f32, f32)> = None;
        let mut resize_delta: Option<(u32, f32, f32, f32, f32)> = None;
        let mut drag_started = false;

        for (nid, kind, props) in &ui_nodes {
            let r = ui_node_screen_rect(
                canvas,
                props.anchor_x,
                props.anchor_y,
                props.pos_x,
                props.pos_y,
                props.width,
                props.height,
            );
            paint_ui_element(&painter, *kind, r, props, [0.0, 0.0], false, scale_factor);

            let resp = ui.interact(r, Id::new(("bbe_ui_canvas_el", *nid)), Sense::click_and_drag());
            if resp.clicked() || resp.drag_started() {
                clicked_id = Some(*nid);
            }
            if resp.drag_started() {
                drag_started = true;
            }
            if resp.dragged() && studio.ui_gizmo_mode != UiGizmoMode::Resize {
                let d = resp.drag_delta();
                if d.x.abs() > 0.0 || d.y.abs() > 0.0 {
                    move_delta = Some((*nid, d.x / sx.max(0.01), d.y / sy.max(0.01)));
                }
            }
        }

        if let Some(sel_id) = studio.selected_node_id {
            if let Some((_, _, props)) = ui_nodes.iter().find(|(id, _, _)| *id == sel_id) {
                let r = ui_node_screen_rect(
                    canvas,
                    props.anchor_x,
                    props.anchor_y,
                    props.pos_x,
                    props.pos_y,
                    props.width,
                    props.height,
                );
                let gizmo_col = Color32::from_rgb(0x38, 0xBD, 0xF8);
                painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.8_f32, gizmo_col), StrokeKind::Outside);
                painter.text(
                    pos2(r.center().x, r.top() - 10.0),
                    Align2::CENTER_BOTTOM,
                    format!("{:.0} x {:.0}", props.width, props.height),
                    FontId::monospace(9.5),
                    gizmo_col,
                );

                let handle_sz = 10.0;
                let handles: [(Pos2, f32, f32, f32, f32, &str); 4] = [
                    (r.left_top(), 0.5, 0.5, -1.0, -1.0, "lt"),
                    (r.right_top(), 0.5, 0.5, 1.0, -1.0, "rt"),
                    (r.left_bottom(), 0.5, 0.5, -1.0, 1.0, "lb"),
                    (r.right_bottom(), 0.5, 0.5, 1.0, 1.0, "rb"),
                ];
                for (hpos, px_mul, py_mul, w_mul, h_mul, tag) in handles {
                    let hrect = Rect::from_center_size(hpos, vec2(handle_sz, handle_sz));
                    painter.rect_filled(hrect, CornerRadius::same(2), Color32::WHITE);
                    painter.rect_stroke(hrect, CornerRadius::same(2), Stroke::new(1.5_f32, gizmo_col), StrokeKind::Outside);
                    let hresp = ui.interact(
                        hrect.expand(4.0),
                        Id::new(("bbe_ui_resize_handle", sel_id, tag)),
                        Sense::drag(),
                    );
                    if hresp.drag_started() {
                        drag_started = true;
                    }
                    if hresp.dragged() {
                        let d = hresp.drag_delta();
                        let dx = d.x / sx.max(0.01);
                        let dy = d.y / sy.max(0.01);
                        resize_delta = Some((
                            sel_id,
                            dx * px_mul,
                            dy * py_mul,
                            dx * w_mul,
                            dy * h_mul,
                        ));
                    }
                }
            }
        }

        if drag_started {
            studio.push_undo();
        }
        if let Some(cid) = clicked_id {
            studio.select_single_node(cid);
        }
        if let Some((nid, dx, dy)) = move_delta {
            if let Some(n) = studio.scene.node_by_id_mut(nid) {
                n.ui.pos_x += dx;
                n.ui.pos_y += dy;
                if studio.ui_snap_grid {
                    n.ui.pos_x = (n.ui.pos_x / 8.0).round() * 8.0;
                    n.ui.pos_y = (n.ui.pos_y / 8.0).round() * 8.0;
                }
                studio.dirty = true;
            }
        }
        if let Some((nid, dpx, dpy, dw, dh)) = resize_delta {
            if let Some(n) = studio.scene.node_by_id_mut(nid) {
                n.ui.pos_x += dpx;
                n.ui.pos_y += dpy;
                n.ui.width = (n.ui.width + dw).clamp(24.0, 1280.0);
                n.ui.height = (n.ui.height + dh).clamp(20.0, 720.0);
                if studio.ui_snap_grid {
                    n.ui.width = (n.ui.width / 8.0).round() * 8.0;
                    n.ui.height = (n.ui.height / 8.0).round() * 8.0;
                }
                studio.dirty = true;
            }
        }
    });
}

fn compute_joystick_axis(r: Rect, pos: Pos2, deadzone: f32) -> [f32; 2] {
    let center = r.center();
    let outer_r = (r.width().min(r.height()) * 0.5).max(16.0);
    let mut dx = (pos.x - center.x) / outer_r;
    let mut dy = (pos.y - center.y) / outer_r;
    let len = (dx * dx + dy * dy).sqrt();
    if len > 1.0 {
        dx /= len;
        dy /= len;
    }
    let dz = deadzone.clamp(0.0, 0.5);
    if len >= dz {
        [dx, -dy]
    } else {
        [0.0, 0.0]
    }
}

pub fn render_playtest_gui_overlay(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    actions: &mut Vec<StudioAction>,
) {
    let mut ui_nodes: Vec<(u32, NodeKind, crate::model::UiElementProps, Rect)> = studio
        .scene
        .nodes
        .iter()
        .filter(|n| n.kind.is_ui_element() && studio.scene.is_effectively_visible(n.id))
        .map(|n| {
            let r = ui_node_screen_rect(
                rect,
                n.ui.anchor_x,
                n.ui.anchor_y,
                n.ui.pos_x,
                n.ui.pos_y,
                n.ui.width,
                n.ui.height,
            );
            (n.id, n.kind, n.ui.clone(), r)
        })
        .collect();
    if ui_nodes.is_empty() {
        studio.playtest_touch_events.clear();
        return;
    }
    ui_nodes.sort_by_key(|(_, _, u, _)| u.z_index);

    let scale_factor = (rect.width() / 1280.0).clamp(0.3, 2.0);
    let painter = ui.painter_at(rect);

    if !studio.playtest_touch_events.is_empty()
        || !studio.playtest_touches.is_empty()
        || !studio.playtest_touch_captures.is_empty()
    {
        studio.using_multitouch_backend = true;
    }
    let use_multitouch = studio.using_multitouch_backend;

    if use_multitouch {
        let events: Vec<(i32, u8, [f32; 2])> = std::mem::take(&mut studio.playtest_touch_events);
        for (pid, action, pos_arr) in events {
            let pos = Pos2::new(pos_arr[0], pos_arr[1]);
            match action {
                0 => {
                    if !rect.contains(pos) {
                        continue;
                    }
                    let hit = ui_nodes.iter().rev().find(|(_, kind, props, r)| {
                        let interactive = match kind {
                            NodeKind::UiJoyStick => true,
                            NodeKind::UiTextButton | NodeKind::UiImageButton | NodeKind::UiFrame => {
                                props.interactive && !props.pass_through
                            }
                            _ => false,
                        };
                        interactive && r.contains(pos)
                    });
                    if let Some((nid, kind, props, r)) = hit {
                        let nid = *nid;
                        let kind = *kind;
                        let r = *r;
                        studio.playtest_touch_captures.insert(pid, nid);
                        studio.playtest_touch_prev_pos.insert(pid, pos_arr);
                        match kind {
                            NodeKind::UiJoyStick => {
                                let axis = compute_joystick_axis(r, pos, props.joystick_deadzone);
                                studio.runtime_joystick_axes.insert(nid, axis);
                                actions.push(StudioAction::UiJoystick {
                                    node_id: nid,
                                    x: axis[0],
                                    y: axis[1],
                                });
                            }
                            NodeKind::UiTextButton | NodeKind::UiImageButton => {
                                studio.runtime_button_states.insert(nid, true);
                                actions.push(StudioAction::UiButton {
                                    node_id: nid,
                                    pressed: true,
                                    clicked: false,
                                });
                            }
                            NodeKind::UiFrame => {
                                actions.push(StudioAction::UiTouch {
                                    node_id: nid,
                                    phase: 0,
                                    x: pos.x - r.left(),
                                    y: pos.y - r.top(),
                                    dx: 0.0,
                                    dy: 0.0,
                                });
                            }
                            _ => {}
                        }
                    }
                }
                2 => {
                    if let Some(&nid) = studio.playtest_touch_captures.get(&pid) {
                        let prev = studio
                            .playtest_touch_prev_pos
                            .insert(pid, pos_arr)
                            .unwrap_or(pos_arr);
                        let dx = pos_arr[0] - prev[0];
                        let dy = pos_arr[1] - prev[1];
                        if let Some((_, kind, props, r)) = ui_nodes.iter().find(|(id, _, _, _)| *id == nid) {
                            match kind {
                                NodeKind::UiJoyStick => {
                                    let axis = compute_joystick_axis(*r, pos, props.joystick_deadzone);
                                    studio.runtime_joystick_axes.insert(nid, axis);
                                    actions.push(StudioAction::UiJoystick {
                                        node_id: nid,
                                        x: axis[0],
                                        y: axis[1],
                                    });
                                }
                                NodeKind::UiFrame => {
                                    if dx.abs() > 0.0 || dy.abs() > 0.0 {
                                        actions.push(StudioAction::UiTouch {
                                            node_id: nid,
                                            phase: 1,
                                            x: pos.x - r.left(),
                                            y: pos.y - r.top(),
                                            dx,
                                            dy,
                                        });
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                1 | 3 => {
                    studio.playtest_touch_prev_pos.remove(&pid);
                    if let Some(nid) = studio.playtest_touch_captures.remove(&pid) {
                        let still_held = studio.playtest_touch_captures.values().any(|&v| v == nid);
                        if let Some((_, kind, _, r)) = ui_nodes.iter().find(|(id, _, _, _)| *id == nid) {
                            match kind {
                                NodeKind::UiJoyStick => {
                                    if !still_held {
                                        studio.runtime_joystick_axes.insert(nid, [0.0, 0.0]);
                                        actions.push(StudioAction::UiJoystick {
                                            node_id: nid,
                                            x: 0.0,
                                            y: 0.0,
                                        });
                                    }
                                }
                                NodeKind::UiTextButton | NodeKind::UiImageButton => {
                                    if !still_held {
                                        let clicked = action == 1 && r.contains(pos);
                                        studio.runtime_button_states.insert(nid, false);
                                        actions.push(StudioAction::UiButton {
                                            node_id: nid,
                                            pressed: false,
                                            clicked,
                                        });
                                    }
                                }
                                NodeKind::UiFrame => {
                                    actions.push(StudioAction::UiTouch {
                                        node_id: nid,
                                        phase: 2,
                                        x: pos.x - r.left(),
                                        y: pos.y - r.top(),
                                        dx: 0.0,
                                        dy: 0.0,
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        for (nid, kind, props, r) in &ui_nodes {
            match kind {
                NodeKind::UiJoyStick => {
                    let live_axis = studio
                        .runtime_joystick_axes
                        .get(nid)
                        .copied()
                        .unwrap_or([0.0, 0.0]);
                    let active = studio.playtest_touch_captures.values().any(|&v| v == *nid);
                    paint_ui_element(
                        &painter,
                        *kind,
                        *r,
                        props,
                        [live_axis[0], -live_axis[1]],
                        active,
                        scale_factor,
                    );
                }
                NodeKind::UiTextButton | NodeKind::UiImageButton => {
                    let pressed = studio.runtime_button_states.get(nid).copied().unwrap_or(false);
                    paint_ui_element(&painter, *kind, *r, props, [0.0, 0.0], pressed, scale_factor);
                }
                NodeKind::UiFrame | NodeKind::UiTextView | NodeKind::UiImageView => {
                    paint_ui_element(&painter, *kind, *r, props, [0.0, 0.0], false, scale_factor);
                }
                _ => {}
            }
        }
        return;
    }

    for (nid, kind, props, r) in &ui_nodes {
        let r = *r;
        match kind {
            NodeKind::UiJoyStick => {
                let resp = ui.interact(r, Id::new(("bbe_pt_joy", *nid)), Sense::drag());
                if resp.dragged() {
                    let axis = resp
                        .interact_pointer_pos()
                        .map(|pos| compute_joystick_axis(r, pos, props.joystick_deadzone))
                        .unwrap_or([0.0, 0.0]);
                    studio.runtime_joystick_axes.insert(*nid, axis);
                    actions.push(StudioAction::UiJoystick {
                        node_id: *nid,
                        x: axis[0],
                        y: axis[1],
                    });
                } else if resp.drag_stopped() {
                    studio.runtime_joystick_axes.insert(*nid, [0.0, 0.0]);
                    actions.push(StudioAction::UiJoystick {
                        node_id: *nid,
                        x: 0.0,
                        y: 0.0,
                    });
                }
                let live_axis = studio
                    .runtime_joystick_axes
                    .get(nid)
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                paint_ui_element(
                    &painter,
                    *kind,
                    r,
                    props,
                    [live_axis[0], -live_axis[1]],
                    resp.dragged(),
                    scale_factor,
                );
            }
            NodeKind::UiTextButton | NodeKind::UiImageButton => {
                let resp = if props.interactive && !props.pass_through {
                    Some(ui.interact(r, Id::new(("bbe_pt_btn", *nid)), Sense::click_and_drag()))
                } else {
                    None
                };
                let pressed = resp.as_ref().is_some_and(|r| r.is_pointer_button_down_on());
                let clicked = resp.as_ref().is_some_and(|r| r.clicked());
                let prev = studio.runtime_button_states.get(nid).copied().unwrap_or(false);
                if pressed != prev || clicked {
                    studio.runtime_button_states.insert(*nid, pressed);
                    actions.push(StudioAction::UiButton {
                        node_id: *nid,
                        pressed,
                        clicked,
                    });
                }
                paint_ui_element(&painter, *kind, r, props, [0.0, 0.0], pressed, scale_factor);
            }
            NodeKind::UiFrame => {
                paint_ui_element(&painter, *kind, r, props, [0.0, 0.0], false, scale_factor);
                if props.interactive && !props.pass_through {
                    let resp = ui.interact(r, Id::new(("bbe_pt_frame", *nid)), Sense::click_and_drag());
                    if resp.drag_started() {
                        let p = resp.interact_pointer_pos().unwrap_or(r.center());
                        actions.push(StudioAction::UiTouch {
                            node_id: *nid,
                            phase: 0,
                            x: p.x - r.left(),
                            y: p.y - r.top(),
                            dx: 0.0,
                            dy: 0.0,
                        });
                    }
                    if resp.dragged() {
                        let p = resp.interact_pointer_pos().unwrap_or(r.center());
                        let d = resp.drag_delta();
                        if d.x.abs() > 0.0 || d.y.abs() > 0.0 {
                            actions.push(StudioAction::UiTouch {
                                node_id: *nid,
                                phase: 1,
                                x: p.x - r.left(),
                                y: p.y - r.top(),
                                dx: d.x,
                                dy: d.y,
                            });
                        }
                    }
                    if resp.drag_stopped() {
                        let p = resp.interact_pointer_pos().unwrap_or(r.center());
                        actions.push(StudioAction::UiTouch {
                            node_id: *nid,
                            phase: 2,
                            x: p.x - r.left(),
                            y: p.y - r.top(),
                            dx: 0.0,
                            dy: 0.0,
                        });
                    }
                }
            }
            NodeKind::UiTextView | NodeKind::UiImageView => {
                paint_ui_element(&painter, *kind, r, props, [0.0, 0.0], false, scale_factor);
            }
            _ => {}
        }
    }
}
