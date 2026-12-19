use crate::icons;
use crate::model::NodeKind;
use crate::studio::{BbeStudioUi, BottomTab, ConsoleLevel, ScriptDiagnostic, ScriptTab};
use crate::theme::Palette;
use bbe_bb::lexer::{TokenKind, lex};
use egui::{
    Align, Area, Button, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Order, Rect,
    RichText, ScrollArea, Stroke, TextEdit, TextFormat, UiBuilder,
    text::{CCursor, CCursorRange, LayoutJob},
    pos2, vec2,
};

const MATERIAL_PRESETS: &[(&str, [f32; 3], f32, f32)] = &[
    ("Brushed Steel", [0.76, 0.78, 0.82], 0.92, 0.28),
    ("Matte Clay", [0.80, 0.44, 0.30], 0.02, 0.85),
    ("Cobalt Plastic", [0.22, 0.50, 0.94], 0.05, 0.32),
    ("Gold Alloy", [0.95, 0.76, 0.28], 0.96, 0.22),
    ("Obsidian", [0.12, 0.13, 0.17], 0.15, 0.18),
    ("Emerald Glass", [0.16, 0.78, 0.52], 0.10, 0.12),
];

const SCRIPT_SNIPPETS: &[(&str, &str)] = &[
    ("on start", "on start {\n}\n"),
    ("on update", "on update(dt: num) {\n}\n"),
    ("on touch_drag", "on touch_drag(dx: num, dy: num) {\n}\n"),
    ("on joystick", "on joystick(x: num, y: num) {\n}\n"),
    ("on click", "on click {\n}\n"),
];

pub fn render_center_script_editor(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    if studio.project_scripts.is_empty() && studio.active_project.is_some() {
        studio.refresh_project_scripts_cache();
    }
    let syntax_ok = studio.syntax_diagnostics.is_empty();
    let active_script_label = studio.active_script_label();

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, Palette::BG_DEEP);
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                let inner_w = (rect.width() - 16.0).max(40.0);
                let inner_h = (rect.height() - 16.0).max(40.0);
                ui.set_min_size(vec2(inner_w, inner_h));

                let sidebar_w = (inner_w * 0.24).clamp(138.0, 200.0);
                let mut open_path: Option<String> = None;
                let mut delete_path: Option<String> = None;
                let mut create_script = false;

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    Frame::new()
                        .fill(Palette::BG_DEEP)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_width(sidebar_w);
                            ui.set_min_height((inner_h - 14.0).max(80.0));
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("SCRIPTS")
                                        .size(9.5)
                                        .strong()
                                        .color(Palette::TEXT_MUTED),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            Button::new(RichText::new(icons::REFRESH_CW).size(10.0).color(Palette::TEXT_MUTED))
                                                .fill(Palette::BG_SURFACE)
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(20.0, 20.0)),
                                        )
                                        .on_hover_text("Refresh Scripts")
                                        .clicked()
                                    {
                                        studio.refresh_project_scripts_cache();
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let te = ui.add(
                                    TextEdit::singleline(&mut studio.script_new_name)
                                        .hint_text("ScriptName")
                                        .desired_width((sidebar_w - 46.0).max(60.0))
                                        .font(FontId::proportional(10.0)),
                                );
                                if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    create_script = true;
                                }
                                if ui
                                    .add(
                                        Button::new(RichText::new(icons::PLUS).size(10.5).color(Palette::TEXT_PRIMARY))
                                            .fill(Palette::ACCENT)
                                            .corner_radius(CornerRadius::same(4))
                                            .min_size(vec2(24.0, 22.0)),
                                    )
                                    .on_hover_text("New .bb Script in Scripts/")
                                    .clicked()
                                {
                                    create_script = true;
                                }
                            });
                            ui.add_space(6.0);
                            ScrollArea::vertical()
                                .id_salt("bbe_script_mode_file_list")
                                .auto_shrink([false, false])
                                .max_height((inner_h - 76.0).max(40.0))
                                .show(ui, |ui| {
                                    if studio.project_scripts.is_empty() {
                                        ui.label(
                                            RichText::new("No .bb files yet.
Add a Script via Properties (+) or + above.")
                                                .size(9.5)
                                                .color(Palette::TEXT_MUTED),
                                        );
                                    } else {
                                        let files = studio.project_scripts.clone();
                                        for rel in &files {
                                            let is_active = studio.active_script_tab == ScriptTab::File
                                                && studio.active_script_file_path.as_deref() == Some(rel.as_str());
                                            let display_name = rel.strip_prefix("Scripts/").unwrap_or(rel.as_str());
                                            ui.horizontal(|ui| {
                                                let btn = ui.add(
                                                    Button::new(
                                                        RichText::new(format!("{} {display_name}", icons::FILE_CODE_2))
                                                            .size(10.0)
                                                            .color(if is_active {
                                                                Palette::TEXT_PRIMARY
                                                            } else {
                                                                Palette::TEXT_SECONDARY
                                                            }),
                                                    )
                                                    .fill(if is_active {
                                                        Palette::BG_SURFACE
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    })
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        if is_active { Palette::ACCENT } else { Color32::TRANSPARENT },
                                                    ))
                                                    .corner_radius(CornerRadius::same(4))
                                                    .min_size(vec2((sidebar_w - 34.0).max(60.0), 22.0)),
                                                );
                                                if btn.clicked() {
                                                    open_path = Some(rel.clone());
                                                }
                                                if ui
                                                    .add(
                                                        Button::new(RichText::new(icons::TRASH_2).size(9.5).color(Palette::TEXT_MUTED))
                                                            .frame(false)
                                                            .min_size(vec2(18.0, 20.0)),
                                                    )
                                                    .on_hover_text("Delete Script")
                                                    .clicked()
                                                {
                                                    delete_path = Some(rel.clone());
                                                }
                                            });
                                        }
                                    }
                                });
                        });

                    ui.vertical(|ui| {
                        ui.set_width((inner_w - sidebar_w - 22.0).max(120.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                            ui.label(
                                RichText::new(format!("{}  {active_script_label}", icons::FILE_CODE_2))
                                    .size(11.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            if ui
                                .add_enabled(
                                    !studio.script_undo_stack.is_empty(),
                                    Button::new(RichText::new(format!("{} Undo", icons::UNDO_2)).size(10.0))
                                        .fill(Palette::BG_SURFACE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                studio.script_undo();
                            }
                            if ui
                                .add_enabled(
                                    !studio.script_redo_stack.is_empty(),
                                    Button::new(RichText::new(format!("{} Redo", icons::REDO_2)).size(10.0))
                                        .fill(Palette::BG_SURFACE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                studio.script_redo();
                            }
                            if ui
                                .add(
                                    Button::new(RichText::new(format!("{} Save", icons::SAVE)).size(10.0))
                                        .fill(Palette::BG_SURFACE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                studio.sync_active_script_to_disk_and_nodes();
                                studio.log_info(format!("Saved {active_script_label}"));
                            }
                            if ui
                                .add(
                                    Button::new(RichText::new(format!("{} Find", icons::SEARCH)).size(10.0))
                                        .fill(if studio.script_find_open { Palette::ACCENT } else { Palette::BG_SURFACE })
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                studio.script_find_open = !studio.script_find_open;
                            }
                            if ui
                                .add(
                                    Button::new(RichText::new("Clear").size(10.0))
                                        .fill(Palette::BG_SURFACE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                studio.push_script_undo();
                                studio.active_script_mut().clear();
                                studio.sync_active_script_to_disk_and_nodes();
                                studio.refresh_syntax_check();
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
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
                                    studio.script_mode_active = false;
                                    if studio.top_ribbon_tab == 3 {
                                        studio.top_ribbon_tab = 0;
                                    }
                                }
                                let (status_txt, status_col) = if syntax_ok {
                                    ("Syntax OK".to_string(), Palette::SUCCESS)
                                } else {
                                    (
                                        format!("{} Error(s)", studio.syntax_diagnostics.len()),
                                        Palette::DANGER,
                                    )
                                };
                                ui.label(RichText::new(status_txt).size(10.0).color(status_col));
                            });
                        });
                        if studio.script_find_open {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut studio.script_find_query)
                                        .hint_text("Find...")
                                        .desired_width(120.0)
                                        .font(FontId::proportional(10.0)),
                                );
                                ui.add(
                                    TextEdit::singleline(&mut studio.script_replace_query)
                                        .hint_text("Replace with...")
                                        .desired_width(120.0)
                                        .font(FontId::proportional(10.0)),
                                );
                                let matches = if studio.script_find_query.is_empty() {
                                    0
                                } else {
                                    studio.active_script_str().matches(&studio.script_find_query).count()
                                };
                                ui.label(RichText::new(format!("{matches} match(es)")).size(9.5).color(Palette::TEXT_MUTED));
                                if ui
                                    .add_enabled(
                                        matches > 0,
                                        Button::new(RichText::new("Replace All").size(10.0))
                                            .fill(Palette::BG_SURFACE)
                                            .corner_radius(CornerRadius::same(4)),
                                    )
                                    .clicked()
                                {
                                    let q = studio.script_find_query.clone();
                                    let r = studio.script_replace_query.clone();
                                    studio.push_script_undo();
                                    let replaced = studio.active_script_str().replace(&q, &r);
                                    *studio.active_script_mut() = replaced;
                                    studio.sync_active_script_to_disk_and_nodes();
                                    studio.refresh_syntax_check();
                                }
                            });
                        }
                        ui.add_space(5.0);
                        render_script_tab(studio, ui, true);
                    });
                });

                if create_script {
                    let name = if studio.script_new_name.trim().is_empty() {
                        "NewScript".to_string()
                    } else {
                        studio.script_new_name.trim().to_string()
                    };
                    studio.script_new_name.clear();
                    studio.create_new_script_file(&name);
                }
                if let Some(rel) = open_path {
                    studio.open_script_file(&rel);
                }
                if let Some(rel) = delete_path {
                    if let Some(proj) = studio.active_project.clone() {
                        let _ = studio.storage.delete_project_script(&proj, &rel);
                    }
                    for n in &mut studio.scene.nodes {
                        if n.script_path.as_deref() == Some(rel.as_str()) {
                            n.script_path = None;
                        }
                    }
                    if studio.active_script_file_path.as_deref() == Some(rel.as_str()) {
                        studio.active_script_file_path = None;
                        studio.active_script_file_buf.clear();
                        studio.active_script_tab = ScriptTab::None;
                    }
                    studio.refresh_project_scripts_cache();
                    studio.log_info(format!("Deleted script '{rel}'"));
                }
            });
    });
}

