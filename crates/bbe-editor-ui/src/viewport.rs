use crate::icons;
use crate::model::{GizmoMode, NodeKind, UiControlProps};
use crate::studio::{BbeStudioUi, StudioAction, UiDragMode, UiDragState, UiResizeCorner};
use crate::theme::Palette;
use egui::{
    Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Margin, Order, Pos2, Rect, RichText,
    Sense, Stroke, Vec2, pos2, vec2,
};
use std::f32::consts::{FRAC_PI_2, PI};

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
    if vp_rect.height() < 200.0 {
        Rect::from_min_size(pos2(vp_rect.left() + 8.0, vp_rect.top() + 8.0), vec2(178.0, 32.0))
    } else {
        Rect::from_min_size(pos2(vp_rect.left() + 8.0, vp_rect.top() + 8.0), vec2(32.0, 178.0))
    }
}

pub fn view_mode_bar_rect(vp_rect: Rect) -> Rect {
    let bar_w = 160.0_f32.min((vp_rect.width() - 54.0).max(110.0));
    let bar_h = 26.0;
    let bar_x = (vp_rect.right() - bar_w - 8.0).max(vp_rect.left() + 46.0);
    Rect::from_min_size(pos2(bar_x, vp_rect.top() + 8.0), vec2(bar_w, bar_h))
}

