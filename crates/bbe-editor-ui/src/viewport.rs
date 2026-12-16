use crate::model::{GizmoMode, NodeKind, UiControlProps};
use crate::studio::{BbeStudioUi, StudioAction, UiDragMode, UiDragState, UiResizeCorner};
use crate::theme::Palette;
use egui::{
    Align2, Area, Button, Color32, CornerRadius, FontId, Frame, Id, Margin, Order, Pos2, Rect,
    RichText, Sense, Stroke, Vec2, pos2, vec2,
};
use std::f32::consts::FRAC_PI_2;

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

    let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
    if bg_resp.hovered() && scroll_y.abs() > 0.1 {
        actions.push(StudioAction::ZoomCamera(-scroll_y * 0.015));
    }

    let ui_drag_active = studio.ui_drag_state.is_some();
    if !ui_drag_active {
        if bg_resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = bg_resp.interact_pointer_pos() {
                if studio.selected_node_id.is_some() && studio.gizmo_mode != GizmoMode::Select {
                    let nx = ((pos.x - vp_rect.left()) / vp_rect.width().max(1.0)).clamp(0.0, 1.0);
                    let ny = ((pos.y - vp_rect.top()) / vp_rect.height().max(1.0)).clamp(0.0, 1.0);
                    studio.gizmo_drag_start = Some([nx, ny]);
                } else {
                    studio.gizmo_drag_start = None;
                }
            }
        }
        if bg_resp.dragged_by(egui::PointerButton::Primary) {
            if let Some([sx, sy]) = studio.gizmo_drag_start {
                if let Some(pos) = bg_resp.interact_pointer_pos() {
                    let ex = ((pos.x - vp_rect.left()) / vp_rect.width().max(1.0)).clamp(0.0, 1.0);
                    let ey = ((pos.y - vp_rect.top()) / vp_rect.height().max(1.0)).clamp(0.0, 1.0);
                    actions.push(StudioAction::DragGizmo3D {
                        start_nx: sx,
                        start_ny: sy,
                        end_nx: ex,
                        end_ny: ey,
                    });
                    studio.gizmo_drag_start = Some([ex, ey]);
                }
            } else {
                let d = bg_resp.drag_delta();
                if d.length_sq() > 0.01 {
                    actions.push(StudioAction::OrbitCamera(-d.x * 0.008, -d.y * 0.008));
                }
            }
        }
        if bg_resp.drag_stopped() {
            studio.gizmo_drag_start = None;
        }
        if bg_resp.dragged_by(egui::PointerButton::Middle)
            || bg_resp.dragged_by(egui::PointerButton::Secondary)
        {
            let d = bg_resp.drag_delta();
            if d.length_sq() > 0.01 {
                actions.push(StudioAction::PanCamera(-d.x * 0.015, d.y * 0.015));
            }
        }
        if bg_resp.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = bg_resp.interact_pointer_pos() {
                let nx = ((pos.x - vp_rect.left()) / vp_rect.width().max(1.0)).clamp(0.0, 1.0);
                let ny = ((pos.y - vp_rect.top()) / vp_rect.height().max(1.0)).clamp(0.0, 1.0);
                actions.push(StudioAction::TapPick3D(nx, ny));
            }
        }
    }

    if studio.ui_overlay_enabled {
        render_screen_gui_overlay(studio, ui, vp_rect, false, actions);
    }

    Area::new(Id::new("bbe_gizmo_rail"))
        .order(Order::Foreground)
        .fixed_pos(pos2(vp_rect.left() + 8.0, vp_rect.top() + 8.0))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(0x17, 0x1A, 0x22, 224))
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        for (mode, label) in [
                            (GizmoMode::Select, "Sel"),
                            (GizmoMode::Move, "Mov"),
                            (GizmoMode::Rotate, "Rot"),
                            (GizmoMode::Scale, "Scl"),
                        ] {
                            let active = studio.gizmo_mode == mode;
                            if ui
                                .add_sized(
                                    vec2(38.0, 26.0),
                                    Button::new(RichText::new(label).size(10.5).strong().color(
                                        if active {
                                            Palette::TEXT_PRIMARY
                                        } else {
                                            Palette::TEXT_MUTED
                                        },
                                    ))
                                    .fill(if active {
                                        Palette::ACCENT_SOFT
                                    } else {
                                        Palette::BG_SURFACE
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if active {
                                            Palette::ACCENT
                                        } else {
                                            Palette::BORDER
                                        },
                                    )),
                                )
                                .clicked()
                            {
                                studio.gizmo_mode = mode;
                            }
                        }
                        let snap_active = studio.snap_enabled;
                        if ui
                            .add_sized(
                                vec2(38.0, 26.0),
                                Button::new(RichText::new("Snp").size(10.5).strong().color(
                                    if snap_active {
                                        Palette::AMBER
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ))
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if snap_active {
                                        Palette::AMBER
                                    } else {
                                        Palette::BORDER
                                    },
                                )),
                            )
                            .clicked()
                        {
                            studio.snap_enabled = !studio.snap_enabled;
                        }
                    });
                });
        });

    Area::new(Id::new("bbe_vp_top_right"))
        .order(Order::Foreground)
        .fixed_pos(pos2((vp_rect.right() - 252.0).max(vp_rect.left() + 60.0), vp_rect.top() + 8.0))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(0x17, 0x1A, 0x22, 224))
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(5, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let proj_txt = if studio.is_ortho { "Ortho" } else { "Persp" };
                        if ui
                            .add(Button::new(RichText::new(proj_txt).size(10.5)).min_size(vec2(46.0, 24.0)))
                            .clicked()
                        {
                            studio.is_ortho = !studio.is_ortho;
                        }
                        let shade_txt = if studio.wireframe { "Wire" } else { "Shaded" };
                        if ui
                            .add(Button::new(RichText::new(shade_txt).size(10.5)).min_size(vec2(52.0, 24.0)))
                            .clicked()
                        {
                            studio.wireframe = !studio.wireframe;
                        }
                        if ui
                            .add(
                                Button::new(RichText::new("# Grid").size(10.5).color(
                                    if studio.show_grid {
                                        Palette::ACCENT
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ))
                                .min_size(vec2(48.0, 24.0)),
                            )
                            .clicked()
                        {
                            studio.show_grid = !studio.show_grid;
                        }
                        if ui
                            .add(
                                Button::new(RichText::new("Stats").size(10.5).color(
                                    if studio.show_stats {
                                        Palette::AMBER
                                    } else {
                                        Palette::TEXT_MUTED
                                    },
                                ))
                                .min_size(vec2(44.0, 24.0)),
                            )
                            .clicked()
                        {
                            studio.show_stats = !studio.show_stats;
                        }
                    });
                });
        });

    render_orientation_gizmo(ui, vp_rect, camera_yaw, camera_pitch, actions);

    if studio.show_stats {
        render_profiler_card(studio, ui, vp_rect, fps, backend_label);
    }
}