pub fn render_bottom_dock_card(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    show_close: bool,
) {
    let syntax_ok = studio.syntax_diagnostics.is_empty();
    let active_script_label = studio.active_script_label();

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_size(vec2(
                    (rect.width() - 16.0).max(40.0),
                    (rect.height() - 16.0).max(40.0),
                ));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let has_animator = studio
                        .scene
                        .resolve_animation_player_node(studio.selected_node_id)
                        .is_some();
                    if !has_animator && studio.bottom_tab == BottomTab::Animator {
                        studio.bottom_tab = BottomTab::Output;
                    }
                    let mut tabs: Vec<(BottomTab, &str, &str)> =
                        vec![(BottomTab::Output, icons::TERMINAL, "Output")];
                    if has_animator {
                        tabs.push((BottomTab::Animator, icons::CLAPPERBOARD, "BludosMate"));
                    }
                    tabs.push((BottomTab::Assets, icons::PACKAGE, "Scenes & Assets"));
                    tabs.push((
                        BottomTab::Script,
                        icons::FILE_CODE_2,
                        active_script_label.as_str(),
                    ));
                    for (tab, icon, label) in tabs {
                        let active = studio.bottom_tab == tab;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{icon} {label}"))
                                        .size(10.0)
                                        .color(if active {
                                            Palette::TEXT_PRIMARY
                                        } else {
                                            Palette::TEXT_MUTED
                                        }),
                                )
                                .fill(if active {
                                    Palette::BG_ACTIVE
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(4))
                                .min_size(vec2(0.0, 20.0)),
                            )
                            .clicked()
                        {
                            studio.bottom_tab = tab;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if show_close
                            && ui
                                .add(
                                    Button::new(
                                        RichText::new(icons::X)
                                            .size(11.0)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Close Dock")
                                .clicked()
                        {
                            studio.set_bottom_expanded(false);
                            ui.ctx().request_repaint();
                        }
                        let (status_txt, status_col) = if syntax_ok {
                            ("Syntax OK".to_string(), Palette::SUCCESS)
                        } else {
                            (
                                format!("{} Error(s)", studio.syntax_diagnostics.len()),
                                Palette::DANGER,
                            )
                        };
                        ui.label(RichText::new(status_txt).size(9.5).color(status_col));
                    });
                });

                ui.add_space(4.0);
                match studio.bottom_tab {
                    BottomTab::Output => render_output_tab(studio, ui),
                    BottomTab::Animator => {
                        let avail = ui.available_rect_before_wrap();
                        crate::animator::render_animator_panel(studio, ui, avail, false);
                    }
                    BottomTab::Assets => render_assets_tab(studio, ui),
                    BottomTab::Script => render_script_tab(studio, ui, false),
                }
            });
    });
}