pub fn orientation_cube_rect(vp_rect: Rect) -> Rect {
    let cube_size = 60.0;
    let show_bar = vp_rect.width() >= 220.0 && vp_rect.height() >= 52.0;
    let cube_y = if show_bar {
        vp_rect.top() + 40.0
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

    let short_vp = vp_rect.height() < 200.0;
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
        ui.set_clip_rect(vp_rect);
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0x14, 0x15, 0x1A, 232))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                let btn_sz = vec2(24.0, 24.0);
                let render_tools = |ui: &mut egui::Ui| {
                    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                    for (mode, icon, tip) in [
                        (GizmoMode::Select, icons::MOUSE_POINTER_2, "Select (Q)"),
                        (GizmoMode::Move, icons::MOVE, "Move (W)"),
                        (GizmoMode::Rotate, icons::ROTATE_CW, "Rotate (E)"),
                        (GizmoMode::Scale, icons::MAXIMIZE_2, "Scale (R)"),
                    ] {
                        let active = studio.gizmo_mode == mode;
                        let (r, resp) = ui.allocate_exact_size(btn_sz, Sense::click());
                        if active {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(5),
                                Color32::from_rgb(0x36, 0x3A, 0x46),
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(5),
                                Color32::from_rgb(0x22, 0x25, 0x2E),
                            );
                        }
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            icon,
                            FontId::proportional(13.0),
                            if active {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(0xC2, 0xC6, 0xD0)
                            },
                        );
                        if resp.on_hover_text(tip).clicked() {
                            studio.gizmo_mode = mode;
                            studio.bump_scene_revision();
                            overlay_consumed = true;
                        }
                    }

                    let add_active = studio.add_node_popup_open;
                    let (ar, aresp) = ui.allocate_exact_size(btn_sz, Sense::click());
                    if add_active {
                        ui.painter().rect_filled(
                            ar,
                            CornerRadius::same(5),
                            Color32::from_rgb(0x36, 0x3A, 0x46),
                        );
                    } else if aresp.hovered() {
                        ui.painter().rect_filled(
                            ar,
                            CornerRadius::same(5),
                            Color32::from_rgb(0x22, 0x25, 0x2E),
                        );
                    }
                    ui.painter().text(
                        ar.center(),
                        Align2::CENTER_CENTER,
                        icons::PLUS,
                        FontId::proportional(13.0),
                        if add_active {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(0xC2, 0xC6, 0xD0)
                        },
                    );
                    if aresp.on_hover_text("Create New Node").clicked() {
                        studio.open_create_node_modal();
                        overlay_consumed = true;
                    }

                    let snap_active = studio.snap_enabled;
                    let (sr, sresp) = ui.allocate_exact_size(btn_sz, Sense::click());
                    if snap_active {
                        ui.painter().rect_filled(
                            sr,
                            CornerRadius::same(5),
                            Color32::from_rgb(0x36, 0x3A, 0x46),
                        );
                    } else if sresp.hovered() {
                        ui.painter().rect_filled(
                            sr,
                            CornerRadius::same(5),
                            Color32::from_rgb(0x22, 0x25, 0x2E),
                        );
                    }
                    ui.painter().text(
                        sr.center(),
                        Align2::CENTER_CENTER,
                        icons::MAGNET,
                        FontId::proportional(13.0),
                        if snap_active {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(0xC2, 0xC6, 0xD0)
                        },
                    );
                    if sresp.on_hover_text("Toggle Grid Snap").clicked() {
                        studio.snap_enabled = !studio.snap_enabled;
                        studio.bump_scene_revision();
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

    let show_cube = vp_rect.height() >= 76.0 && vp_rect.width() >= 76.0;
    let cube_rect = if show_cube {
        let r = orientation_cube_rect(vp_rect);
        if render_orientation_cube(ui, vp_rect, r, camera_yaw, camera_pitch, actions) {
            overlay_consumed = true;
        }
        Some(r)
    } else {
        None
    };

    let pointer_on_overlay = ui.rect_contains_pointer(tool_rect)
        || bar_rect.is_some_and(|r| ui.rect_contains_pointer(r))
        || cube_rect.is_some_and(|r| ui.rect_contains_pointer(r))
        || bg_resp.interact_pointer_pos().is_some_and(|p| {
            tool_rect.contains(p)
                || bar_rect.is_some_and(|r| r.contains(p))
                || cube_rect.is_some_and(|r| r.contains(p))
        });

    let allow_vp_input = !overlay_consumed
        && !pointer_on_overlay
        && !studio.any_modal_open()
        && studio.panel_layout.active_splitter.is_none()
        && studio.ui_drag_state.is_none();

    if allow_vp_input {
        let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
        if bg_resp.hovered() && scroll_y.abs() > 0.1 {
            actions.push(StudioAction::ZoomCamera(-scroll_y * 0.015));
        }

        if bg_resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = bg_resp.interact_pointer_pos() {
                if studio.selected_node_id.is_some() && studio.gizmo_mode != GizmoMode::Select {
                    studio.push_undo();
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

    if studio.show_stats {
        render_profiler_card(studio, ui, vp_rect, fps, backend_label);
    }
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
        Sense::click_and_drag(),
    );
    if block.hovered() || block.dragged() || block.clicked() {
        consumed = true;
    }

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(bar_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
        |ui| {
            ui.shrink_clip_rect(vp_rect);
            Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0x14, 0x15, 0x1A, 228))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let proj_label = if studio.is_ortho { "Ortho" } else { "Persp" };
                    if view_mode_chip(
                        ui,
                        proj_label,
                        studio.is_ortho,
                        "Toggle Orthographic / Perspective",
                    ) {
                        studio.is_ortho = !studio.is_ortho;
                        studio.bump_scene_revision();
                        consumed = true;
                    }
                    if view_mode_chip(ui, icons::BOX, studio.wireframe, "Toggle Wireframe") {
                        studio.wireframe = !studio.wireframe;
                        studio.bump_scene_revision();
                        consumed = true;
                    }
                    if view_mode_chip(ui, icons::GRID_3X3, studio.show_grid, "Toggle Grid") {
                        studio.show_grid = !studio.show_grid;
                        studio.bump_scene_revision();
                        consumed = true;
                    }
                    if view_mode_chip(ui, icons::ACTIVITY, studio.show_stats, "Toggle Stats") {
                        studio.show_stats = !studio.show_stats;
                        consumed = true;
                    }
                    if view_mode_chip(
                        ui,
                        icons::FOCUS,
                        false,
                        "Focus Selected Node (F)",
                    ) {
                        if let Some(sel_id) = studio.selected_node_id {
                            actions.push(StudioAction::FocusNode(sel_id));
                        }
                        consumed = true;
                    }
                });
            });
        },
    );

    consumed
}

