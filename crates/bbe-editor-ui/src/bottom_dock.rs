use crate::icons;
use crate::model::{NodeKind, SceneDocument};
use crate::studio::{BbeStudioUi, BottomTab, ConsoleLevel, ScriptTab};
use crate::theme::Palette;
use egui::{
    Align, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Stroke, TextEdit, UiBuilder, vec2,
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
    ("on once", "on once {\n    let init = 1\n}\n"),
    ("on repeat", "on repeat(dt: num) {\n    let speed = 2.0 * dt\n}\n"),
    (
        "helper fn",
        "fn clamp_speed(v: num) -> num {\n    if v > 10.0 {\n        return 10.0\n    }\n    return v\n}\n",
    ),
];

pub fn render_bottom_dock_card(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    let syntax_ok = studio.syntax_diagnostics.is_empty();
    let active_script_label = match studio.active_script_tab {
        ScriptTab::Main => "main.bb".to_string(),
        ScriptTab::Node(id) => studio
            .scene
            .node_by_id(id)
            .map(|n| format!("{}.bb", n.name))
            .unwrap_or_else(|| "main.bb".to_string()),
    };

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_size(vec2((rect.width() - 16.0).max(40.0), (rect.height() - 16.0).max(40.0)));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (tab, icon, label) in [
                        (BottomTab::Script, icons::FILE_CODE_2, active_script_label.as_str()),
                        (BottomTab::Output, icons::TERMINAL, "Output"),
                        (BottomTab::Assets, icons::PACKAGE, "Assets"),
                        (BottomTab::Icons, icons::SHAPES, "Icons (620+)"),
                    ] {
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
                        if ui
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
                            studio.bottom_expanded = false;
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
                    BottomTab::Assets => render_assets_tab(studio, ui),
                    BottomTab::Script => render_script_tab(studio, ui),
                    BottomTab::Icons => render_icons_tab(studio, ui),
                }
            });
    });
}

fn render_output_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{}  Output Console", icons::TERMINAL))
                .size(10.5)
                .strong()
                .color(Palette::TEXT_SECONDARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
    });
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
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if studio.console_logs.is_empty() {
                        ui.label(
                            RichText::new("No console messages yet.")
                                .size(10.0)
                                .color(Palette::TEXT_MUTED),
                        );
                    }
                    for entry in &studio.console_logs {
                        let col = match entry.level {
                            ConsoleLevel::Info => Palette::TEXT_SECONDARY,
                            ConsoleLevel::Warn => Palette::WARNING,
                            ConsoleLevel::Error => Palette::DANGER,
                        };
                        let tag = match entry.level {
                            ConsoleLevel::Info => "[INFO]",
                            ConsoleLevel::Warn => "[WARN]",
                            ConsoleLevel::Error => "[ERR]",
                        };
                        ui.label(
                            RichText::new(format!("{tag} {}", entry.message))
                                .font(FontId::monospace(10.0))
                                .color(col),
                        );
                    }
                });
        });
}

fn render_assets_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    ScrollArea::vertical()
        .id_salt("bbe_assets_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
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
                            Button::new(RichText::new(*name).size(10.0).color(Palette::TEXT_PRIMARY))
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
                                studio.log_info(format!("Applied material '{name}'"));
                            } else {
                                studio.log_info("Select a 3D mesh node to apply a material preset.");
                            }
                        }
                    }
                }
            });

            ui.add_space(5.0);
            ui.label(
                RichText::new("Starter Scene Templates")
                    .size(10.0)
                    .strong()
                    .color(Palette::TEXT_MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (key, icon, label) in [
                    ("empty_3d", icons::BOX, "Empty 3D"),
                    ("3d_action", icons::GAMEPAD_2, "3D Action"),
                    ("3d_physics", icons::BOXES, "3D Physics"),
                    ("2d_platformer", icons::LAYERS, "2D Platformer"),
                    ("ui_dashboard", icons::LAYOUT_DASHBOARD, "UI Dashboard"),
                    ("day_night", icons::CLOUD_SUN, "Day / Night"),
                ] {
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("{icon} {label}"))
                                    .size(10.0)
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(vec2(0.0, 21.0)),
                        )
                        .clicked()
                    {
                        studio.push_undo();
                        let name = studio.active_scene_name.clone();
                        studio.scene = SceneDocument::from_template(&name, key);
                        studio.sync_ui_overlay_default();
                        studio.selected_node_id = studio.scene.environment_id();
                        studio.active_script_tab = ScriptTab::Main;
                        studio.refresh_syntax_check();
                        studio.dirty = true;
                        studio.log_info(format!("Loaded template '{label}'"));
                    }
                }
            });

            ui.add_space(5.0);
            let prefabs = studio
                .active_project
                .as_deref()
                .map(|p| studio.storage.list_prefabs(p))
                .unwrap_or_default();
            if !prefabs.is_empty() {
                ui.label(
                    RichText::new("Project Prefabs")
                        .size(10.0)
                        .strong()
                        .color(Palette::TEXT_MUTED),
                );
                let mut spawn_prefab: Option<String> = None;
                let mut delete_prefab: Option<String> = None;
                ui.horizontal_wrapped(|ui| {
                    for pf in &prefabs {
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
                if let Some(pf) = spawn_prefab {
                    if let Some(proj) = studio.active_project.clone() {
                        match studio.storage.load_prefab(&proj, &pf) {
                            Ok(node) => {
                                studio.push_undo();
                                let new_id =
                                    studio.scene.insert_prefab(node, studio.selected_node_id);
                                studio.selected_node_id = Some(new_id);
                                studio.sync_ui_overlay_default();
                                studio.dirty = true;
                                studio.log_info(format!("Spawned prefab '{pf}'"));
                            }
                            Err(e) => studio.log_error(format!("Prefab load failed: {e}")),
                        }
                    }
                }
                if let Some(pf) = delete_prefab {
                    if let Some(proj) = studio.active_project.clone() {
                        let _ = studio.storage.delete_prefab(&proj, &pf);
                        studio.log_info(format!("Deleted prefab '{pf}'"));
                    }
                }
            }
        });
}