fn render_output_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    let mut info_cnt = 0usize;
    let mut warn_cnt = 0usize;
    let mut err_cnt = studio.syntax_diagnostics.len();
    for entry in &studio.console_logs {
        match entry.level {
            ConsoleLevel::Info => info_cnt += 1,
            ConsoleLevel::Warn => warn_cnt += 1,
            ConsoleLevel::Error => err_cnt += 1,
        }
    }

    let mut copy_requested = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
        for (enabled, label, col) in [
            (
                &mut studio.output_filter_info,
                format!("Info ({info_cnt})"),
                Palette::TEXT_SECONDARY,
            ),
            (
                &mut studio.output_filter_warn,
                format!("Warn ({warn_cnt})"),
                Palette::WARNING,
            ),
            (
                &mut studio.output_filter_error,
                format!("Error ({err_cnt})"),
                Palette::DANGER,
            ),
        ] {
            if ui
                .add(
                    Button::new(RichText::new(label).size(9.5).color(if *enabled {
                        col
                    } else {
                        Palette::TEXT_MUTED
                    }))
                    .fill(if *enabled {
                        Palette::BG_SURFACE
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if *enabled {
                            Palette::BORDER_BRIGHT
                        } else {
                            Palette::BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(0.0, 18.0)),
                )
                .clicked()
            {
                *enabled = !*enabled;
            }
        }

        Frame::new()
            .fill(Palette::BG_INPUT)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(5, 2))
            .show(ui, |ui| {
                ui.add(
                    TextEdit::singleline(&mut studio.output_search)
                        .frame(false)
                        .font(FontId::proportional(9.5))
                        .hint_text("Filter logs...")
                        .desired_width(92.0),
                );
            });

        if ui
            .add(
                Button::new(
                    RichText::new(format!("{} Auto", icons::ARROW_DOWN))
                        .size(9.5)
                        .color(if studio.output_auto_scroll {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        }),
                )
                .fill(if studio.output_auto_scroll {
                    Palette::BG_ACTIVE
                } else {
                    Palette::BG_SURFACE
                })
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .min_size(vec2(0.0, 18.0)),
            )
            .on_hover_text("Toggle Auto-Scroll")
            .clicked()
        {
            studio.output_auto_scroll = !studio.output_auto_scroll;
        }

        if ui
            .add(
                Button::new(
                    RichText::new(format!("{} Copy", icons::COPY))
                        .size(9.5)
                        .color(Palette::TEXT_SECONDARY),
                )
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .min_size(vec2(0.0, 18.0)),
            )
            .on_hover_text("Copy Visible Logs")
            .clicked()
        {
            copy_requested = true;
        }

        if ui
            .add(
                Button::new(
                    RichText::new(format!("{} Clear", icons::TRASH_2))
                        .size(9.5)
                        .color(Palette::TEXT_MUTED),
                )
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .min_size(vec2(0.0, 18.0)),
            )
            .clicked()
        {
            studio.console_logs.clear();
        }
    });

    let q = studio.output_search.trim().to_ascii_lowercase();
    let mut visible_lines: Vec<(Color32, String)> = Vec::new();
    if studio.output_filter_error {
        for diag in &studio.syntax_diagnostics {
            let tag = if diag.is_warning { "[SCRIPT WARN]" } else { "[SCRIPT ERR]" };
            let col = if diag.is_warning { Palette::WARNING } else { Palette::DANGER };
            let line = format!("{tag} {}", diag.formatted());
            if q.is_empty() || line.to_ascii_lowercase().contains(&q) {
                visible_lines.push((col, line));
            }
        }
    }
    for entry in &studio.console_logs {
        let allowed = match entry.level {
            ConsoleLevel::Info => studio.output_filter_info,
            ConsoleLevel::Warn => studio.output_filter_warn,
            ConsoleLevel::Error => studio.output_filter_error,
        };
        if !allowed {
            continue;
        }
        let (tag, col) = match entry.level {
            ConsoleLevel::Info => ("[INFO]", Palette::TEXT_SECONDARY),
            ConsoleLevel::Warn => ("[WARN]", Palette::WARNING),
            ConsoleLevel::Error => ("[ERR]", Palette::DANGER),
        };
        let line = format!("{tag} {}", entry.message);
        if q.is_empty() || line.to_ascii_lowercase().contains(&q) {
            visible_lines.push((col, line));
        }
    }

    if copy_requested {
        let joined: String = visible_lines
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        ui.ctx().copy_text(joined);
    }

    ui.add_space(3.0);
    Frame::new()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("bbe_console_scroll")
                .auto_shrink([false, false])
                .stick_to_bottom(studio.output_auto_scroll)
                .show(ui, |ui| {
                    if visible_lines.is_empty() {
                        ui.label(
                            RichText::new("No matching console messages.")
                                .size(10.0)
                                .color(Palette::TEXT_MUTED),
                        );
                    }
                    for (col, line) in &visible_lines {
                        ui.label(
                            RichText::new(line)
                                .font(FontId::monospace(10.0))
                                .color(*col),
                        );
                    }
                });
        });
}

