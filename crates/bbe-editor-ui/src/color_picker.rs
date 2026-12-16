use crate::icons;
use crate::theme::Palette;
use egui::{
    Align, Align2, Area, Button, Color32, CornerRadius, Frame, Id, Layout, Margin, Mesh, Order,
    Rect, RichText, Sense, Shape, Stroke, TextureId, epaint::Vertex, pos2, vec2,
};
use std::f32::consts::TAU;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    NodeBaseColor(u32),
    NodeLightColor(u32),
    EnvFogColor,
    NodeUiColor(u32),
    NodeSprite2DColor(u32),
    NodeTilemap2DColor(u32),
    NodeParticleColor(u32),
}

#[derive(Clone, Debug)]
pub struct ColorWheelPickerState {
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    pub original_rgb: [f32; 3],
}

impl ColorWheelPickerState {
    pub fn from_rgb(rgb: [f32; 3]) -> Self {
        let clamped = [
            rgb[0].clamp(0.0, 1.0),
            rgb[1].clamp(0.0, 1.0),
            rgb[2].clamp(0.0, 1.0),
        ];
        let (hue, sat, val) = rgb_to_hsv(clamped);
        Self {
            hue,
            sat,
            val,
            original_rgb: clamped,
        }
    }

    pub fn current_rgb(&self) -> [f32; 3] {
        hsv_to_rgb(self.hue, self.sat, self.val)
    }

    pub fn current_color32(&self) -> Color32 {
        rgb_to_color32(self.current_rgb())
    }

    pub fn original_color32(&self) -> Color32 {
        rgb_to_color32(self.original_rgb)
    }
}

#[derive(Clone, Debug)]
pub struct ActiveColorPicker {
    pub title: String,
    pub target: ColorTarget,
    pub state: ColorWheelPickerState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ColorPickerOutcome {
    Open,
    Applied([f32; 3]),
    Cancelled,
}

pub fn rgb_to_color32(rgb: [f32; 3]) -> Color32 {
    Color32::from_rgb(
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let i = (h * 6.0).floor() as i32;
    let f = h * 6.0 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    match i.rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

pub fn rgb_to_hsv(rgb: [f32; 3]) -> (f32, f32, f32) {
    let r = rgb[0].clamp(0.0, 1.0);
    let g = rgb[1].clamp(0.0, 1.0);
    let b = rgb[2].clamp(0.0, 1.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta <= 1e-6 {
        0.0
    } else if (max - r).abs() <= 1e-6 {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() <= 1e-6 {
        (((b - r) / delta) + 2.0) / 6.0
    } else {
        (((r - g) / delta) + 4.0) / 6.0
    };
    let s = if max <= 1e-6 { 0.0 } else { delta / max };
    (h.rem_euclid(1.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

fn draw_hsv_wheel(ui: &mut egui::Ui, state: &mut ColorWheelPickerState, diameter: f32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click_and_drag());
    let center = rect.center();
    let radius = diameter * 0.5 - 2.0;

    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let dx = pos.x - center.x;
            let dy = pos.y - center.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let angle = dy.atan2(dx).rem_euclid(TAU);
            state.hue = angle / TAU;
            state.sat = (dist / radius.max(1.0)).clamp(0.0, 1.0);
        }
    }

    let painter = ui.painter();
    let segs = 64u32;
    let rings = 6u32;
    let mut mesh = Mesh::default();
    let uv = egui::epaint::WHITE_UV;

    let center_col = rgb_to_color32(hsv_to_rgb(0.0, 0.0, state.val));
    mesh.vertices.push(Vertex {
        pos: center,
        uv,
        color: center_col,
    });

    for ring in 1..=rings {
        let sat = ring as f32 / rings as f32;
        let r = radius * sat;
        for seg in 0..segs {
            let hue = seg as f32 / segs as f32;
            let angle = hue * TAU;
            let pos = pos2(center.x + angle.cos() * r, center.y + angle.sin() * r);
            let col = rgb_to_color32(hsv_to_rgb(hue, sat, state.val));
            mesh.vertices.push(Vertex {
                pos,
                uv,
                color: col,
            });
        }
    }

    for seg in 0..segs {
        let next = (seg + 1) % segs;
        mesh.indices.push(0);
        mesh.indices.push(1 + seg);
        mesh.indices.push(1 + next);
    }

    for ring in 1..rings {
        let inner_base = 1 + (ring - 1) * segs;
        let outer_base = 1 + ring * segs;
        for seg in 0..segs {
            let next = (seg + 1) % segs;
            let i0 = inner_base + seg;
            let i1 = inner_base + next;
            let o0 = outer_base + seg;
            let o1 = outer_base + next;
            mesh.indices.extend_from_slice(&[i0, o0, o1, i0, o1, i1]);
        }
    }

    painter.add(Shape::mesh(mesh));
    painter.circle_stroke(center, radius, Stroke::new(1.2_f32, Palette::BORDER_BRIGHT));

    let cur_angle = state.hue * TAU;
    let cur_pos = pos2(
        center.x + cur_angle.cos() * state.sat * radius,
        center.y + cur_angle.sin() * state.sat * radius,
    );
    painter.circle_filled(cur_pos, 7.0, Color32::from_black_alpha(180));
    painter.circle_filled(cur_pos, 5.5, state.current_color32());
    painter.circle_stroke(cur_pos, 6.0, Stroke::new(1.5_f32, Color32::WHITE));
}

fn draw_value_bar(ui: &mut egui::Ui, state: &mut ColorWheelPickerState, size: egui::Vec2) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
            state.val = 1.0 - t;
        }
    }

    let painter = ui.painter();
    let steps = 16u32;
    let mut mesh = Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let y = rect.top() + rect.height() * t;
        let col = rgb_to_color32(hsv_to_rgb(state.hue, state.sat, 1.0 - t));
        mesh.vertices.push(Vertex {
            pos: pos2(rect.left(), y),
            uv,
            color: col,
        });
        mesh.vertices.push(Vertex {
            pos: pos2(rect.right(), y),
            uv,
            color: col,
        });
    }
    for i in 0..steps {
        let base = i * 2;
        mesh.indices.extend_from_slice(&[
            base,
            base + 1,
            base + 3,
            base,
            base + 3,
            base + 2,
        ]);
    }
    mesh.texture_id = TextureId::default();
    painter.add(Shape::mesh(mesh));
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
        egui::StrokeKind::Inside,
    );

