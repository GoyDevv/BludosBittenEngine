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
                ui.set_max_size(vec2(inner_w, inner_h));

                let sidebar_outer_w = (inner_w * 0.24).clamp(155.0, 210.0).min((inner_w * 0.42).max(110.0));
                let sidebar_inner_w = (sidebar_outer_w - 14.0).max(96.0);
                let sidebar_inner_h = (inner_h - 14.0).max(60.0);
                let editor_w = (inner_w - sidebar_outer_w - 8.0).max(120.0);

                let mut open_path: Option<String> = None;
                let mut delete_path: Option<String> = None;
                let mut rename_commit: Option<(String, String)> = None;
                let mut create_script = false;

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    ui.allocate_ui_with_layout(
                        vec2(sidebar_outer_w, inner_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            Frame::new()
                                .fill(Palette::BG_DEEP)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_min_size(vec2(sidebar_inner_w, sidebar_inner_h));
                                        ui.set_max_size(vec2(sidebar_inner_w, sidebar_inner_h));
                                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);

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
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let input_w = (sidebar_inner_w - 28.0).max(64.0);
                                            let te = ui.add(
                                                TextEdit::singleline(&mut studio.script_new_name)
                                                    .hint_text("ScriptName")
                                                    .desired_width(input_w)
                                                    .font(FontId::proportional(10.0)),
                                            );
                                            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                                create_script = true;
                                            }
                                            if ui
                                                .add(
                                                    Button::new(RichText::new(icons::PLUS).size(11.0).color(Palette::BG_DEEP))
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
                                        ui.add_space(4.0);
                                        ScrollArea::vertical()
                                            .id_salt("bbe_script_mode_file_list")
                                            .auto_shrink([false, false])
                                            .max_height((sidebar_inner_h - 62.0).max(40.0))
                                            .show(ui, |ui| {
                                                ui.set_max_width(sidebar_inner_w);
                                                if studio.project_scripts.is_empty() {
                                                    ui.label(
                                                        RichText::new("No .bb files yet.
Add a Script via Properties (+) or + above.")
                                                            .size(9.5)
                                                            .color(Palette::TEXT_MUTED),
                                                    );
                                                } else {
                                                    let files = studio.project_scripts.clone();
                                                    let row_btn_w = (sidebar_inner_w - 42.0).max(56.0);
                                                    for rel in &files {
                                                        let is_active = studio.active_script_tab == ScriptTab::File
                                                            && studio.active_script_file_path.as_deref() == Some(rel.as_str());
                                                        let display_name = rel.strip_prefix("Scripts/").unwrap_or(rel.as_str());
                                                        let is_renaming = studio.script_rename_target.as_deref() == Some(rel.as_str());
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 3.0;
                                                            if is_renaming {
                                                                let rte = ui.add(
                                                                    TextEdit::singleline(&mut studio.script_rename_buf)
                                                                        .desired_width((sidebar_inner_w - 26.0).max(60.0))
                                                                        .font(FontId::proportional(10.0)),
                                                                );
                                                                if rte.lost_focus() {
                                                                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                                                        studio.script_rename_target = None;
                                                                    } else {
                                                                        rename_commit = Some((rel.clone(), studio.script_rename_buf.clone()));
                                                                        studio.script_rename_target = None;
                                                                    }
                                                                }
                                                            } else {
                                                                let btn = ui.add_sized(
                                                                    vec2(row_btn_w, 22.0),
                                                                    Button::new(
                                                                        RichText::new(format!("{} {display_name}", icons::FILE_CODE_2))
                                                                            .size(10.0)
                                                                            .color(if is_active {
                                                                                Palette::TEXT_PRIMARY
                                                                            } else {
                                                                                Palette::TEXT_SECONDARY
                                                                            }),
                                                                    )
                                                                    .truncate()
                                                                    .fill(if is_active {
                                                                        Palette::BG_SURFACE
                                                                    } else {
                                                                        Color32::TRANSPARENT
                                                                    })
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        if is_active { Palette::ACCENT } else { Color32::TRANSPARENT },
                                                                    ))
                                                                    .corner_radius(CornerRadius::same(4)),
                                                                );
                                                                if btn.clicked() {
                                                                    open_path = Some(rel.clone());
                                                                }
                                                                if ui
                                                                    .add(
                                                                        Button::new(RichText::new(icons::PEN_TOOL).size(9.5).color(Palette::TEXT_MUTED))
                                                                            .frame(false)
                                                                            .min_size(vec2(16.0, 20.0)),
                                                                    )
                                                                    .on_hover_text("Rename Script")
                                                                    .clicked()
                                                                {
                                                                    studio.script_rename_target = Some(rel.clone());
                                                                    studio.script_rename_buf = display_name
                                                                        .strip_suffix(".bb")
                                                                        .unwrap_or(display_name)
                                                                        .to_string();
                                                                }
                                                                if ui
                                                                    .add(
                                                                        Button::new(RichText::new(icons::TRASH_2).size(9.5).color(Palette::TEXT_MUTED))
                                                                            .frame(false)
                                                                            .min_size(vec2(16.0, 20.0)),
                                                                    )
                                                                    .on_hover_text("Delete Script")
                                                                    .clicked()
                                                                {
                                                                    delete_path = Some(rel.clone());
                                                                }
                                                            }
                                                        });
                                                    }
                                                }
                                            });
                                    });
                                });
                        },
                    );

                    ui.allocate_ui_with_layout(
                        vec2(editor_w, inner_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_min_size(vec2(editor_w, inner_h));
                            ui.set_max_size(vec2(editor_w, inner_h));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                                let short_label = active_script_label
                                    .strip_prefix("Scripts/")
                                    .unwrap_or(active_script_label.as_str());
                                ui.label(
                                    RichText::new(format!("{} {short_label}", icons::FILE_CODE_2))
                                        .size(11.0)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                let (status_txt, status_col) = if syntax_ok {
                                    ("OK".to_string(), Palette::SUCCESS)
                                } else {
                                    (
                                        format!("{} err", studio.syntax_diagnostics.len()),
                                        Palette::DANGER,
                                    )
                                };
                                ui.label(RichText::new(status_txt).size(9.5).color(status_col));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(icons::X)
                                                    .size(11.0)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(4))
                                            .min_size(vec2(24.0, 22.0)),
                                        )
                                        .on_hover_text("Return to 3D Viewport")
                                        .clicked()
                                    {
                                        studio.sync_active_script_to_disk_and_nodes();
                                        studio.script_mode_active = false;
                                        if studio.top_ribbon_tab == 3 {
                                            studio.top_ribbon_tab = 0;
                                        }
                                    }
                                    if ui
                                        .add_enabled(
                                            studio.active_script_tab != ScriptTab::None,
                                            Button::new(RichText::new(icons::TRASH_2).size(11.0).color(Palette::TEXT_SECONDARY))
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(24.0, 22.0)),
                                        )
                                        .on_hover_text("Clear Script")
                                        .clicked()
                                    {
                                        studio.push_script_undo();
                                        studio.active_script_mut().clear();
                                        studio.sync_active_script_to_disk_and_nodes();
                                        studio.refresh_syntax_check();
                                    }
                                    let find_fg = if studio.script_find_open {
                                        Palette::BG_DEEP
                                    } else {
                                        Palette::TEXT_PRIMARY
                                    };
                                    if ui
                                        .add(
                                            Button::new(RichText::new(icons::SEARCH).size(11.0).color(find_fg))
                                                .fill(if studio.script_find_open { Palette::ACCENT } else { Palette::BG_SURFACE })
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(24.0, 22.0)),
                                        )
                                        .on_hover_text("Find / Replace")
                                        .clicked()
                                    {
                                        studio.script_find_open = !studio.script_find_open;
                                    }
                                    ui.menu_button(
                                        RichText::new(icons::CODE_2).size(11.0).color(Palette::TEXT_PRIMARY),
                                        |ui| {
                                            for (label, snippet) in SCRIPT_SNIPPETS {
                                                if ui
                                                    .button(RichText::new(format!("{} {label}", icons::PLUS)).size(10.5))
                                                    .clicked()
                                                {
                                                    if studio.active_script_tab != ScriptTab::None {
                                                        studio.push_script_undo();
                                                        let target = studio.active_script_mut();
                                                        if !target.ends_with('\n') && !target.is_empty() {
                                                            target.push('\n');
                                                        }
                                                        target.push_str(snippet);
                                                        studio.sync_active_script_to_disk_and_nodes();
                                                        studio.refresh_syntax_check();
                                                    }
                                                    ui.close_menu();
                                                }
                                            }
                                        },
                                    )
                                    .response
                                    .on_hover_text("Insert Snippet");
                                    if ui
                                        .add_enabled(
                                            studio.active_script_tab != ScriptTab::None,
                                            Button::new(RichText::new(icons::SAVE).size(11.0).color(Palette::TEXT_PRIMARY))
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(24.0, 22.0)),
                                        )
                                        .on_hover_text("Save Script")
                                        .clicked()
                                    {
                                        studio.sync_active_script_to_disk_and_nodes();
                                        studio.log_info(format!("Saved {active_script_label}"));
                                    }
                                    if ui
                                        .add_enabled(
                                            !studio.script_redo_stack.is_empty(),
                                            Button::new(RichText::new(icons::REDO_2).size(11.0))
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(24.0, 22.0)),
                                        )
                                        .on_hover_text("Redo")
                                        .clicked()
                                    {
                                        studio.script_redo();
                                    }
                                    if ui
                                        .add_enabled(
                                            !studio.script_undo_stack.is_empty(),
                                            Button::new(RichText::new(icons::UNDO_2).size(11.0))
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4))
                                                .min_size(vec2(24.0, 22.0)),
                                        )
                                        .on_hover_text("Undo")
                                        .clicked()
                                    {
                                        studio.script_undo();
                                    }
                                });
                            });
                            if studio.script_find_open {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                    ui.add(
                                        TextEdit::singleline(&mut studio.script_find_query)
                                            .hint_text("Find...")
                                            .desired_width(110.0)
                                            .font(FontId::proportional(10.0)),
                                    );
                                    ui.add(
                                        TextEdit::singleline(&mut studio.script_replace_query)
                                            .hint_text("Replace...")
                                            .desired_width(110.0)
                                            .font(FontId::proportional(10.0)),
                                    );
                                    let aa_fg = if studio.script_find_case_sensitive {
                                        Palette::BG_DEEP
                                    } else {
                                        Palette::TEXT_MUTED
                                    };
                                    if ui
                                        .add(
                                            Button::new(RichText::new("Aa").size(9.5).color(aa_fg))
                                                .fill(if studio.script_find_case_sensitive {
                                                    Palette::ACCENT
                                                } else {
                                                    Palette::BG_SURFACE
                                                })
                                                .corner_radius(CornerRadius::same(4)),
                                        )
                                        .on_hover_text("Case Sensitive")
                                        .clicked()
                                    {
                                        studio.script_find_case_sensitive = !studio.script_find_case_sensitive;
                                    }
                                    let matches = if studio.script_find_query.is_empty() {
                                        0
                                    } else if studio.script_find_case_sensitive {
                                        studio.active_script_str().matches(&studio.script_find_query).count()
                                    } else {
                                        studio
                                            .active_script_str()
                                            .to_ascii_lowercase()
                                            .matches(&studio.script_find_query.to_ascii_lowercase())
                                            .count()
                                    };
                                    ui.label(
                                        RichText::new(format!("{matches} match(es)"))
                                            .size(9.5)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    if ui
                                        .add_enabled(
                                            matches > 0,
                                            Button::new(RichText::new("Replace").size(9.5))
                                                .fill(Palette::BG_SURFACE)
                                                .corner_radius(CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        let q = studio.script_find_query.clone();
                                        let r = studio.script_replace_query.clone();
                                        let src = studio.active_script_str().to_string();
                                        let pos = if studio.script_find_case_sensitive {
                                            src.find(&q)
                                        } else {
                                            src.to_ascii_lowercase().find(&q.to_ascii_lowercase())
                                        };
                                        if let Some(idx) = pos {
                                            studio.push_script_undo();
                                            let mut replaced = String::with_capacity(src.len() + r.len());
                                            replaced.push_str(&src[..idx]);
                                            replaced.push_str(&r);
                                            replaced.push_str(&src[idx + q.len()..]);
                                            *studio.active_script_mut() = replaced;
                                            studio.sync_active_script_to_disk_and_nodes();
                                            studio.refresh_syntax_check();
                                        }
                                    }
                                    if ui
                                        .add_enabled(
                                            matches > 0,
                                            Button::new(RichText::new("Replace All").size(9.5))
                                                .fill(Palette::BG_SURFACE)
                                                .corner_radius(CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        let q = studio.script_find_query.clone();
                                        let r = studio.script_replace_query.clone();
                                        studio.push_script_undo();
                                        let replaced = if studio.script_find_case_sensitive {
                                            studio.active_script_str().replace(&q, &r)
                                        } else {
                                            let src = studio.active_script_str().to_string();
                                            let low_src = src.to_ascii_lowercase();
                                            let low_q = q.to_ascii_lowercase();
                                            let mut out = String::with_capacity(src.len());
                                            let mut cursor = 0usize;
                                            while let Some(rel_pos) = low_src[cursor..].find(&low_q) {
                                                let abs_pos = cursor + rel_pos;
                                                out.push_str(&src[cursor..abs_pos]);
                                                out.push_str(&r);
                                                cursor = abs_pos + q.len();
                                            }
                                            out.push_str(&src[cursor..]);
                                            out
                                        };
                                        *studio.active_script_mut() = replaced;
                                        studio.sync_active_script_to_disk_and_nodes();
                                        studio.refresh_syntax_check();
                                    }
                                });
                            }
                            ui.add_space(4.0);
                            render_script_tab(studio, ui, true);
                        },
                    );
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
                if let Some((old_rel, new_name)) = rename_commit {
                    studio.rename_script_file(&old_rel, &new_name);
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
                            n.script_source.clear();
                        }
                    }
                    if studio.active_script_file_path.as_deref() == Some(rel.as_str()) {
                        studio.active_script_file_path = None;
                        studio.active_script_file_buf.clear();
                        studio.active_script_tab = ScriptTab::None;
                    }
                    studio.dirty = true;
                    studio.bump_scene_revision();
                    studio.refresh_project_scripts_cache();
                    studio.refresh_syntax_check();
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
            let base_name = node.name.strip_suffix(".bb").unwrap_or(node.name.as_str());
            script_tabs.push((
                ScriptTab::Node(node.id),
                format!("{base_name}.bb{parent_ctx}"),
            ));
            seen_ids.insert(node.id);
        }
    }

    if let ScriptTab::Node(active_id) = studio.active_script_tab {
        if !seen_ids.contains(&active_id) {
            if let Some(node) = studio.scene.node_by_id(active_id) {
                script_tabs.push((ScriptTab::Node(active_id), format!("{}.bb", if node.name.len() >= 3 && node.name[node.name.len() - 3..].eq_ignore_ascii_case(".bb") { &node.name[..node.name.len() - 3] } else { node.name.as_str() })));
                seen_ids.insert(active_id);
            }
        }
    }

    if let Some(sel_id) = studio.selected_node_id {
        if !seen_ids.contains(&sel_id) {
            if let Some(node) = studio.scene.node_by_id(sel_id) {
                if node.kind != NodeKind::Environment {
                    script_tabs.push((ScriptTab::Node(sel_id), format!("{}.bb", if node.name.len() >= 3 && node.name[node.name.len() - 3..].eq_ignore_ascii_case(".bb") { &node.name[..node.name.len() - 3] } else { node.name.as_str() })));
                }
            }
        }
    }

    if !is_center_view {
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
                if studio.active_script_tab != *tab {
                    studio.sync_active_script_to_disk_and_nodes();
                    studio.active_script_tab = *tab;
                    studio.script_undo_stack.clear();
                    studio.script_redo_stack.clear();
                    studio.refresh_syntax_check();
                }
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
                if studio.active_script_tab != ScriptTab::None {
                    studio.push_script_undo();
                    let target = studio.active_script_mut();
                    if !target.ends_with('\n') && !target.is_empty() {
                        target.push('\n');
                    }
                    target.push_str(snippet);
                    studio.sync_active_script_to_disk_and_nodes();
                    studio.refresh_syntax_check();
                }
            }
        }
    });
    ui.add_space(4.0);
    }

    if studio.active_script_tab == ScriptTab::None {
        Frame::new()
            .fill(Palette::BG_INPUT)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(vec2(ui.available_width(), ui.available_height().max(80.0)));
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("Select a .bb script from the SCRIPTS list on the left, or click + to create one.")
                            .size(11.0)
                            .color(Palette::TEXT_MUTED),
                    );
                });
            });
        return;
    }

    studio.refresh_syntax_check();
    let line_count = studio.active_script_str().split('\n').count().max(1);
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

    let drag_scroll_id = Id::new(("bbe_script_drag_scrolling", scroll_id));
    let mut ac_key_accept = false;
    let mut ac_key_down = false;
    let mut ac_key_up = false;
    let mut ac_key_esc = false;
    let mut is_drag_scrolling: bool = ui.ctx().data(|d| d.get_temp(drag_scroll_id)).unwrap_or(false);
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    let pointer_delta = ui.input(|i| i.pointer.delta());
    if !pointer_down {
        is_drag_scrolling = false;
    }

    Frame::new()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            let viewport_clip = ui.max_rect();
            let pointer_in_editor = ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|p| viewport_clip.contains(p))
            });
            if pointer_down && pointer_in_editor && pointer_delta.y.abs() > 2.5 {
                is_drag_scrolling = true;
            }
            ScrollArea::vertical()
                .id_salt(scroll_id)
                .drag_to_scroll(true)
                .auto_shrink([false, false])
                .max_height((ui.available_height() - diag_reserve).max(46.0))
                .show(ui, |ui| {
                    if is_drag_scrolling && pointer_down && pointer_delta.y.abs() > 0.01 {
                        ui.scroll_with_delta(vec2(0.0, pointer_delta.y));
                    }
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
                        let ac_was_open = ui
                            .ctx()
                            .data(|d| d.get_temp::<Rect>(Id::new(("bbe_script_ac_rect", editor_id))))
                            .is_some();
                        if ac_was_open && ui.ctx().memory(|m| m.has_focus(editor_id)) {
                            ui.input_mut(|i| {
                                if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)
                                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                                {
                                    ac_key_accept = true;
                                }
                                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                                    ac_key_down = true;
                                }
                                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                                    ac_key_up = true;
                                }
                                if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                                    ac_key_esc = true;
                                }
                            });
                        }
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

                        if is_drag_scrolling {
                            if let Some(crange) = output.cursor_range {
                                if crange.primary != crange.secondary {
                                    output.state.cursor.set_char_range(Some(CCursorRange::one(
                                        crange.primary.ccursor,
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
    let cached_ac_id = Id::new(("bbe_script_ac_cache", editor_id));
    let cached_ac_rect_id = Id::new(("bbe_script_ac_rect", editor_id));
    let ac_sel_id = Id::new(("bbe_script_ac_sel", editor_id));
    let ac_prefix_id = Id::new(("bbe_script_ac_prefix", editor_id));
    let cached_ac_rect: Option<Rect> = ui.ctx().data(|d| d.get_temp(cached_ac_rect_id));
    let pointer_on_ac = cached_ac_rect.is_some_and(|r| {
        ui.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.hover_pos())
                .is_some_and(|pt| r.expand(6.0).contains(pt))
        })
    });
    if completion_anchor.is_none() && pointer_on_ac {
        if let Some((c_anchor, c_state)) = ui
            .ctx()
            .data(|d| d.get_temp::<((Rect, usize, usize, String), egui::text_edit::TextEditState)>(cached_ac_id))
        {
            completion_anchor = Some(c_anchor);
            editor_state_out = Some(c_state);
        }
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(prev_len_id, cur_len);
        d.insert_temp(drag_scroll_id, is_drag_scrolling);
        if let (Some(anchor), Some(st)) = (&completion_anchor, &editor_state_out) {
            d.insert_temp(cached_ac_id, (anchor.clone(), st.clone()));
        } else {
            d.remove::<((Rect, usize, usize, String), egui::text_edit::TextEditState)>(cached_ac_id);
            d.remove::<Rect>(cached_ac_rect_id);
        }
    });

    if let (Some((caret_rect, start_b, end_b, prefix)), Some(mut ed_state)) =
        (completion_anchor, editor_state_out)
    {
        let items = build_bb_completions(&prefix, &scene_node_names);
        if !items.is_empty() {
            let visible_count = items.len().min(6);
            let prev_prefix: Option<String> = ui.ctx().data(|d| d.get_temp(ac_prefix_id));
            let mut sel_idx: usize = if prev_prefix.as_deref() == Some(prefix.as_str()) {
                ui.ctx().data(|d| d.get_temp::<usize>(ac_sel_id)).unwrap_or(0)
            } else {
                0
            };
            if sel_idx >= visible_count {
                sel_idx = 0;
            }
            if ac_key_down {
                sel_idx = (sel_idx + 1) % visible_count;
            }
            if ac_key_up {
                sel_idx = if sel_idx == 0 { visible_count - 1 } else { sel_idx - 1 };
            }
            ui.ctx().data_mut(|d| {
                d.insert_temp(ac_sel_id, sel_idx);
                d.insert_temp(ac_prefix_id, prefix.clone());
            });

            if ac_key_esc {
                ui.ctx().data_mut(|d| {
                    d.remove::<Rect>(cached_ac_rect_id);
                });
            } else {
                let screen = ui.ctx().screen_rect();
                let popup_w = (screen.width() - 16.0).clamp(260.0, 348.0);
                let row_h = 24.0_f32;
                let footer_h = 22.0_f32;
                let popup_h = (visible_count as f32 * row_h + footer_h + 12.0).min(200.0);
                let visible_bottom = (screen.bottom() - studio.ime_inset_px).max(screen.top() + 80.0);
                let x = caret_rect.left().clamp(
                    screen.left() + 6.0,
                    (screen.right() - popup_w - 6.0).max(screen.left() + 6.0),
                );
                let y_below = caret_rect.bottom() + 4.0;
                let y = if y_below + popup_h <= visible_bottom - 6.0 {
                    y_below
                } else {
                    (caret_rect.top() - popup_h - 4.0).clamp(
                        screen.top() + 6.0,
                        (visible_bottom - popup_h - 6.0).max(screen.top() + 6.0),
                    )
                };
                let mut chosen: Option<String> = if ac_key_accept {
                    items.get(sel_idx).map(|it| it.insert.clone())
                } else {
                    None
                };
                let ac_resp = Area::new(Id::new("bbe_script_autocomplete"))
                    .order(Order::Foreground)
                    .fixed_pos(pos2(x, y))
                    .show(ui.ctx(), |ui| {
                        Frame::new()
                            .fill(Color32::from_rgb(0x1E, 0x1F, 0x22))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x39, 0x3B, 0x40)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(4))
                            .show(ui, |ui| {
                                let inner_w = popup_w - 8.0;
                                ui.set_width(inner_w);
                                for (idx, item) in items.iter().take(visible_count).enumerate() {
                                    let is_sel = idx == sel_idx;
                                    let (row_rect, row_resp) = ui.allocate_exact_size(
                                        vec2(inner_w, row_h),
                                        egui::Sense::click(),
                                    );
                                    let p = ui.painter();
                                    if is_sel || row_resp.hovered() {
                                        let bg = if is_sel {
                                            Color32::from_rgb(0x2E, 0x43, 0x6E)
                                        } else {
                                            Color32::from_rgb(0x2B, 0x2D, 0x30)
                                        };
                                        p.rect_filled(row_rect, CornerRadius::same(4), bg);
                                        if is_sel {
                                            p.rect_filled(
                                                Rect::from_min_size(row_rect.min, vec2(2.5, row_h)),
                                                CornerRadius::same(2),
                                                item.kind.color(),
                                            );
                                        }
                                    }
                                    let badge_rect = Rect::from_center_size(
                                        pos2(row_rect.left() + 13.0, row_rect.center().y),
                                        vec2(16.0, 16.0),
                                    );
                                    let kc = item.kind.color();
                                    p.rect_filled(
                                        badge_rect,
                                        CornerRadius::same(3),
                                        Color32::from_rgba_unmultiplied(kc.r(), kc.g(), kc.b(), 44),
                                    );
                                    p.text(
                                        badge_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        item.kind.badge(),
                                        FontId::monospace(10.0),
                                        kc,
                                    );
                                    let mut job = egui::text::LayoutJob::default();
                                    job.append(
                                        &item.symbol,
                                        0.0,
                                        egui::TextFormat {
                                            font_id: FontId::monospace(10.5),
                                            color: kc,
                                            ..Default::default()
                                        },
                                    );
                                    if !item.signature.is_empty() {
                                        job.append(
                                            item.signature,
                                            0.0,
                                            egui::TextFormat {
                                                font_id: FontId::monospace(9.5),
                                                color: Color32::from_rgb(0x9A, 0x9E, 0xA6),
                                                ..Default::default()
                                            },
                                        );
                                    }
                                    let galley = ui.fonts(|f| f.layout_job(job));
                                    let text_x = badge_rect.right() + 6.0;
                                    let text_pos = pos2(text_x, row_rect.center().y - galley.size().y * 0.5);
                                    let doc_reserve = 110.0_f32;
                                    let sym_clip = Rect::from_min_max(
                                        pos2(text_x, row_rect.top()),
                                        pos2((row_rect.right() - doc_reserve).max(text_x + 40.0), row_rect.bottom()),
                                    );
                                    p.with_clip_rect(sym_clip).galley(text_pos, galley, Color32::WHITE);

                                    let doc_clip = Rect::from_min_max(
                                        pos2(sym_clip.right() + 4.0, row_rect.top()),
                                        pos2(row_rect.right() - 4.0, row_rect.bottom()),
                                    );
                                    if doc_clip.width() > 24.0 && !item.doc.is_empty() {
                                        p.with_clip_rect(doc_clip).text(
                                            pos2(doc_clip.right(), row_rect.center().y),
                                            egui::Align2::RIGHT_CENTER,
                                            item.doc,
                                            FontId::proportional(9.5),
                                            Color32::from_rgb(0x88, 0x8D, 0x96),
                                        );
                                    }
                                    if row_resp.hovered() && !is_sel {
                                        ui.ctx().data_mut(|d| d.insert_temp(ac_sel_id, idx));
                                    }
                                    if row_resp.clicked() {
                                        chosen = Some(item.insert.clone());
                                    }
                                }
                                if let Some(active) = items.get(sel_idx) {
                                    ui.add_space(2.0);
                                    let (f_rect, _) = ui.allocate_exact_size(vec2(inner_w, footer_h - 4.0), egui::Sense::hover());
                                    let p = ui.painter();
                                    p.rect_filled(f_rect, CornerRadius::same(3), Color32::from_rgb(0x16, 0x17, 0x1A));
                                    p.with_clip_rect(f_rect.shrink2(vec2(4.0, 0.0))).text(
                                        pos2(f_rect.left() + 5.0, f_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        format!("{} [{}] - {}", active.display, active.kind.label(), active.doc),
                                        FontId::proportional(9.5),
                                        Color32::from_rgb(0xB8, 0xBD, 0xC6),
                                    );
                                }
                            });
                    });
                ui.ctx().data_mut(|d| {
                    d.insert_temp(cached_ac_rect_id, ac_resp.response.rect);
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
                            d.remove::<Rect>(cached_ac_rect_id);
                        });
                        script_changed = true;
                    }
                }
            }
        } else {
            ui.ctx().data_mut(|d| {
                d.remove::<Rect>(cached_ac_rect_id);
            });
        }
    }

    studio.script_editor_focused = has_focus;
    if gained_focus {
        studio.push_script_undo();
    }
    if script_changed {
        studio.dirty = true;
    }
    studio.refresh_syntax_check();

    if !studio.syntax_diagnostics.is_empty() {
        ui.add_space(3.0);
        ScrollArea::vertical()
            .id_salt(if is_center_view { "bbe_center_diags_scroll" } else { "bbe_dock_diags_scroll" })
            .max_height(if is_center_view { 54.0 } else { 32.0 })
            .show(ui, |ui| {
                for diag in &studio.syntax_diagnostics {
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
            });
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
            | "start"
            | "update"
            | "touch_drag"
            | "joystick"
            | "click"
            | "move"
            | "set_pos"
            | "rotate"
            | "set_rot"
            | "set_scale"
            | "get_pos_x"
            | "get_pos_y"
            | "get_pos_z"
            | "get_rot_x"
            | "get_rot_y"
            | "get_rot_z"
            | "get_scale_x"
            | "get_scale_y"
            | "get_scale_z"
            | "get_forward_x"
            | "get_forward_y"
            | "get_forward_z"
            | "get_right_x"
            | "get_right_y"
            | "get_right_z"
            | "get_up_x"
            | "get_up_y"
            | "get_up_z"
            | "look_at"
            | "dist_3d"
            | "set_fov"
            | "nav_move_to"
            | "nav_stop"
            | "nav_remaining"
            | "set_active_camera"
            | "set_time"
            | "log"
            | "log_text"
            | "input_x"
            | "input_y"
            | "is_pressed"
            | "get_joystick_x"
            | "get_joystick_y"
            | "is_button_pressed"
            | "is_button_clicked"
            | "set_ui_value"
            | "set_ui_progress"
            | "set_ui_text"
            | "set_ui_color"
            | "set_ui_pos"
            | "set_velocity"
            | "set_angular_velocity"
            | "apply_impulse"
            | "apply_force"
            | "apply_torque"
            | "move_and_slide"
            | "is_on_floor"
            | "is_on_wall"
            | "is_on_ceiling"
            | "get_vel_x"
            | "get_vel_y"
            | "get_vel_z"
            | "raycast_dist"
            | "raycast_node"
            | "spherecast_dist"
            | "emit_particles"
            | "play_sound"
            | "play_sound_3d"
            | "stop_sound"
            | "load_scene"
            | "restart_scene"
            | "set_visible"
            | "set_light_enabled"
            | "set_light_intensity"
            | "set_light_color"
            | "set_light_range"
            | "grab_prop"
            | "update_held_prop"
            | "release_prop"
            | "ai_register"
            | "ai_notify_sound"
            | "ai_set_peek"
            | "ai_get_state"
            | "is_action_down"
            | "is_action_just_pressed"
            | "action_strength"
            | "is_key_down"
            | "is_key_just_pressed"
            | "nav_add_link"
            | "save_var"
            | "load_var"
            | "has_save_var"
            | "delete_save_var"
            | "save_str"
            | "load_str"
            | "tween_pos"
            | "tween_rot"
            | "tween_scale"
            | "stop_tweens"
            | "anim_create"
            | "anim_add_key_pos"
            | "anim_add_key_rot"
            | "anim_add_key_scale"
            | "anim_play_scripted"
            | "spawn_primitive"
            | "clone_node"
            | "destroy_node"
            | "set_parent"
            | "get_child_count"
            | "get_child"
            | "set_material_color"
            | "set_material_pbr"
            | "set_emissive"
            | "set_fog"
            | "set_postfx_param"
            | "set_sky_exposure"
            | "set_gi_enabled"
            | "get_gi_enabled"
            | "set_gi_preset"
            | "set_gi_intensity"
            | "get_gi_intensity"
            | "set_gi_bounce"
            | "get_gi_bounce"
            | "set_gi_multi_bounce"
            | "get_gi_multi_bounce"
            | "set_gi_sky"
            | "get_gi_sky"
            | "set_gi_sun_bounce"
            | "get_gi_sun_bounce"
            | "set_gi_ground"
            | "get_gi_ground"
            | "set_gi_albedo"
            | "get_gi_albedo"
            | "set_gi_ambient"
            | "get_gi_ambient"
            | "set_gi_range"
            | "get_gi_range"
            | "get_mouse_dx"
            | "get_mouse_dy"
            | "to_str"
            | "str_contains"
            | "rand_range"
            | "timer_set"
            | "timer_left"
            | "timer_done"
            | "emit_signal"
            | "has_signal"
            | "get_signal"
            | "camera_shake"
            | "vibrate"
            | "get_dt"
            | "play_anim"
            | "stop_anim"
            | "set_anim_speed"
            | "find_node"
            | "get_parent"
            | "get_self_id"
            | "set_var"
            | "get_var"
            | "elapsed"
            | "sqrt"
            | "abs"
            | "vec3_dot"
            | "list_len"
            | "sin"
            | "cos"
            | "tan"
            | "atan2"
            | "asin"
            | "acos"
            | "floor"
            | "ceil"
            | "round"
            | "min"
            | "max"
            | "clamp"
            | "lerp"
            | "pow"
            | "deg_to_rad"
            | "rad_to_deg"
            | "sign"
            | "rand"
    )
}

