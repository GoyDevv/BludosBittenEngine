use crate::icons;
use crate::model::{PlaytestWindowMode, WorkspaceMode};
use crate::studio::{BbeStudioUi, StudioAction};
use crate::theme::Palette;
use crate::viewport::render_2d_canvas;
use egui::{
    Align2, Area, Button, CentralPanel, Color32, CornerRadius, FontId, Frame, Id, Margin, Order,
    Rect, RichText, Stroke, pos2, vec2,
};

pub fn render_fullscreen_playtest(
    studio: &mut BbeStudioUi,
    ctx: &egui::Context,
    screen_px: [u32; 2],
    actions: &mut Vec<StudioAction>,
) -> Option<[f32; 4]> {
    if studio.playtest_running && !studio.playtest_paused {
        studio.playtest_2d_elapsed += ctx.input(|i| i.stable_dt.clamp(0.0, 0.05));
    }

    let vp_out = match studio.workspace_mode {
        WorkspaceMode::Mode3D => {
            CentralPanel::default()
                .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::ZERO))
                .show(ctx, |ui| {
                    let full_rect = ui.available_rect_before_wrap();
                    if studio.playtest_running {
                        crate::ui_mode::render_playtest_gui_overlay(studio, ui, full_rect, actions);
                    } else {
                        crate::ui_mode::render_game_preview_gui_overlay(studio, ui, full_rect);
                    }
                });
            Some([0.0, 0.0, screen_px[0] as f32, screen_px[1] as f32])
        }
        WorkspaceMode::Mode2D => {
            CentralPanel::default()
                .frame(Frame::new().fill(Palette::BG_DEEP).inner_margin(Margin::ZERO))
                .show(ctx, |ui| {
                    let full_rect = ui.available_rect_before_wrap();
                    render_2d_canvas(studio, ui, full_rect, studio.playtest_running, actions);
                });
            Some([0.0, 0.0, 0.0, 0.0])
        }
    };

    // Sleek top-right floating control pill with Stop + Minimize (and Play/Pause/Step).
    Area::new(Id::new("bbe_fullscreen_playtest_pill"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_TOP, vec2(-12.0, 10.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(0x0C, 0x0E, 0x13, 232))
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if studio.playtest_running {
                            let pause_lbl = if studio.playtest_paused {
                                format!("{} Resume", icons::PLAY)
                            } else {
                                format!("{} Pause", icons::PAUSE)
                            };
                            if ui
                                .add(
                                    Button::new(RichText::new(pause_lbl).size(11.0))
                                        .min_size(vec2(66.0, 25.0)),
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
                                        .min_size(vec2(58.0, 25.0)),
                                    )
                                    .on_hover_text("Step Single Frame")
                                    .clicked()
                            {
                                studio.playtest_2d_elapsed += 1.0 / 60.0;
                                actions.push(StudioAction::StepPlaytestFrame);
                            }
                        } else if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Play", icons::PLAY))
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::SUCCESS),
                                )
                                .min_size(vec2(58.0, 25.0)),
                            )
                            .on_hover_text("Start Playtest in Fullscreen")
                            .clicked()
                        {
                            studio.start_playtest(actions);
                            if studio.playtest_running {
                                studio.playtest_window_mode = PlaytestWindowMode::Fullscreen;
                            }
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Stop", icons::SQUARE))
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::DANGER),
                                )
                                .min_size(vec2(58.0, 25.0)),
                            )
                            .on_hover_text(if studio.playtest_running {
                                "Stop Playtest"
                            } else {
                                "Exit Fullscreen Game View"
                            })
                            .clicked()
                        {
                            if studio.playtest_running {
                                studio.stop_playtest(actions);
                            } else {
                                studio.playtest_window_mode = PlaytestWindowMode::Windowed;
                                studio.game_mode_active = false;
                                studio.top_ribbon_tab = 0;
                                studio.bump_scene_revision();
                            }
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::MINIMIZE_2)
                                        .size(12.0)
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .min_size(vec2(28.0, 25.0)),
                            )
                            .on_hover_text("Minimize to Docked Game Tab")
                            .clicked()
                        {
                            studio.playtest_window_mode = PlaytestWindowMode::Windowed;
                        }
                    });
                });
        });

    vp_out
}

