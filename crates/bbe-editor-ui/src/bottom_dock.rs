use crate::model::{NodeKind, SceneDocument};
use crate::studio::{BbeStudioUi, BottomTab, ConsoleLevel, ScriptTab};
use crate::theme::Palette;
use egui::{
    Align, Button, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke,
    TextEdit, TopBottomPanel, vec2,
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
    (
        "on_once",
        "fn on_once() {\n    let init = 1;\n}\n",
    ),
    (
        "on_repeat",
        "fn on_repeat(dt: f32) {\n    let speed = 2.0 * dt;\n}\n",
    ),
    (
        "helper fn",
        "fn clamp_speed(v: f32) -> f32 {\n    if v > 10.0 {\n        return 10.0;\n    }\n    return v;\n}\n",
    ),
];

pub fn render_bottom_dock(studio: &mut BbeStudioUi, ctx: &egui::Context) {
    let syntax_ok = studio.syntax_diagnostics.is_empty();
    let active_script_label = match studio.active_script_tab {
        ScriptTab::Main => "main.bb".to_string(),
        ScriptTab::Node(id) => studio
            .scene
            .node_by_id(id)
            .map(|n| format!("{}.bb", n.name))
            .unwrap_or_else(|| "main.bb".to_string()),
    };

    let panel = if studio.bottom_expanded {
        TopBottomPanel::bottom("bbe_bottom_dock_expanded")
            .resizable(true)
            .default_height(210.0)
            .min_height(110.0)
            .max_height(420.0)
    } else {
        TopBottomPanel::bottom("bbe_bottom_dock_collapsed")
            .resizable(false)
            .exact_height(28.0)
    };
    panel
        .frame(
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .inner_margin(Margin::symmetric(8, 3)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let status_col = if syntax_ok {
                    Palette::SUCCESS
                } else {
                    Palette::DANGER
                };
                let status_txt = if syntax_ok {
                    format!("{active_script_label} • Syntax OK")
                } else {
                    format!(
                        "{active_script_label} • {} Error(s)",
                        studio.syntax_diagnostics.len()
                    )
                };
                if ui
                    .add(
                        Button::new(RichText::new(status_txt).size(11.0).color(status_col))
                            .frame(false),
                    )
                    .clicked()
                {
                    studio.bottom_expanded = true;
                    studio.bottom_tab = BottomTab::Script;
                    ctx.request_repaint();
                }

                ui.separator();

                for (tab, label) in [
                    (BottomTab::Output, "Output"),
                    (BottomTab::Assets, "Assets"),
                    (BottomTab::Script, "Script"),
                ] {
                    let active = studio.bottom_expanded && studio.bottom_tab == tab;
                    let resp = ui.add(
                        Button::new(
                            RichText::new(label)
                                .size(11.0)
                                .strong()
                                .color(if active {
                                    Palette::TEXT_PRIMARY
                                } else {
                                    Palette::TEXT_MUTED
                                }),
                        )
                        .fill(if active {
                            Palette::ACCENT_SOFT
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if active {
                            Stroke::new(1.0_f32, Palette::ACCENT)
                        } else {
                            Stroke::NONE
                        })
                        .min_size(vec2(56.0, 22.0)),
                    );
                    if resp.clicked() {
                        if studio.bottom_expanded && studio.bottom_tab == tab {
                            studio.bottom_expanded = false;
                        } else {
                            studio.bottom_expanded = true;
                            studio.bottom_tab = tab;
                        }
                        ctx.request_repaint();
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let toggle_label = if studio.bottom_expanded { "▼" } else { "▲" };
                    if ui
                        .add_sized(vec2(24.0, 22.0), Button::new(RichText::new(toggle_label).size(10.5)))
                        .clicked()
                    {
                        studio.bottom_expanded = !studio.bottom_expanded;
                        ctx.request_repaint();
                    }
                    ui.label(
                        RichText::new(format!("{} logs", studio.console_logs.len()))
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    );
                });
            });

            if !studio.bottom_expanded {
                return;
            }

            ui.add_space(4.0);
            match studio.bottom_tab {
                BottomTab::Output => render_output_tab(studio, ui),
                BottomTab::Assets => render_assets_tab(studio, ui),
                BottomTab::Script => render_script_tab(studio, ui),
            }
        });
}

fn render_output_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Output Console")
                .size(11.5)
                .strong()
                .color(Palette::AMBER),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("Clear").clicked() {
                studio.console_logs.clear();
            }
        });
    });
    ScrollArea::vertical()
        .id_salt("bbe_console_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if studio.console_logs.is_empty() {
                ui.label(
                    RichText::new("No console messages yet.")
                        .size(11.0)
                        .color(Palette::TEXT_MUTED),
                );
            }
            for entry in &studio.console_logs {
                let col = match entry.level {
                    ConsoleLevel::Info => Palette::TEXT_PRIMARY,
                    ConsoleLevel::Warn => Palette::AMBER,
                    ConsoleLevel::Error => Palette::DANGER,
                };
                let tag = match entry.level {
                    ConsoleLevel::Info => "[INFO]",
                    ConsoleLevel::Warn => "[WARN]",
                    ConsoleLevel::Error => "[ERR]",
                };
                ui.label(
                    RichText::new(format!("{tag} {}", entry.message))
                        .size(11.0)
                        .monospace()
                        .color(col),
                );
            }
        });
}