fn is_bb_type(ident: &str) -> bool {
    matches!(
        ident,
        "num" | "int" | "i32" | "f64" | "bool" | "flag" | "str" | "text" | "void" | "vec3" | "Vec3" | "none" | "list" | "List"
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum CompletionKind {
    Snippet,
    Function,
    Keyword,
    Type,
    Node,
}

impl CompletionKind {
    fn badge(self) -> &'static str {
        match self {
            Self::Snippet => "S",
            Self::Function => "f",
            Self::Keyword => "K",
            Self::Type => "T",
            Self::Node => "N",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Snippet => "Hook",
            Self::Function => "Function",
            Self::Keyword => "Keyword",
            Self::Type => "Type",
            Self::Node => "Scene Node",
        }
    }

    fn color(self) -> Color32 {
        match self {
            Self::Snippet => COL_BB_FN_DECL,
            Self::Function => COL_BB_CALL,
            Self::Keyword => COL_BB_KEYWORD,
            Self::Type => COL_BB_TYPE,
            Self::Node => COL_BB_STRING,
        }
    }
}

struct CompletionItem {
    kind: CompletionKind,
    symbol: String,
    signature: &'static str,
    doc: &'static str,
    display: String,
    insert: String,
}

fn build_bb_completions(prefix: &str, scene_nodes: &[String]) -> Vec<CompletionItem> {
    let q = prefix.to_ascii_lowercase();
    let mut out: Vec<CompletionItem> = Vec::new();

    const SNIPPETS: &[(&str, &str, &str)] = &[
        ("on start", "on start {\n    \n}", "Runs once when playtest starts"),
        ("on update", "on update(dt: num) {\n    \n}", "Runs every frame with delta time"),
        ("on once", "on once {\n    \n}", "Runs once on node spawn"),
        ("on repeat", "on repeat(dt: num) {\n    \n}", "Runs every frame (alias of update)"),
        ("on touch_drag", "on touch_drag(dx: num, dy: num) {\n    \n}", "Fires on touch drag delta"),
        ("on joystick", "on joystick(jx: num, jy: num) {\n    \n}", "Fires with virtual stick axes"),
        ("on click", "on click {\n    \n}", "Fires when UI button is clicked"),
    ];
    for &(label, ins, doc) in SNIPPETS {
        let hook_part = label.strip_prefix("on ").unwrap_or(label);
        if (label.starts_with(&q) || hook_part.starts_with(&q)) && label != q {
            out.push(CompletionItem {
                kind: CompletionKind::Snippet,
                symbol: label.to_string(),
                signature: "",
                doc,
                display: label.to_string(),
                insert: ins.to_string(),
            });
        }
    }

    const BUILTINS: &[(&str, &str, &str)] = &[
        ("move(id, dx, dy, dz)", "move(", "Translate node by world delta"),
        ("set_pos(id, x, y, z)", "set_pos(", "Set node world position"),
        ("rotate(id, rx, ry, rz)", "rotate(", "Rotate node by Euler degrees"),
        ("set_rot(id, rx, ry, rz)", "set_rot(", "Set node Euler rotation in deg"),
        ("set_scale(id, sx, sy, sz)", "set_scale(", "Set node XYZ scale"),
        ("get_pos_x(id)", "get_pos_x(", "Read node X position"),
        ("get_pos_y(id)", "get_pos_y(", "Read node Y position"),
        ("get_pos_z(id)", "get_pos_z(", "Read node Z position"),
        ("get_rot_x(id)", "get_rot_x(", "Read node X rotation (deg)"),
        ("get_rot_y(id)", "get_rot_y(", "Read node Y rotation (deg)"),
        ("get_rot_z(id)", "get_rot_z(", "Read node Z rotation (deg)"),
        ("get_scale_x(id)", "get_scale_x(", "Read node X scale"),
        ("get_scale_y(id)", "get_scale_y(", "Read node Y scale"),
        ("get_scale_z(id)", "get_scale_z(", "Read node Z scale"),
        ("get_forward_x(id)", "get_forward_x(", "Node forward vector X"),
        ("get_forward_y(id)", "get_forward_y(", "Node forward vector Y"),
        ("get_forward_z(id)", "get_forward_z(", "Node forward vector Z"),
        ("get_right_x(id)", "get_right_x(", "Node right vector X"),
        ("get_right_y(id)", "get_right_y(", "Node right vector Y"),
        ("get_right_z(id)", "get_right_z(", "Node right vector Z"),
        ("get_up_x(id)", "get_up_x(", "Node up vector X"),
        ("get_up_y(id)", "get_up_y(", "Node up vector Y"),
        ("get_up_z(id)", "get_up_z(", "Node up vector Z"),
        ("look_at(id, tx, ty, tz)", "look_at(", "Aim node toward target point"),
        ("dist_3d(x1, y1, z1, x2, y2, z2)", "dist_3d(", "Euclidean distance in 3D"),
        ("set_fov(id, fov_deg)", "set_fov(", "Set Camera3D vertical FOV"),
        ("nav_move_to(id, x, y, z, speed)", "nav_move_to(", "Steer node along baked NavigationRegion3D"),
        ("nav_stop(id)", "nav_stop(", "Stop active navmesh steering for node"),
        ("nav_remaining(id)", "nav_remaining(", "Remaining navmesh path distance in meters"),
        ("set_active_camera(id)", "set_active_camera(", "Switch active playtest camera"),
        ("set_time(hours)", "set_time(", "Set sky time of day (0-24)"),
        ("log(value: num)", "log(", "Print numeric value to console"),
        ("log_text(msg: str)", "log_text(", "Print text string to console"),
        ("input_x()", "input_x()", "Horizontal movement axis (-1..1)"),
        ("input_y()", "input_y()", "Vertical movement axis (-1..1)"),
        ("is_pressed(key: int)", "is_pressed(", "1 if keycode is held, else 0"),
        ("get_joystick_x(id)", "get_joystick_x(", "UI joystick X axis (-1..1)"),
        ("get_joystick_y(id)", "get_joystick_y(", "UI joystick Y axis (-1..1)"),
        ("is_button_pressed(id)", "is_button_pressed(", "1 while UI button is held"),
        ("is_button_clicked(id)", "is_button_clicked(", "1 on UI button click frame"),
        ("set_ui_value(id, val)", "set_ui_value(", "Set UI slider/numeric value"),
        ("set_ui_progress(id, val)", "set_ui_progress(", "Set UI progress bar (0..1)"),
        ("set_ui_text(id, text: str)", "set_ui_text(", "Update UI label or button text"),
        ("set_ui_color(id, r, g, b, a)", "set_ui_color(", "Set UI element RGBA color"),
        ("set_ui_pos(id, x, y)", "set_ui_pos(", "Move UI element position"),
        ("set_velocity(id, vx, vy, vz)", "set_velocity(", "Set linear physics velocity"),
        ("set_angular_velocity(id, wx, wy, wz)", "set_angular_velocity(", "Set angular velocity (rad/s)"),
        ("apply_impulse(id, ix, iy, iz)", "apply_impulse(", "Apply instant linear impulse"),
        ("apply_force(id, fx, fy, fz)", "apply_force(", "Apply continuous physics force"),
        ("apply_torque(id, tx, ty, tz)", "apply_torque(", "Apply rotational torque"),
        ("move_and_slide(id, vx, vy, vz)", "move_and_slide(", "Move CharacterBody3D with slide"),
        ("is_on_floor(id)", "is_on_floor(", "1 if character is grounded"),
        ("is_on_wall(id)", "is_on_wall(", "1 if character touches wall"),
        ("is_on_ceiling(id)", "is_on_ceiling(", "1 if character hits ceiling"),
        ("get_vel_x(id)", "get_vel_x(", "Read body linear velocity X"),
        ("get_vel_y(id)", "get_vel_y(", "Read body linear velocity Y"),
        ("get_vel_z(id)", "get_vel_z(", "Read body linear velocity Z"),
        ("raycast_dist(ox, oy, oz, dx, dy, dz, max_d)", "raycast_dist(", "Hit distance or -1 if miss"),
        ("raycast_node(ox, oy, oz, dx, dy, dz, max_d)", "raycast_node(", "Hit node ID or 0 if miss"),
        ("spherecast_dist(ox, oy, oz, dx, dy, dz, r, max_d)", "spherecast_dist(", "Sphere sweep hit distance"),
        ("emit_particles(id, count)", "emit_particles(", "Burst N particles from emitter"),
        ("play_sound(sound_id: int)", "play_sound(", "Trigger audio clip playback"),
        ("load_scene(scene_id: int)", "load_scene(", "Load scene by index"),
        ("set_visible(id, vis: int)", "set_visible(", "Show (1) or hide (0) node"),
        ("play_anim(id, clip: str, loop: bool)", "play_anim(", "Play skeletal animation clip"),
        ("stop_anim(id)", "stop_anim(", "Stop active animation on node"),
        ("set_anim_speed(id, speed)", "set_anim_speed(", "Set animation playback speed"),
        ("find_node(name: str)", "find_node(", "Find node ID by name"),
        ("get_parent(id)", "get_parent(", "Get parent node ID (0=root)"),
        ("get_self_id()", "get_self_id()", "Current script owner node ID"),
        ("set_var(key: str, val: num)", "set_var(", "Write shared scene variable"),
        ("get_var(key: str)", "get_var(", "Read shared scene variable"),
        ("elapsed()", "elapsed()", "Seconds since playtest started"),
        ("sqrt(x)", "sqrt(", "Square root of x"),
        ("abs(x)", "abs(", "Absolute value of x"),
        ("vec3_dot(a, b)", "vec3_dot(", "Dot product of two vec3s"),
        ("list_len(list)", "list_len(", "Number of items in list"),
        ("sin(x)", "sin(", "Sine of angle in radians"),
        ("cos(x)", "cos(", "Cosine of angle in radians"),
        ("tan(x)", "tan(", "Tangent of angle in radians"),
        ("atan2(y, x)", "atan2(", "Two-argument arctangent (rad)"),
        ("asin(x)", "asin(", "Arcsine in radians"),
        ("acos(x)", "acos(", "Arccosine in radians"),
        ("floor(x)", "floor(", "Round down to integer"),
        ("ceil(x)", "ceil(", "Round up to integer"),
        ("round(x)", "round(", "Round to nearest integer"),
        ("min(a, b)", "min(", "Smaller of two numbers"),
        ("max(a, b)", "max(", "Larger of two numbers"),
        ("clamp(x, lo, hi)", "clamp(", "Clamp x between lo and hi"),
        ("lerp(a, b, t)", "lerp(", "Linear interpolate a to b by t"),
        ("pow(base, exp)", "pow(", "Raise base to exponent"),
        ("deg_to_rad(deg)", "deg_to_rad(", "Convert degrees to radians"),
        ("rad_to_deg(rad)", "rad_to_deg(", "Convert radians to degrees"),
        ("sign(x)", "sign(", "Returns -1, 0, or 1"),
        ("rand()", "rand()", "Random float in [0, 1)"),
        ("set_light_enabled(id, on)", "set_light_enabled(", "Enable (1) or disable (0) a light node"),
        ("set_light_intensity(id, val)", "set_light_intensity(", "Set light intensity (flicker / dimmer)"),
        ("set_light_color(id, r, g, b)", "set_light_color(", "Set light RGB color"),
        ("set_light_range(id, range)", "set_light_range(", "Set point/spot light range"),
        ("restart_scene()", "restart_scene()", "Reload and restart the current scene"),
        ("stop_sound(id)", "stop_sound(", "Stop active audio (0 = stop all)"),
        ("play_sound_3d(id, x, y, z, vol)", "play_sound_3d(", "Play a spatial 3D sound at world XYZ"),
        ("grab_prop(id, cx, cy, cz)", "grab_prop(", "Grab a physics prop within reach"),
        ("update_held_prop(cx, cy, cz, fx, fy, fz)", "update_held_prop(", "Carry held prop in front of camera"),
        ("release_prop(fx, fy, fz, throw)", "release_prop(", "Place (0) or throw (1) held prop"),
        ("ai_register(id, view_r, hear_r)", "ai_register(", "Register node as stalking/peeking AI agent"),
        ("ai_notify_sound(x, y, z, loud)", "ai_notify_sound(", "Alert AI agents to a 3D sound"),
        ("ai_set_peek(id, tx, ty, tz)", "ai_set_peek(", "Put AI agent into Peeking state at target"),
        ("ai_get_state(id)", "ai_get_state(", "Get AI alert level (0=Patrol..3=Chase)"),
        ("is_action_down(name)", "is_action_down(", "1.0 while Input Map action is held"),
        ("is_action_just_pressed(name)", "is_action_just_pressed(", "1.0 on frame Input Map action is pressed"),
        ("action_strength(name)", "action_strength(", "Analog/digital strength (0..1) of Input Map action"),
        ("is_key_down(key)", "is_key_down(", "1.0 while key or gamepad button is held"),
        ("is_key_just_pressed(key)", "is_key_just_pressed(", "1.0 on frame key or gamepad button is pressed"),
        ("nav_add_link(x1,y1,z1,x2,y2,z2,bidir)", "nav_add_link(", "Add off-mesh NavMesh link (stairs/doors/floors)"),
        ("save_var(key, val)", "save_var(", "Persist a number atomically to disk with checksum & backup"),
        ("load_var(key, default)", "load_var(", "Load a saved number from disk (or default if missing)"),
        ("has_save_var(key)", "has_save_var(", "1.0 if a saved number or string key exists on disk"),
        ("delete_save_var(key)", "delete_save_var(", "Delete a saved key from disk"),
        ("save_str(key, text)", "save_str(", "Persist a string atomically to disk with checksum & backup"),
        ("load_str(key, default)", "load_str(", "Load a saved string from disk (or default if missing)"),
        ("tween_pos(id, x, y, z, dur, ease)", "tween_pos(", "Smoothly tween node position (ease 0=linear,1=in,2=out,3=in_out,4=bounce)"),
        ("tween_rot(id, rx, ry, rz, dur, ease)", "tween_rot(", "Smoothly tween node Euler rotation in degrees"),
        ("tween_scale(id, sx, sy, sz, dur, ease)", "tween_scale(", "Smoothly tween node scale"),
        ("stop_tweens(id)", "stop_tweens(", "Cancel all active tweens on a node"),
        ("anim_create(clip)", "anim_create(", "Create or reset a procedural keyframe animation clip"),
        ("anim_add_key_pos(clip, t, x, y, z)", "anim_add_key_pos(", "Add a position keyframe at time t (seconds) to a scripted clip"),
        ("anim_add_key_rot(clip, t, rx, ry, rz)", "anim_add_key_rot(", "Add a rotation keyframe (degrees) at time t to a scripted clip"),
        ("anim_add_key_scale(clip, t, sx, sy, sz)", "anim_add_key_scale(", "Add a scale keyframe at time t to a scripted clip"),
        ("anim_play_scripted(id, clip, loop)", "anim_play_scripted(", "Play a procedural scripted animation clip on a node (loop: 1/0)"),
        ("spawn_primitive(kind, x, y, z, sx, sy, sz)", "spawn_primitive(", "Spawn a runtime primitive (cube/sphere/plane/cylinder/capsule) -> node id"),
        ("clone_node(src_id, x, y, z)", "clone_node(", "Clone an existing scene node at a new position -> new node id"),
        ("destroy_node(id)", "destroy_node(", "Destroy a runtime node and detach its children"),
        ("set_parent(child, parent)", "set_parent(", "Reparent a node at runtime (0 detaches to root)"),
        ("get_child_count(id)", "get_child_count(", "Return number of direct children of a node"),
        ("get_child(id, idx)", "get_child(", "Return child node id at index idx (or -1 if out of bounds)"),
        ("set_material_color(id, r, g, b, a)", "set_material_color(", "Set node PBR albedo color and opacity (0..1)"),
        ("set_material_pbr(id, metallic, roughness)", "set_material_pbr(", "Set node PBR metallic and roughness (0..1)"),
        ("set_emissive(id, r, g, b, strength)", "set_emissive(", "Set node emissive glow color and HDR strength"),
        ("set_fog(enabled, density, r, g, b)", "set_fog(", "Toggle and configure atmospheric distance fog at runtime"),
        ("set_postfx_param(slot, value)", "set_postfx_param(", "Set post-processing parameter slot (0=exp,1=contrast,2=sat,3=vig,4=bloom,5=grain,6=chroma,7=sharp)"),
        ("set_sky_exposure(exposure)", "set_sky_exposure(", "Set sky/environment exposure at runtime"),
        ("set_gi_enabled(enabled)", "set_gi_enabled(", "Enable (1) or disable (0) live Voxel Global Illumination"),
        ("get_gi_enabled()", "get_gi_enabled()", "Read whether Global Illumination is currently enabled (1 or 0)"),
        ("set_gi_preset(preset)", "set_gi_preset(", "Apply GI preset: studio, outdoor, indoor, torchlight, cinematic, performance, off"),
        ("set_gi_intensity(val)", "set_gi_intensity(", "Set Global Illumination intensity (0.0..3.0)"),
        ("get_gi_intensity()", "get_gi_intensity()", "Read current Global Illumination intensity"),
        ("set_gi_bounce(val)", "set_gi_bounce(", "Set Global Illumination bounce strength (0.0..2.0)"),
        ("get_gi_bounce()", "get_gi_bounce()", "Read current Global Illumination bounce strength"),
        ("set_gi_multi_bounce(enabled)", "set_gi_multi_bounce(", "Enable (1) or disable (0) multi-bounce radiosity"),
        ("get_gi_multi_bounce()", "get_gi_multi_bounce()", "Read whether multi-bounce GI is enabled (1 or 0)"),
        ("set_gi_sky(val)", "set_gi_sky(", "Set GI sky ambient strength (0.0..2.5)"),
        ("get_gi_sky()", "get_gi_sky()", "Read current GI sky strength"),
        ("set_gi_sun_bounce(val)", "set_gi_sun_bounce(", "Set GI sun bounce strength (0.0..2.5)"),
        ("get_gi_sun_bounce()", "get_gi_sun_bounce()", "Read current GI sun bounce strength"),
        ("set_gi_ground(val)", "set_gi_ground(", "Set GI ground factor (0.0..1.5)"),
        ("get_gi_ground()", "get_gi_ground()", "Read current GI ground factor"),
        ("set_gi_albedo(val)", "set_gi_albedo(", "Set GI bounce albedo reflectivity (0.0..1.0)"),
        ("get_gi_albedo()", "get_gi_albedo()", "Read current GI bounce albedo"),
        ("set_gi_ambient(val)", "set_gi_ambient(", "Set GI ambient fill (0.0..1.5)"),
        ("get_gi_ambient()", "get_gi_ambient()", "Read current GI ambient fill"),
        ("set_gi_range(meters)", "set_gi_range(", "Set GI voxel volume probe range in meters (6.0..64.0)"),
        ("get_gi_range()", "get_gi_range()", "Read current GI voxel volume probe range"),
        ("get_mouse_dx()", "get_mouse_dx()", "Read mouse look delta X for this frame"),
        ("get_mouse_dy()", "get_mouse_dy()", "Read mouse look delta Y for this frame"),
        ("to_str(val)", "to_str(", "Convert a number to a string"),
        ("str_contains(haystack, needle)", "str_contains(", "1.0 if haystack contains needle substring"),
        ("rand_range(min, max)", "rand_range(", "Random f64 uniformly distributed in [min, max)"),
        ("timer_set(name, dur)", "timer_set(", "Start or reset a named countdown timer (seconds)"),
        ("timer_left(name)", "timer_left(", "Remaining seconds on a named timer (0.0 if expired)"),
        ("timer_done(name)", "timer_done(", "1.0 on the frame a named timer finishes"),
        ("emit_signal(name, val)", "emit_signal(", "Broadcast a named frame signal with a numeric payload"),
        ("has_signal(name)", "has_signal(", "1.0 if a named signal was emitted"),
        ("get_signal(name)", "get_signal(", "Read payload value of a named signal (0.0 if absent)"),
        ("camera_shake(intensity, dur)", "camera_shake(", "Trigger damped procedural camera shake"),
        ("vibrate(ms, amplitude)", "vibrate(", "Trigger Android haptic vibration (duration ms, amplitude 0..1)"),
        ("get_dt()", "get_dt()", "Return current frame delta time in seconds"),
        ("user_data_path()", "user_data_path()", "Return sandboxed game user_data folder path"),
        ("file_write(path, content)", "file_write(", "Write UTF-8 text file inside sandboxed user_data (1=ok, 0=fail)"),
        ("file_append(path, content)", "file_append(", "Append UTF-8 text to a file in user_data (1=ok, 0=fail)"),
        ("file_read(path)", "file_read(", "Read UTF-8 text file from user_data (empty string if missing)"),
        ("file_exists(path)", "file_exists(", "1 if file or folder exists in user_data, else 0"),
        ("file_delete(path)", "file_delete(", "Delete a file or empty folder in user_data (1=ok, 0=fail)"),
        ("dir_create(path)", "dir_create(", "Create directory (and parents) in user_data (1=ok, 0=fail)"),
        ("dir_list(path)", "dir_list(", "Newline-separated sorted entries in a user_data folder"),
        ("node_exists(id)", "node_exists(", "1 if node ID exists in scene, else 0"),
        ("get_node_name(id)", "get_node_name(", "Return scene node display name for node ID"),
        ("find_child(parent_id, name)", "find_child(", "Find direct child node ID by name (-1 if not found)"),
        ("add_tag(node_id, tag)", "add_tag(", "Attach a gameplay tag/group to a node"),
        ("remove_tag(node_id, tag)", "remove_tag(", "Remove a gameplay tag/group from a node"),
        ("has_tag(node_id, tag)", "has_tag(", "1 if node has the given tag, else 0"),
        ("get_tag_count(tag)", "get_tag_count(", "Count how many nodes currently have a tag"),
        ("get_node_by_tag(tag, index)", "get_node_by_tag(", "Get the Nth node ID with a tag (-1 if out of range)"),
        ("has_prop(node_id, key)", "has_prop(", "1 if node has numeric or text property key, else 0"),
        ("get_prop_num(node_id, key)", "get_prop_num(", "Read a custom or engine numeric property on a node"),
        ("set_prop_num(node_id, key, val)", "set_prop_num(", "Set a custom or engine numeric property on a node"),
        ("get_prop_text(node_id, key)", "get_prop_text(", "Read a custom or engine text property on a node"),
        ("set_prop_text(node_id, key, val)", "set_prop_text(", "Set a custom or engine text property on a node"),
        ("call_node(node_id, method)", "call_node(", "Invoke a function on another node's attached .bb script"),
        ("create_node(kind, name)", "create_node(", "Spawn a named node of the given primitive kind"),
        ("connect_signal(signal, handler)", "connect_signal(", "Bind a script function name to a named signal"),
        ("str_split(text, sep)", "str_split(", "Split string by separator into a List<str>"),
        ("str_trim(text)", "str_trim(", "Trim leading and trailing whitespace from string"),
        ("str_replace(text, from, to)", "str_replace(", "Replace all occurrences of from with to"),
        ("str_lower(text)", "str_lower(", "Convert string to lowercase"),
        ("str_upper(text)", "str_upper(", "Convert string to uppercase"),
        ("str_starts_with(text, prefix)", "str_starts_with(", "1 if string starts with prefix, else 0"),
        ("str_ends_with(text, suffix)", "str_ends_with(", "1 if string ends with suffix, else 0"),
        ("str_sub(text, start, len)", "str_sub(", "Extract Unicode-safe substring by character index and length"),
        ("str_index_of(text, needle)", "str_index_of(", "First character index of needle in text (-1 if absent)"),
        ("str_join(list, sep)", "str_join(", "Join a List<str> with separator into one string"),
        ("parse_num(text)", "parse_num(", "Parse string to f64 (0.0 on invalid input)"),
        ("parse_int(text)", "parse_int(", "Parse string to i32 (0 on invalid input)"),
        ("int_to_str(val)", "int_to_str(", "Convert an i32 integer to a string"),
        ("map()", "map()", "Create a new empty key-value map"),
        ("map_len(m)", "map_len(", "Number of entries in a map"),
        ("map_keys(m)", "map_keys(", "Return List<str> of all keys in a map"),
        ("map_remove(m, key)", "map_remove(", "Remove key from map (1 if removed, 0 if missing)"),
        ("map_clear(m)", "map_clear(", "Remove all entries from a map"),
        ("lerp_angle(a_deg, b_deg, t)", "lerp_angle(", "Shortest-arc degree interpolation between two angles"),
        ("move_toward(cur, target, delta)", "move_toward(", "Move cur toward target by at most delta"),
        ("smoothstep(edge0, edge1, x)", "smoothstep(", "Smooth Hermite interpolation in [0, 1]"),
        ("unix_time()", "unix_time()", "Current UTC epoch timestamp in seconds"),
    ];
    for &(sig, ins, doc) in BUILTINS {
        let split_at = sig.find('(').unwrap_or(sig.len());
        let name = &sig[..split_at];
        let params = &sig[split_at..];
        if name.starts_with(&q) && name != q {
            out.push(CompletionItem {
                kind: CompletionKind::Function,
                symbol: name.to_string(),
                signature: params,
                doc,
                display: sig.to_string(),
                insert: ins.to_string(),
            });
        }
    }

    const KEYWORDS: &[(&str, &str)] = &[
        ("on", "Declare event hook block"),
        ("fn", "Declare function"),
        ("act", "Declare action function"),
        ("let", "Bind immutable variable"),
        ("var", "Bind mutable variable"),
        ("bite", "Bind mutable variable (alias)"),
        ("lock", "Bind immutable constant"),
        ("mut", "Mark binding mutable"),
        ("shape", "Declare record/struct type"),
        ("struct", "Declare struct type"),
        ("if", "Conditional branch"),
        ("elif", "Else-if branch"),
        ("else", "Fallback branch"),
        ("while", "Condition-controlled loop"),
        ("for", "Iterator loop"),
        ("in", "Membership / loop range"),
        ("repeat", "Fixed-count loop"),
        ("times", "Repeat loop count keyword"),
        ("break", "Exit the innermost loop immediately"),
        ("continue", "Skip to the next iteration of the innermost loop"),
        ("return", "Return value from function"),
        ("give", "Return value (alias)"),
        ("end", "Close block"),
        ("true", "Boolean true literal"),
        ("false", "Boolean false literal"),
        ("nil", "Empty/null literal"),
        ("none", "Empty/null literal"),
        ("and", "Logical AND operator"),
        ("or", "Logical OR operator"),
        ("not", "Logical NOT operator"),
        ("is", "Equality check"),
        ("isnt", "Inequality check"),
    ];
    for &(kw, doc) in KEYWORDS {
        if kw.starts_with(&q) && kw != q {
            out.push(CompletionItem {
                kind: CompletionKind::Keyword,
                symbol: kw.to_string(),
                signature: "",
                doc,
                display: kw.to_string(),
                insert: kw.to_string(),
            });
        }
    }

    const TYPES: &[(&str, &str)] = &[
        ("num", "64-bit floating-point number"),
        ("int", "Integer number"),
        ("i32", "32-bit signed integer"),
        ("f64", "64-bit floating-point number"),
        ("bool", "Boolean true/false"),
        ("flag", "Boolean flag (alias)"),
        ("str", "UTF-8 text string"),
        ("text", "UTF-8 text string (alias)"),
        ("void", "No return value"),
        ("vec3", "3D vector (x, y, z)"),
        ("Vec3", "3D vector type"),
        ("list", "Dynamic array"),
        ("List", "Dynamic array type"),
    ];
    for &(ty, doc) in TYPES {
        let lower = ty.to_ascii_lowercase();
        if lower.starts_with(&q) && lower != q {
            out.push(CompletionItem {
                kind: CompletionKind::Type,
                symbol: ty.to_string(),
                signature: "",
                doc,
                display: ty.to_string(),
                insert: ty.to_string(),
            });
        }
    }

    for name in scene_nodes {
        let lower = name.to_ascii_lowercase();
        if lower.starts_with(&q) && lower != q {
            out.push(CompletionItem {
                kind: CompletionKind::Node,
                symbol: name.clone(),
                signature: "",
                doc: "Scene node name",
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
