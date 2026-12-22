use crate::icons;
use crate::modal::show_draggable_modal;
use crate::theme::{Palette, apply_input_visuals};
use egui::{
    Button, Color32, CornerRadius, Frame, Margin, Mesh, Rect, RichText, Sense, Shape, Stroke,
    TextEdit, TextureId, epaint::Vertex, pos2, vec2,
};
use std::f32::consts::TAU;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    NodeBaseColor(u32),
    NodeLightColor(u32),
    EnvFogColor,
    EnvVolumetricFogColor,
    EnvVolumetricCloudColor,
    NodeVolumetricCloudColor(u32),
    NodeSprite2DColor(u32),
    NodeTilemap2DColor(u32),
    NodeParticleColor(u32),
    NodeParticleEndColor(u32),
}

#[derive(Clone, Debug)]
pub struct ColorWheelPickerState {
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    pub alpha: f32,
    pub has_alpha: bool,
    pub original_rgb: [f32; 3],
    pub original_alpha: f32,
    pub hex_input: String,
    pub live_changed: bool,
}

impl ColorWheelPickerState {
    pub fn from_rgb(rgb: [f32; 3]) -> Self {
        let clamped = [
            rgb[0].clamp(0.0, 1.0),
            rgb[1].clamp(0.0, 1.0),
            rgb[2].clamp(0.0, 1.0),
        ];
        let (hue, sat, val) = rgb_to_hsv(clamped);
        let hex_input = format_hex_rgb(clamped);
        Self {
            hue,
            sat,
            val,
            alpha: 1.0,
            has_alpha: false,
            original_rgb: clamped,
            original_alpha: 1.0,
            hex_input,
            live_changed: false,
        }
    }

    pub fn from_rgba(rgba: [f32; 4]) -> Self {
        let clamped_rgb = [
            rgba[0].clamp(0.0, 1.0),
            rgba[1].clamp(0.0, 1.0),
            rgba[2].clamp(0.0, 1.0),
        ];
        let alpha = rgba[3].clamp(0.0, 1.0);
        let (hue, sat, val) = rgb_to_hsv(clamped_rgb);
        let hex_input = format_hex_rgb(clamped_rgb);
        Self {
            hue,
            sat,
            val,
            alpha,
            has_alpha: true,
            original_rgb: clamped_rgb,
            original_alpha: alpha,
            hex_input,
            live_changed: false,
        }
    }

    pub fn current_rgb(&self) -> [f32; 3] {
        hsv_to_rgb(self.hue, self.sat, self.val)
    }

    pub fn current_rgba(&self) -> [f32; 4] {
        let rgb = self.current_rgb();
        [rgb[0], rgb[1], rgb[2], self.alpha.clamp(0.0, 1.0)]
    }

    pub fn original_rgba(&self) -> [f32; 4] {
        [
            self.original_rgb[0],
            self.original_rgb[1],
            self.original_rgb[2],
            self.original_alpha.clamp(0.0, 1.0),
        ]
    }

    pub fn current_color32(&self) -> Color32 {
        if self.has_alpha {
            rgba_to_color32(self.current_rgba())
        } else {
            rgb_to_color32(self.current_rgb())
        }
    }

    pub fn original_color32(&self) -> Color32 {
        if self.has_alpha {
            rgba_to_color32(self.original_rgba())
        } else {
            rgb_to_color32(self.original_rgb)
        }
    }