fn render_assets_tab(studio: &mut BbeStudioUi, ui: &mut egui::Ui) {
    ScrollArea::vertical()
        .id_salt("bbe_assets_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(
                RichText::new("Materials (apply to selected 3D mesh)")
                    .size(11.0)
                    .strong()
                    .color(Palette::AMBER),
            );
            ui.horizontal_wrapped(|ui| {
                for (name, rgb, metallic, roughness) in MATERIAL_PRESETS {
                    let swatch = Color32::from_rgb(
                        (rgb[0] * 255.0) as u8,
                        (rgb[1] * 255.0) as u8,
                        (rgb[2] * 255.0) as u8,
                    );
                    if ui
                        .add(
                            Button::new(RichText::new(*name).size(11.0))
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, swatch))
                                .min_size(vec2(0.0, 24.0)),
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

            ui.add_space(6.0);
            ui.label(
                RichText::new("Starter Scene Templates")
                    .size(11.0)
                    .strong()
                    .color(Palette::AMBER),
            );
            ui.horizontal_wrapped(|ui| {
                for (key, label) in [
                    ("empty_3d", "Empty 3D"),
                    ("3d_physics", "3D Physics"),
                    ("2d_platformer", "2D Platformer"),
                    ("day_night", "Day / Night"),
                ] {
                    if ui
                        .add(Button::new(label).min_size(vec2(0.0, 24.0)))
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

            ui.add_space(6.0);
            ui.label(
                RichText::new("Project Prefabs")
                    .size(11.0)
                    .strong()
                    .color(Palette::AMBER),
            );
            let prefabs = studio
                .active_project
                .as_deref()
                .map(|p| studio.storage.list_prefabs(p))
                .unwrap_or_default();
            if prefabs.is_empty() {
                ui.label(
                    RichText::new("No saved prefabs yet. Select a node and click 'Save Prefab' in Properties.")
                        .size(11.0)
                        .color(Palette::TEXT_MUTED),
                );
            } else {
                let mut spawn_prefab: Option<String> = None;
                let mut delete_prefab: Option<String> = None;
                ui.horizontal_wrapped(|ui| {
                    for pf in &prefabs {
                        Frame::new()
                            .fill(Palette::BG_DEEP)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::symmetric(6, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(Button::new(RichText::new(pf).size(11.0)).frame(false))
                                        .clicked()
                                    {
                                        spawn_prefab = Some(pf.clone());
                                    }
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("×").size(10.5).color(Palette::DANGER),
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
                                let new_id = studio.scene.insert_prefab(node, studio.selected_node_id);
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
        let is_main = matches!(studio.active_script_tab, ScriptTab::Main);
        if ui
            .selectable_label(is_main, RichText::new("main.bb").monospace().size(11.0))
            .clicked()
        {
            studio.active_script_tab = ScriptTab::Main;
        }
        if let Some(sel_id) = studio.selected_node_id {
            if let Some(node) = studio.scene.node_by_id(sel_id) {
                if !matches!(node.kind, NodeKind::Environment | NodeKind::ScreenGui) {
                    let is_node_tab = matches!(studio.active_script_tab, ScriptTab::Node(id) if id == sel_id);
                    if ui
                        .selectable_label(
                            is_node_tab,
                            RichText::new(format!("{}.bb", node.name)).monospace().size(11.0),
                        )
                        .clicked()
                    {
                        studio.active_script_tab = ScriptTab::Node(sel_id);
                    }
                }
            }
        }

        ui.separator();
        for (label, snippet) in SCRIPT_SNIPPETS {
            if ui
                .add(Button::new(RichText::new(format!("+ {label}")).size(10.5)).min_size(vec2(0.0, 22.0)))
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

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new("Quick Ref: fn on_once() | fn on_repeat(dt: f32) | let x = 1;")
                    .size(10.0)
                    .color(Palette::TEXT_MUTED),
            );
        });
    });

    ui.add_space(3.0);

    let line_count = studio.active_script_str().lines().count().max(1);
    let mut line_nums = String::new();
    for i in 1..=line_count {
        line_nums.push_str(&format!("{i:>3}\n"));
    }

    let mut script_changed = false;
    let diag_reserve = if studio.syntax_diagnostics.is_empty() {
        0.0
    } else {
        36.0
    };
    ScrollArea::vertical()
        .id_salt("bbe_script_editor_scroll")
        .auto_shrink([false, false])
        .max_height((ui.available_height() - diag_reserve).max(60.0))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&line_nums)
                            .monospace()
                            .size(11.5)
                            .color(Palette::TEXT_MUTED),
                    )
                    .selectable(false),
                );
                let buf = studio.active_script_mut();
                let resp = ui.add(
                    TextEdit::multiline(buf)
                        .code_editor()
                        .desired_rows(7)
                        .desired_width(f32::INFINITY),
                );
                script_changed = resp.changed();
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
                    .size(10.5)
                    .monospace()
                    .color(Palette::DANGER),
            );
        }
    }
}
