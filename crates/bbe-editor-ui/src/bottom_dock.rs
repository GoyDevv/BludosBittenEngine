use crate::icons;
use crate::model::NodeKind;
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

pub fn render_center_script_editor(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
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
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_size(vec2(
                    (rect.width() - 20.0).max(40.0),
                    (rect.height() - 20.0).max(40.0),
                ));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(format!("{}  {active_script_label}", icons::FILE_CODE_2))
                            .size(11.5)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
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
                ui.add_space(5.0);
                render_script_tab(studio, ui, true);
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
                    for (tab, icon, label) in [
                        (BottomTab::Output, icons::TERMINAL, "Output"),
                        (BottomTab::Assets, icons::PACKAGE, "Scenes & Assets"),
                        (BottomTab::Script, icons::FILE_CODE_2, active_script_label.as_str()),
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
            let line = format!("[SCRIPT ERR] {diag}");
            if q.is_empty() || line.to_ascii_lowercase().contains(&q) {
                visible_lines.push((Palette::DANGER, line));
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
    let mut script_tabs: Vec<(ScriptTab, String)> = vec![(ScriptTab::Main, "main.bb".to_string())];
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
                if !matches!(node.kind, NodeKind::Environment | NodeKind::ScreenGui) {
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
                        let buf = studio.active_script_mut();
                        let resp = ui.add(
                            TextEdit::multiline(buf)
                                .frame(false)
                                .code_editor()
                                .font(FontId::monospace(font_size))
                                .desired_rows(min_rows)
                                .desired_width(f32::INFINITY),
                        );
                        gained_focus = resp.gained_focus();
                        script_changed = resp.changed();
                        has_focus = resp.has_focus();
                    });
                });
        });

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
            ui.label(
                RichText::new(diag)
                    .font(FontId::monospace(9.5))
                    .color(Palette::DANGER),
            );
        }
    }
}