fn render_assets_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    let mut switch_scene_to: Option<String> = None;
    let mut rename_scene_target: Option<String> = None;
    let mut duplicate_scene_target: Option<String> = None;
    let mut delete_scene_target: Option<String> = None;
    let mut open_new_scene = false;
    let mut spawn_prefab: Option<String> = None;
    let mut delete_prefab: Option<String> = None;
    let can_delete_scene = studio.cached_scenes.len() > 1;

    ScrollArea::vertical()
        .id_salt("bbe_assets_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Project Scenes")
                        .size(10.0)
                        .strong()
                        .color(Palette::TEXT_MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("{} New Scene", icons::PLUS))
                                    .size(9.5)
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(vec2(0.0, 19.0)),
                        )
                        .clicked()
                    {
                        open_new_scene = true;
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for scene_name in &studio.cached_scenes {
                    let is_active = scene_name == &studio.active_scene_name;
                    let display_name = if is_active && studio.dirty {
                        format!("{} {scene_name}*", icons::LAYERS)
                    } else {
                        format!("{} {scene_name}", icons::LAYERS)
                    };
                    Frame::new()
                        .fill(if is_active {
                            Palette::BG_ACTIVE
                        } else {
                            Palette::BG_SURFACE
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if is_active {
                                Palette::BORDER_BRIGHT
                            } else {
                                Palette::BORDER
                            },
                        ))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(5, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(display_name).size(10.0).color(
                                                if is_active {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_SECONDARY
                                                },
                                            ),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                    && !is_active
                                {
                                    switch_scene_to = Some(scene_name.clone());
                                }
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::PEN_TOOL)
                                                .size(9.5)
                                                .color(Palette::TEXT_MUTED),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Rename Scene")
                                    .clicked()
                                {
                                    rename_scene_target = Some(scene_name.clone());
                                }
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(icons::COPY)
                                                .size(9.5)
                                                .color(Palette::TEXT_MUTED),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Duplicate Scene")
                                    .clicked()
                                {
                                    duplicate_scene_target = Some(scene_name.clone());
                                }
                                if can_delete_scene
                                    && ui
                                        .add(
                                            Button::new(
                                                RichText::new(icons::TRASH_2)
                                                    .size(9.5)
                                                    .color(Palette::DANGER),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("Delete Scene")
                                        .clicked()
                                {
                                    delete_scene_target = Some(scene_name.clone());
                                }
                            });
                        });
                }
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new("Materials (apply to selected 3D mesh)")
                    .size(10.0)
                    .strong()
                    .color(Palette::TEXT_MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (name, rgb, metallic, roughness) in MATERIAL_PRESETS {
                    let swatch = Color32::from_rgb(
                        (rgb[0] * 255.0) as u8,
                        (rgb[1] * 255.0) as u8,
                        (rgb[2] * 255.0) as u8,
                    );
                    if ui
                        .add(
                            Button::new(
                                RichText::new(*name)
                                    .size(10.0)
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, swatch))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(vec2(0.0, 21.0)),
                        )
                        .clicked()
                    {
                        if let Some(sel_id) = studio.selected_node_id {
                            let is_mesh = studio
                                .scene
                                .node_by_id(sel_id)
                                .is_some_and(|n| n.kind.is_3d_mesh());
                            if is_mesh {
                                studio.push_undo();
                                if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                    node.material.base_color = *rgb;
                                    node.material.metallic = *metallic;
                                    node.material.roughness = *roughness;
                                    studio.dirty = true;
                                }
                                studio.bump_scene_revision();
                                studio.log_info(format!("Applied material '{name}'"));
                            } else {
                                studio
                                    .log_info("Select a 3D mesh node to apply a material preset.");
                            }
                        }
                    }
                }
            });

            if !studio.cached_prefabs.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Project Prefabs")
                        .size(10.0)
                        .strong()
                        .color(Palette::TEXT_MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    for pf in &studio.cached_prefabs {
                        Frame::new()
                            .fill(Palette::BG_INPUT)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(Button::new(RichText::new(pf).size(10.0)).frame(false))
                                        .clicked()
                                    {
                                        spawn_prefab = Some(pf.clone());
                                    }
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(icons::X)
                                                    .size(10.0)
                                                    .color(Palette::DANGER),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        delete_prefab = Some(pf.clone());
                                    }
                                });
                            });
                    }
                });
            }
        });

    if open_new_scene {
        studio.new_scene_modal = true;
    }
    if let Some(target_scene) = switch_scene_to {
        studio.switch_scene(&target_scene);
    }
    if let Some(scene_to_rename) = rename_scene_target {
        studio.rename_scene_modal = Some(scene_to_rename.clone());
        studio.rename_scene_buf = scene_to_rename;
    }
    if let Some(scene_to_dup) = duplicate_scene_target {
        studio.duplicate_scene(&scene_to_dup);
    }
    if let Some(scene_to_del) = delete_scene_target {
        studio.delete_scene(&scene_to_del);
    }
    if let Some(pf) = spawn_prefab {
        if let Some(proj) = studio.active_project.clone() {
            match studio.storage.load_prefab_subtree(&proj, &pf) {
                Ok(subtree) => {
                    studio.push_undo();
                    if let Some(new_id) = studio.scene.insert_prefab_subtree(
                        subtree,
                        studio.selected_node_id,
                        Some(format!("prefabs/{pf}.json")),
                    ) {
                        studio.selected_node_id = Some(new_id);
                        studio.expand_ancestors(new_id);
                        studio.sync_ui_overlay_default();
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        studio.log_info(format!("Spawned prefab '{pf}'"));
                    }
                }
                Err(e) => studio.log_error(format!("Prefab load failed: {e}")),
            }
        }
    }
    if let Some(pf) = delete_prefab {
        if let Some(proj) = studio.active_project.clone() {
            let _ = studio.storage.delete_prefab(&proj, &pf);
            studio.refresh_project_assets_cache();
            studio.log_info(format!("Deleted prefab '{pf}'"));
        }
    }
}

