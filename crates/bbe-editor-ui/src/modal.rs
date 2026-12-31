use crate::icons;
use crate::theme::Palette;
use egui::{
    Align, Align2, Area, Button, Color32, CornerRadius, FontId, Id, Key, Layout, Order, Rect,
    RichText, ScrollArea, Sense, Stroke, UiBuilder, Vec2, pos2, vec2,
};

pub const MODAL_TITLEBAR_H: f32 = 32.0;
pub const MODAL_FOOTER_H: f32 = 40.0;

#[derive(Copy, Clone, Debug)]
pub struct ModalOutcome {
    pub closed: bool,
    pub rect: Rect,
    pub titlebar_rect: Rect,
    pub body_rect: Rect,
    pub footer_rect: Rect,
}

pub fn modal_pos_id(id_salt: &str) -> Id {
    Id::new((id_salt, "bbe_modal_pos"))
}

pub fn modal_rect_id(id_salt: &str) -> Id {
    Id::new((id_salt, "bbe_modal_last_rect"))
}

pub fn show_draggable_modal(
    ctx: &egui::Context,
    id_salt: &str,
    title: &str,
    desired_size: Vec2,
    scrollable_body: bool,
    body: impl FnOnce(&mut egui::Ui),
    footer: impl FnOnce(&mut egui::Ui),
) -> ModalOutcome {
    let screen = ctx.screen_rect();
    let mut closed = !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Escape));

    Area::new(Id::new((id_salt, "scrim")))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .fade_in(false)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter()
                .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(135));
            if resp.clicked() {
                closed = true;
            }
        });

    let pad = 8.0_f32;
    let max_w = (screen.width() - pad * 2.0).max(200.0);
    let max_h = (screen.height() - pad * 2.0).max(120.0);
    let size = vec2(desired_size.x.min(max_w), desired_size.y.min(max_h));

    let min_x = screen.left() + pad;
    let max_x = (screen.right() - pad - size.x).max(min_x);
    let min_y = screen.top() + pad;
    let max_y = (screen.bottom() - pad - size.y).max(min_y);

    let default_pos = pos2(
        (screen.center().x - size.x * 0.5).clamp(min_x, max_x),
        (screen.center().y - size.y * 0.5).clamp(min_y, max_y),
    );
    let pos_id = modal_pos_id(id_salt);
    let mut pos = ctx.data_mut(|d| {
        let p = *d.get_temp_mut_or(pos_id, default_pos);
        pos2(p.x.clamp(min_x, max_x), p.y.clamp(min_y, max_y))
    });

    let modal_rect = Rect::from_min_size(pos, size);
    let titlebar_rect = Rect::from_min_size(pos, vec2(size.x, MODAL_TITLEBAR_H));
    let footer_rect = Rect::from_min_size(
        pos2(pos.x, modal_rect.bottom() - MODAL_FOOTER_H),
        vec2(size.x, MODAL_FOOTER_H),
    );
    let body_rect = Rect::from_min_max(
        pos2(pos.x, titlebar_rect.bottom()),
        pos2(modal_rect.right(), footer_rect.top()),
    );

    Area::new(Id::new(id_salt))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .movable(false)
        .fade_in(false)
        .show(ctx, |ui| {
            let (allocated_rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let painter = ui.painter();
            // Crisp zero-blur drop frame avoids feathered alpha-blended shadow mesh overdraw on mobile GPUs.
            painter.rect_filled(
                allocated_rect.translate(vec2(0.0, 4.0)).expand(1.0),
                CornerRadius::same(11),
                Color32::from_black_alpha(115),
            );
            painter.rect_filled(allocated_rect, CornerRadius::same(10), Palette::BG_PANEL);
            painter.rect_filled(
                titlebar_rect,
                CornerRadius {
                    nw: 10,
                    ne: 10,
                    sw: 0,
                    se: 0,
                },
                Palette::BG_SURFACE,
            );
            painter.line_segment(
                [
                    pos2(titlebar_rect.left(), titlebar_rect.bottom()),
                    pos2(titlebar_rect.right(), titlebar_rect.bottom()),
                ],
                Stroke::new(1.0_f32, Palette::BORDER),
            );
            painter.rect_filled(
                footer_rect,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 10,
                    se: 10,
                },
                Palette::BG_BAR,
            );
            painter.line_segment(
                [
                    pos2(footer_rect.left(), footer_rect.top()),
                    pos2(footer_rect.right(), footer_rect.top()),
                ],
                Stroke::new(1.0_f32, Palette::BORDER),
            );
            painter.rect_stroke(
                allocated_rect,
                CornerRadius::same(10),
                Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                egui::StrokeKind::Inside,
            );

            let close_btn_w = 28.0_f32;
            let drag_rect = Rect::from_min_max(
                titlebar_rect.min,
                pos2(
                    (titlebar_rect.right() - close_btn_w - 4.0).max(titlebar_rect.left() + 24.0),
                    titlebar_rect.bottom(),
                ),
            );
            let drag_resp = ui.interact(
                drag_rect,
                Id::new((id_salt, "titlebar_drag")),
                Sense::drag(),
            );
            if drag_resp.dragged() {
                let d = drag_resp.drag_delta();
                pos = pos2(
                    (pos.x + d.x).clamp(min_x, max_x),
                    (pos.y + d.y).clamp(min_y, max_y),
                );
                ctx.data_mut(|d_map| d_map.insert_temp(pos_id, pos));
                ctx.request_repaint();
            }

            let title_clip = drag_rect.shrink2(vec2(10.0, 2.0));
            ui.painter().with_clip_rect(title_clip).text(
                pos2(title_clip.left(), title_clip.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(11.5),
                Palette::TEXT_PRIMARY,
            );

            let close_rect = Rect::from_min_size(
                pos2(titlebar_rect.right() - close_btn_w - 4.0, titlebar_rect.top() + 4.0),
                vec2(close_btn_w, MODAL_TITLEBAR_H - 8.0),
            );
            ui.scope_builder(UiBuilder::new().max_rect(close_rect), |ui| {
                ui.set_clip_rect(close_rect);
                if ui
                    .add_sized(
                        close_rect.size(),
                        Button::new(
                            RichText::new(icons::X)
                                .size(11.5)
                                .color(Palette::TEXT_MUTED),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    closed = true;
                }
            });

            let body_inner = body_rect.shrink2(vec2(10.0, 8.0));
            if body_inner.height() > 4.0 && body_inner.width() > 4.0 {
                ui.scope_builder(UiBuilder::new().max_rect(body_inner), |ui| {
                    ui.set_clip_rect(body_inner);
                    if scrollable_body {
                        ScrollArea::vertical()
                            .id_salt((id_salt, "body_scroll"))
                            .auto_shrink([false, false])
                            .max_height(body_inner.height())
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                body(ui);
                            });
                    } else {
                        body(ui);
                    }
                });
            }

            let footer_inner = footer_rect.shrink2(vec2(10.0, 6.0));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(footer_inner)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    ui.set_clip_rect(footer_inner);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    footer(ui);
                },
            );
        });

    let final_rect = Rect::from_min_size(pos, size);
    ctx.data_mut(|d| d.insert_temp(modal_rect_id(id_salt), final_rect));

    ModalOutcome {
        closed,
        rect: final_rect,
        titlebar_rect: Rect::from_min_size(pos, vec2(size.x, MODAL_TITLEBAR_H)),
        body_rect: Rect::from_min_max(
            pos2(pos.x, pos.y + MODAL_TITLEBAR_H),
            pos2(pos.x + size.x, pos.y + size.y - MODAL_FOOTER_H),
        ),
        footer_rect: Rect::from_min_size(
            pos2(pos.x, pos.y + size.y - MODAL_FOOTER_H),
            vec2(size.x, MODAL_FOOTER_H),
        ),
    }
}