pub fn render_docked_game_preview_overlay(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    actions: &mut Vec<StudioAction>,
) {
    studio.playtest_window_rect = vp_rect;

    crate::ui_mode::render_game_preview_gui_overlay(studio, ui, vp_rect);

    ui.painter().rect_stroke(
        vp_rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
        egui::StrokeKind::Inside,
    );

    // Top-left camera info pill
    let cam_badge = if let Some(cam) = studio.active_camera_3d() {
        if cam.camera.orthographic {
            format!("{}  {} · ORTHO {:.1}", icons::GAMEPAD_2, cam.name, cam.camera.ortho_size)
        } else {
            format!("{}  {} · {:.0}°", icons::GAMEPAD_2, cam.name, cam.camera.fov_deg)
        }
    } else {
        format!("{}  No Active Camera3D", icons::GAMEPAD_2)
    };
    let badge_rect = Rect::from_min_size(
        pos2(vp_rect.left() + 8.0, vp_rect.top() + 8.0),
        vec2(220.0_f32.min((vp_rect.width() - 150.0).max(90.0)), 24.0),
    );
    ui.painter().rect_filled(
        badge_rect,
        CornerRadius::same(12),
        Color32::from_rgba_unmultiplied(0x0C, 0x0E, 0x13, 210),
    );
    ui.painter().text(
        pos2(badge_rect.left() + 10.0, badge_rect.center().y),
        Align2::LEFT_CENTER,
        cam_badge,
        FontId::proportional(10.5),
        Palette::TEXT_SECONDARY,
    );

    // Top-right docked game controls: Play + Fullscreen
    let pill_w = 112.0_f32.min((vp_rect.width() - 16.0).max(88.0));
    let pill_rect = Rect::from_min_size(
        pos2((vp_rect.right() - pill_w - 8.0).max(vp_rect.left() + 8.0), vp_rect.top() + 8.0),
        vec2(pill_w, 28.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(pill_rect), |ui| {
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0x0C, 0x0E, 0x13, 232))
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("{} Play", icons::PLAY))
                                    .size(10.5)
                                    .strong()
                                    .color(Palette::SUCCESS),
                            )
                            .min_size(vec2(54.0, 22.0)),
                        )
                        .on_hover_text("Run Playtest in Docked Game Tab")
                        .clicked()
                    {
                        studio.start_playtest(actions);
                    }
                    if ui
                        .add(
                            Button::new(
                                RichText::new(icons::MAXIMIZE_2)
                                    .size(11.0)
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .min_size(vec2(26.0, 22.0)),
                        )
                        .on_hover_text("Fullscreen Game View")
                        .clicked()
                    {
                        studio.playtest_window_mode = PlaytestWindowMode::Fullscreen;
                    }
                });
            });
    });
}

pub fn render_docked_playtest_overlay(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    vp_rect: Rect,
    actions: &mut Vec<StudioAction>,
) {
    if !studio.playtest_paused {
        studio.playtest_2d_elapsed += ui.ctx().input(|i| i.stable_dt.clamp(0.0, 0.05));
    }

    studio.playtest_window_rect = vp_rect;

    match studio.workspace_mode {
        WorkspaceMode::Mode3D => {
            crate::ui_mode::render_playtest_gui_overlay(studio, ui, vp_rect, actions);
        }
        WorkspaceMode::Mode2D => {
            render_2d_canvas(studio, ui, vp_rect, true, actions);
        }
    }

    ui.painter().rect_stroke(
        vp_rect,
        CornerRadius::same(4),
        Stroke::new(1.5_f32, Palette::ACCENT),
        egui::StrokeKind::Inside,
    );

    let pill_w = if studio.playtest_paused { 246.0_f32 } else { 188.0_f32 }
        .min((vp_rect.width() - 16.0).max(120.0));
    let pill_rect = Rect::from_min_size(
        pos2(
            (vp_rect.right() - pill_w - 8.0).max(vp_rect.left() + 8.0),
            vp_rect.top() + 8.0,
        ),
        vec2(pill_w, 30.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(pill_rect), |ui| {
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0x0C, 0x0E, 0x13, 236))
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("{} Stop", icons::SQUARE))
                                    .size(10.5)
                                    .color(Palette::DANGER),
                            )
                            .min_size(vec2(52.0, 22.0)),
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
                                .min_size(vec2(62.0, 22.0)),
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
                                .min_size(vec2(50.0, 22.0)),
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
                                RichText::new(icons::MAXIMIZE_2)
                                    .size(11.0)
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .min_size(vec2(26.0, 22.0)),
                        )
                        .on_hover_text("Fullscreen Game View")
                        .clicked()
                    {
                        studio.playtest_window_mode = PlaytestWindowMode::Fullscreen;
                    }
                });
            });
    });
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
