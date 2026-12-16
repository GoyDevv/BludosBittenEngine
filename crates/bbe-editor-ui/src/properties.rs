use crate::model::{NodeKind, PostProcessSettings, UiAnchor};
use crate::studio::{BbeStudioUi, BottomTab, ScriptTab};
use crate::theme::Palette;
use egui::{
    Align, Button, ComboBox, CornerRadius, DragValue, Frame, Grid, Layout, Margin, RichText,
    ScrollArea, SidePanel, Stroke, vec2,
};

#[derive(Copy, Clone, Default)]
struct EditTrack {
    changed: bool,
    record_undo: bool,
}

impl EditTrack {
    fn merge(&mut self, other: Self) {
        self.changed |= other.changed;
        self.record_undo |= other.record_undo;
    }

    fn discrete(&mut self, resp: egui::Response) -> bool {
        if resp.changed() {
            self.changed = true;
            self.record_undo = true;
            true
        } else {
            false
        }
    }

    fn drag(&mut self, resp: egui::Response) -> bool {
        if resp.drag_started() {
            self.record_undo = true;
        }
        if resp.changed() {
            self.changed = true;
            if !resp.dragged() {
                self.record_undo = true;
            }
            true
        } else {
            false
        }
    }

    fn mark_discrete(&mut self) {
        self.changed = true;
        self.record_undo = true;
    }
}

