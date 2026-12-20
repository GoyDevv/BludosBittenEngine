use crate::icons;
use crate::model::NodeKind;
use crate::studio::{StudioAction, BbeStudioUi};
use crate::terrain::generate_terrain_heights;
use crate::theme::Palette;
use egui::{
    CornerRadius, Frame, Margin, Rect, RichText, ScrollArea, Stroke, UiBuilder, vec2,
};

const WORLD_SPAWN_KINDS: [(NodeKind, &str, &str); 9] = [
    (NodeKind::Terrain3D, icons::MOUNTAIN, "Terrain3D"),
    (NodeKind::WaterVolume3D, icons::WAVES, "WaterVolume3D"),
    (NodeKind::Spline3D, icons::ACTIVITY, "Spline3D"),
    (NodeKind::AreaLight, icons::SUN, "AreaLight"),
    (NodeKind::ReflectionProbe, icons::ORBIT, "ReflectionProbe"),
    (NodeKind::Decal, icons::LAYERS, "Decal"),
    (NodeKind::FogVolume3D, icons::CLOUD_FOG, "FogVolume3D"),
    (NodeKind::NavigationRegion3D, icons::COMPASS, "NavigationRegion3D"),
    (NodeKind::WindZone3D, icons::WIND, "WindZone3D"),
];

