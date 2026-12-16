use crate::icons;
use crate::model::{PlaytestWindowMode, WorkspaceMode};
use crate::studio::{BbeStudioUi, StudioAction};
use crate::theme::Palette;
use crate::viewport::{render_2d_canvas, render_screen_gui_overlay};
use egui::{
    Align2, Area, Button, CentralPanel, Color32, CornerRadius, Frame, Id, Margin, Order, Rect,
    RichText, Stroke, Window, pos2, vec2,
};

pub fn render_fullscreen_playtest(
    studio: &mut BbeStudioUi,
    ctx: &egui::Context,
    screen_px: [u32; 2],
    actions: &mut Vec<StudioAction>,
) -> Option<[f32; 4]> {
    if !studio.playtest_paused {
        studio.playtest_2d_elapsed += ctx.input(|i| i.stable_dt.clamp(0.0, 0.05));
    }

    let vp_out = match studio.workspace_mode {
        WorkspaceMode::Mode3D => {
            CentralPanel::default()
                .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::ZERO))
                .show(ctx, |ui| {
                    let full_rect = ui.available_rect_before_wrap();
                    render_screen_gui_overlay(studio, ui, full_rect, true, actions);
                });
            Some([0.0, 0.0, screen_px[0] as f32, screen_px[1] as f32])
        }
        WorkspaceMode::Mode2D => {
            CentralPanel::default()
                .frame(Frame::new().fill(Palette::BG_DEEP).inner_margin(Margin::ZERO))
                .show(ctx, |ui| {
                    let full_rect = ui.available_rect_before_wrap();
                    render_2d_canvas(studio, ui, full_rect, true, actions);
                });
            Some([0.0, 0.0, 0.0, 0.0])
        }
    };

    Area::new(Id::new("bbe_fullscreen_playtest_pill"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, vec2(0.0, 10.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(0x0C, 0x0E, 0x13, 232))
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Stop", icons::SQUARE))
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::DANGER),
                                )
                                .min_size(vec2(62.0, 25.0)),
                            )
                            .clicked()
                        {
                            studio.stop_playtest(actions);
                        }
                        let pause_lbl = if studio.playtest_paused {
                            format!("{} Resume", icons::PLAY)
                        } else {
                            format!("{} Pause", icons::PAUSE)
                        };
                        if ui
                            .add(
                                Button::new(RichText::new(pause_lbl).size(11.0))
                                    .min_size(vec2(72.0, 25.0)),
                            )
                            .clicked()
                        {
                            studio.toggle_pause_playtest(actions);
                        }
                        if studio.playtest_paused
                            && ui
                                .add(
                                    Button::new(
                                        RichText::new(format!("{} Step", icons::SKIP_FORWARD))
                                            .size(11.0)
                                            .color(Palette::TEXT_PRIMARY),
                                    )
                                    .min_size(vec2(62.0, 25.0)),
                                )
                                .on_hover_text("Step Single Frame")
                                .clicked()
                        {
                            studio.playtest_2d_elapsed += 1.0 / 60.0;
                            actions.push(StudioAction::StepPlaytestFrame);
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Windowed", icons::MINIMIZE_2))
                                        .size(11.0),
                                )
                                .min_size(vec2(82.0, 25.0)),
                            )
                            .clicked()
                        {
                            studio.playtest_window_mode = PlaytestWindowMode::Windowed;
                        }
                    });
                });
        });

    vp_out
}