pub fn render_properties_panel(studio: &mut BbeStudioUi, ctx: &egui::Context) {
    if studio.properties_minimized {
        SidePanel::right("bbe_properties_rail")
            .resizable(false)
            .exact_width(32.0)
            .frame(
                Frame::new()
                    .fill(Palette::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(Margin::symmetric(3, 6)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let expand_btn = ui
                        .add_sized(
                            vec2(24.0, 26.0),
                            Button::new(RichText::new("◀").size(12.0).color(Palette::TEXT_PRIMARY)),
                        )
                        .on_hover_text("Expand Properties");
                    if expand_btn.clicked() {
                        studio.properties_minimized = false;
                        ctx.request_repaint();
                    }
                    ui.add_space(6.0);
                    let prop_btn = ui
                        .add_sized(
                            vec2(24.0, 24.0),
                            Button::new(RichText::new("⚙").size(11.5).color(Palette::AMBER))
                                .fill(Palette::BG_SURFACE),
                        )
                        .on_hover_text("Open Properties");
                    if prop_btn.clicked() {
                        studio.properties_minimized = false;
                        ctx.request_repaint();
                    }
                });
            });
        return;
    }

    SidePanel::right("bbe_properties_dock")
        .resizable(true)
        .default_width(276.0)
        .width_range(220.0..=420.0)
        .frame(
            Frame::new()
                .fill(Palette::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .inner_margin(Margin::same(6)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let header = ui.add(
                    Button::new(
                        RichText::new("Properties")
                            .size(12.5)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .frame(false),
                );
                if header.clicked() {
                    studio.properties_minimized = true;
                    ctx.request_repaint();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_sized(
                            vec2(24.0, 24.0),
                            Button::new(RichText::new("▶").size(11.0)),
                        )
                        .on_hover_text("Minimize Properties")
                        .clicked()
                    {
                        studio.properties_minimized = true;
                        ctx.request_repaint();
                    }
                });
            });
            ui.add_space(4.0);

            let Some(sel_id) = studio.selected_node_id else {
                ui.label(
                    RichText::new("Select a node in Explorer to inspect its properties.")
                        .size(11.5)
                        .color(Palette::TEXT_MUTED),
                );
                return;
            };

            let Some(kind) = studio.scene.node_by_id(sel_id).map(|n| n.kind) else {
                ui.label(
                    RichText::new("Selected node no longer exists.")
                        .size(11.5)
                        .color(Palette::TEXT_MUTED),
                );
                return;
            };

            let has_input = ctx.input(|i| {
                i.pointer.any_pressed()
                    || i.pointer.any_released()
                    || i.pointer.any_down()
                    || !i.events.is_empty()
            });
            let pre_edit_snapshot = if has_input {
                Some(studio.scene.clone())
            } else {
                None
            };

            let mut track = EditTrack::default();
            let mut open_script = false;
            let mut open_save_prefab = false;
            let mut trigger_burst = false;
            let mut quick_add_ui: Option<NodeKind> = None;

            ScrollArea::vertical()
                .id_salt("bbe_properties_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                        section_header(ui, "Identity");
                        Grid::new("prop_identity")
                            .num_columns(2)
                            .spacing([8.0, 4.0])
                            .show(ui, |ui| {
                                prop_label(ui, "Name");
                                track.discrete(ui.text_edit_singleline(&mut node.name));
                                ui.end_row();

                                prop_label(ui, "Type");
                                ui.label(
                                    RichText::new(node.kind.display_name())
                                        .size(11.5)
                                        .strong()
                                        .color(Palette::ACCENT),
                                );
                                ui.end_row();

                                prop_label(ui, "Visible");
                                track.discrete(ui.checkbox(&mut node.visible, ""));
                                ui.end_row();
                            });

                        if !matches!(node.kind, NodeKind::Environment | NodeKind::ScreenGui) {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(Button::new("Edit Script").min_size(vec2(84.0, 24.0)))
                                    .clicked()
                                {
                                    open_script = true;
                                }
                                if ui
                                    .add(Button::new("Save Prefab").min_size(vec2(84.0, 24.0)))
                                    .clicked()
                                {
                                    open_save_prefab = true;
                                }
                            });
                        }
                    }

                    ui.add_space(6.0);

                    match kind {
                        NodeKind::Environment => {
                            track.merge(render_environment_properties(studio, ui));
                        }
                        NodeKind::ScreenGui => {
                            section_header(ui, "ScreenGUI Quick Add");
                            ui.horizontal_wrapped(|ui| {
                                for ui_kind in [
                                    NodeKind::UiPanel,
                                    NodeKind::UiLabel,
                                    NodeKind::UiButton,
                                    NodeKind::UiProgressBar,
                                    NodeKind::UiJoystick,
                                ] {
                                    if ui
                                        .add(
                                            Button::new(format!("+ {}", ui_kind.display_name()))
                                                .min_size(vec2(0.0, 24.0)),
                                        )
                                        .clicked()
                                    {
                                        quick_add_ui = Some(ui_kind);
                                    }
                                }
                            });
                        }
                        k if k.is_ui() => {
                            if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                section_header(ui, "UI Layout & Control");
                                Grid::new("prop_ui_grid")
                                    .num_columns(2)
                                    .spacing([8.0, 4.0])
                                    .show(ui, |ui| {
                                        prop_label(ui, "Anchor");
                                        let mut chosen_anchor = node.ui.anchor;
                                        ComboBox::from_id_salt("ui_anchor_combo")
                                            .selected_text(chosen_anchor.label())
                                            .show_ui(ui, |ui| {
                                                for a in UiAnchor::ALL {
                                                    if ui
                                                        .selectable_value(
                                                            &mut chosen_anchor,
                                                            a,
                                                            a.label(),
                                                        )
                                                        .clicked()
                                                    {
                                                        node.ui.snap_to_anchor(a);
                                                        track.mark_discrete();
                                                    }
                                                }
                                            });
                                        ui.end_row();

                                        prop_label(ui, "Pos X %");
                                        let max_x = (100.0 - node.ui.width_pct).max(0.0);
                                        if track.drag(ui.add(
                                            DragValue::new(&mut node.ui.offset_x_pct)
                                                .speed(0.5)
                                                .range(0.0..=max_x)
                                                .suffix("%"),
                                        )) {
                                            node.ui.clamp_to_viewport();
                                        }
                                        ui.end_row();

                                        prop_label(ui, "Pos Y %");
                                        let max_y = (100.0 - node.ui.height_pct).max(0.0);
                                        if track.drag(ui.add(
                                            DragValue::new(&mut node.ui.offset_y_pct)
                                                .speed(0.5)
                                                .range(0.0..=max_y)
                                                .suffix("%"),
                                        )) {
                                            node.ui.clamp_to_viewport();
                                        }
                                        ui.end_row();

                                        prop_label(ui, "Width %");
                                        if track.drag(ui.add(
                                            DragValue::new(&mut node.ui.width_pct)
                                                .speed(0.5)
                                                .range(4.0..=100.0)
                                                .suffix("%"),
                                        )) {
                                            node.ui.clamp_to_viewport();
                                        }
                                        ui.end_row();

                                        prop_label(ui, "Height %");
                                        if track.drag(ui.add(
                                            DragValue::new(&mut node.ui.height_pct)
                                                .speed(0.5)
                                                .range(3.0..=100.0)
                                                .suffix("%"),
                                        )) {
                                            node.ui.clamp_to_viewport();
                                        }
                                        ui.end_row();

                                        prop_label(ui, "Text");
                                        track.discrete(ui.text_edit_singleline(&mut node.ui.text));
                                        ui.end_row();

                                        if k == NodeKind::UiProgressBar {
                                            prop_label(ui, "Value");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.ui.value)
                                                    .speed(0.02)
                                                    .range(0.0..=1.0),
                                            ));
                                            ui.end_row();
                                        }

                                        if matches!(k, NodeKind::UiButton | NodeKind::UiJoystick) {
                                            prop_label(ui, "Action ID");
                                            track.discrete(
                                                ui.text_edit_singleline(&mut node.ui.action_id),
                                            );
                                            ui.end_row();
                                        }

                                        prop_label(ui, "Color");
                                        track.discrete(
                                            ui.color_edit_button_rgba_unmultiplied(
                                                &mut node.ui.color,
                                            ),
                                        );
                                        ui.end_row();
                                    });
                            }
                        }
                        NodeKind::Sprite2D | NodeKind::Camera2D => {
                            if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                section_header(ui, "2D Transform");
                                Grid::new("prop_2d_grid")
                                    .num_columns(2)
                                    .spacing([8.0, 4.0])
                                    .show(ui, |ui| {
                                        prop_label(ui, "Position");
                                        ui.horizontal(|ui| {
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.node_2d.position[0])
                                                    .prefix("X ")
                                                    .speed(1.0),
                                            ));
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.node_2d.position[1])
                                                    .prefix("Y ")
                                                    .speed(1.0),
                                            ));
                                        });
                                        ui.end_row();

                                        prop_label(ui, "Rotation");
                                        track.drag(ui.add(
                                            DragValue::new(&mut node.node_2d.rotation_deg)
                                                .speed(1.0)
                                                .suffix("°"),
                                        ));
                                        ui.end_row();

                                        if kind == NodeKind::Sprite2D {
                                            prop_label(ui, "Size");
                                            ui.horizontal(|ui| {
                                                track.drag(ui.add(
                                                    DragValue::new(&mut node.node_2d.size[0])
                                                        .prefix("W ")
                                                        .range(4.0..=1024.0),
                                                ));
                                                track.drag(ui.add(
                                                    DragValue::new(&mut node.node_2d.size[1])
                                                        .prefix("H ")
                                                        .range(4.0..=1024.0),
                                                ));
                                            });
                                            ui.end_row();

                                            prop_label(ui, "Color");
                                            track.discrete(
                                                ui.color_edit_button_rgba_unmultiplied(
                                                    &mut node.node_2d.color,
                                                ),
                                            );
                                            ui.end_row();

                                            prop_label(ui, "Z-Index");
                                            track.drag(
                                                ui.add(DragValue::new(&mut node.node_2d.z_index)),
                                            );
                                            ui.end_row();
                                        } else {
                                            prop_label(ui, "Zoom");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.node_2d.camera_zoom)
                                                    .speed(0.05)
                                                    .range(0.25..=4.0),
                                            ));
                                            ui.end_row();
                                        }
                                    });

                                if kind == NodeKind::Sprite2D {
                                    ui.add_space(6.0);
                                    section_header(ui, "2D Physics");
                                    Grid::new("prop_2d_phys")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "Enabled");
                                            track.discrete(
                                                ui.checkbox(&mut node.node_2d.physics_enabled, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Static");
                                            track.discrete(
                                                ui.checkbox(&mut node.node_2d.is_static, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Mass");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.node_2d.mass)
                                                    .speed(0.1)
                                                    .range(0.1..=100.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Gravity");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.node_2d.gravity_scale)
                                                    .speed(0.1)
                                                    .range(-4.0..=4.0),
                                            ));
                                            ui.end_row();
                                        });
                                }
                            }
                        }
                        NodeKind::Tilemap2D => {
                            let erase_mode = &mut studio.tilemap_erase_mode;
                            section_header(ui, "Tilemap2D Brush");
                            ui.horizontal(|ui| {
                                if ui.selectable_label(!*erase_mode, "Paint").clicked() {
                                    *erase_mode = false;
                                }
                                if ui.selectable_label(*erase_mode, "Erase").clicked() {
                                    *erase_mode = true;
                                }
                            });
                            ui.add_space(4.0);
                            if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                Grid::new("prop_tilemap")
                                    .num_columns(2)
                                    .spacing([8.0, 4.0])
                                    .show(ui, |ui| {
                                        prop_label(ui, "Origin");
                                        ui.horizontal(|ui| {
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.tilemap_2d.origin[0])
                                                    .prefix("X "),
                                            ));
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.tilemap_2d.origin[1])
                                                    .prefix("Y "),
                                            ));
                                        });
                                        ui.end_row();

                                        prop_label(ui, "Tile Size");
                                        track.drag(ui.add(
                                            DragValue::new(&mut node.tilemap_2d.tile_size)
                                                .range(8.0..=128.0),
                                        ));
                                        ui.end_row();

                                        prop_label(ui, "Collision");
                                        track.discrete(
                                            ui.checkbox(
                                                &mut node.tilemap_2d.collision_enabled,
                                                "",
                                            ),
                                        );
                                        ui.end_row();

                                        prop_label(ui, "Color");
                                        track.discrete(
                                            ui.color_edit_button_rgba_unmultiplied(
                                                &mut node.tilemap_2d.color,
                                            ),
                                        );
                                        ui.end_row();

                                        prop_label(ui, "Painted");
                                        ui.label(
                                            RichText::new(format!(
                                                "{} cells",
                                                node.tilemap_2d.cells.len()
                                            ))
                                            .color(Palette::TEXT_MUTED),
                                        );
                                        ui.end_row();
                                    });
                                if ui.small_button("Clear All Tiles").clicked() {
                                    node.tilemap_2d.cells.clear();
                                    track.mark_discrete();
                                }
                            }
                        }
                        _ => {
                            if let Some(node) = studio.scene.node_by_id_mut(sel_id) {
                                section_header(ui, "Transform 3D");
                                track.merge(vec3_row(
                                    ui,
                                    "Position",
                                    &mut node.transform.position,
                                    0.05,
                                ));
                                track.merge(vec3_row(
                                    ui,
                                    "Rotation",
                                    &mut node.transform.rotation_deg,
                                    1.0,
                                ));
                                track.merge(vec3_row(
                                    ui,
                                    "Scale",
                                    &mut node.transform.scale,
                                    0.05,
                                ));

                                if kind.is_3d_mesh() {
                                    ui.add_space(6.0);
                                    section_header(ui, "PBR Material");
                                    Grid::new("prop_mat")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "Albedo");
                                            track.discrete(
                                                ui.color_edit_button_rgb(
                                                    &mut node.material.base_color,
                                                ),
                                            );
                                            ui.end_row();

                                            prop_label(ui, "Metallic");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.material.metallic)
                                                    .speed(0.02)
                                                    .range(0.0..=1.0),
                                            ));
                                            ui.end_row();

                                            prop_label(ui, "Roughness");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.material.roughness)
                                                    .speed(0.02)
                                                    .range(0.04..=1.0),
                                            ));
                                            ui.end_row();

                                            prop_label(ui, "Emissive");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.material.emissive)
                                                    .speed(0.05)
                                                    .range(0.0..=10.0),
                                            ));
                                            ui.end_row();
                                        });

                                    ui.add_space(6.0);
                                    section_header(ui, "Physics 3D");
                                    Grid::new("prop_phys3d")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "RigidBody");
                                            track.discrete(
                                                ui.checkbox(&mut node.physics.enabled, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Static");
                                            track.discrete(
                                                ui.checkbox(&mut node.physics.is_static, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Mass");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.physics.mass)
                                                    .speed(0.1)
                                                    .range(0.05..=500.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Restitution");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.physics.restitution)
                                                    .speed(0.02)
                                                    .range(0.0..=1.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Gravity");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.physics.gravity_scale)
                                                    .speed(0.05)
                                                    .range(-4.0..=4.0),
                                            ));
                                            ui.end_row();
                                        });
                                }

                                if kind.is_light() {
                                    ui.add_space(6.0);
                                    section_header(ui, "Light");
                                    Grid::new("prop_light")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "Enabled");
                                            track.discrete(
                                                ui.checkbox(&mut node.light.enabled, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Color");
                                            track.discrete(
                                                ui.color_edit_button_rgb(&mut node.light.color),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Intensity");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.light.intensity)
                                                    .speed(0.1)
                                                    .range(0.0..=32.0),
                                            ));
                                            ui.end_row();
                                            if kind != NodeKind::SunLight {
                                                prop_label(ui, "Range");
                                                track.drag(ui.add(
                                                    DragValue::new(&mut node.light.range)
                                                        .speed(0.25)
                                                        .range(0.5..=200.0),
                                                ));
                                                ui.end_row();
                                            }
                                            if kind == NodeKind::SpotLight {
                                                prop_label(ui, "Spot Angle");
                                                track.drag(ui.add(
                                                    DragValue::new(&mut node.light.spot_angle_deg)
                                                        .speed(1.0)
                                                        .range(5.0..=120.0)
                                                        .suffix("°"),
                                                ));
                                                ui.end_row();
                                            }
                                            prop_label(ui, "Shadows");
                                            track.discrete(
                                                ui.checkbox(&mut node.light.cast_shadows, ""),
                                            );
                                            ui.end_row();
                                        });
                                }

                                if kind == NodeKind::Camera {
                                    ui.add_space(6.0);
                                    section_header(ui, "Camera");
                                    Grid::new("prop_cam")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "Active");
                                            track.discrete(
                                                ui.checkbox(&mut node.camera.is_active, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "FOV");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.camera.fov_deg)
                                                    .speed(0.5)
                                                    .range(20.0..=120.0)
                                                    .suffix("°"),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Near Clip");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.camera.near_clip)
                                                    .speed(0.02)
                                                    .range(0.01..=10.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Far Clip");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.camera.far_clip)
                                                    .speed(2.0)
                                                    .range(10.0..=5000.0),
                                            ));
                                            ui.end_row();
                                        });
                                }

                                if kind == NodeKind::TriggerZone {
                                    ui.add_space(6.0);
                                    section_header(ui, "Trigger Zone");
                                    track.merge(vec3_row(
                                        ui,
                                        "Half Extents",
                                        &mut node.trigger.half_extents,
                                        0.05,
                                    ));
                                    Grid::new("prop_trigger")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "Enabled");
                                            track.discrete(
                                                ui.checkbox(&mut node.trigger.enabled, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "One-Shot");
                                            track.discrete(
                                                ui.checkbox(&mut node.trigger.one_shot, ""),
                                            );
                                            ui.end_row();
                                        });
                                }

                                if kind == NodeKind::AudioSource {
                                    ui.add_space(6.0);
                                    section_header(ui, "Audio Source");
                                    Grid::new("prop_audio")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "Clip");
                                            track.discrete(
                                                ui.text_edit_singleline(&mut node.audio.clip_name),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Volume");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.audio.volume)
                                                    .speed(0.02)
                                                    .range(0.0..=2.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Pitch");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.audio.pitch)
                                                    .speed(0.02)
                                                    .range(0.25..=3.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Looping");
                                            track.discrete(
                                                ui.checkbox(&mut node.audio.looping, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Spatial");
                                            track.discrete(
                                                ui.checkbox(&mut node.audio.spatial, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Max Dist");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.audio.max_distance)
                                                    .speed(0.5)
                                                    .range(1.0..=250.0),
                                            ));
                                            ui.end_row();
                                        });
                                }

                                if kind == NodeKind::ParticleEmitter {
                                    ui.add_space(6.0);
                                    section_header(ui, "Particle Emitter");
                                    Grid::new("prop_vfx")
                                        .num_columns(2)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            prop_label(ui, "Playing");
                                            track.discrete(
                                                ui.checkbox(&mut node.particles.playing, ""),
                                            );
                                            ui.end_row();
                                            prop_label(ui, "Rate / s");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.particles.emission_rate)
                                                    .speed(1.0)
                                                    .range(0.0..=500.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Lifetime");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.particles.lifetime)
                                                    .speed(0.05)
                                                    .range(0.1..=20.0)
                                                    .suffix("s"),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Speed");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.particles.speed)
                                                    .speed(0.1)
                                                    .range(0.0..=50.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Size");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.particles.size)
                                                    .speed(0.02)
                                                    .range(0.02..=5.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Spread");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.particles.spread_deg)
                                                    .speed(1.0)
                                                    .range(0.0..=180.0)
                                                    .suffix("°"),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Gravity");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.particles.gravity)
                                                    .speed(0.1)
                                                    .range(-30.0..=30.0),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Burst");
                                            track.drag(ui.add(
                                                DragValue::new(&mut node.particles.burst_count)
                                                    .range(1..=256),
                                            ));
                                            ui.end_row();
                                            prop_label(ui, "Color");
                                            track.discrete(
                                                ui.color_edit_button_rgba_unmultiplied(
                                                    &mut node.particles.color,
                                                ),
                                            );
                                            ui.end_row();
                                        });
                                    ui.add_space(4.0);
                                    if ui
                                        .add(
                                            Button::new("Test Burst")
                                                .fill(Palette::ACCENT_SOFT)
                                                .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                                                .min_size(vec2(96.0, 24.0)),
                                        )
                                        .clicked()
                                    {
                                        trigger_burst = true;
                                    }
                                }
                            }
                        }
                    }
                });

            if track.record_undo {
                if let Some(snap) = pre_edit_snapshot {
                    studio.undo_stack.push(snap);
                } else {
                    studio.push_undo();
                }
            }
            if track.changed {
                studio.dirty = true;
            }
            if open_script {
                studio.bottom_expanded = true;
                studio.bottom_tab = BottomTab::Script;
                studio.active_script_tab = ScriptTab::Node(sel_id);
            }
            if open_save_prefab {
                if let Some(n) = studio.scene.node_by_id(sel_id) {
                    studio.prefab_name_buf = n.name.clone();
                    studio.save_prefab_modal = true;
                }
            }
            if trigger_burst {
                studio.particle_burst_timer = 1.0;
                studio.log_info(format!("Triggered particle burst on node #{sel_id}"));
            }
            if let Some(ui_kind) = quick_add_ui {
                studio.add_node_and_select(ui_kind);
            }
        });
}