fn render_script_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui, is_center_view: bool) {
    let mut script_tabs: Vec<(ScriptTab, String)> = Vec::new();
    if !studio.scene.main_script.trim().is_empty() || studio.active_script_tab == ScriptTab::Main {
        script_tabs.push((ScriptTab::Main, "main.bb".to_string()));
    }
    if studio.active_script_tab == ScriptTab::File {
        if let Some(rel) = studio.active_script_file_path.as_deref() {
            let short = rel.strip_prefix("Scripts/").unwrap_or(rel);
            script_tabs.push((ScriptTab::File, short.to_string()));
        }
    }
    let mut seen_ids = std::collections::HashSet::new();

    for node in &studio.scene.nodes {
        if node.kind == NodeKind::Script {
            let parent_ctx = node
                .parent_id
                .and_then(|pid| studio.scene.node_by_id(pid))
                .map(|p| format!(" ({})", p.name))
                .unwrap_or_default();
            script_tabs.push((
                ScriptTab::Node(node.id),
                format!("{}.bb{parent_ctx}", node.name),
            ));
            seen_ids.insert(node.id);
        }
    }

    if let ScriptTab::Node(active_id) = studio.active_script_tab {
        if !seen_ids.contains(&active_id) {
            if let Some(node) = studio.scene.node_by_id(active_id) {
                script_tabs.push((ScriptTab::Node(active_id), format!("{}.bb", node.name)));
                seen_ids.insert(active_id);
            }
        }
    }

    if let Some(sel_id) = studio.selected_node_id {
        if !seen_ids.contains(&sel_id) {
            if let Some(node) = studio.scene.node_by_id(sel_id) {
                if node.kind != NodeKind::Environment {
                    script_tabs.push((ScriptTab::Node(sel_id), format!("{}.bb", node.name)));
                }
            }
        }
    }

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
        for (tab, label) in &script_tabs {
            let active = studio.active_script_tab == *tab;
            if ui
                .add(
                    Button::new(
                        RichText::new(label)
                            .monospace()
                            .size(if is_center_view { 10.5 } else { 9.5 })
                            .color(if active {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_MUTED
                            }),
                    )
                    .fill(if active {
                        Palette::BG_SURFACE
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if active {
                            Palette::BORDER_BRIGHT
                        } else {
                            Palette::BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(0.0, if is_center_view { 22.0 } else { 18.0 })),
                )
                .clicked()
            {
                studio.active_script_tab = *tab;
                studio.refresh_syntax_check();
            }
        }

        for (label, snippet) in SCRIPT_SNIPPETS {
            if ui
                .add(
                    Button::new(
                        RichText::new(format!("{} {label}", icons::PLUS))
                            .size(if is_center_view { 10.0 } else { 9.5 })
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(0.0, if is_center_view { 22.0 } else { 18.0 })),
                )
                .clicked()
            {
                studio.push_undo();
                let target = studio.active_script_mut();
                if !target.ends_with('\n') && !target.is_empty() {
                    target.push('\n');
                }
                target.push_str(snippet);
                studio.dirty = true;
                studio.refresh_syntax_check();
            }
        }
    });

    ui.add_space(4.0);

    let line_count = studio.active_script_str().lines().count().max(1);
    let mut line_nums = String::new();
    for i in 1..=line_count {
        line_nums.push_str(&format!("{i:>3}\n"));
    }

    let mut script_changed = false;
    let mut gained_focus = false;
    let mut has_focus = false;
    let diag_reserve = if studio.syntax_diagnostics.is_empty() {
        0.0
    } else if is_center_view {
        42.0
    } else {
        26.0
    };
    let font_size = if is_center_view { 11.5 } else { 10.0 };
    let min_rows = if is_center_view { 16 } else { 4 };
    let scroll_id = if is_center_view {
        "bbe_center_script_editor_scroll"
    } else {
        "bbe_script_editor_scroll"
    };
    let editor_id = Id::new((
        if is_center_view {
            "bbe_center_script_textedit"
        } else {
            "bbe_dock_script_textedit"
        },
        studio.active_script_tab,
    ));
    let prev_len_id = Id::new(("bbe_script_prev_len", editor_id));
    let prev_len: usize = ui.ctx().data(|d| d.get_temp(prev_len_id)).unwrap_or(usize::MAX);
    let diags_snapshot: Vec<ScriptDiagnostic> = studio.syntax_diagnostics.clone();
    let scene_node_names: Vec<String> = studio.scene.nodes.iter().map(|n| n.name.clone()).collect();
    let mut completion_anchor: Option<(Rect, usize, usize, String)> = None;
    let mut editor_state_out: Option<egui::text_edit::TextEditState> = None;

    Frame::new()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt(scroll_id)
                .auto_shrink([false, false])
                .max_height((ui.available_height() - diag_reserve).max(46.0))
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&line_nums)
                                    .font(FontId::monospace(font_size))
                                    .color(Palette::TEXT_MUTED),
                            )
                            .selectable(false),
                        );
                        let mut layouter =
                            |ui: &egui::Ui, text: &str, wrap_width: f32| {
                                let job = highlight_bb_layout_job(text, font_size, wrap_width);
                                ui.fonts(|f| f.layout_job(job))
                            };
                        let buf = studio.active_script_mut();
                        let mut output = TextEdit::multiline(buf)
                            .id(editor_id)
                            .frame(false)
                            .code_editor()
                            .font(FontId::monospace(font_size))
                            .desired_rows(min_rows)
                            .desired_width(f32::INFINITY)
                            .layouter(&mut layouter)
                            .show(ui);
                        gained_focus = output.response.gained_focus();
                        script_changed = output.response.changed();
                        has_focus = output.response.has_focus();

                        if script_changed && prev_len != usize::MAX {
                            if let Some(crange) = output.cursor_range {
                                if let Some(new_cidx) = apply_script_smart_edits(
                                    buf,
                                    prev_len,
                                    crange.primary.ccursor.index,
                                ) {
                                    output.state.cursor.set_char_range(Some(CCursorRange::one(
                                        CCursor::new(new_cidx),
                                    )));
                                    output.state.clone().store(ui.ctx(), output.response.id);
                                }
                            }
                        }

                        paint_diagnostic_squiggles(ui, buf, &output, &diags_snapshot);

                        if has_focus {
                            if let Some(crange) = output.cursor_range {
                                let cidx = crange.primary.ccursor.index;
                                if let Some((start_b, end_b, prefix)) =
                                    extract_identifier_prefix(buf, cidx)
                                {
                                    let caret_rect = output
                                        .galley
                                        .pos_from_cursor(&crange.primary)
                                        .translate(output.galley_pos.to_vec2());
                                    completion_anchor = Some((caret_rect, start_b, end_b, prefix));
                                    editor_state_out = Some(output.state.clone());
                                }
                            }
                        }
                    });
                });
        });

    let cur_len = studio.active_script_str().len();
    ui.ctx().data_mut(|d| {
        d.insert_temp(prev_len_id, cur_len);
    });

    if let (Some((caret_rect, start_b, end_b, prefix)), Some(mut ed_state)) =
        (completion_anchor, editor_state_out)
    {
        let items = build_bb_completions(&prefix, &scene_node_names);
        if !items.is_empty() {
            let popup_w = 240.0_f32;
            let popup_h = (items.len() as f32 * 22.0 + 10.0).min(188.0);
            let screen = ui.ctx().screen_rect();
            let x = caret_rect
                .left()
                .clamp(screen.left() + 6.0, (screen.right() - popup_w - 6.0).max(screen.left() + 6.0));
            let y_below = caret_rect.bottom() + 2.0;
            let y = if y_below + popup_h <= screen.bottom() - 6.0 {
                y_below
            } else {
                (caret_rect.top() - popup_h - 2.0).max(screen.top() + 6.0)
            };
            let mut chosen: Option<String> = None;
            Area::new(Id::new("bbe_script_autocomplete"))
                .order(Order::Foreground)
                .fixed_pos(pos2(x, y))
                .show(ui.ctx(), |ui| {
                    Frame::new()
                        .fill(Palette::BG_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::same(4))
                        .show(ui, |ui| {
                            ui.set_width(popup_w - 8.0);
                            for item in items.iter().take(8) {
                                let row = ui.add(
                                    Button::new(
                                        RichText::new(format!("{}  {}", item.tag, item.display))
                                            .font(FontId::monospace(10.0))
                                            .color(Palette::TEXT_PRIMARY),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(vec2(popup_w - 12.0, 20.0)),
                                );
                                if row.clicked() {
                                    chosen = Some(item.insert.clone());
                                }
                            }
                        });
                });
            if let Some(insert) = chosen {
                let buf = studio.active_script_mut();
                if start_b <= end_b && end_b <= buf.len() && buf.is_char_boundary(start_b) && buf.is_char_boundary(end_b) {
                    buf.replace_range(start_b..end_b, &insert);
                    let new_byte = start_b + insert.len();
                    let new_cidx = byte_to_char_idx(buf, new_byte);
                    ed_state
                        .cursor
                        .set_char_range(Some(CCursorRange::one(CCursor::new(new_cidx))));
                    ed_state.store(ui.ctx(), editor_id);
                    ui.ctx().memory_mut(|m| m.request_focus(editor_id));
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(prev_len_id, buf.len());
                    });
                    script_changed = true;
                }
            }
        }
    }

    if has_focus {
        studio.script_editor_focused = true;
    }
    if gained_focus {
        studio.push_undo();
    }
    if script_changed {
        studio.dirty = true;
    }
    studio.refresh_syntax_check();

    if !studio.syntax_diagnostics.is_empty() {
        ui.add_space(3.0);
        let max_diags = if is_center_view { 4 } else { 2 };
        for diag in studio.syntax_diagnostics.iter().take(max_diags) {
            let col = if diag.is_warning {
                Palette::WARNING
            } else {
                Palette::DANGER
            };
            let text = match &diag.help {
                Some(h) => format!("{}  ({h})", diag.formatted()),
                None => diag.formatted(),
            };
            ui.label(
                RichText::new(text)
                    .font(FontId::monospace(9.5))
                    .color(col),
            );
        }
    }
}