fn view_mode_chip(ui: &mut egui::Ui, label: &str, active: bool, tip: &str) -> bool {
    let resp = ui
        .add(
            egui::Button::new(RichText::new(label).size(10.0).color(if active {
                Color32::WHITE
            } else {
                Palette::TEXT_SECONDARY
            }))
            .fill(if active {
                Color32::from_rgb(0x36, 0x3A, 0x46)
            } else {
                Color32::TRANSPARENT
            })
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(4))
            .min_size(vec2(22.0, 20.0)),
        )
        .on_hover_text(tip);
    resp.clicked()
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
    let d = 4.5_f32;
    let scale = 68.0_f32;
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
    }

    let faces = [
        CubeFace {
            indices: [3, 2, 6, 7],
            normal: [0.0, 1.0, 0.0],
            right_3d: [1.0, 0.0, 0.0],
            up_3d: [0.0, 0.0, -1.0],
            label: "TOP",
            snap: (0.0, 1.48),
        },
        CubeFace {
            indices: [0, 4, 5, 1],
            normal: [0.0, -1.0, 0.0],
            right_3d: [1.0, 0.0, 0.0],
            up_3d: [0.0, 0.0, 1.0],
            label: "BOT",
            snap: (0.0, -1.48),
        },
        CubeFace {
            indices: [4, 7, 6, 5],
            normal: [0.0, 0.0, 1.0],
            right_3d: [1.0, 0.0, 0.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "FRONT",
            snap: (0.0, 0.0),
        },
        CubeFace {
            indices: [0, 1, 2, 3],
            normal: [0.0, 0.0, -1.0],
            right_3d: [-1.0, 0.0, 0.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "BACK",
            snap: (PI, 0.0),
        },
        CubeFace {
            indices: [1, 5, 6, 2],
            normal: [1.0, 0.0, 0.0],
            right_3d: [0.0, 0.0, -1.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "RIGHT",
            snap: (FRAC_PI_2, 0.0),
        },
        CubeFace {
            indices: [0, 3, 7, 4],
            normal: [-1.0, 0.0, 0.0],
            right_3d: [0.0, 0.0, 1.0],
            up_3d: [0.0, 1.0, 0.0],
            label: "LEFT",
            snap: (-FRAC_PI_2, 0.0),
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

    let painter = ui.painter().with_clip_rect(vp_rect);
    let tripod_origin = [-1.18, -1.18, -1.18];
    let (to_pos, to_z) = project(tripod_origin);
    let mut axes = [
        ([0.15, -1.18, -1.18], Palette::AXIS_X),
        ([-1.18, 0.15, -1.18], Palette::AXIS_Y),
        ([-1.18, -1.18, 0.15], Palette::AXIS_Z),
    ]
    .map(|(end, col)| {
        let (ep, ez) = project(end);
        (ep, (to_z + ez) * 0.5, col)
    });
    axes.sort_by(|a, b| a.1.total_cmp(&b.1));

    for (ep, az, col) in axes {
        if az < 0.0 {
            painter.line_segment([to_pos, ep], Stroke::new(1.4_f32, col));
            painter.circle_filled(ep, 2.0, col);
        }
    }

    for (i, vf) in visible.iter().enumerate() {
        let is_hov = hovered_idx == Some(i);
        let shade = (0.42 + 0.52 * vf.facing).clamp(0.0, 1.0);
        let boost = if is_hov { 34.0 } else { 0.0 };
        let r = (36.0 + shade * 78.0 + boost).clamp(0.0, 255.0) as u8;
        let g = (40.0 + shade * 82.0 + boost).clamp(0.0, 255.0) as u8;
        let b = (50.0 + shade * 92.0 + boost).clamp(0.0, 255.0) as u8;
        let fill = Color32::from_rgba_unmultiplied(r, g, b, 232);
        let stroke = Stroke::new(
            1.0_f32,
            if is_hov {
                Palette::ACCENT
            } else {
                Color32::from_rgb(0x52, 0x57, 0x66)
            },
        );
        painter.add(egui::Shape::convex_polygon(vf.quad.to_vec(), fill, stroke));
        if vf.facing > 0.14 {
            let alpha = (((vf.facing - 0.14) / 0.52).clamp(0.0, 1.0) * 242.0) as u8;
            let text_col = Color32::from_rgba_unmultiplied(0xEC, 0xEE, 0xF2, alpha);
            let glyph_stroke = Stroke::new(1.15_f32, text_col);
            let chars = vf.label.as_bytes();
            let count = chars.len() as f32;
            if count > 0.0 {
                let max_span = 1.40_f32;
                let gap_ratio = 0.28_f32;
                let unit_w = (max_span / (count + (count - 1.0) * gap_ratio)).min(0.28_f32);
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
                                let v = -0.24_f32 + gy * 0.48_f32;
                                let p3 = [
                                    vf.normal[0] * 1.002 + vf.right_3d[0] * u + vf.up_3d[0] * v,
                                    vf.normal[1] * 1.002 + vf.right_3d[1] * u + vf.up_3d[1] * v,
                                    vf.normal[2] * 1.002 + vf.right_3d[2] * u + vf.up_3d[2] * v,
                                ];
                                project(p3).0
                            })
                            .collect();
                        if pts.len() >= 2 {
                            painter.add(egui::Shape::line(pts, glyph_stroke));
                        }
                    }
                }
            }
        }
    }

    for (ep, az, col) in axes {
        if az >= 0.0 {
            painter.line_segment([to_pos, ep], Stroke::new(1.5_f32, col));
            painter.circle_filled(ep, 2.2, col);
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
                    actions.push(StudioAction::SnapCameraView(vf.snap.0, vf.snap.1));
                    break;
                }
            }
        }
        consumed = true;
    }

    consumed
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