fn render_orientation_gizmo(
    ui: &mut egui::Ui,
    vp_rect: Rect,
    camera_yaw: f32,
    camera_pitch: f32,
    actions: &mut Vec<StudioAction>,
) {
    let gizmo_size = 72.0;
    let center = pos2(
        (vp_rect.right() - 46.0).max(vp_rect.left() + 46.0),
        (vp_rect.top() + 82.0).min(vp_rect.bottom() - 46.0),
    );
    let gizmo_rect = Rect::from_center_size(center, vec2(gizmo_size, gizmo_size));
    let painter = ui.painter().with_clip_rect(vp_rect);
    painter.circle(
        center,
        32.0,
        Color32::from_rgba_unmultiplied(0x11, 0x13, 0x18, 200),
        Stroke::new(1.0_f32, Palette::BORDER),
    );

    let cy = camera_yaw.cos();
    let sy = camera_yaw.sin();
    let cp = camera_pitch.cos();
    let sp = camera_pitch.sin();

    let project = |v: [f32; 3]| -> (Pos2, f32) {
        let rx = v[0] * cy - v[2] * sy;
        let rz_yaw = v[0] * sy + v[2] * cy;
        let ry = v[1] * cp - rz_yaw * sp;
        let rz = v[1] * sp + rz_yaw * cp;
        let screen = pos2(center.x + rx * 22.0, center.y - ry * 22.0);
        (screen, rz)
    };

    let mut axes = [
        ("X", [1.0, 0.0, 0.0], Palette::AXIS_X, FRAC_PI_2, 0.0),
        ("Y", [0.0, 1.0, 0.0], Palette::AXIS_Y, 0.0, 1.48),
        ("Z", [0.0, 0.0, 1.0], Palette::AXIS_Z, 0.0, 0.0),
    ];
    axes.sort_by(|a, b| {
        let za = project(a.1).1;
        let zb = project(b.1).1;
        za.total_cmp(&zb)
    });

    for (label, vec, color, snap_yaw, snap_pitch) in axes {
        let (pt, _z) = project(vec);
        painter.line_segment([center, pt], Stroke::new(2.0_f32, color));
        painter.circle_filled(pt, 8.0, color);
        painter.text(
            pt,
            Align2::CENTER_CENTER,
            label,
            FontId::monospace(9.5),
            Color32::WHITE,
        );
        let hit_rect = Rect::from_center_size(pt, vec2(28.0, 28.0));
        let hit = ui.interact(
            hit_rect,
            Id::new(("bbe_orient_axis", label)),
            Sense::click(),
        );
        if hit.clicked() {
            actions.push(StudioAction::SnapCameraView(snap_yaw, snap_pitch));
        }
    }

    let _ = gizmo_rect;
}