const COL_BB_DEFAULT: Color32 = Color32::from_rgb(0xBC, 0xBE, 0xC4);
const COL_BB_KEYWORD: Color32 = Color32::from_rgb(0xCF, 0x8E, 0x6D);
const COL_BB_CALL: Color32 = Color32::from_rgb(0x56, 0xA8, 0xF5);
const COL_BB_FN_DECL: Color32 = Color32::from_rgb(0xD5, 0xB7, 0x78);
const COL_BB_STRING: Color32 = Color32::from_rgb(0x6A, 0xAB, 0x73);
const COL_BB_NUMBER: Color32 = Color32::from_rgb(0x2A, 0xAC, 0xB8);
const COL_BB_COMMENT: Color32 = Color32::from_rgb(0x7A, 0x7E, 0x85);
const COL_BB_TYPE: Color32 = Color32::from_rgb(0xB3, 0xAE, 0x60);
const COL_BB_INVALID: Color32 = Color32::from_rgb(0xF7, 0x54, 0x64);

fn is_bb_builtin_or_hook(ident: &str) -> bool {
    matches!(
        ident,
        "once"
            | "repeat"
            | "move"
            | "set_pos"
            | "rotate"
            | "set_rot"
            | "set_scale"
            | "get_pos_x"
            | "get_pos_y"
            | "get_pos_z"
            | "log"
            | "input_x"
            | "input_y"
            | "is_pressed"
            | "set_velocity"
            | "apply_impulse"
            | "emit_particles"
            | "play_sound"
            | "load_scene"
            | "set_visible"
            | "elapsed"
            | "sqrt"
            | "sin"
            | "cos"
            | "abs"
            | "rand"
            | "clamp"
            | "lerp"
            | "min"
            | "max"
    )
}

fn is_bb_type(ident: &str) -> bool {
    matches!(
        ident,
        "num" | "int" | "float" | "bool" | "str" | "void" | "vec2" | "vec3" | "node"
    )
}

fn append_gap_with_comments(job: &mut LayoutJob, gap: &str, font: &FontId) {
    let bytes = gap.as_bytes();
    let mut i = 0usize;
    let mut seg_start = 0usize;
    while i < bytes.len() {
        let is_hash = bytes[i] == b'#';
        let is_slash = bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/';
        if is_hash || is_slash {
            if i > seg_start {
                job.append(
                    &gap[seg_start..i],
                    0.0,
                    TextFormat::simple(font.clone(), COL_BB_DEFAULT),
                );
            }
            let comment_start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            job.append(
                &gap[comment_start..i],
                0.0,
                TextFormat::simple(font.clone(), COL_BB_COMMENT),
            );
            seg_start = i;
        } else {
            i += 1;
        }
    }
    if seg_start < gap.len() {
        job.append(
            &gap[seg_start..],
            0.0,
            TextFormat::simple(font.clone(), COL_BB_DEFAULT),
        );
    }
}