    pub fn sync_hex_from_hsv(&mut self) {
        self.hex_input = format_hex_rgb(self.current_rgb());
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

pub fn format_hex_rgb(rgb: [f32; 3]) -> String {
    let c = rgb_to_color32(rgb);
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub fn parse_hex_rgb(input: &str) -> Option<[f32; 3]> {
    let trimmed = input.trim().trim_start_matches('#');
    if !trimmed.is_ascii() {
        return None;
    }
    if trimmed.len() == 6 {
        let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
        let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
        let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
        Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
    } else if trimmed.len() == 3 {
        let r = u8::from_str_radix(&trimmed[0..1], 16).ok()?;
        let g = u8::from_str_radix(&trimmed[1..2], 16).ok()?;
        let b = u8::from_str_radix(&trimmed[2..3], 16).ok()?;
        Some([
            ((r << 4) | r) as f32 / 255.0,
            ((g << 4) | g) as f32 / 255.0,
            ((b << 4) | b) as f32 / 255.0,
        ])
    } else {
        None
    }
}

pub fn rgb_to_color32(rgb: [f32; 3]) -> Color32 {
    Color32::from_rgb(
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub fn rgba_to_color32(rgba: [f32; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba[3].clamp(0.0, 1.0) * 255.0).round() as u8,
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

fn draw_hsv_wheel(ui: &mut egui::Ui, state: &mut ColorWheelPickerState, diameter: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click_and_drag());
    let center = rect.center();
    let radius = diameter * 0.5 - 2.0;
    let mut changed = false;

    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let dx = pos.x - center.x;
            let dy = pos.y - center.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let angle = dy.atan2(dx).rem_euclid(TAU);
            state.hue = angle / TAU;
            state.sat = (dist / radius.max(1.0)).clamp(0.0, 1.0);
            state.sync_hex_from_hsv();
            changed = true;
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
    painter.circle_filled(cur_pos, 5.5, rgb_to_color32(state.current_rgb()));
    painter.circle_stroke(cur_pos, 6.0, Stroke::new(1.5_f32, Color32::WHITE));
    changed
}

fn draw_value_bar(ui: &mut egui::Ui, state: &mut ColorWheelPickerState, size: egui::Vec2) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let mut changed = false;
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
            state.val = 1.0 - t;
            state.sync_hex_from_hsv();
            changed = true;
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
    changed
}

fn draw_alpha_bar(ui: &mut egui::Ui, state: &mut ColorWheelPickerState, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 16.0), Sense::click_and_drag());
    let mut changed = false;
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            state.alpha = t;
            changed = true;
        }
    }