fn render_environment_properties(studio: &mut BbeStudioUi, ui: &mut egui::Ui) -> EditTrack {
    let mut track = EditTrack::default();
    let env = &mut studio.scene.environment;
    section_header(ui, "Atmosphere & Sky");
    Grid::new("prop_env_grid")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            prop_label(ui, "Sky Mode");
            let sky_label = match env.sky_mode {
                0 => "Clear",
                2 => "Studio",
                _ => "Atmospheric",
            };
            ComboBox::from_id_salt("env_sky_mode")
                .selected_text(sky_label)
                .show_ui(ui, |ui| {
                    track.discrete(ui.selectable_value(&mut env.sky_mode, 0, "Clear"));
                    track.discrete(ui.selectable_value(&mut env.sky_mode, 1, "Atmospheric"));
                    track.discrete(ui.selectable_value(&mut env.sky_mode, 2, "Studio"));
                });
            ui.end_row();

            prop_label(ui, "Time of Day");
            track.drag(ui.add(
                DragValue::new(&mut env.time_of_day)
                    .speed(0.08)
                    .range(0.0..=24.0)
                    .suffix("h"),
            ));
            ui.end_row();

            prop_label(ui, "Sun Angle");
            track.drag(ui.add(
                DragValue::new(&mut env.sun_angle)
                    .speed(1.0)
                    .range(0.0..=360.0)
                    .suffix("°"),
            ));
            ui.end_row();

            prop_label(ui, "Turbidity");
            track.drag(ui.add(
                DragValue::new(&mut env.turbidity)
                    .speed(0.05)
                    .range(1.0..=10.0),
            ));
            ui.end_row();

            prop_label(ui, "Atmosphere");
            track.drag(ui.add(
                DragValue::new(&mut env.atmosphere)
                    .speed(0.02)
                    .range(0.0..=1.0),
            ));
            ui.end_row();

            prop_label(ui, "GI Intensity");
            track.drag(ui.add(
                DragValue::new(&mut env.gi_intensity)
                    .speed(0.05)
                    .range(0.0..=4.0),
            ));
            ui.end_row();

            prop_label(ui, "Exposure");
            track.drag(ui.add(
                DragValue::new(&mut env.exposure)
                    .speed(0.02)
                    .range(0.1..=4.0),
            ));
            ui.end_row();
        });

    ui.add_space(6.0);
    section_header(ui, "Fog");
    Grid::new("prop_env_fog_grid")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            prop_label(ui, "Enabled");
            track.discrete(ui.checkbox(&mut env.fog_enabled, ""));
            ui.end_row();

            if env.fog_enabled {
                prop_label(ui, "Fog Color");
                track.discrete(ui.color_edit_button_rgb(&mut env.fog_color));
                ui.end_row();

                prop_label(ui, "Fog Density");
                track.drag(
                    ui.add(
                        egui::Slider::new(&mut env.fog_density, 0.001..=0.20)
                            .fixed_decimals(3),
                    ),
                );
                ui.end_row();
            }
        });

    ui.add_space(8.0);
    let pp = &mut studio.scene.post_process;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Post-Process")
                .size(11.5)
                .strong()
                .color(Palette::AMBER),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.menu_button(RichText::new("+ FX").size(11.0).strong(), |ui| {
                if ui.button("Bloom").clicked() {
                    pp.bloom_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Vignette").clicked() {
                    pp.vignette_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Ambient Occlusion").clicked() {
                    pp.ao_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Chromatic Aberration").clicked() {
                    pp.chroma_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Film Grain").clicked() {
                    pp.grain_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Depth of Field").clicked() {
                    pp.dof_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Color Grading").clicked() {
                    pp.color_grading_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Motion Blur").clicked() {
                    pp.motion_blur_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
                if ui.button("Sharpen").clicked() {
                    pp.sharpen_enabled = true;
                    track.mark_discrete();
                    ui.close_menu();
                }
            });
        });
    });

    Grid::new("prop_pp_base")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            prop_label(ui, "Tonemap");
            let tm_label = match pp.tonemap_mode {
                1 => "ACES",
                2 => "Reinhard",
                3 => "Linear",
                _ => "AgX",
            };
            ComboBox::from_id_salt("pp_tonemap")
                .selected_text(tm_label)
                .show_ui(ui, |ui| {
                    track.discrete(ui.selectable_value(&mut pp.tonemap_mode, 0, "AgX"));
                    track.discrete(ui.selectable_value(&mut pp.tonemap_mode, 1, "ACES"));
                    track.discrete(ui.selectable_value(&mut pp.tonemap_mode, 2, "Reinhard"));
                    track.discrete(ui.selectable_value(&mut pp.tonemap_mode, 3, "Linear"));
                });
            ui.end_row();

            prop_label(ui, "Exposure");
            track.drag(ui.add(
                DragValue::new(&mut pp.exposure)
                    .speed(0.02)
                    .range(0.1..=3.0),
            ));
            ui.end_row();

            prop_label(ui, "Contrast");
            track.drag(ui.add(
                DragValue::new(&mut pp.contrast)
                    .speed(0.02)
                    .range(0.4..=2.0),
            ));
            ui.end_row();

            prop_label(ui, "Saturation");
            track.drag(ui.add(
                DragValue::new(&mut pp.saturation)
                    .speed(0.02)
                    .range(0.0..=2.5),
            ));
            ui.end_row();
        });

    track.merge(render_fx_cards(pp, ui));
    track
}