    let handle_y = rect.top() + (1.0 - state.val.clamp(0.0, 1.0)) * rect.height();
    let handle_rect = Rect::from_center_size(
        pos2(rect.center().x, handle_y),
        vec2(rect.width() + 4.0, 7.0),
    );
    painter.rect_filled(handle_rect, CornerRadius::same(3), Color32::WHITE);
    painter.rect_stroke(
        handle_rect,
        CornerRadius::same(3),
        Stroke::new(1.2_f32, Palette::BG_DEEP),
        egui::StrokeKind::Inside,
    );
}

pub fn render_color_wheel_modal(
    ctx: &egui::Context,
    picker: &mut ActiveColorPicker,
) -> ColorPickerOutcome {
    let mut outcome = ColorPickerOutcome::Open;
    let screen = ctx.screen_rect();
    Area::new(Id::new("bbe_color_picker_scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(130));
            if resp.clicked() {
                outcome = ColorPickerOutcome::Cancelled;
            }
        });

    Area::new(Id::new("bbe_color_picker_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 28,
                    spread: 0,
                    color: Color32::from_black_alpha(195),
                })
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(228.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(icons::PALETTE)
                                .size(13.0)
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(&picker.title)
                                .size(12.0)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(icons::X)
                                            .size(12.0)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                outcome = ColorPickerOutcome::Cancelled;
                            }
                        });
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        draw_hsv_wheel(ui, &mut picker.state, 168.0);
                        draw_value_bar(ui, &mut picker.state, vec2(22.0, 168.0));
                    });

                    ui.add_space(10.0);
                    let cur_rgb = picker.state.current_rgb();
                    let cur_col = picker.state.current_color32();
                    let old_col = picker.state.original_color32();
                    let hex_str = format!(
                        "#{:02X}{:02X}{:02X}",
                        cur_col.r(),
                        cur_col.g(),
                        cur_col.b()
                    );
                    let rgb_str = format!(
                        "R {}  G {}  B {}",
                        cur_col.r(),
                        cur_col.g(),
                        cur_col.b()
                    );

                    Frame::new()
                        .fill(Palette::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (sw_rect, sw_resp) =
                                    ui.allocate_exact_size(vec2(52.0, 26.0), Sense::click());
                                let half_w = sw_rect.width() * 0.5;
                                let left_r = Rect::from_min_size(
                                    sw_rect.min,
                                    vec2(half_w, sw_rect.height()),
                                );
                                let right_r = Rect::from_min_size(
                                    pos2(sw_rect.min.x + half_w, sw_rect.min.y),
                                    vec2(half_w, sw_rect.height()),
                                );
                                ui.painter().rect_filled(
                                    left_r,
                                    CornerRadius {
                                        nw: 4,
                                        sw: 4,
                                        ne: 0,
                                        se: 0,
                                    },
                                    old_col,
                                );
                                ui.painter().rect_filled(
                                    right_r,
                                    CornerRadius {
                                        nw: 0,
                                        sw: 0,
                                        ne: 4,
                                        se: 4,
                                    },
                                    cur_col,
                                );
                                ui.painter().rect_stroke(
                                    sw_rect,
                                    CornerRadius::same(4),
                                    Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                                    egui::StrokeKind::Inside,
                                );
                                if sw_resp.clicked() {
                                    if let Some(pos) = sw_resp.interact_pointer_pos() {
                                        if pos.x < sw_rect.center().x {
                                            picker.state = ColorWheelPickerState::from_rgb(
                                                picker.state.original_rgb,
                                            );
                                        }
                                    }
                                }

                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(
                                        RichText::new(hex_str)
                                            .monospace()
                                            .size(11.5)
                                            .strong()
                                            .color(Palette::TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(rgb_str)
                                            .size(9.5)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                });
                            });
                        });

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("Apply")
                                            .size(11.0)
                                            .strong()
                                            .color(Palette::BG_DEEP),
                                    )
                                    .fill(Palette::ACCENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(vec2(68.0, 26.0)),
                                )
                                .clicked()
                            {
                                outcome = ColorPickerOutcome::Applied(cur_rgb);
                            }
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("Cancel")
                                            .size(11.0)
                                            .color(Palette::TEXT_SECONDARY),
                                    )
                                    .fill(Palette::BG_SURFACE)
                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(vec2(64.0, 26.0)),
                                )
                                .clicked()
                            {
                                outcome = ColorPickerOutcome::Cancelled;
                            }
                        });
                    });
                });
        });

    outcome
}