fn highlight_bb_layout_job(text: &str, font_size: f32, wrap_width: f32) -> LayoutJob {
    let font = FontId::monospace(font_size);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;

    let tokens = lex(text);
    let mut cursor = 0usize;
    let mut prev_kind: Option<TokenKind> = None;

    for idx in 0..tokens.len() {
        let tok = &tokens[idx];
        if tok.kind == TokenKind::Eof {
            break;
        }
        let start = (tok.span.start as usize).min(text.len());
        let end = (tok.span.end as usize).min(text.len());
        if start < cursor || end < start || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            continue;
        }
        if start > cursor {
            append_gap_with_comments(&mut job, &text[cursor..start], &font);
        }
        let slice = &text[start..end];
        let next_kind = tokens.get(idx + 1).map(|t| t.kind);
        let color = match tok.kind {
            TokenKind::On
            | TokenKind::Fn
            | TokenKind::Let
            | TokenKind::Var
            | TokenKind::Mut
            | TokenKind::Lock
            | TokenKind::Bite
            | TokenKind::Act
            | TokenKind::Shape
            | TokenKind::Struct
            | TokenKind::End
            | TokenKind::If
            | TokenKind::Elif
            | TokenKind::Else
            | TokenKind::While
            | TokenKind::For
            | TokenKind::In
            | TokenKind::Repeat
            | TokenKind::Times
            | TokenKind::Give
            | TokenKind::Return
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Nil
            | TokenKind::And
            | TokenKind::Or
            | TokenKind::Not => COL_BB_KEYWORD,
            TokenKind::Str => COL_BB_STRING,
            TokenKind::Int | TokenKind::Float => COL_BB_NUMBER,
            TokenKind::Invalid => COL_BB_INVALID,
            TokenKind::Ident => {
                if matches!(prev_kind, Some(TokenKind::Fn | TokenKind::Act)) {
                    COL_BB_FN_DECL
                } else if matches!(prev_kind, Some(TokenKind::Colon | TokenKind::Arrow))
                    || is_bb_type(slice)
                {
                    COL_BB_TYPE
                } else if is_bb_builtin_or_hook(slice) || next_kind == Some(TokenKind::LParen) {
                    COL_BB_CALL
                } else {
                    COL_BB_DEFAULT
                }
            }
            _ => COL_BB_DEFAULT,
        };
        job.append(slice, 0.0, TextFormat::simple(font.clone(), color));
        cursor = end;
        prev_kind = Some(tok.kind);
    }

    if cursor < text.len() {
        append_gap_with_comments(&mut job, &text[cursor..], &font);
    }

    job
}

fn byte_to_char_idx(text: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(text.len());
    let mut b = clamped;
    while b > 0 && !text.is_char_boundary(b) {
        b -= 1;
    }
    text[..b].chars().count()
}

fn char_to_byte_idx(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

fn paint_diagnostic_squiggles(
    ui: &egui::Ui,
    src: &str,
    output: &egui::text_edit::TextEditOutput,
    diags: &[ScriptDiagnostic],
) {
    if diags.is_empty() || src.is_empty() {
        return;
    }
    let total_chars = src.chars().count();
    let painter = ui.painter();
    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
    let mut hovered_tip: Option<String> = None;

    for diag in diags {
        let start_c = byte_to_char_idx(src, diag.span.start as usize).min(total_chars);
        let raw_end_c = byte_to_char_idx(src, diag.span.end as usize).min(total_chars);
        let end_c = raw_end_c.max(start_c + 1).min(total_chars);

        let cur_start = output.galley.from_ccursor(CCursor::new(start_c));
        let cur_end = output.galley.from_ccursor(CCursor::new(end_c));
        let r_start = output
            .galley
            .pos_from_cursor(&cur_start)
            .translate(output.galley_pos.to_vec2());
        let r_end = output
            .galley
            .pos_from_cursor(&cur_end)
            .translate(output.galley_pos.to_vec2());

        let x0 = r_start.left();
        let x1 = if (r_end.bottom() - r_start.bottom()).abs() < 2.0 {
            r_end.right().max(x0 + 8.0)
        } else {
            (output.galley_pos.x + output.galley.rect.width()).max(x0 + 12.0)
        };
        let y_base = r_start.bottom() - 1.0;
        let col = if diag.is_warning {
            Palette::WARNING
        } else {
            COL_BB_INVALID
        };

        let mut pts = Vec::new();
        let mut x = x0;
        let mut up = false;
        while x < x1 {
            let y = if up { y_base - 1.5 } else { y_base + 1.0 };
            pts.push(pos2(x, y));
            x += 3.0;
            up = !up;
        }
        pts.push(pos2(x1, if up { y_base - 1.5 } else { y_base + 1.0 }));
        if pts.len() >= 2 {
            painter.add(egui::Shape::line(pts, Stroke::new(1.2_f32, col)));
        }

        let hit_rect = Rect::from_min_max(pos2(x0, r_start.top()), pos2(x1, r_start.bottom() + 2.0));
        if pointer_pos.is_some_and(|p| hit_rect.contains(p)) && hovered_tip.is_none() {
            hovered_tip = Some(match &diag.help {
                Some(h) => format!("{}\nHelp: {h}", diag.formatted()),
                None => diag.formatted(),
            });
        }
    }

    if let Some(tip) = hovered_tip {
        egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), Id::new("bbe_script_diag_tip"), |ui| {
            ui.label(
                RichText::new(tip)
                    .font(FontId::monospace(10.0))
                    .color(Palette::TEXT_PRIMARY),
            );
        });
    }
}

fn apply_script_smart_edits(buf: &mut String, prev_len: usize, cursor_char: usize) -> Option<usize> {
    if buf.len() != prev_len + 1 || cursor_char == 0 {
        return None;
    }
    let cursor_byte = char_to_byte_idx(buf, cursor_char);
    let before = &buf[..cursor_byte];
    let inserted = before.chars().next_back()?;
    let after = &buf[cursor_byte..];
    let next_ch = after.chars().next();

    if inserted == '\n' {
        let prev_part = &before[..before.len() - 1];
        let line_start = prev_part.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let prev_line = &prev_part[line_start..];
        let indent_len = prev_line.bytes().take_while(|b| *b == b' ').count();
        let indent = " ".repeat(indent_len);
        let opens_brace = prev_line.trim_end().ends_with('{');
        if opens_brace && next_ch == Some('}') {
            let insertion = format!("{indent}    \n{indent}");
            buf.insert_str(cursor_byte, &insertion);
            return Some(cursor_char + indent_len + 4);
        } else if opens_brace {
            let insertion = format!("{indent}    ");
            buf.insert_str(cursor_byte, &insertion);
            return Some(cursor_char + indent_len + 4);
        } else if indent_len > 0 {
            buf.insert_str(cursor_byte, &indent);
            return Some(cursor_char + indent_len);
        }
        return None;
    }

    let close = match inserted {
        '{' => Some('}'),
        '(' => Some(')'),
        '[' => Some(']'),
        '"' => Some('"'),
        _ => None,
    }?;

    if inserted == '"' {
        if next_ch == Some('"') {
            return None;
        }
        let line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let line_end = after.find('\n').map(|i| cursor_byte + i).unwrap_or(buf.len());
        let quote_count = buf[line_start..line_end].bytes().filter(|b| *b == b'"').count();
        if quote_count % 2 == 0 {
            return None;
        }
    } else if let Some(nc) = next_ch {
        if !nc.is_whitespace() && !matches!(nc, ')' | ']' | '}' | ',' | ';') {
            return None;
        }
    }

    buf.insert(cursor_byte, close);
    Some(cursor_char)
}