pub fn render_windowed_playtest(
    studio: &mut BbeStudioUi,
    ctx: &egui::Context,
    screen_px: [u32; 2],
    pixels_per_point: f32,
    actions: &mut Vec<StudioAction>,
) -> Option<[f32; 4]> {
    if !studio.playtest_paused {
        studio.playtest_2d_elapsed += ctx.input(|i| i.stable_dt.clamp(0.0, 0.05));
    }

    let mut inner_vp_rect: Option<Rect> = None;

    let screen = ctx.screen_rect();
    let default_w = 560.0_f32.min((screen.width() - 24.0).max(240.0));
    let default_h = 340.0_f32.min((screen.height() - 64.0).max(160.0));
    let max_x = (screen.right() - default_w - 8.0).max(screen.left() + 8.0);
    let max_y = (screen.bottom() - default_h - 8.0).max(screen.top() + 38.0);
    let default_x = (screen.center().x - default_w * 0.5).clamp(screen.left() + 8.0, max_x);
    let default_y = (screen.center().y - default_h * 0.5).clamp(screen.top() + 38.0, max_y);
    let min_w = 280.0_f32.min(default_w);
    let min_h = 180.0_f32.min(default_h);

    Window::new("Playtest")
        .id(Id::new("bbe_windowed_playtest_win"))
        .order(Order::Foreground)
        .default_pos(pos2(default_x, default_y))
        .default_size(vec2(default_w, default_h))
        .min_size(vec2(min_w, min_h))
        .resizable(true)
        .collapsible(false)
        .frame(
            Frame::new()
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.5_f32, Palette::ACCENT))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(4)),
        )
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(0x0C, 0x0E, 0x13, 238))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Stop", icons::SQUARE))
                                        .size(10.5)
                                        .color(Palette::DANGER),
                                )
                                .min_size(vec2(56.0, 22.0)),
                            )
                            .clicked()
                        {
                            studio.stop_playtest(actions);
                        }
                        let pause_lbl = if studio.playtest_paused {
                            format!("{} Resume", icons::PLAY)
                        } else {
                            format!("{} Pause", icons::PAUSE)
                        };
                        if ui
                            .add(
                                Button::new(RichText::new(pause_lbl).size(10.5))
                                    .min_size(vec2(68.0, 22.0)),
                            )
                            .clicked()
                        {
                            studio.toggle_pause_playtest(actions);
                        }
                        if studio.playtest_paused
                            && ui
                                .add(
                                    Button::new(
                                        RichText::new(format!("{} Step", icons::SKIP_FORWARD))
                                            .size(10.5)
                                            .color(Palette::TEXT_PRIMARY),
                                    )
                                    .min_size(vec2(56.0, 22.0)),
                                )
                                .on_hover_text("Step Single Frame")
                                .clicked()
                        {
                            studio.playtest_2d_elapsed += 1.0 / 60.0;
                            actions.push(StudioAction::StepPlaytestFrame);
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Fullscreen", icons::MAXIMIZE_2))
                                        .size(10.5),
                                )
                                .min_size(vec2(82.0, 22.0)),
                            )
                            .clicked()
                        {
                            studio.playtest_window_mode = PlaytestWindowMode::Fullscreen;
                        }
                    });
                });

            let avail = ui.available_rect_before_wrap();
            let vp = Rect::from_min_size(
                avail.min,
                vec2(avail.width().max(120.0), avail.height().max(90.0)),
            );
            let _ = ui.allocate_rect(vp, egui::Sense::hover());
            studio.playtest_window_rect = vp;
            inner_vp_rect = Some(vp);

            match studio.workspace_mode {
                WorkspaceMode::Mode3D => {
                    render_screen_gui_overlay(studio, ui, vp, true, actions);
                }
                WorkspaceMode::Mode2D => {
                    render_2d_canvas(studio, ui, vp, true, actions);
                }
            }
        });

    match studio.workspace_mode {
        WorkspaceMode::Mode3D => {
            if let Some(r) = inner_vp_rect {
                Some(rect_to_px(r, screen_px, pixels_per_point))
            } else {
                Some([0.0, 0.0, 0.0, 0.0])
            }
        }
        WorkspaceMode::Mode2D => Some([0.0, 0.0, 0.0, 0.0]),
    }
}

pub fn rect_to_px(rect: Rect, screen_px: [u32; 2], pixels_per_point: f32) -> [f32; 4] {
    let ppp = pixels_per_point.max(0.5);
    let max_w = screen_px[0] as f32;
    let max_h = screen_px[1] as f32;
    let x = (rect.min.x * ppp).clamp(0.0, max_w);
    let y = (rect.min.y * ppp).clamp(0.0, max_h);
    let w = (rect.width() * ppp).clamp(0.0, (max_w - x).max(0.0));
    let h = (rect.height() * ppp).clamp(0.0, (max_h - y).max(0.0));
    [x, y, w, h]
}