    let painter = ui.painter();
    let cell = 4.0;
    let cols = (rect.width() / cell).ceil() as i32;
    let rows = (rect.height() / cell).ceil() as i32;
    for r in 0..rows {
        for c in 0..cols {
            let x0 = rect.left() + c as f32 * cell;
            let y0 = rect.top() + r as f32 * cell;
            let x1 = (x0 + cell).min(rect.right());
            let y1 = (y0 + cell).min(rect.bottom());
            let col = if (r + c) % 2 == 0 {
                Color32::from_rgb(72, 76, 86)
            } else {
                Color32::from_rgb(42, 46, 54)
            };
            painter.rect_filled(Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)), 0.0, col);
        }
    }

    let rgb = state.current_rgb();
    let steps = 16u32;
    let mut mesh = Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = rect.left() + rect.width() * t;
        let col = rgba_to_color32([rgb[0], rgb[1], rgb[2], t]);
        mesh.vertices.push(Vertex {
            pos: pos2(x, rect.top()),
            uv,
            color: col,
        });
        mesh.vertices.push(Vertex {
            pos: pos2(x, rect.bottom()),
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

    let handle_x = rect.left() + state.alpha.clamp(0.0, 1.0) * rect.width();
    let handle_rect = Rect::from_center_size(
        pos2(handle_x, rect.center().y),
        vec2(7.0, rect.height() + 4.0),
    );
    painter.rect_filled(handle_rect, CornerRadius::same(3), Color32::WHITE);
    painter.rect_stroke(
        handle_rect,
        CornerRadius::same(3),
        Stroke::new(1.2_f32, Palette::BG_DEEP),
        egui::StrokeKind::Inside,
    );
    changed
}

pub fn render_color_wheel_modal(
    ctx: &egui::Context,
    picker: &mut ActiveColorPicker,
) -> ColorPickerOutcome {
    render_color_wheel_modal_with_preview(ctx, picker, |_| {})
}

pub fn render_color_wheel_modal_with_preview(
    ctx: &egui::Context,
    picker: &mut ActiveColorPicker,
    mut on_preview: impl FnMut([f32; 4]),
) -> ColorPickerOutcome {
    let mut outcome = ColorPickerOutcome::Open;
    let mut apply_clicked = false;
    let mut changed_this_frame = false;
    picker.state.live_changed = false;
    let title = format!("{}  {}", icons::PALETTE, picker.title);
    let modal_h = if picker.state.has_alpha { 366.0 } else { 334.0 };

    let modal = show_draggable_modal(
        ctx,
        "bbe_color_picker_modal",
        &title,
        vec2(264.0, modal_h),
        true,
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                changed_this_frame |= draw_hsv_wheel(ui, &mut picker.state, 168.0);
                changed_this_frame |= draw_value_bar(ui, &mut picker.state, vec2(22.0, 168.0));
            });

            if picker.state.has_alpha {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("A").size(10.0).strong().color(Palette::TEXT_MUTED));
                    let bar_w = (ui.available_width() - 36.0).max(120.0);
                    changed_this_frame |= draw_alpha_bar(ui, &mut picker.state, bar_w);
                    ui.label(
                        RichText::new(format!("{:.0}%", picker.state.alpha * 100.0))
                            .size(9.5)
                            .color(Palette::TEXT_SECONDARY),
                    );
                });
            }

            ui.add_space(10.0);
            let cur_col = picker.state.current_color32();
            let old_col = picker.state.original_color32();
            let rgb_str = if picker.state.has_alpha {
                format!(
                    "R {}  G {}  B {}  A {}",
                    cur_col.r(),
                    cur_col.g(),
                    cur_col.b(),
                    cur_col.a()
                )
            } else {
                format!("R {}  G {}  B {}", cur_col.r(), cur_col.g(), cur_col.b())
            };

            Frame::new()
                .fill(Palette::BG_INPUT)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (sw_rect, sw_resp) =
                            ui.allocate_exact_size(vec2(52.0, 32.0), Sense::click());
                        let half_w = sw_rect.width() * 0.5;
                        let left_r =
                            Rect::from_min_size(sw_rect.min, vec2(half_w, sw_rect.height()));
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
                                    let has_alpha = picker.state.has_alpha;
                                    let orig_rgba = picker.state.original_rgba();
                                    picker.state = if has_alpha {
                                        ColorWheelPickerState::from_rgba(orig_rgba)
                                    } else {
                                        ColorWheelPickerState::from_rgb(picker.state.original_rgb)
                                    };
                                    changed_this_frame = true;
                                }
                            }
                        }

                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            apply_input_visuals(ui);
                            let hex_resp = ui.add(
                                TextEdit::singleline(&mut picker.state.hex_input)
                                    .desired_width(92.0)
                                    .font(egui::TextStyle::Body)
                                    .hint_text("#RRGGBB"),
                            );
                            if hex_resp.changed() {
                                if let Some(rgb) = parse_hex_rgb(&picker.state.hex_input) {
                                    let (h, s, v) = rgb_to_hsv(rgb);
                                    picker.state.hue = h;
                                    picker.state.sat = s;
                                    picker.state.val = v;
                                    changed_this_frame = true;
                                }
                            }
                            if hex_resp.lost_focus() {
                                picker.state.sync_hex_from_hsv();
                            }
                            ui.label(
                                RichText::new(rgb_str)
                                    .size(9.5)
                                    .color(Palette::TEXT_MUTED),
                            );
                        });
                    });
                });
        },
        |ui| {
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
                apply_clicked = true;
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
        },
    );

    if changed_this_frame {
        picker.state.live_changed = true;
        on_preview(picker.state.current_rgba());
    }

    if apply_clicked {
        outcome = ColorPickerOutcome::Applied(picker.state.current_rgb());
    } else if modal.closed && outcome == ColorPickerOutcome::Open {
        outcome = ColorPickerOutcome::Cancelled;
    }

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parse_and_rgba_roundtrip() {
        let rgb = parse_hex_rgb("#FF8000").expect("parse 6-digit");
        assert!((rgb[0] - 1.0).abs() < 1e-3);
        assert!((rgb[1] - 128.0 / 255.0).abs() < 1e-3);
        assert!(rgb[2].abs() < 1e-3);
        assert!(parse_hex_rgb("0F8").is_some());
        assert!(parse_hex_rgb("invalid").is_none());

        let state = ColorWheelPickerState::from_rgba([0.2, 0.4, 0.8, 0.5]);
        assert!(state.has_alpha);
        assert!((state.current_rgba()[3] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn parse_hex_rgb_rejects_multibyte_utf8_without_panic() {
        assert_eq!(parse_hex_rgb("ééé"), None);
        assert_eq!(parse_hex_rgb("🔥a"), None);
        assert_eq!(parse_hex_rgb("#🔥🔥"), None);
        assert!(parse_hex_rgb("#FF8800").is_some());
    }
}