fn render_script_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let is_main = matches!(studio.active_script_tab, ScriptTab::Main);
        if ui
            .add(
                Button::new(
                    RichText::new("main.bb")
                        .monospace()
                        .size(9.5)
                        .color(if is_main {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        }),
                )
                .fill(if is_main {
                    Palette::BG_SURFACE
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .min_size(vec2(0.0, 18.0)),
            )
            .clicked()
        {
            studio.active_script_tab = ScriptTab::Main;
        }
        if let Some(sel_id) = studio.selected_node_id {
            if let Some(node) = studio.scene.node_by_id(sel_id) {
                if !matches!(node.kind, NodeKind::Environment | NodeKind::ScreenGui) {
                    let is_node_tab =
                        matches!(studio.active_script_tab, ScriptTab::Node(id) if id == sel_id);
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("{}.bb", node.name))
                                    .monospace()
                                    .size(9.5)
                                    .color(if is_node_tab {
                                        Palette::TEXT_PRIMARY
                                    } else {
                                        Palette::TEXT_MUTED
                                    }),
                            )
                            .fill(if is_node_tab {
                                Palette::BG_SURFACE
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(vec2(0.0, 18.0)),
                        )
                        .clicked()
                    {
                        studio.active_script_tab = ScriptTab::Node(sel_id);
                    }
                }
            }
        }
        for (label, snippet) in SCRIPT_SNIPPETS {
            if ui
                .add(
                    Button::new(
                        RichText::new(format!("{} {label}", icons::PLUS))
                            .size(9.5)
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(0.0, 18.0)),
                )
                .clicked()
            {
                let target = studio.active_script_mut();
                if !target.ends_with('\n') && !target.is_empty() {
                    target.push('\n');
                }
                target.push_str(snippet);
                studio.dirty = true;
            }
        }
    });

    ui.add_space(3.0);

    let line_count = studio.active_script_str().lines().count().max(1);
    let mut line_nums = String::new();
    for i in 1..=line_count {
        line_nums.push_str(&format!("{i:>2}\n"));
    }

    let mut script_changed = false;
    let diag_reserve = if studio.syntax_diagnostics.is_empty() {
        0.0
    } else {
        26.0
    };
    Frame::new()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("bbe_script_editor_scroll")
                .auto_shrink([false, false])
                .max_height((ui.available_height() - diag_reserve).max(46.0))
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&line_nums)
                                    .font(FontId::monospace(10.0))
                                    .color(Palette::TEXT_MUTED),
                            )
                            .selectable(false),
                        );
                        let buf = studio.active_script_mut();
                        let resp = ui.add(
                            TextEdit::multiline(buf)
                                .frame(false)
                                .code_editor()
                                .font(FontId::monospace(10.0))
                                .desired_rows(4)
                                .desired_width(f32::INFINITY),
                        );
                        script_changed = resp.changed();
                    });
                });
        });

    if script_changed {
        studio.dirty = true;
    }
    studio.refresh_syntax_check();

    if !studio.syntax_diagnostics.is_empty() {
        ui.add_space(2.0);
        for diag in studio.syntax_diagnostics.iter().take(2) {
            ui.label(
                RichText::new(diag)
                    .font(FontId::monospace(9.5))
                    .color(Palette::DANGER),
            );
        }
    }
}

fn render_icons_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    let query = studio.icon_search.trim().to_ascii_lowercase();
    let matched: Vec<(&'static str, &'static str)> = icons::ALL_ICONS
        .iter()
        .copied()
        .filter(|(name, _)| query.is_empty() || name.contains(&query))
        .collect();

    ui.horizontal(|ui| {
        Frame::new()
            .fill(Palette::BG_INPUT)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(icons::SEARCH)
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    );
                    ui.add(
                        TextEdit::singleline(&mut studio.icon_search)
                            .frame(false)
                            .font(FontId::proportional(10.0))
                            .hint_text("Search 620+ icons...")
                            .desired_width(150.0),
                    );
                    if !studio.icon_search.is_empty()
                        && ui
                            .add(
                                Button::new(
                                    RichText::new(icons::X)
                                        .size(10.0)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .frame(false),
                            )
                            .clicked()
                    {
                        studio.icon_search.clear();
                    }
                });
            });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{} / {} icons", matched.len(), icons::ICON_COUNT))
                    .size(9.5)
                    .color(Palette::TEXT_MUTED),
            );
        });
    });

    ui.add_space(4.0);
    let mut clicked_icon: Option<&'static str> = None;
    ScrollArea::vertical()
        .id_salt("bbe_icons_grid_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let cell_w = 78.0;
            let cols = ((ui.available_width() / cell_w).floor() as usize).max(3);
            for chunk in matched.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for &(name, glyph) in chunk {
                        let btn = ui
                            .add_sized(
                                vec2(cell_w - 4.0, 38.0),
                                Button::new(
                                    RichText::new(format!("{glyph}\n{name}"))
                                        .size(9.5)
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(5)),
                            )
                            .on_hover_text(format!(
                                "icons::{}",
                                name.to_ascii_uppercase().replace('-', "_")
                            ));
                        if btn.clicked() {
                            clicked_icon = Some(name);
                        }
                    }
                });
            }
        });
    if let Some(name) = clicked_icon {
        studio.log_info(format!("Selected icon '{name}'"));
    }
}