fn render_fx_cards(pp: &mut PostProcessSettings, ui: &mut egui::Ui) -> EditTrack {
    let mut track = EditTrack::default();

    if pp.bloom_enabled {
        track.merge(fx_card(ui, "Bloom", &mut pp.bloom_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_drag(
                ui,
                "Intensity",
                &mut pp.bloom_intensity,
                0.02,
                0.0..=2.0,
            ));
            t.merge(fx_drag(
                ui,
                "Threshold",
                &mut pp.bloom_threshold,
                0.02,
                0.1..=4.0,
            ));
            t
        }));
    }
    if pp.vignette_enabled {
        track.merge(fx_card(ui, "Vignette", &mut pp.vignette_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_drag(
                ui,
                "Intensity",
                &mut pp.vignette_intensity,
                0.02,
                0.0..=1.0,
            ));
            t.merge(fx_drag(
                ui,
                "Smooth",
                &mut pp.vignette_smoothness,
                0.02,
                0.05..=1.0,
            ));
            t
        }));
    }
    if pp.ao_enabled {
        track.merge(fx_card(
            ui,
            "Ambient Occlusion",
            &mut pp.ao_enabled,
            |ui| fx_drag(ui, "Intensity", &mut pp.ao_intensity, 0.02, 0.0..=2.0),
        ));
    }
    if pp.chroma_enabled {
        track.merge(fx_card(
            ui,
            "Chromatic Aberration",
            &mut pp.chroma_enabled,
            |ui| fx_drag(ui, "Intensity", &mut pp.chroma_intensity, 0.01, 0.0..=1.0),
        ));
    }
    if pp.grain_enabled {
        track.merge(fx_card(ui, "Film Grain", &mut pp.grain_enabled, |ui| {
            fx_drag(ui, "Intensity", &mut pp.grain_intensity, 0.01, 0.0..=1.0)
        }));
    }
    if pp.dof_enabled {
        track.merge(fx_card(ui, "Depth of Field", &mut pp.dof_enabled, |ui| {
            let mut t = EditTrack::default();
            t.merge(fx_drag(
                ui,
                "Focus Dist",
                &mut pp.dof_focus_dist,
                0.1,
                0.2..=100.0,
            ));
            t.merge(fx_drag(
                ui,
                "Aperture",
                &mut pp.dof_aperture,
                0.02,
                0.0..=2.0,
            ));
            t
        }));
    }
    if pp.color_grading_enabled {
        track.merge(fx_card(
            ui,
            "Color Grading",
            &mut pp.color_grading_enabled,
            |ui| {
                let mut t = EditTrack::default();
                t.merge(fx_drag(ui, "Temp", &mut pp.temperature, 0.02, -1.0..=1.0));
                t.merge(fx_drag(ui, "Tint", &mut pp.tint, 0.02, -1.0..=1.0));
                t
            },
        ));
    }
    if pp.motion_blur_enabled {
        track.merge(fx_card(
            ui,
            "Motion Blur",
            &mut pp.motion_blur_enabled,
            |ui| {
                let mut t = EditTrack::default();
                t.merge(fx_drag(
                    ui,
                    "Intensity",
                    &mut pp.motion_blur_intensity,
                    0.02,
                    0.0..=1.0,
                ));
                t.merge(fx_drag(
                    ui,
                    "Shutter",
                    &mut pp.motion_blur_shutter,
                    0.02,
                    0.05..=1.0,
                ));
                t
            },
        ));
    }
    if pp.sharpen_enabled {
        track.merge(fx_card(ui, "Sharpen", &mut pp.sharpen_enabled, |ui| {
            fx_drag(ui, "Strength", &mut pp.sharpen_strength, 0.02, 0.0..=1.0)
        }));
    }

    track
}