pub fn render_world_window(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    actions: &mut Vec<StudioAction>,
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.label(
                    RichText::new(format!("{} 3D World", icons::GLOBE))
                        .size(11.0)
                        .strong()
                        .color(Palette::TEXT_PRIMARY),
                );
                ui.add_space(4.0);

                ScrollArea::vertical()
                    .id_salt("bbe_world_panel_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("ADD WORLD ELEMENT")
                                .size(9.0)
                                .strong()
                                .color(Palette::TEXT_MUTED),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for (kind, icon, label) in WORLD_SPAWN_KINDS {
                                let resp = ui.add(
                                    egui::Button::new(
                                        RichText::new(icon)
                                            .size(13.0)
                                            .color(Palette::TEXT_PRIMARY),
                                    )
                                    .fill(Palette::BG_SURFACE)
                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(26.0, 24.0)),
                                );
                                if resp.on_hover_text(format!("Add {label}")).clicked() {
                                    studio.push_undo();
                                    let nid = studio.scene.add_node(kind, None);
                                    if kind == NodeKind::Terrain3D {
                                        if let Some(n) = studio.scene.node_by_id_mut(nid) {
                                            generate_terrain_heights(&mut n.terrain);
                                        }
                                    }
                                    studio.select_single_node(nid);
                                    studio.dirty = true;
                                    studio.bump_scene_revision();
                                    actions.push(StudioAction::FocusNode(nid));
                                }
                            }
                        });

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("SKY & ATMOSPHERE")
                                .size(9.0)
                                .strong()
                                .color(Palette::TEXT_MUTED),
                        );
                        let mut env_changed = false;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Time").size(10.0).color(Palette::TEXT_MUTED));
                            env_changed |= ui
                                .add(
                                    egui::Slider::new(
                                        &mut studio.scene.environment.time_of_day,
                                        0.0..=24.0,
                                    )
                                    .suffix("h"),
                                )
                                .changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Sun").size(10.0).color(Palette::TEXT_MUTED));
                            env_changed |= ui
                                .add(
                                    egui::Slider::new(
                                        &mut studio.scene.environment.sun_angle,
                                        0.0..=360.0,
                                    )
                                    .suffix("°"),
                                )
                                .changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Exposure").size(10.0).color(Palette::TEXT_MUTED),
                            );
                            env_changed |= ui
                                .add(egui::Slider::new(
                                    &mut studio.scene.environment.exposure,
                                    0.2..=3.0,
                                ))
                                .changed();
                        });
                        env_changed |= ui
                            .checkbox(&mut studio.scene.environment.fog_enabled, "Distance Fog")
                            .changed();
                        if studio.scene.environment.fog_enabled {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Density").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                env_changed |= ui
                                    .add(egui::Slider::new(
                                        &mut studio.scene.environment.fog_density,
                                        0.0..=0.08,
                                    ))
                                    .changed();
                            });
                        }
                        env_changed |= ui
                            .checkbox(
                                &mut studio.scene.environment.volumetric_fog.enabled,
                                "Volumetric Fog",
                            )
                            .changed();
                        if studio.scene.environment.volumetric_fog.enabled {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Shafts").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                env_changed |= ui
                                    .add(egui::Slider::new(
                                        &mut studio.scene.environment.volumetric_fog.shaft_intensity,
                                        0.0..=4.0,
                                    ))
                                    .changed();
                            });
                        }
                        if env_changed {
                            studio.dirty = true;
                            studio.bump_scene_revision();
                        }

                        let active_terrain_id = studio
                            .selected_node_id
                            .filter(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.kind == NodeKind::Terrain3D)
                            })
                            .or_else(|| {
                                studio
                                    .scene
                                    .nodes
                                    .iter()
                                    .find(|n| n.kind == NodeKind::Terrain3D)
                                    .map(|n| n.id)
                            });
                        if let Some(tid) = active_terrain_id {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("FOLIAGE & WIND SCATTER")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let (wind_mult, wind_zones) =
                                crate::foliage::scene_wind_multiplier(&studio.scene);
                            let wind_info = if wind_zones > 0 {
                                format!("WindZone active ({wind_zones}) • {wind_mult:.2}x sway")
                            } else {
                                "No WindZone3D (1.00x default sway)".to_string()
                            };
                            ui.label(
                                RichText::new(wind_info)
                                    .size(9.0)
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut f_changed = false;
                            if let Some(tn) = studio.scene.node_by_id_mut(tid) {
                                f_changed |= ui
                                    .checkbox(&mut tn.terrain.foliage.enabled, "Enable Foliage")
                                    .changed();
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                    for preset in crate::foliage::FoliagePreset::ALL {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(preset.label())
                                                        .size(9.5)
                                                        .color(Palette::TEXT_PRIMARY),
                                                )
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4)),
                                            )
                                            .clicked()
                                        {
                                            preset.apply(&mut tn.terrain.foliage);
                                            f_changed = true;
                                        }
                                    }
                                });
                                if tn.terrain.foliage.enabled {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                        for st in crate::model::FoliageStyle::ALL {
                                            let active = tn.terrain.foliage.style == st;
                                            let btn = egui::Button::new(
                                                RichText::new(st.label())
                                                    .size(9.0)
                                                    .color(if active {
                                                        Palette::ACCENT
                                                    } else {
                                                        Palette::TEXT_PRIMARY
                                                    }),
                                            )
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if active {
                                                    Palette::ACCENT
                                                } else {
                                                    Palette::BORDER
                                                },
                                            ))
                                            .corner_radius(CornerRadius::same(4));
                                            if ui.add(btn).clicked() {
                                                tn.terrain.foliage.style = st;
                                                f_changed = true;
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Count").size(10.0).color(Palette::TEXT_MUTED));
                                        f_changed |= ui
                                            .add(egui::Slider::new(&mut tn.terrain.foliage.density, 50..=2400))
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Scale").size(10.0).color(Palette::TEXT_MUTED));
                                        f_changed |= ui
                                            .add(egui::Slider::new(&mut tn.terrain.foliage.scale, 0.25..=3.5))
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Slope").size(10.0).color(Palette::TEXT_MUTED));
                                        f_changed |= ui
                                            .add(egui::Slider::new(&mut tn.terrain.foliage.max_slope_deg, 5.0..=75.0).suffix("°"))
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Sway").size(10.0).color(Palette::TEXT_MUTED));
                                        f_changed |= ui
                                            .add(egui::Slider::new(&mut tn.terrain.foliage.wind_sway, 0.0..=2.0))
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Jitter").size(10.0).color(Palette::TEXT_MUTED));
                                        f_changed |= ui
                                            .add(egui::Slider::new(&mut tn.terrain.foliage.scale_jitter, 0.0..=0.85))
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Min H").size(10.0).color(Palette::TEXT_MUTED));
                                        f_changed |= ui
                                            .add(egui::Slider::new(&mut tn.terrain.foliage.min_height, 0.0..=1.0))
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Tint").size(10.0).color(Palette::TEXT_MUTED));
                                        f_changed |= ui
                                            .color_edit_button_rgb(&mut tn.terrain.foliage.color_tint)
                                            .changed();
                                        if ui.small_button("Reseed").clicked() {
                                            tn.terrain.foliage.seed =
                                                tn.terrain.foliage.seed.wrapping_add(101);
                                            f_changed = true;
                                        }
                                    });
                                }
                            }
                            if f_changed {
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }

                        let active_water_id = studio
                            .selected_node_id
                            .filter(|id| {
                                studio
                                    .scene
                                    .node_by_id(*id)
                                    .is_some_and(|n| n.kind == NodeKind::WaterVolume3D)
                            })
                            .or_else(|| {
                                studio
                                    .scene
                                    .nodes
                                    .iter()
                                    .find(|n| n.kind == NodeKind::WaterVolume3D)
                                    .map(|n| n.id)
                            });
                        if let Some(wid) = active_water_id {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("WATER PRESETS & WAVES")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut w_changed = false;
                            if let Some(wn) = studio.scene.node_by_id_mut(wid) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                    for preset in crate::water::WaterPreset::all() {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(preset.label())
                                                        .size(9.5)
                                                        .color(Palette::TEXT_PRIMARY),
                                                )
                                                .fill(Palette::BG_SURFACE)
                                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                                .corner_radius(CornerRadius::same(4)),
                                            )
                                            .clicked()
                                        {
                                            preset.apply(&mut wn.water_volume);
                                            w_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Waves")
                                            .size(10.0)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    w_changed |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut wn.water_volume.wave_height,
                                                0.0..=1.5,
                                            )
                                            .suffix("m"),
                                        )
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Speed")
                                            .size(10.0)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    w_changed |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut wn.water_volume.wave_speed,
                                                0.0..=5.0,
                                            )
                                            .suffix("x"),
                                        )
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Clarity")
                                            .size(10.0)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    w_changed |= ui
                                        .add(egui::Slider::new(
                                            &mut wn.water_volume.clarity,
                                            0.0..=1.0,
                                        ))
                                        .changed();
                                });
                            }
                            if w_changed {
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }

                        let selected_area = studio
                            .selected_node_id
                            .and_then(|id| studio.scene.node_by_id(id))
                            .filter(|n| n.kind == NodeKind::AreaLight)
                            .map(|n| n.id);
                        if let Some(aid) = selected_area {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("AREA LIGHT")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut a_changed = false;
                            if let Some(an) = studio.scene.node_by_id_mut(aid) {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, shp, w, h, col, inten, two_s) in [
                                        ("Softbox", crate::model::AreaLightShape::Rectangle, 2.4_f32, 1.4_f32, [1.0_f32, 0.96, 0.90], 3.2_f32, false),
                                        ("Ring", crate::model::AreaLightShape::Disk, 1.8, 1.8, [0.95, 0.98, 1.0], 3.6, false),
                                        ("Neon Tube", crate::model::AreaLightShape::Tube, 3.2, 0.16, [0.20, 0.85, 1.0], 4.0, true),
                                        ("Ceiling", crate::model::AreaLightShape::Rectangle, 4.5, 2.5, [1.0, 0.98, 0.95], 2.5, false),
                                    ] {
                                        if ui.small_button(lbl).clicked() {
                                            an.area_light.shape = shp;
                                            an.area_light.width = w;
                                            an.area_light.height = h;
                                            an.area_light.two_sided = two_s;
                                            an.light.color = col;
                                            an.light.intensity = inten;
                                            a_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    for shp in [
                                        crate::model::AreaLightShape::Rectangle,
                                        crate::model::AreaLightShape::Disk,
                                        crate::model::AreaLightShape::Tube,
                                    ] {
                                        let active = an.area_light.shape == shp;
                                        if ui.selectable_label(active, shp.label()).clicked() {
                                            an.area_light.shape = shp;
                                            a_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Size").size(10.0).color(Palette::TEXT_MUTED));
                                    a_changed |= ui
                                        .add(egui::DragValue::new(&mut an.area_light.width).speed(0.05).range(0.1..=30.0).prefix("W "))
                                        .changed();
                                    a_changed |= ui
                                        .add(egui::DragValue::new(&mut an.area_light.height).speed(0.05).range(0.05..=30.0).prefix("H "))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Power").size(10.0).color(Palette::TEXT_MUTED));
                                    a_changed |= ui
                                        .add(egui::Slider::new(&mut an.light.intensity, 0.0..=16.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Range").size(10.0).color(Palette::TEXT_MUTED));
                                    a_changed |= ui
                                        .add(egui::Slider::new(&mut an.light.range, 0.5..=80.0).suffix("m"))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Spec").size(10.0).color(Palette::TEXT_MUTED));
                                    a_changed |= ui
                                        .add(egui::Slider::new(&mut an.area_light.specular_scale, 0.0..=3.5))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Color").size(10.0).color(Palette::TEXT_MUTED));
                                    a_changed |= ui.color_edit_button_rgb(&mut an.light.color).changed();
                                    a_changed |= ui.checkbox(&mut an.area_light.two_sided, "2-Sided").changed();
                                });
                                ui.horizontal(|ui| {
                                    a_changed |= ui.checkbox(&mut an.area_light.show_fixture, "Fixture").changed();
                                    a_changed |= ui.checkbox(&mut an.light.cast_shadows, "Shadows").changed();
                                });
                            }
                            if a_changed {
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }

                        let selected_probe = studio
                            .selected_node_id
                            .and_then(|id| studio.scene.node_by_id(id))
                            .filter(|n| n.kind == NodeKind::ReflectionProbe)
                            .map(|n| n.id);
                        if let Some(pid) = selected_probe {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("REFLECTION PROBE")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut p_changed = false;
                            if let Some(pn) = studio.scene.node_by_id_mut(pid) {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, box_proj, intr, inten, sky, gnd) in [
                                        ("Outdoor", true, false, 1.0_f32, [0.72_f32, 0.84, 1.0], [0.24_f32, 0.23, 0.22]),
                                        ("Interior", true, true, 1.15, [0.88, 0.85, 0.80], [0.18, 0.16, 0.14]),
                                        ("Chrome", true, false, 1.6, [0.92, 0.96, 1.0], [0.12, 0.14, 0.18]),
                                        ("Warm Room", true, true, 1.2, [1.0, 0.82, 0.62], [0.26, 0.16, 0.10]),
                                    ] {
                                        if ui.small_button(lbl).clicked() {
                                            pn.reflection_probe.box_projection = box_proj;
                                            pn.reflection_probe.interior = intr;
                                            pn.reflection_probe.intensity = inten;
                                            pn.reflection_probe.sky_tint = sky;
                                            pn.reflection_probe.ground_tint = gnd;
                                            p_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Box").size(10.0).color(Palette::TEXT_MUTED));
                                    p_changed |= ui
                                        .add(egui::DragValue::new(&mut pn.reflection_probe.box_size[0]).speed(0.1).range(0.5..=200.0).prefix("X "))
                                        .changed();
                                    p_changed |= ui
                                        .add(egui::DragValue::new(&mut pn.reflection_probe.box_size[1]).speed(0.1).range(0.5..=200.0).prefix("Y "))
                                        .changed();
                                    p_changed |= ui
                                        .add(egui::DragValue::new(&mut pn.reflection_probe.box_size[2]).speed(0.1).range(0.5..=200.0).prefix("Z "))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Intensity").size(10.0).color(Palette::TEXT_MUTED));
                                    p_changed |= ui
                                        .add(egui::Slider::new(&mut pn.reflection_probe.intensity, 0.0..=4.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Blend").size(10.0).color(Palette::TEXT_MUTED));
                                    p_changed |= ui
                                        .add(egui::Slider::new(&mut pn.reflection_probe.blend_distance, 0.05..=15.0).suffix("m"))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    p_changed |= ui.checkbox(&mut pn.reflection_probe.box_projection, "Box Proj").changed();
                                    p_changed |= ui.checkbox(&mut pn.reflection_probe.interior, "Interior").changed();
                                });
                                ui.horizontal(|ui| {
                                    p_changed |= ui.checkbox(&mut pn.reflection_probe.show_preview, "Preview").changed();
                                    ui.label(RichText::new("Sky").size(10.0).color(Palette::TEXT_MUTED));
                                    p_changed |= ui.color_edit_button_rgb(&mut pn.reflection_probe.sky_tint).changed();
                                    ui.label(RichText::new("Gnd").size(10.0).color(Palette::TEXT_MUTED));
                                    p_changed |= ui.color_edit_button_rgb(&mut pn.reflection_probe.ground_tint).changed();
                                });
                            }
                            if p_changed {
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }

                        let selected_decal = studio
                            .selected_node_id
                            .and_then(|id| studio.scene.node_by_id(id))
                            .filter(|n| n.kind == NodeKind::Decal)
                            .map(|n| n.id);
                        if let Some(did) = selected_decal {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("DECAL")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut d_changed = false;
                            if let Some(dn) = studio.scene.node_by_id_mut(did) {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, pat, col, op) in [
                                        ("Target", crate::model::DecalPattern::Target, [0.95_f32, 0.22, 0.22], 0.95_f32),
                                        ("Hazard", crate::model::DecalPattern::Hazard, [0.98, 0.80, 0.12], 0.95),
                                        ("Scorch", crate::model::DecalPattern::Scorch, [0.06, 0.05, 0.05], 0.88),
                                        ("Puddle", crate::model::DecalPattern::Puddle, [0.16, 0.24, 0.30], 0.72),
                                        ("Paint", crate::model::DecalPattern::SoftSpot, [0.22, 0.72, 1.0], 0.85),
                                    ] {
                                        if ui.small_button(lbl).clicked() {
                                            dn.decal.pattern = pat;
                                            dn.decal.color = col;
                                            dn.decal.opacity = op;
                                            d_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    for pat in crate::model::DecalPattern::all() {
                                        let active = dn.decal.pattern == pat;
                                        if ui.selectable_label(active, pat.label()).clicked() {
                                            dn.decal.pattern = pat;
                                            d_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Box").size(10.0).color(Palette::TEXT_MUTED));
                                    d_changed |= ui
                                        .add(egui::DragValue::new(&mut dn.decal.size[0]).speed(0.05).range(0.1..=40.0).prefix("X "))
                                        .changed();
                                    d_changed |= ui
                                        .add(egui::DragValue::new(&mut dn.decal.size[1]).speed(0.05).range(0.1..=20.0).prefix("Y "))
                                        .changed();
                                    d_changed |= ui
                                        .add(egui::DragValue::new(&mut dn.decal.size[2]).speed(0.05).range(0.1..=40.0).prefix("Z "))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Opacity").size(10.0).color(Palette::TEXT_MUTED));
                                    d_changed |= ui
                                        .add(egui::Slider::new(&mut dn.decal.opacity, 0.0..=1.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Angle").size(10.0).color(Palette::TEXT_MUTED));
                                    d_changed |= ui
                                        .add(egui::Slider::new(&mut dn.decal.fade_angle_deg, 5.0..=89.0).suffix("°"))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Color").size(10.0).color(Palette::TEXT_MUTED));
                                    d_changed |= ui.color_edit_button_rgb(&mut dn.decal.color).changed();
                                });
                            }
                            if d_changed {
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }

                        let selected_fog = studio
                            .selected_node_id
                            .and_then(|id| studio.scene.node_by_id(id))
                            .filter(|n| n.kind == NodeKind::FogVolume3D)
                            .map(|n| n.id);
                        if let Some(fid) = selected_fog {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("FOG VOLUME")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut f_changed = false;
                            if let Some(fn_) = studio.scene.node_by_id_mut(fid) {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, dens, alb, emi, fade) in [
                                        ("Mist", 0.25_f32, [0.85_f32, 0.90, 0.98], [0.0_f32, 0.0, 0.0], 0.35_f32),
                                        ("Toxic", 0.45, [0.35, 0.92, 0.42], [0.06, 0.22, 0.08], 0.25),
                                        ("Cave", 0.55, [0.28, 0.34, 0.44], [0.0, 0.0, 0.0], 0.40),
                                        ("Mystic", 0.40, [0.68, 0.45, 0.95], [0.12, 0.05, 0.22], 0.30),
                                    ] {
                                        if ui.small_button(lbl).clicked() {
                                            fn_.fog_volume.density = dens;
                                            fn_.fog_volume.albedo = alb;
                                            fn_.fog_volume.emission = emi;
                                            fn_.fog_volume.edge_fade = fade;
                                            f_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Box").size(10.0).color(Palette::TEXT_MUTED));
                                    f_changed |= ui
                                        .add(egui::DragValue::new(&mut fn_.fog_volume.extents[0]).speed(0.1).range(0.5..=200.0).prefix("X "))
                                        .changed();
                                    f_changed |= ui
                                        .add(egui::DragValue::new(&mut fn_.fog_volume.extents[1]).speed(0.1).range(0.5..=200.0).prefix("Y "))
                                        .changed();
                                    f_changed |= ui
                                        .add(egui::DragValue::new(&mut fn_.fog_volume.extents[2]).speed(0.1).range(0.5..=200.0).prefix("Z "))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Density").size(10.0).color(Palette::TEXT_MUTED));
                                    f_changed |= ui
                                        .add(egui::Slider::new(&mut fn_.fog_volume.density, 0.0..=3.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Fade").size(10.0).color(Palette::TEXT_MUTED));
                                    f_changed |= ui
                                        .add(egui::Slider::new(&mut fn_.fog_volume.edge_fade, 0.02..=1.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Albedo").size(10.0).color(Palette::TEXT_MUTED));
                                    f_changed |= ui.color_edit_button_rgb(&mut fn_.fog_volume.albedo).changed();
                                    ui.label(RichText::new("Glow").size(10.0).color(Palette::TEXT_MUTED));
                                    f_changed |= ui.color_edit_button_rgb(&mut fn_.fog_volume.emission).changed();
                                });
                            }
                            if f_changed {
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }

                        let selected_nav = studio
                            .selected_node_id
                            .and_then(|id| studio.scene.node_by_id(id))
                            .filter(|n| n.kind == NodeKind::NavigationRegion3D)
                            .map(|n| n.id);
                        if let Some(nav_id) = selected_nav {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("NAVIGATION REGION")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut n_changed = false;
                            if let Some(nav_n) = studio.scene.node_by_id_mut(nav_id) {
                                ui.horizontal_wrapped(|ui| {
                                    for preset in crate::navmesh_ui::NavPreset::all() {
                                        if ui.small_button(preset.label()).clicked() {
                                            preset.apply(&mut nav_n.navigation_region);
                                            n_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.small_button("Bake NavMesh").clicked() {
                                        nav_n.navigation_region.bake_revision =
                                            nav_n.navigation_region.bake_revision.wrapping_add(1);
                                        n_changed = true;
                                    }
                                    n_changed |= ui
                                        .checkbox(&mut nav_n.navigation_region.show_overlay, "Overlay")
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Bounds").size(10.0).color(Palette::TEXT_MUTED));
                                    n_changed |= ui
                                        .add(egui::DragValue::new(&mut nav_n.navigation_region.bounds_size[0]).speed(0.5).range(2.0..=256.0).prefix("X "))
                                        .changed();
                                    n_changed |= ui
                                        .add(egui::DragValue::new(&mut nav_n.navigation_region.bounds_size[1]).speed(0.2).range(2.0..=64.0).prefix("Y "))
                                        .changed();
                                    n_changed |= ui
                                        .add(egui::DragValue::new(&mut nav_n.navigation_region.bounds_size[2]).speed(0.5).range(2.0..=256.0).prefix("Z "))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Cell").size(10.0).color(Palette::TEXT_MUTED));
                                    n_changed |= ui
                                        .add(egui::Slider::new(&mut nav_n.navigation_region.cell_size, 0.2..=2.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Radius").size(10.0).color(Palette::TEXT_MUTED));
                                    n_changed |= ui
                                        .add(egui::Slider::new(&mut nav_n.navigation_region.agent_radius, 0.1..=2.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Slope").size(10.0).color(Palette::TEXT_MUTED));
                                    n_changed |= ui
                                        .add(egui::Slider::new(&mut nav_n.navigation_region.max_slope_deg, 10.0..=75.0))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Climb").size(10.0).color(Palette::TEXT_MUTED));
                                    n_changed |= ui
                                        .add(egui::Slider::new(&mut nav_n.navigation_region.max_climb, 0.1..=2.0))
                                        .changed();
                                });
                            }
                            if n_changed {
                                studio.dirty = true;
                                studio.bump_scene_revision();
                            }
                        }

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("WORLD NODES")
                                .size(9.0)
                                .strong()
                                .color(Palette::TEXT_MUTED),
                        );
                        let world_nodes: Vec<(u32, NodeKind, String, bool)> = studio
                            .scene
                            .nodes
                            .iter()
                            .filter(|n| {
                                matches!(
                                    n.kind,
                                    NodeKind::Terrain3D
                                        | NodeKind::WaterVolume3D
                                        | NodeKind::Spline3D
                                        | NodeKind::AreaLight
                                        | NodeKind::ReflectionProbe
                                        | NodeKind::Decal
                                        | NodeKind::FogVolume3D
                                        | NodeKind::NavigationRegion3D
                                )
                            })
                            .map(|n| (n.id, n.kind, n.name.clone(), n.visible))
                            .collect();

                        if world_nodes.is_empty() {
                            ui.label(
                                RichText::new("Tap an icon above to add a 3D world node.")
                                    .size(10.0)
                                    .color(Palette::TEXT_MUTED),
                            );
                        } else {
                            for (nid, kind, name, vis) in world_nodes {
                                let icon = WORLD_SPAWN_KINDS
                                    .iter()
                                    .find(|(k, _, _)| *k == kind)
                                    .map(|(_, i, _)| *i)
                                    .unwrap_or(icons::GLOBE);
                                let selected = studio.selected_node_id == Some(nid);
                                ui.horizontal(|ui| {
                                    let eye_icon = if vis { icons::EYE } else { icons::EYE_OFF };
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(eye_icon).size(10.0))
                                                .frame(false)
                                                .min_size(vec2(18.0, 18.0)),
                                        )
                                        .clicked()
                                    {
                                        if let Some(n) = studio.scene.node_by_id_mut(nid) {
                                            n.visible = !n.visible;
                                            studio.dirty = true;
                                            studio.bump_scene_revision();
                                        }
                                    }
                                    if ui
                                        .selectable_label(selected, format!("{icon} {name}"))
                                        .clicked()
                                    {
                                        studio.select_single_node(nid);
                                    }
                                });
                            }
                        }
                    });
            });
    });
}

pub fn render_spline_window(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    actions: &mut Vec<StudioAction>,
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                let splines: Vec<(u32, String)> = studio
                    .scene
                    .nodes
                    .iter()
                    .filter(|n| n.kind == NodeKind::Spline3D)
                    .map(|n| (n.id, n.name.clone()))
                    .collect();

                let active_spline_id = studio
                    .selected_node_id
                    .filter(|id| {
                        studio
                            .scene
                            .node_by_id(*id)
                            .is_some_and(|n| n.kind == NodeKind::Spline3D)
                    })
                    .or_else(|| splines.first().map(|(id, _)| *id));

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} Spline Path", icons::ACTIVITY))
                            .size(11.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new(icons::PLUS).size(11.0))
                                    .fill(Palette::BG_SURFACE)
                                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(vec2(22.0, 20.0)),
                            )
                            .on_hover_text("Create Spline3D")
                            .clicked()
                        {
                            studio.push_undo();
                            let nid = studio.scene.add_node(NodeKind::Spline3D, None);
                            studio.select_single_node(nid);
                            studio.dirty = true;
                            studio.bump_scene_revision();
                            actions.push(StudioAction::FocusNode(nid));
                        }
                    });
                });

                ui.add_space(4.0);
                let Some(sid) = active_spline_id else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("No Spline3D in scene.")
                                .size(11.0)
                                .color(Palette::TEXT_MUTED),
                        );
                        ui.add_space(6.0);
                        if ui
                            .button(RichText::new(format!("{} Create Spline3D", icons::PLUS)).size(11.0))
                            .clicked()
                        {
                            studio.push_undo();
                            let nid = studio.scene.add_node(NodeKind::Spline3D, None);
                            studio.select_single_node(nid);
                            studio.dirty = true;
                            studio.bump_scene_revision();
                            actions.push(StudioAction::FocusNode(nid));
                        }
                    });
                    return;
                };

                ScrollArea::vertical()
                    .id_salt("bbe_spline_panel_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut changed = false;
                        if let Some(node) = studio.scene.node_by_id_mut(sid) {
                            let arc_len = crate::spline::spline_arc_length(&node.spline);
                            ui.label(
                                RichText::new(format!("PROFILE · {arc_len:.1}m"))
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                for prof in crate::model::SplineProfile::all() {
                                    let active = node.spline.profile == prof;
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(prof.label()).size(9.5).color(
                                                    if active {
                                                        Palette::TEXT_PRIMARY
                                                    } else {
                                                        Palette::TEXT_MUTED
                                                    },
                                                ),
                                            )
                                            .fill(if active {
                                                Palette::BG_ACTIVE
                                            } else {
                                                Palette::BG_SURFACE
                                            })
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if active {
                                                    Palette::ACCENT
                                                } else {
                                                    Palette::BORDER
                                                },
                                            ))
                                            .corner_radius(CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        node.spline.profile = prof;
                                        changed = true;
                                    }
                                }
                            });

                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("SHAPE PRESETS")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                for preset in crate::spline::SplinePreset::all() {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(preset.label())
                                                    .size(9.5)
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .fill(Palette::BG_SURFACE)
                                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                            .corner_radius(CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        preset.apply(&mut node.spline);
                                        changed = true;
                                    }
                                }
                            });

                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Width").size(10.0).color(Palette::TEXT_MUTED));
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut node.spline.width)
                                            .speed(0.05)
                                            .range(0.05..=20.0)
                                            .suffix("m"),
                                    )
                                    .changed();
                                ui.label(RichText::new("Thick").size(10.0).color(Palette::TEXT_MUTED));
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut node.spline.thickness)
                                            .speed(0.02)
                                            .range(0.02..=10.0)
                                            .suffix("m"),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Color").size(10.0).color(Palette::TEXT_MUTED));
                                changed |= ui.color_edit_button_rgb(&mut node.spline.color).changed();
                                changed |= ui.checkbox(&mut node.spline.cast_shadows, "Shadows").changed();
                            });
                            ui.horizontal(|ui| {
                                changed |= ui.checkbox(&mut node.spline.closed, "Closed").changed();
                                changed |= ui
                                    .checkbox(&mut node.spline.generate_collider, "Collider")
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("Subdivide").clicked() && node.spline.points.len() >= 2 && node.spline.points.len() < 48 {
                                    let mut next = Vec::with_capacity(node.spline.points.len() * 2);
                                    for w in node.spline.points.windows(2) {
                                        next.push(w[0]);
                                        next.push([
                                            (w[0][0] + w[1][0]) * 0.5,
                                            (w[0][1] + w[1][1]) * 0.5,
                                            (w[0][2] + w[1][2]) * 0.5,
                                        ]);
                                    }
                                    if let Some(&last) = node.spline.points.last() {
                                        next.push(last);
                                    }
                                    node.spline.points = next;
                                    changed = true;
                                }
                                if ui.small_button("Reverse").clicked() {
                                    node.spline.points.reverse();
                                    changed = true;
                                }
                                if ui.small_button("Flat Y").clicked() {
                                    let y0 = node.spline.points.first().map(|p| p[1]).unwrap_or(0.0);
                                    for p in &mut node.spline.points {
                                        p[1] = y0;
                                    }
                                    changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Tension").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                changed |= ui
                                    .add(egui::Slider::new(&mut node.spline.tension, 0.0..=1.0))
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Subdivs").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut node.spline.subdivisions)
                                            .range(2..=64),
                                    )
                                    .changed();
                            });

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("POINTS ({})", node.spline.points.len()))
                                        .size(9.0)
                                        .strong()
                                        .color(Palette::TEXT_MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button(RichText::new(icons::PLUS).size(10.0))
                                            .on_hover_text("Append Control Point")
                                            .clicked()
                                        {
                                            let last = node
                                                .spline
                                                .points
                                                .last()
                                                .copied()
                                                .unwrap_or([0.0, 0.0, 0.0]);
                                            node.spline
                                                .points
                                                .push([last[0] + 2.0, last[1], last[2]]);
                                            changed = true;
                                        }
                                    },
                                );
                            });

                            let mut remove_idx: Option<usize> = None;
                            let can_remove = node.spline.points.len() > 2;
                            for (idx, pt) in node.spline.points.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("#{idx}"))
                                            .size(9.5)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    changed |= ui
                                        .add(egui::DragValue::new(&mut pt[0]).speed(0.1).prefix("x "))
                                        .changed();
                                    changed |= ui
                                        .add(egui::DragValue::new(&mut pt[1]).speed(0.1).prefix("y "))
                                        .changed();
                                    changed |= ui
                                        .add(egui::DragValue::new(&mut pt[2]).speed(0.1).prefix("z "))
                                        .changed();
                                    if can_remove
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(icons::TRASH_2).size(10.0),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                    {
                                        remove_idx = Some(idx);
                                    }
                                });
                            }
                            if let Some(idx) = remove_idx {
                                node.spline.points.remove(idx);
                                changed = true;
                            }
                        }
                        if changed {
                            studio.dirty = true;
                            studio.bump_scene_revision();
                        }
                    });
            });
    });
}