fn render_profiler_card(
    studio: &BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    fps: f32,
    backend_label: &str,
) {
    Area::new(Id::new("bbe_live_profiler"))
        .order(Order::Foreground)
        .fixed_pos(pos2(vp_rect.left() + 58.0, vp_rect.top() + 8.0))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(0x11, 0x13, 0x18, 224))
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(168.0);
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

                    let (graph_rect, _) = ui.allocate_exact_size(vec2(156.0, 32.0), Sense::hover());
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
            if is_sel { Palette::AMBER } else { Palette::BORDER },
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
                FontId::monospace(10.0),
                Palette::ACCENT,
            );
        }

        let resp = ui.interact(vp_rect, Id::new("bbe_2d_canvas_interact"), Sense::click_and_drag());
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if resp.hovered() && scroll.abs() > 0.1 {
            studio.canvas_2d_zoom = (studio.canvas_2d_zoom * (1.0 + scroll * 0.0015)).clamp(0.25, 4.0);
        }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            studio.canvas_2d_pan += resp.drag_delta();
        }

        let selected_is_tilemap = studio
            .selected_node_id
            .and_then(|id| studio.scene.node_by_id(id))
            .is_some_and(|n| n.kind == NodeKind::Tilemap2D);

        if selected_is_tilemap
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
        } else if resp.dragged_by(egui::PointerButton::Primary) && studio.ui_drag_state.is_none() {
            let is_drag_start = resp.drag_started_by(egui::PointerButton::Primary);
            let is_movable_2d = studio
                .selected_node_id
                .and_then(|id| studio.scene.node_by_id(id))
                .is_some_and(|n| matches!(n.kind, NodeKind::Sprite2D | NodeKind::Camera2D));
            if is_drag_start && is_movable_2d {
                studio.push_undo();
            }
            let delta = resp.drag_delta() / zoom;
            let moved_sprite = studio
                .selected_node_id
                .and_then(|id| studio.scene.node_by_id_mut(id))
                .filter(|n| matches!(n.kind, NodeKind::Sprite2D | NodeKind::Camera2D))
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
        } else if resp.clicked_by(egui::PointerButton::Primary) {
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
                let btn_fill = if pressed { Palette::AMBER } else { fill };
                painter.rect_filled(rect, CornerRadius::same(5), btn_fill);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(5),
                    Stroke::new(1.0_f32, Color32::from_white_alpha(80)),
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
                    Color32::from_rgba_unmultiplied(0x11, 0x13, 0x18, 210),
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
                painter.circle(
                    center,
                    radius,
                    Color32::from_rgba_unmultiplied(0x17, 0x1A, 0x22, 165),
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
                Stroke::new(1.0_f32, Palette::AMBER),
            );
        }
        if show_center_y_guide {
            let cy = vp_rect.center().y;
            painter.line_segment(
                [pos2(vp_rect.left(), cy), pos2(vp_rect.right(), cy)],
                Stroke::new(1.0_f32, Palette::AMBER),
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