fn extract_identifier_prefix(buf: &str, cursor_char: usize) -> Option<(usize, usize, String)> {
    let end_b = char_to_byte_idx(buf, cursor_char);
    let before = &buf[..end_b];
    let mut start_b = end_b;
    for (idx, ch) in before.char_indices().rev() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            start_b = idx;
        } else {
            break;
        }
    }
    let prefix = &buf[start_b..end_b];
    if prefix.is_empty() {
        return None;
    }
    let first = prefix.chars().next()?;
    if !first.is_ascii_alphabetic() && first != '_' {
        return None;
    }
    Some((start_b, end_b, prefix.to_string()))
}

struct CompletionItem {
    tag: &'static str,
    display: String,
    insert: String,
}

fn build_bb_completions(prefix: &str, scene_nodes: &[String]) -> Vec<CompletionItem> {
    let q = prefix.to_ascii_lowercase();
    let mut out: Vec<CompletionItem> = Vec::new();

    const SNIPPETS: &[(&str, &str)] = &[
        ("on once", "on once {\n    \n}"),
        ("on repeat", "on repeat(dt: num) {\n    \n}"),
    ];
    for &(label, ins) in SNIPPETS {
        if label.starts_with(&q) && label != q {
            out.push(CompletionItem {
                tag: "snp",
                display: label.to_string(),
                insert: ins.to_string(),
            });
        }
    }

    const BUILTINS: &[(&str, &str)] = &[
        ("move(node, dx, dy, dz)", "move("),
        ("set_pos(node, x, y, z)", "set_pos("),
        ("rotate(node, rx, ry, rz)", "rotate("),
        ("set_rot(node, rx, ry, rz)", "set_rot("),
        ("set_scale(node, sx, sy, sz)", "set_scale("),
        ("get_pos_x(node)", "get_pos_x("),
        ("get_pos_y(node)", "get_pos_y("),
        ("get_pos_z(node)", "get_pos_z("),
        ("log(msg)", "log("),
        ("input_x()", "input_x()"),
        ("input_y()", "input_y()"),
        ("is_pressed(key)", "is_pressed("),
        ("set_velocity(node, vx, vy, vz)", "set_velocity("),
        ("apply_impulse(node, ix, iy, iz)", "apply_impulse("),
        ("emit_particles(node, count)", "emit_particles("),
        ("play_sound(name)", "play_sound("),
        ("load_scene(name)", "load_scene("),
        ("set_visible(node, vis)", "set_visible("),
        ("elapsed()", "elapsed()"),
        ("sqrt(x)", "sqrt("),
        ("sin(x)", "sin("),
        ("cos(x)", "cos("),
        ("abs(x)", "abs("),
        ("rand()", "rand()"),
    ];
    for &(sig, ins) in BUILTINS {
        let name = sig.split('(').next().unwrap_or(sig);
        if name.starts_with(&q) && name != q {
            out.push(CompletionItem {
                tag: "fn ",
                display: sig.to_string(),
                insert: ins.to_string(),
            });
        }
    }

    const KEYWORDS: &[&str] = &[
        "on", "fn", "let", "var", "if", "elif", "else", "while", "for", "in", "repeat", "return",
        "true", "false", "and", "or", "not",
    ];
    for &kw in KEYWORDS {
        if kw.starts_with(&q) && kw != q {
            out.push(CompletionItem {
                tag: "kw ",
                display: kw.to_string(),
                insert: kw.to_string(),
            });
        }
    }

    for name in scene_nodes {
        let lower = name.to_ascii_lowercase();
        if lower.starts_with(&q) && lower != q {
            out.push(CompletionItem {
                tag: "nod",
                display: name.clone(),
                insert: format!("\"{name}\""),
            });
        }
    }

    out
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bb_highlighter_and_smart_edits_and_autocomplete() {
        let code = "on once {\n    let x: num = 42\n    log(\"hi\")\n}\n";
        let job = highlight_bb_layout_job(code, 11.0, 400.0);
        assert!(job.sections.len() >= 6);
        assert!(job.sections.iter().any(|s| s.format.color == COL_BB_KEYWORD));
        assert!(job.sections.iter().any(|s| s.format.color == COL_BB_NUMBER));
        assert!(job.sections.iter().any(|s| s.format.color == COL_BB_STRING));
        assert!(job.sections.iter().any(|s| s.format.color == COL_BB_CALL));
        assert!(job.sections.iter().any(|s| s.format.color == COL_BB_TYPE));

        let mut buf = "on once {\n}".to_string();
        let prev = buf.len() - 1;
        let next = apply_script_smart_edits(&mut buf, prev, 10);
        assert_eq!(next, Some(14));
        assert_eq!(buf, "on once {\n    \n}");

        let mut pair_buf = "log(".to_string();
        let pair_cursor = apply_script_smart_edits(&mut pair_buf, 3, 4);
        assert_eq!(pair_cursor, Some(4));
        assert_eq!(pair_buf, "log()");

        let nodes = vec!["HeroCube".to_string(), "MainCamera".to_string()];
        let comps = build_bb_completions("set_", &nodes);
        assert!(comps.iter().any(|c| c.insert == "set_pos("));
        let node_comps = build_bb_completions("Hero", &nodes);
        assert!(node_comps.iter().any(|c| c.display == "HeroCube"));
    }
}