fn fx_card(
    ui: &mut egui::Ui,
    title: &str,
    enabled: &mut bool,
    body: impl FnOnce(&mut egui::Ui) -> EditTrack,
) -> EditTrack {
    let mut track = EditTrack::default();
    ui.add_space(3.0);
    Frame::new()
        .fill(Palette::BG_DEEP)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::same(5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(11.0)
                        .strong()
                        .color(Palette::TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        *enabled = false;
                        track.mark_discrete();
                    }
                });
            });
            track.merge(body(ui));
        });
    track
}

fn fx_drag(
    ui: &mut egui::Ui,
    label: &str,
    val: &mut f32,
    speed: f32,
    range: std::ops::RangeInclusive<f32>,
) -> EditTrack {
    let mut track = EditTrack::default();
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(10.5).color(Palette::TEXT_MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            track.drag(ui.add(DragValue::new(val).speed(speed).range(range)));
        });
    });
    track
}

fn section_header(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.5)
            .strong()
            .color(Palette::AMBER),
    );
    ui.add_space(2.0);
}

fn prop_label(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).size(11.0).color(Palette::TEXT_MUTED));
}

fn vec3_row(ui: &mut egui::Ui, label: &str, v: &mut [f32; 3], speed: f32) -> EditTrack {
    let mut track = EditTrack::default();
    ui.horizontal(|ui| {
        ui.add_sized(
            vec2(58.0, 22.0),
            egui::Label::new(RichText::new(label).size(11.0).color(Palette::TEXT_MUTED)),
        );
        track.drag(ui.add(DragValue::new(&mut v[0]).prefix("X ").speed(speed)));
        track.drag(ui.add(DragValue::new(&mut v[1]).prefix("Y ").speed(speed)));
        track.drag(ui.add(DragValue::new(&mut v[2]).prefix("Z ").speed(speed)));
    });
    track
}
