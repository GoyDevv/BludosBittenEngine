#![deny(warnings)]

pub mod animator;
mod bottom_dock;
pub mod color_picker;
pub mod dock;
pub mod explorer;
pub mod file_browser;
pub mod icons;
pub mod modal;
pub mod model;
mod playtest;
mod properties;
pub mod settings;
pub mod shader_studio;
pub mod studio;
pub mod foliage;
pub mod navmesh_ui;
pub mod spline;
pub mod water;
pub mod world_panel;
pub mod theme;
pub mod ui_mode;
pub mod viewport;

pub use animator::{AnimatorState, AnimatorViewMode, apply_animator_pose_to_scene, capture_auto_keyframe_for_node};
pub use color_picker::{
    ActiveColorPicker, ColorPickerOutcome, ColorTarget, ColorWheelPickerState, hsv_to_rgb,
    rgb_to_hsv,
};
pub use explorer::CREATE_NODE_CATEGORIES;
pub use modal::{
    MODAL_FOOTER_H, MODAL_TITLEBAR_H, ModalOutcome, modal_pos_id, modal_rect_id,
    show_draggable_modal,
};
pub use model::*;
pub use studio::{
    BbeStudioUi, ProjectLoadStage, BottomTab, ConsoleEntry, ConsoleLevel, DockRects, DockSplitter, ImportRequestKind,
    PanelLayoutState, ScriptTab, SettingsTab, ExportGameTarget, StudioAction, StudioFrameOutput, compute_dock_rects,
};
pub use theme::{DockMetrics, Palette, apply_studio_theme};
pub use ui_mode::UiGizmoMode;

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_renderer::vulkan_live::LiveSceneParams;
    use egui::{RawInput, Rect, pos2, vec2};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_storage_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("bbe_editor_ui_test_{tag}_{nanos}"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn run_headless_frame(
        studio: &mut BbeStudioUi,
        ctx: &egui::Context,
        screen_px: [u32; 2],
        ppp: f32,
    ) -> StudioFrameOutput {
        let mut raw = RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(screen_px[0] as f32 / ppp, screen_px[1] as f32 / ppp),
        ));
        let mut frame_out = StudioFrameOutput {
            viewport_rect_px: None,
            wants_keyboard: false,
            actions: Vec::new(),
        };
        let _ = ctx.run(raw, |c| {
            frame_out = studio.update_frame(c, screen_px, ppp, 60.0, "Vulkan", 0.4, 0.2);
        });
        frame_out
    }

    #[test]
    fn script_node_attachment_and_reparent_cycle_rejection() {
        let mut doc = SceneDocument::from_template("ReparentTest", "empty_3d");
        let env_id = doc.environment_id().expect("env");
        let cube_a = doc.add_node(NodeKind::Cube, Some(env_id));
        let cube_b = doc.add_node(NodeKind::Cube, Some(cube_a));
        let script_id = doc.add_node(NodeKind::Script, Some(cube_b));

        let script_node = doc.node_by_id(script_id).expect("script node");
        assert_eq!(script_node.kind, NodeKind::Script);
        assert!(script_node.kind.is_script());
        assert_eq!(script_node.parent_id, Some(cube_b));
        assert!(bbe_bb::compile_source(&script_node.script_source).is_ok());

        assert!(!doc.can_reparent(env_id, cube_a));
        assert!(!doc.can_reparent(cube_a, cube_a));
        assert!(!doc.can_reparent(cube_a, cube_b));
        assert!(!doc.can_reparent(cube_a, script_id));
        assert!(!doc.reparent_node(cube_a, script_id));

        assert!(doc.can_reparent(script_id, cube_a));
        assert!(doc.reparent_node(script_id, cube_a));
        assert_eq!(doc.node_by_id(script_id).unwrap().parent_id, Some(cube_a));
    }

    #[test]
    fn create_node_categories_cover_all_addable_kinds() {
        let mut all_listed = Vec::new();
        for (_, kinds) in CREATE_NODE_CATEGORIES {
            all_listed.extend_from_slice(kinds);
        }
        assert_eq!(CREATE_NODE_CATEGORIES.len(), 8);
        for kind in [
            NodeKind::Node3D,
            NodeKind::Skeleton3D,
            NodeKind::Bone3D,
            NodeKind::AnimationPlayer,
            NodeKind::CharacterBody3D,
            NodeKind::Joint3D,
            NodeKind::SpawnPoint,
            NodeKind::NavigationRegion3D,
            NodeKind::AudioListener3D,
            NodeKind::Billboard3D,
            NodeKind::WaterVolume3D,
            NodeKind::Spline3D,
            NodeKind::FogVolume3D,
            NodeKind::VolumetricCloud3D,
            NodeKind::Occluder3D,
            NodeKind::WindZone3D,
            NodeKind::AreaLight,
            NodeKind::Cube,
            NodeKind::Sphere,
            NodeKind::Cylinder,
            NodeKind::Capsule,
            NodeKind::Plane,
            NodeKind::Camera,
            NodeKind::AudioSource,
            NodeKind::TriggerZone,
            NodeKind::ParticleEmitter,
            NodeKind::SunLight,
            NodeKind::PointLight,
            NodeKind::SpotLight,
            NodeKind::Script,
            NodeKind::Sprite2D,
            NodeKind::Camera2D,
            NodeKind::Tilemap2D,
        ] {
            assert!(
                all_listed.contains(&kind),
                "Missing {:?} in CREATE_NODE_CATEGORIES",
                kind
            );
        }
    }

    #[test]
    fn dock_layout_clamping_prevents_overlap() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(480.0, 300.0));
        let layout = PanelLayoutState {
            explorer_width: 360.0,
            properties_width: 420.0,
            bottom_dock_height: 280.0,
            active_splitter: None,
        };
        let rects = compute_dock_rects(area, &layout, false, false, true);
        assert!(rects.left_rect.right() <= rects.vp_rect.left());
        assert!(rects.vp_rect.right() <= rects.right_rect.left());
        assert!(rects.vp_rect.width() >= DockMetrics::VIEWPORT_MIN_W - 1.0);
        assert!(rects.vp_rect.height() >= DockMetrics::VIEWPORT_MIN_H - 1.0);
        let dr = rects.dock_rect.expect("dock rect");
        assert!(rects.vp_rect.bottom() <= dr.top());
    }

    #[test]
    fn modal_state_and_back_button_chain() {
        let root = temp_storage_dir("back_chain");
        let mut studio = BbeStudioUi::new(root.clone());
        let ctx = egui::Context::default();
        let mut actions = Vec::new();

        assert!(!studio.any_modal_open());
        assert!(!studio.handle_back_pressed(&ctx, &mut actions));

        studio
            .storage
            .create_project("BackTest", "empty_3d")
            .expect("create");
        studio.open_project("BackTest");
        studio.bottom_expanded = true;
        studio.playtest_running = true;
        studio.settings_modal = true;
        studio.open_create_node_modal();
        assert!(studio.any_modal_open());

        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(!studio.add_node_popup_open);
        assert!(studio.settings_modal);

        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(!studio.settings_modal);
        assert!(!studio.any_modal_open());

        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(!studio.playtest_running);

        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(!studio.bottom_expanded);

        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(studio.confirm_quit_open);
        assert!(studio.any_modal_open());
        assert!(studio.active_project.is_some());

        assert!(studio.handle_back_pressed(&ctx, &mut actions));
        assert!(!studio.confirm_quit_open);
        assert!(!studio.any_modal_open());

        studio.active_project = None;
        assert!(!studio.handle_back_pressed(&ctx, &mut actions));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn storage_roundtrip_projects_scenes_and_prefabs() {
        let root = temp_storage_dir("storage");
        let storage = StorageManager::new(root.clone());

        let settings = storage
            .create_project("AlphaGame", "3d_physics")
            .expect("create project");
        assert_eq!(settings.app_name, "AlphaGame");
        assert!(storage.create_project("AlphaGame", "empty_3d").is_err());
        assert!(storage.list_projects().contains(&"AlphaGame".to_string()));
        assert!(storage.list_scenes("AlphaGame").contains(&"Main".to_string()));

        let mut loaded = storage.load_scene("AlphaGame", "Main").expect("load scene");
        loaded.post_process.bloom_enabled = true;
        loaded.post_process.dof_enabled = true;
        loaded.post_process.motion_blur_enabled = true;
        let cube_id = loaded.add_node(NodeKind::Cube, None);
        storage
            .save_scene("AlphaGame", "Level2", &loaded)
            .expect("save scene");
        let reloaded = storage
            .load_scene("AlphaGame", "Level2")
            .expect("reload scene");
        assert!(reloaded.post_process.bloom_enabled);
        assert!(reloaded.post_process.dof_enabled);
        assert!(reloaded.post_process.motion_blur_enabled);
        assert!(reloaded.node_by_id(cube_id).is_some());

        let prefab_node = reloaded.node_by_id(cube_id).unwrap().clone();
        storage
            .save_prefab("AlphaGame", "CratePrefab", &prefab_node)
            .expect("save prefab");
        assert!(
            storage
                .list_prefabs("AlphaGame")
                .contains(&"CratePrefab".to_string())
        );
        let loaded_prefab = storage
            .load_prefab("AlphaGame", "CratePrefab")
            .expect("load prefab");
        assert_eq!(loaded_prefab.kind, NodeKind::Cube);

        storage
            .delete_prefab("AlphaGame", "CratePrefab")
            .expect("delete prefab");
        assert!(
            !storage
                .list_prefabs("AlphaGame")
                .contains(&"CratePrefab".to_string())
        );

        storage
            .delete_scene("AlphaGame", "Level2")
            .expect("delete scene");
        assert!(
            !storage
                .list_scenes("AlphaGame")
                .contains(&"Level2".to_string())
        );

        storage
            .delete_project("AlphaGame")
            .expect("delete project");
        assert!(!storage.list_projects().contains(&"AlphaGame".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn headless_egui_modes_docks_ui_overlay_and_playtest() {
        let root = temp_storage_dir("headless");
        let mut studio = BbeStudioUi::new(root.clone());
        let ctx = egui::Context::default();
        let screen = [1920, 1080];
        let ppp = 1.5;

        let pm_out = run_headless_frame(&mut studio, &ctx, screen, ppp);
        assert_eq!(pm_out.viewport_rect_px, Some([0.0, 0.0, 0.0, 0.0]));

        studio
            .storage
            .create_project("DemoProj", "day_night")
            .expect("create project");
        studio.open_project("DemoProj");

        let edit_3d_full = run_headless_frame(&mut studio, &ctx, screen, ppp);
        let r_full = edit_3d_full.viewport_rect_px.expect("3D viewport rect");
        assert!(r_full[2] > 200.0 && r_full[3] > 200.0);

        studio.explorer_minimized = true;
        studio.properties_minimized = true;
        let edit_3d_min = run_headless_frame(&mut studio, &ctx, screen, ppp);
        let r_min = edit_3d_min
            .viewport_rect_px
            .expect("minimized 3D viewport rect");
        assert!(r_min[2] > r_full[2]);

        studio.explorer_minimized = false;
        studio.properties_minimized = false;
        studio.workspace_mode = WorkspaceMode::Mode2D;
        let edit_2d = run_headless_frame(&mut studio, &ctx, screen, ppp);
        assert_eq!(edit_2d.viewport_rect_px, Some([0.0, 0.0, 0.0, 0.0]));

        studio.workspace_mode = WorkspaceMode::Mode3D;
        studio.playtest_running = true;
        studio.playtest_window_mode = PlaytestWindowMode::Fullscreen;
        let pt_full = run_headless_frame(&mut studio, &ctx, screen, ppp);
        assert_eq!(pt_full.viewport_rect_px, Some([0.0, 0.0, 1920.0, 1080.0]));

        studio.playtest_window_mode = PlaytestWindowMode::Windowed;
        let pt_win = run_headless_frame(&mut studio, &ctx, screen, ppp);
        let r_win = pt_win.viewport_rect_px.expect("windowed playtest rect");
        assert!(r_win[2] > 100.0 && r_win[3] > 80.0);

        let mut live = LiveSceneParams::default();
        studio.scene.post_process.tonemap_mode = 2;
        studio.scene.post_process.dof_enabled = true;
        studio.scene.post_process.dof_aperture = 0.6;
        studio.scene.post_process.motion_blur_enabled = true;
        studio.scene.post_process.motion_blur_intensity = 0.4;
        studio.sync_to_live_params(&mut live);
        assert_eq!(live.tonemap_mode, 2);
        assert!((live.dof_aperture - 0.6).abs() < 1e-4);
        assert!((live.motion_blur_intensity - 0.4).abs() < 1e-4);
        assert!(!live.objects.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn effectively_visible_respects_ancestors_and_cycles() {
        let mut doc = SceneDocument::from_template("VisTest", "empty_3d");
        let gui_id = doc.add_node(NodeKind::Node3D, None);
        let frame_id = doc.add_node(NodeKind::Node3D, Some(gui_id));
        let btn_id = doc.add_node(NodeKind::Cube, Some(frame_id));
        let cube_id = doc.add_node(NodeKind::Cube, None);

        assert!(doc.is_effectively_visible(gui_id));
        assert!(doc.is_effectively_visible(frame_id));
        assert!(doc.is_effectively_visible(btn_id));
        assert!(doc.is_effectively_visible(cube_id));

        doc.node_by_id_mut(frame_id).unwrap().visible = false;
        assert!(!doc.is_effectively_visible(frame_id));
        assert!(!doc.is_effectively_visible(btn_id));
        assert!(doc.is_effectively_visible(gui_id));

        doc.node_by_id_mut(frame_id).unwrap().visible = true;
        doc.node_by_id_mut(gui_id).unwrap().visible = false;
        assert!(!doc.is_effectively_visible(btn_id));

        doc.node_by_id_mut(gui_id).unwrap().visible = true;
        doc.node_by_id_mut(frame_id).unwrap().parent_id = Some(btn_id);
        assert!(!doc.is_effectively_visible(btn_id));
        assert!(!doc.is_effectively_visible(999_999));
    }

    #[test]
    fn start_playtest_resets_window_mode_to_fullscreen_and_stop_releases_inputs() {
        let root = temp_storage_dir("playtest_reset");
        let mut studio = BbeStudioUi::new(root.clone());
        studio.playtest_window_mode = PlaytestWindowMode::Windowed;

        let mut blocked_actions = Vec::new();
        studio.start_playtest(&mut blocked_actions);
        assert!(!studio.playtest_running);
        assert!(studio.missing_camera_modal);
        assert!(blocked_actions.is_empty());

        let cam_id = studio.scene.add_node(NodeKind::Camera, None);
        if let Some(cam) = studio.scene.node_by_id_mut(cam_id) {
            cam.camera.is_active = true;
        }
        studio.missing_camera_modal = false;

        let mut actions = Vec::new();
        studio.start_playtest(&mut actions);
        assert!(studio.playtest_running);
        assert!(studio.game_mode_active);
        assert!(!studio.playtest_paused);
        // Docked in the Game tab by default; user can switch to Fullscreen via the tab button.
        assert_eq!(studio.playtest_window_mode, PlaytestWindowMode::Windowed);
        assert!(actions.contains(&StudioAction::StartPlaytest));

        studio.joystick_axis = [0.75, -0.5];
        studio.pressed_ui_buttons.insert(42);
        let mut stop_actions = Vec::new();
        studio.stop_playtest(&mut stop_actions);
        assert!(!studio.playtest_running);
        assert!(studio.pressed_ui_buttons.is_empty());
        assert_eq!(studio.joystick_axis, [0.0, 0.0]);
        assert!(stop_actions.contains(&StudioAction::StopPlaytest));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ao_disabled_syncs_zero_intensity() {
        let root = temp_storage_dir("ao_sync");
        let mut studio = BbeStudioUi::new(root.clone());
        let mut live = LiveSceneParams::default();

        studio.scene.post_process.ao_enabled = false;
        studio.scene.post_process.ao_intensity = 1.4;
        studio.sync_to_live_params(&mut live);
        assert_eq!(live.ao_intensity, 0.0);

        studio.scene.post_process.ao_enabled = true;
        studio.scene.post_process.ao_intensity = 0.85;
        studio.sync_to_live_params(&mut live);
        assert!((live.ao_intensity - 0.85).abs() < 1e-5);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sync_emissive_sun_color_fog_and_spotlight() {
        let root = temp_storage_dir("sync_new_features");
        let mut studio = BbeStudioUi::new(root.clone());

        let legacy_env_json = r#"{"sky_mode":1,"time_of_day":10.5,"turbidity":2.0,"atmosphere":0.45,"sun_angle":38.0,"gi_intensity":1.0,"exposure":0.95}"#;
        let legacy_env: EnvironmentSettings =
            serde_json::from_str(legacy_env_json).expect("legacy env json must deserialize");
        assert!(!legacy_env.fog_enabled);
        assert_eq!(legacy_env.fog_color, [0.68, 0.76, 0.86]);
        assert!((legacy_env.fog_density - 0.025).abs() < 1e-6);

        studio.scene.environment.fog_enabled = true;
        studio.scene.environment.fog_color = [0.4, 0.5, 0.6];
        studio.scene.environment.fog_density = 0.08;

        let cube_id = studio.add_node_and_select(NodeKind::Cube);
        if let Some(cube) = studio.scene.node_by_id_mut(cube_id) {
            cube.material.base_color = [0.5, 0.25, 1.0];
            cube.material.emissive = 2.0;
        }

        let sun_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::SunLight)
            .map(|n| n.id)
            .unwrap_or_else(|| studio.add_node_and_select(NodeKind::SunLight));
        if let Some(sun) = studio.scene.node_by_id_mut(sun_id) {
            sun.light.color = [1.0, 0.72, 0.45];
        }

        let spot_id = studio.add_node_and_select(NodeKind::SpotLight);
        if let Some(spot) = studio.scene.node_by_id_mut(spot_id) {
            spot.transform.rotation_deg = [90.0, 0.0, 0.0];
            spot.light.spot_angle_deg = 42.0;
        }

        let point_id = studio.add_node_and_select(NodeKind::PointLight);

        let mut live = LiveSceneParams::default();
        studio.sync_to_live_params(&mut live);

        assert!(live.fog_enabled);
        assert_eq!(live.fog_color, [0.4, 0.5, 0.6]);
        assert!((live.fog_density - 0.08).abs() < 1e-6);
        assert_eq!(live.sun_color, [1.0, 0.72, 0.45]);

        let synced_cube = live
            .objects
            .iter()
            .find(|o| o.id == cube_id as u64)
            .expect("synced cube");
        assert!((synced_cube.emissive[0] - 1.0).abs() < 1e-5);
        assert!((synced_cube.emissive[1] - 0.5).abs() < 1e-5);
        assert!((synced_cube.emissive[2] - 2.0).abs() < 1e-5);

        let synced_spot = live
            .lights
            .iter()
            .find(|l| l.id == spot_id as u64)
            .expect("synced spotlight");
        assert!((synced_spot.spot_angle_deg - 42.0).abs() < 1e-5);
        assert!(synced_spot.direction[0].abs() < 1e-4);
        assert!(synced_spot.direction[1].abs() < 1e-4);
        assert!((synced_spot.direction[2] + 1.0).abs() < 1e-4);

        let synced_point = live
            .lights
            .iter()
            .find(|l| l.id == point_id as u64)
            .expect("synced point light");
        assert_eq!(synced_point.direction, [0.0, -1.0, 0.0]);
        assert_eq!(synced_point.spot_angle_deg, 0.0);

        if let Some(sun) = studio.scene.node_by_id_mut(sun_id) {
            sun.visible = false;
        }
        studio.sync_to_live_params(&mut live);
        assert!(!live.sun_enabled);
        assert_eq!(live.sun_color, [1.0, 0.96, 0.90]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_3d_scene_clean_grid_syntax_ok_and_icons_loaded() {
        assert!(icons::ICON_COUNT >= 500);
        assert_eq!(icons::ALL_ICONS.len(), icons::ICON_COUNT);

        let doc = SceneDocument::default_3d();
        assert_eq!(doc.nodes.len(), 4);
        assert!(doc.nodes.iter().any(|n| n.kind == NodeKind::Environment));
        assert!(doc.nodes.iter().any(|n| n.kind == NodeKind::SunLight));
        assert!(doc
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Plane && n.name == "Floor"));
        assert!(doc
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Cube && n.name == "HeroCube"));
        assert!(doc.post_process.bloom_enabled);
        assert!(doc.post_process.ao_enabled);
        assert!(doc.post_process.vignette_enabled);
        assert!(!doc.post_process.sharpen_enabled);

        let compiled = bbe_bb::compile_source(&doc.main_script);
        assert!(
            compiled.is_ok(),
            "default_3d main_script must compile with 0 errors: {:?}",
            compiled.err()
        );

        let root = temp_storage_dir("icons_and_syntax");
        let mut studio = BbeStudioUi::new(root.clone());
        assert!(studio.syntax_diagnostics.is_empty());
        studio
            .storage
            .create_project("IconTest", "empty_3d")
            .expect("create project");
        studio.open_project("IconTest");
        studio.bottom_expanded = true;
        studio.bottom_tab = BottomTab::Output;
        let ctx = egui::Context::default();
        let out = run_headless_frame(&mut studio, &ctx, [1920, 1080], 1.5);
        assert!(out.viewport_rect_px.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn color_wheel_hsv_roundtrip_and_picker_modal() {
        let samples = [
            [1.0_f32, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.23, 0.51, 0.96],
            [0.92, 0.92, 0.95],
            [0.05, 0.05, 0.05],
        ];
        for rgb in samples {
            let (h, s, v) = rgb_to_hsv(rgb);
            let out = hsv_to_rgb(h, s, v);
            for i in 0..3 {
                assert!(
                    (rgb[i] - out[i]).abs() < 1e-4,
                    "mismatch for {:?} -> {:?}",
                    rgb,
                    out
                );
            }
        }

        let root = temp_storage_dir("color_picker_modal");
        let mut studio = BbeStudioUi::new(root.clone());
        studio
            .storage
            .create_project("ColorTest", "empty_3d")
            .expect("create project");
        studio.open_project("ColorTest");
        let cube_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Cube)
            .unwrap()
            .id;
        studio.open_color_picker(
            "Albedo Color",
            ColorTarget::NodeBaseColor(cube_id),
            [0.23, 0.51, 0.96],
        );
        assert!(studio.color_picker.is_some());
        let ctx = egui::Context::default();
        let out = run_headless_frame(&mut studio, &ctx, [1600, 720], 2.0);
        assert!(out.viewport_rect_px.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn storage_rename_and_duplicate_project() {
        let root = temp_storage_dir("rename_dup");
        let storage = StorageManager::new(root.clone());
        storage
            .create_project("AlphaGame", "empty_3d")
            .expect("create alpha");
        assert!(!storage.project_is_2d("AlphaGame"));
        let dup = storage.duplicate_project("AlphaGame").expect("duplicate");
        assert_eq!(dup, "AlphaGame Copy");
        assert!(storage.list_projects().contains(&"AlphaGame Copy".to_string()));
        storage
            .rename_project("AlphaGame Copy", "BetaGame")
            .expect("rename");
        let list = storage.list_projects();
        assert!(list.contains(&"BetaGame".to_string()));
        assert!(!list.contains(&"AlphaGame Copy".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn legacy_scene_json_without_new_fields_loads_and_migrates_old_script() {
        let dir = std::env::temp_dir().join("bbe_test_legacy_scene_v2");
        let _ = std::fs::remove_dir_all(&dir);
        let storage = StorageManager::new(dir.clone());
        let proj_scenes = dir.join("projects").join("LegacyProj").join("scenes");
        std::fs::create_dir_all(&proj_scenes).unwrap();
        let legacy_json = r#"{
            "name": "Main",
            "next_node_id": 4,
            "main_script": "fn on_once() {\n    let ready = 1;\n}\nfn on_repeat(dt: f32) {\n    let step = dt * 1.0;\n}\n",
            "environment": {
                "sky_mode": 1,
                "time_of_day": 10.5,
                "turbidity": 2.0,
                "atmosphere": 0.45,
                "sun_angle": 38.0,
                "gi_intensity": 1.0,
                "exposure": 0.95
            },
            "nodes": [
                {
                    "id": 1,
                    "parent_id": null,
                    "name": "Environment",
                    "kind": "Environment",
                    "visible": true
                },
                {
                    "id": 2,
                    "parent_id": 1,
                    "name": "MyCustomCube",
                    "kind": "Cube",
                    "visible": true,
                    "material": {
                        "base_color": [0.9, 0.2, 0.1],
                        "metallic": 0.5,
                        "roughness": 0.3
                    }
                }
            ]
        }"#;
        std::fs::write(proj_scenes.join("Main.json"), legacy_json).unwrap();
        let doc = storage
            .load_scene("LegacyProj", "Main")
            .expect("legacy scene must load");
        assert!(doc.nodes.iter().any(|n| n.name == "MyCustomCube"));
        assert!(doc.main_script.contains("on repeat(dt: num)"));
        assert!(doc.main_script.contains("let ready = 1;"));
        assert!(!doc.main_script.contains("dt: f32"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_errors_populate_diagnostics_without_spamming_console() {
        let dir = std::env::temp_dir().join("bbe_test_output_errs");
        let _ = std::fs::remove_dir_all(&dir);
        let mut studio = BbeStudioUi::new(dir.clone());
        let initial_logs = studio.console_logs.len();
        studio.scene.main_script = "fn bad(x: f32) { let y = x + 1.0 }".to_string();
        studio.refresh_syntax_check();
        assert!(!studio.syntax_diagnostics.is_empty());
        assert_eq!(studio.console_logs.len(), initial_logs);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_headless_frame_with_events(
        studio: &mut BbeStudioUi,
        ctx: &egui::Context,
        screen_px: [u32; 2],
        ppp: f32,
        events: Vec<egui::Event>,
    ) -> (StudioFrameOutput, egui::FullOutput) {
        let mut raw = RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(screen_px[0] as f32 / ppp, screen_px[1] as f32 / ppp),
        ));
        raw.events = events;
        let mut frame_out = StudioFrameOutput {
            viewport_rect_px: None,
            wants_keyboard: false,
            actions: Vec::new(),
        };
        let full_output = ctx.run(raw, |c| {
            frame_out = studio.update_frame(c, screen_px, ppp, 60.0, "Vulkan", 0.4, 0.2);
        });
        (frame_out, full_output)
    }

    fn click_point(
        studio: &mut BbeStudioUi,
        ctx: &egui::Context,
        screen_px: [u32; 2],
        ppp: f32,
        pt: egui::Pos2,
    ) -> StudioFrameOutput {
        let _ = run_headless_frame_with_events(
            studio,
            ctx,
            screen_px,
            ppp,
            vec![egui::Event::PointerMoved(pt)],
        );
        let _ = run_headless_frame_with_events(
            studio,
            ctx,
            screen_px,
            ppp,
            vec![
                egui::Event::PointerMoved(pt),
                egui::Event::PointerButton {
                    pos: pt,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (out, _) = run_headless_frame_with_events(
            studio,
            ctx,
            screen_px,
            ppp,
            vec![
                egui::Event::PointerMoved(pt),
                egui::Event::PointerButton {
                    pos: pt,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        out
    }

    fn collect_shape_texts(shapes: &[egui::epaint::ClippedShape], out: &mut Vec<String>) {
        for clipped in shapes {
            collect_shape_text_inner(&clipped.shape, out);
        }
    }

    fn collect_shape_text_inner(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_shape_text_inner(s, out);
                }
            }
            _ => {}
        }
    }

    fn find_text_rect_in_shape(
        shape: &egui::Shape,
        needle: &str,
        container: Option<Rect>,
    ) -> Option<Rect> {
        match shape {
            egui::Shape::Text(t) if t.galley.job.text == needle => {
                let r = Rect::from_min_size(t.pos, t.galley.size());
                if container.map_or(true, |c| c.contains(r.center())) {
                    Some(r)
                } else {
                    None
                }
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    if let Some(r) = find_text_rect_in_shape(s, needle, container) {
                        return Some(r);
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn find_text_rect_in_shapes(
        shapes: &[egui::epaint::ClippedShape],
        needle: &str,
        container: Option<Rect>,
    ) -> Option<Rect> {
        for clipped in shapes {
            if let Some(r) = find_text_rect_in_shape(&clipped.shape, needle, container) {
                return Some(r);
            }
        }
        None
    }

    #[test]
    fn viewport_gizmo_and_toolbar_buttons_are_clickable() {
        let root = temp_storage_dir("vp_buttons");
        let mut studio = BbeStudioUi::new(root.clone());
        let settings = studio
            .storage
            .create_project("VpBtnTest", "empty_3d")
            .expect("create");
        studio.open_created_project(settings, "empty_3d");
        let ctx = egui::Context::default();
        let screen = [1280, 720];
        let ppp = 1.0;

        let (init, full) =
            run_headless_frame_with_events(&mut studio, &ctx, screen, ppp, Vec::new());
        let vp_px = init.viewport_rect_px.expect("vp rect");
        let vp_rect = Rect::from_min_size(pos2(vp_px[0], vp_px[1]), vec2(vp_px[2], vp_px[3]));
        let tool_rect = viewport::gizmo_toolbar_rect(vp_rect);
        let bar_rect = viewport::view_mode_bar_rect(vp_rect);

        assert_eq!(studio.gizmo_mode, GizmoMode::Select);
        let move_btn_pt = find_text_rect_in_shapes(&full.shapes, icons::MOVE, Some(tool_rect))
            .expect("Move gizmo icon must be rendered inside gizmo toolbar")
            .center();
        let move_out = click_point(&mut studio, &ctx, screen, ppp, move_btn_pt);
        assert_eq!(studio.gizmo_mode, GizmoMode::Move);
        assert!(
            !move_out.actions.iter().any(|a| matches!(
                a,
                StudioAction::TapPick3D(_, _)
                    | StudioAction::OrbitCamera(_, _)
                    | StudioAction::DragGizmo3D { .. }
            )),
            "clicking gizmo button must not trigger viewport pick/orbit: {:?}",
            move_out.actions
        );

        assert!(!studio.wireframe);
        let wire_btn_pt = find_text_rect_in_shapes(&full.shapes, icons::BOX, Some(bar_rect))
            .expect("Wireframe button must be rendered inside view mode bar")
            .center();
        let wire_out = click_point(&mut studio, &ctx, screen, ppp, wire_btn_pt);
        assert!(studio.wireframe);
        assert!(
            !wire_out.actions.iter().any(|a| matches!(
                a,
                StudioAction::TapPick3D(_, _)
                    | StudioAction::OrbitCamera(_, _)
                    | StudioAction::DragGizmo3D { .. }
            )),
            "clicking view-mode bar must not trigger viewport pick/orbit: {:?}",
            wire_out.actions
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_row_is_clickable_across_full_width() {
        let root = temp_storage_dir("explorer_row_hit");
        let mut studio = BbeStudioUi::new(root.clone());
        let settings = studio
            .storage
            .create_project("ExplorerHit", "empty_3d")
            .expect("create");
        studio.open_created_project(settings, "empty_3d");
        let sun_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::SunLight)
            .expect("SunLight")
            .id;
        assert_ne!(studio.selected_node_id, Some(sun_id));

        let ctx = egui::Context::default();
        let screen = [1280, 720];
        let ppp = 1.0;

        let (_, full) = run_headless_frame_with_events(&mut studio, &ctx, screen, ppp, Vec::new());
        let mut sun_row_rect: Option<Rect> = None;
        for clipped in &full.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                if t.galley.job.text == "SunLight" {
                    sun_row_rect = Some(Rect::from_min_size(t.pos, t.galley.size()));
                    break;
                }
            }
        }
        let text_rect = sun_row_rect.expect("SunLight label must be rendered in Explorer");
        let area = Rect::from_min_size(pos2(6.0, 40.0), vec2(1268.0, 652.0));
        let docks = compute_dock_rects(area, &studio.panel_layout, false, false, false);
        let right_side_pt = pos2(
            docks.left_rect.left() + docks.left_rect.width() * 0.72,
            text_rect.center().y,
        );
        assert!(right_side_pt.x > text_rect.left() + 10.0);

        let _ = click_point(&mut studio, &ctx, screen, ppp, right_side_pt);
        assert_eq!(studio.selected_node_id, Some(sun_id));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn modal_drags_only_from_titlebar_not_body() {
        let root = temp_storage_dir("modal_drag_titlebar");
        let mut studio = BbeStudioUi::new(root.clone());
        let settings = studio
            .storage
            .create_project("ModalDrag", "empty_3d")
            .expect("create");
        studio.open_created_project(settings, "empty_3d");
        studio.settings_modal = true;

        let ctx = egui::Context::default();
        let screen = [960, 540];
        let ppp = 1.0;

        let _ = run_headless_frame(&mut studio, &ctx, screen, ppp);
        let initial_rect = ctx
            .data(|d| d.get_temp::<Rect>(modal_rect_id("bbe_studio_settings_modal")))
            .expect("settings modal rect");

        let body_start = pos2(initial_rect.center().x + 40.0, initial_rect.center().y + 30.0);
        let body_end = body_start + vec2(45.0, 25.0);
        let _ = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![
                egui::Event::PointerMoved(body_start),
                egui::Event::PointerButton {
                    pos: body_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let _ = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![egui::Event::PointerMoved(body_end)],
        );
        let _ = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![egui::Event::PointerButton {
                pos: body_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let after_body_drag = ctx
            .data(|d| d.get_temp::<Rect>(modal_rect_id("bbe_studio_settings_modal")))
            .expect("after body drag rect");
        assert!(
            (after_body_drag.min - initial_rect.min).length() < 0.5,
            "dragging modal body must not move modal: before={:?}, after={:?}",
            initial_rect.min,
            after_body_drag.min
        );

        let title_start = pos2(initial_rect.left() + 60.0, initial_rect.top() + 14.0);
        let title_end = title_start + vec2(48.0, 22.0);
        let _ = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![egui::Event::PointerMoved(title_start)],
        );
        let _ = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![
                egui::Event::PointerMoved(title_start),
                egui::Event::PointerButton {
                    pos: title_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let _ = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![egui::Event::PointerMoved(title_end)],
        );
        let _ = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![egui::Event::PointerButton {
                pos: title_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let after_title_drag = ctx
            .data(|d| d.get_temp::<Rect>(modal_rect_id("bbe_studio_settings_modal")))
            .expect("after title drag rect");
        assert!(
            (after_title_drag.min.x - initial_rect.min.x) > 20.0
                && (after_title_drag.min.y - initial_rect.min.y) > 10.0,
            "dragging titlebar must move modal: before={:?}, after={:?}",
            initial_rect.min,
            after_title_drag.min
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn settings_modal_fits_landscape_mobile_and_closes_on_done() {
        let root = temp_storage_dir("settings_mobile");
        let mut studio = BbeStudioUi::new(root.clone());
        let settings = studio
            .storage
            .create_project("SettingsMobile", "empty_3d")
            .expect("create");
        studio.open_created_project(settings, "empty_3d");
        studio.settings_modal = true;

        let ctx = egui::Context::default();
        let screen = [800, 380];
        let ppp = 1.0;
        let screen_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 380.0));
        let _ = run_headless_frame(&mut studio, &ctx, screen, ppp);

        for &tab in settings::SettingsCategory::ALL {
            studio.settings_tab = tab;
            let (_, full) =
                run_headless_frame_with_events(&mut studio, &ctx, screen, ppp, Vec::new());
            let modal_rect = ctx
                .data(|d| d.get_temp::<Rect>(modal_rect_id("bbe_studio_settings_modal")))
                .expect("settings modal rect");
            assert!(
                screen_rect.contains_rect(modal_rect),
                "settings modal must fit inside 800x380 screen: {:?}",
                modal_rect
            );

            let mut texts = Vec::new();
            collect_shape_texts(&full.shapes, &mut texts);
            let done_rect = find_text_rect_in_shapes(&full.shapes, "Done", Some(modal_rect))
                .unwrap_or_else(|| {
                    panic!(
                        "Done button must be visible inside settings footer; modal_rect={:?}, texts={:?}",
                        modal_rect, texts
                    )
                });
            assert!(screen_rect.contains_rect(done_rect));
        }

        let (_, full) = run_headless_frame_with_events(&mut studio, &ctx, screen, ppp, Vec::new());
        let modal_rect = ctx
            .data(|d| d.get_temp::<Rect>(modal_rect_id("bbe_studio_settings_modal")))
            .expect("settings modal rect");
        let done_pt = find_text_rect_in_shapes(&full.shapes, "Done", Some(modal_rect))
            .expect("done button center")
            .center();
        let _ = click_point(&mut studio, &ctx, screen, ppp, done_pt);
        assert!(!studio.settings_modal);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn new_empty_3d_project_contains_floor_plane() {
        let root = temp_storage_dir("empty_3d_floor");
        let mut studio = BbeStudioUi::new(root.clone());
        let settings = studio
            .storage
            .create_project("FloorCheck", "empty_3d")
            .expect("create");
        studio.open_created_project(settings, "empty_3d");

        let floor = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.name == "Floor" && n.kind == NodeKind::Plane)
            .expect("new empty_3d project must contain Floor Plane");
        assert_eq!(floor.transform.scale, [10.0, 1.0, 10.0]);
        assert!(floor.physics.is_static);

        let reloaded = studio
            .storage
            .load_scene("FloorCheck", "Main")
            .expect("reload scene");
        assert!(
            reloaded
                .nodes
                .iter()
                .any(|n| n.name == "Floor" && n.kind == NodeKind::Plane)
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_3d_primitives_have_colliders_and_floor_static_physics() {
        for (kind, expected_shape) in [
            (NodeKind::Cube, ColliderShapeKind::Box),
            (NodeKind::Sphere, ColliderShapeKind::Sphere),
            (NodeKind::Capsule, ColliderShapeKind::Capsule),
            (NodeKind::Cylinder, ColliderShapeKind::Cylinder),
            (NodeKind::Plane, ColliderShapeKind::Plane),
        ] {
            let node = SceneNode::new(10, Some(1), kind, kind.display_name());
            assert!(node.collider.enabled, "{:?} must have collider enabled", kind);
            assert_eq!(node.collider.shape, expected_shape);
            assert!(node.mesh.cast_shadow);
            assert!(node.mesh.receive_shadows);
            assert!(!node.mesh.double_sided);
        }

        let doc = SceneDocument::from_template("Main", "empty_3d");
        let floor = doc
            .nodes
            .iter()
            .find(|n| n.name == "Floor" && n.kind == NodeKind::Plane)
            .expect("Floor");
        assert!(floor.physics.enabled);
        assert!(floor.physics.is_static);
        assert_eq!(floor.physics.body_type, BodyType3D::Static);
        assert!(floor.collider.enabled);
        assert_eq!(floor.collider.shape, ColliderShapeKind::Plane);

        let hero = doc
            .nodes
            .iter()
            .find(|n| n.name == "HeroCube" && n.kind == NodeKind::Cube)
            .expect("HeroCube");
        assert!(hero.collider.enabled);
        assert_eq!(hero.collider.shape, ColliderShapeKind::Box);
    }

    #[test]
    fn scrolled_properties_rows_stay_clipped_inside_panel() {
        let root = temp_storage_dir("props_clip");
        let mut studio = BbeStudioUi::new(root.clone());
        let settings = studio
            .storage
            .create_project("PropsClip", "empty_3d")
            .expect("create");
        studio.open_created_project(settings, "empty_3d");
        let hero_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Cube)
            .expect("HeroCube")
            .id;
        studio.selected_node_id = Some(hero_id);

        let ctx = egui::Context::default();
        let screen = [1000, 360];
        let ppp = 1.0;

        let _ = run_headless_frame(&mut studio, &ctx, screen, ppp);
        let area = Rect::from_min_size(pos2(6.0, 40.0), vec2(988.0, 292.0));
        let docks = compute_dock_rects(area, &studio.panel_layout, false, false, false);
        let props_rect = docks.right_rect;
        let scroll_pt = pos2(props_rect.center().x, props_rect.center().y + 30.0);

        let (_, full) = run_headless_frame_with_events(
            &mut studio,
            &ctx,
            screen,
            ppp,
            vec![
                egui::Event::PointerMoved(scroll_pt),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -180.0),
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );

        let header_bottom = props_rect.top() + 50.0;
        let mut checked_any = false;
        for clipped in &full.shapes {
            let mut texts = Vec::new();
            collect_shape_text_inner(&clipped.shape, &mut texts);
            for label in ["Position", "Rotation", "Scale", "Roughness", "Metallic", "RigidBody", "Collider Enabled"] {
                if texts.iter().any(|t| t == label) {
                    checked_any = true;
                    assert!(
                        clipped.clip_rect.top() >= header_bottom - 2.0,
                        "Property row '{}' clip_rect leaked above header: clip_rect={:?}, header_bottom={}",
                        label,
                        clipped.clip_rect,
                        header_bottom
                    );
                    assert!(
                        clipped.clip_rect.bottom() <= props_rect.bottom() + 2.0,
                        "Property row '{}' clip_rect leaked below panel: clip_rect={:?}, panel_bottom={}",
                        label,
                        clipped.clip_rect,
                        props_rect.bottom()
                    );
                }
            }
        }
        assert!(checked_any, "Expected at least one property row shape to be inspected");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn view_mode_bar_flush_top_right_and_cube_stacked_below() {
        let vp = Rect::from_min_size(pos2(200.0, 40.0), vec2(640.0, 400.0));
        let bar = viewport::view_mode_bar_rect(vp);
        let cube = viewport::orientation_cube_rect(vp);
        assert!((bar.right() - (vp.right() - 8.0)).abs() < 0.5);
        assert!((bar.top() - (vp.top() + 8.0)).abs() < 0.5);
        assert!((cube.right() - (vp.right() - 8.0)).abs() < 0.5);
        assert!(cube.top() >= bar.bottom() + 4.0);
    }

    #[test]
    fn create_node_modal_does_not_autofocus_search_and_confirm_quit_works() {
        let root = temp_storage_dir("create_and_quit");
        let mut studio = BbeStudioUi::new(root.clone());
        let settings = studio
            .storage
            .create_project("QuitCheck", "empty_3d")
            .expect("create");
        studio.open_created_project(settings, "empty_3d");
        studio.open_create_node_modal();
        assert!(!studio.create_node_focus_search);
        let ctx = egui::Context::default();
        let out = run_headless_frame(&mut studio, &ctx, [1280, 720], 1.0);
        assert!(!out.wants_keyboard);

        studio.add_node_popup_open = false;
        studio.confirm_quit_open = true;
        let _ = run_headless_frame(&mut studio, &ctx, [1280, 720], 1.0);
        let (_, full) = run_headless_frame_with_events(&mut studio, &ctx, [1280, 720], 1.0, Vec::new());
        let leave_pt = find_text_rect_in_shapes(&full.shapes, "Save & Leave", None)
            .expect("Save & Leave button must be rendered")
            .center();
        let _ = click_point(&mut studio, &ctx, [1280, 720], 1.0, leave_pt);
        assert!(studio.active_project.is_none());
        assert!(!studio.confirm_quit_open);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn studio_and_project_settings_modals_are_strictly_separated() {
        let root = temp_storage_dir("separated_settings");
        let mut studio = BbeStudioUi::new(root.clone());
        let proj = studio
            .storage
            .create_project("SepSettings", "empty_3d")
            .expect("create");
        studio.open_created_project(proj, "empty_3d");

        assert_eq!(
            settings::STUDIO_CATEGORIES,
            &[
                settings::SettingsCategory::General,
                settings::SettingsCategory::Viewport,
                settings::SettingsCategory::Camera,
                settings::SettingsCategory::Renderer,
                settings::SettingsCategory::Editor,
            ]
        );
        assert_eq!(
            settings::PROJECT_CATEGORIES,
            &[
                settings::SettingsCategory::Project,
                settings::SettingsCategory::Window,
                settings::SettingsCategory::InputMap,
                settings::SettingsCategory::Physics,
                settings::SettingsCategory::Audio,
                settings::SettingsCategory::Export,
            ]
        );

        let ctx = egui::Context::default();
        let screen = [1024, 600];

        studio.settings_modal = true;
        studio.settings_tab = settings::SettingsCategory::Rendering;
        let _ = run_headless_frame(&mut studio, &ctx, screen, 1.0);
        let (_, full) = run_headless_frame_with_events(&mut studio, &ctx, screen, 1.0, Vec::new());
        let mut studio_texts = Vec::new();
        collect_shape_texts(&full.shapes, &mut studio_texts);
        assert!(studio_texts.iter().any(|t| t.contains("Studio Settings")), "texts={:?}", studio_texts);
        assert!(studio_texts.iter().any(|t| t == "General"));
        assert!(studio_texts.iter().any(|t| t == "Viewport"));
        assert!(!studio_texts.iter().any(|t| t == "Rendering"));
        assert!(!studio_texts.iter().any(|t| t == "Physics"));
        assert!(!studio_texts.iter().any(|t| t == "Export"));
        assert!(!studio_texts.iter().any(|t| t.contains("Bloom")));
        assert_eq!(studio.settings_tab, settings::SettingsCategory::General);

        studio.settings_modal = false;
        studio.project_settings_open = true;
        studio.project_settings_tab = settings::SettingsCategory::General;
        let _ = run_headless_frame(&mut studio, &ctx, screen, 1.0);
        let (_, full_proj) =
            run_headless_frame_with_events(&mut studio, &ctx, screen, 1.0, Vec::new());
        let mut proj_texts = Vec::new();
        collect_shape_texts(&full_proj.shapes, &mut proj_texts);
        assert!(proj_texts.iter().any(|t| t.contains("Project Settings")), "texts={:?}", proj_texts);
        assert!(proj_texts.iter().any(|t| t == "Project"));
        assert!(!proj_texts.iter().any(|t| t == "Rendering"));
        assert!(proj_texts.iter().any(|t| t == "Physics"));
        assert!(proj_texts.iter().any(|t| t == "Export"));
        assert!(!proj_texts.iter().any(|t| t == "Viewport"));
        assert!(!proj_texts.iter().any(|t| t == "Camera"));
        assert_eq!(
            studio.project_settings_tab,
            settings::SettingsCategory::Project
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hamburger_menu_actions_panel_restore_and_import_kinds() {
        let root = temp_storage_dir("hamburger_menu");
        let mut studio = BbeStudioUi::new(root.clone());
        let proj = studio
            .storage
            .create_project("MenuCheck", "empty_3d")
            .expect("create");
        studio.open_created_project(proj, "empty_3d");

        let ctx = egui::Context::default();
        let screen = [1280, 720];

        studio.hamburger_menu_open = true;
        let _ = run_headless_frame(&mut studio, &ctx, screen, 1.0);
        let (_, full) = run_headless_frame_with_events(&mut studio, &ctx, screen, 1.0, Vec::new());
        let model_pt = find_text_rect_in_shapes(&full.shapes, "Import 3D Model (.glb / .fbx / .obj)", None)
            .expect("Import 3D Model row")
            .center();
        let _ = click_point(&mut studio, &ctx, screen, 1.0, model_pt);
        assert!(studio.pending_import_request);
        assert_eq!(studio.pending_import_kind, Some(ImportRequestKind::Model3D));
        assert_eq!(studio.take_import_request_kind(), Some(ImportRequestKind::Model3D));
        assert!(!studio.pending_import_request);
        assert!(studio.pending_import_kind.is_none());
        assert!(!studio.hamburger_menu_open);

        studio.hamburger_menu_open = true;
        let _ = run_headless_frame(&mut studio, &ctx, screen, 1.0);
        let (_, full) = run_headless_frame_with_events(&mut studio, &ctx, screen, 1.0, Vec::new());
        let pack_pt =
            find_text_rect_in_shapes(&full.shapes, "Import Asset Pack (.bbpak / .zip)", None)
                .expect("Import Asset Pack row")
                .center();
        let _ = click_point(&mut studio, &ctx, screen, 1.0, pack_pt);
        assert_eq!(
            studio.take_import_request_kind(),
            Some(ImportRequestKind::AssetPack)
        );

        studio.hamburger_menu_open = true;
        let mut back_actions = Vec::new();
        assert!(studio.handle_back_pressed(&ctx, &mut back_actions));
        assert!(!studio.hamburger_menu_open);

        assert!(studio.is_panel_open(dock::DockPanelId::Explorer));
        studio.toggle_panel(dock::DockPanelId::Explorer);
        assert!(!studio.is_panel_open(dock::DockPanelId::Explorer));
        studio.restore_panel(dock::DockPanelId::Explorer);
        assert!(studio.is_panel_open(dock::DockPanelId::Explorer));

        studio.toggle_panel(dock::DockPanelId::Properties);
        assert!(!studio.is_panel_open(dock::DockPanelId::Properties));
        studio.reset_panel_layout();
        assert!(studio.is_panel_open(dock::DockPanelId::Properties));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mesh_path_defaults_roundtrips_and_propagates_to_live_scene() {
        assert_eq!(MeshProps::default().mesh_path, None);
        let legacy: MeshProps = serde_json::from_str(
            r#"{"primitive":"Cube","cast_shadows":true,"receive_shadows":true,"double_sided":false}"#,
        )
        .expect("legacy mesh json");
        assert_eq!(legacy.mesh_path, None);

        let with_path = MeshProps {
            mesh_path: Some("assets/models/hero.glb".to_owned()),
            ..MeshProps::default()
        };
        let encoded = serde_json::to_string(&with_path).expect("encode");
        let decoded: MeshProps = serde_json::from_str(&encoded).expect("decode");
        assert_eq!(decoded.mesh_path.as_deref(), Some("assets/models/hero.glb"));

        let root = temp_storage_dir("mesh_path_live");
        let mut studio = BbeStudioUi::new(root.clone());
        let proj = studio
            .storage
            .create_project("MeshPathProj", "empty_3d")
            .expect("create");
        studio.open_created_project(proj, "empty_3d");
        let cube_id = studio.scene.add_node(NodeKind::Cube, Some(1));
        if let Some(node) = studio.scene.node_by_id_mut(cube_id) {
            node.mesh.mesh_path = Some("assets/models/hero.glb".to_owned());
        }
        studio.scene.select_node(Some(cube_id));
        studio.selected_node_id = Some(cube_id);

        let mut params = bbe_renderer::LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        let obj = params
            .objects
            .iter()
            .find(|o| o.id == cube_id as u64)
            .expect("cube object");
        assert_eq!(obj.mesh_path.as_deref(), Some("assets/models/hero.glb"));

        studio.properties_filter = "mesh".to_owned();
        let ctx = egui::Context::default();
        let _ = run_headless_frame(&mut studio, &ctx, [1280, 900], 1.0);
        let (_, full) =
            run_headless_frame_with_events(&mut studio, &ctx, [1280, 900], 1.0, Vec::new());
        let mut texts = Vec::new();
        collect_shape_texts(&full.shapes, &mut texts);
        assert!(
            texts.iter().any(|t| t.contains("hero.glb")),
            "expected hero.glb in {:?}",
            texts
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn wave_1c_camera_3d_and_diagnostics() {
        assert_eq!(NodeKind::Camera.display_name(), "Camera3D");
        let mut doc = SceneDocument::default_3d();
        assert!(doc.active_camera_3d().is_none());

        let c1 = doc.add_node(NodeKind::Camera, None);
        let c2 = doc.add_node(NodeKind::Camera, None);
        if let Some(n) = doc.node_by_id_mut(c1) {
            n.camera.is_active = false;
        }
        if let Some(n) = doc.node_by_id_mut(c2) {
            n.camera.is_active = true;
        }
        assert_eq!(doc.active_camera_3d().map(|n| n.id), Some(c2));

        if let Some(n) = doc.node_by_id_mut(c2) {
            n.visible = false;
        }
        assert_eq!(doc.active_camera_3d().map(|n| n.id), Some(c1));

        let root = temp_storage_dir("wave_1c_diags");
        let mut studio = BbeStudioUi::new(root.clone());
        studio.scene.main_script = "on once { let = }".to_string();
        studio.refresh_syntax_check();
        assert!(!studio.syntax_diagnostics.is_empty());
        assert_eq!(studio.syntax_diagnostics[0].line, 1);
        assert!(studio.syntax_diagnostics[0].col >= 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn properties_ui_renders_all_task4_material_controls_without_panic() {
        let root = temp_storage_dir("task4_props_ui");
        let mut studio = BbeStudioUi::new(root.clone());
        let proj = studio
            .storage
            .create_project("Task4PropsProj", "empty_3d")
            .expect("create");
        studio.open_created_project(proj, "empty_3d");
        let cube_id = studio.scene.add_node(NodeKind::Cube, Some(1));
        if let Some(node) = studio.scene.node_by_id_mut(cube_id) {
            node.material.uv_scale = [2.0, 3.0];
            node.material.uv_offset = [0.25, 0.5];
            node.material.cull_mode = CullMode::Front;
            node.material.normal_scale = 1.75;
            node.material.ao_map = Some("textures/ao.png".to_string());
            node.material.ao_strength = 0.8;
            node.material.metallic_map = Some("textures/metal.png".to_string());
            node.material.metallic_channel = TextureChannel::R;
            node.material.roughness_map = Some("textures/rough.png".to_string());
            node.material.roughness_channel = TextureChannel::G;
            node.material.specular = 0.65;
            node.material.shading_mode = ShadingMode::Unshaded;
            node.material.vertex_color_use_as_albedo = true;
            node.material.texture_wrap_u = TextureWrapMode::ClampToEdge;
            node.material.texture_wrap_v = TextureWrapMode::ClampToEdge;
            node.material.texture_filter = TextureFilterMode::Nearest;
        }
        studio.scene.select_node(Some(cube_id));
        studio.selected_node_id = Some(cube_id);
        studio.available_textures = vec![
            "textures/ao.png".to_string(),
            "textures/metal.png".to_string(),
            "textures/rough.png".to_string(),
        ];

        let mut params = bbe_renderer::LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        let obj = params
            .objects
            .iter()
            .find(|o| o.id == cube_id as u64)
            .expect("cube object");
        assert_eq!(obj.cull_mode, bbe_renderer::MaterialCullMode::Front);

        let ctx = egui::Context::default();
        let _ = run_headless_frame(&mut studio, &ctx, [1280, 3200], 1.0);
        let (_, full) =
            run_headless_frame_with_events(&mut studio, &ctx, [1280, 3200], 1.0, Vec::new());
        let mut texts = Vec::new();
        collect_shape_texts(&full.shapes, &mut texts);
        for expected in [
            "Normal Scale",
            "AO Map",
            "AO Strength",
            "Metallic Map",
            "Metallic Channel",
            "Roughness Map",
            "Roughness Channel",
            "Specular",
            "Shading Mode",
            "Cull Mode",
            "Vertex Color as Albedo",
            "UV Scale",
            "UV Offset",
            "Texture Repeat",
            "Texture Filter",
        ] {
            assert!(
                texts.iter().any(|t| t == expected),
                "expected '{expected}' in properties panel texts: {:?}",
                texts
            );
        }
        assert!(
            !texts.iter().any(|t| t == "Double Sided"),
            "Double Sided checkbox must be replaced by Cull Mode"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn task5_geometry_props_serde_roundtrip_and_legacy_defaults() {
        let mut geom = GeometryProps::default();
        assert_eq!(geom.material_override, None);
        assert_eq!(geom.material_overlay, None);
        assert_eq!(geom.transparency, 0.0);
        assert_eq!(geom.visibility_range_begin, 0.0);
        assert_eq!(geom.visibility_range_end, 0.0);
        assert_eq!(geom.lod_bias, 1.0);
        assert_eq!(geom.extra_cull_margin, 0.0);
        assert_eq!(geom.render_layers, 1);

        let mut ov = MaterialProps::default();
        ov.base_color = [0.2, 0.8, 0.3];
        ov.roughness = 0.25;
        let mut ol = MaterialProps::default();
        ol.alpha_mode = 2;
        ol.opacity = 0.35;
        ol.shading_mode = ShadingMode::Unshaded;
        ol.emission_strength = 0.4;
        geom.material_override = Some(ov);
        geom.material_overlay = Some(ol);
        geom.transparency = 0.3;
        geom.visibility_range_begin = 2.5;
        geom.visibility_range_end = 150.0;
        geom.lod_bias = 2.0;
        geom.extra_cull_margin = 4.5;
        geom.render_layers = (1 << 0) | (1 << 4);

        let json = serde_json::to_string(&geom).unwrap();
        let parsed: GeometryProps = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, geom);

        let legacy_node_json = r#"{"id":7,"parent_id":null,"name":"LegacyBox","kind":"Cube","visible":true,"script_source":""}"#;
        let legacy_node: SceneNode = serde_json::from_str(legacy_node_json).unwrap();
        assert_eq!(legacy_node.geometry.transparency, 0.0);
        assert_eq!(legacy_node.geometry.lod_bias, 1.0);
        assert_eq!(legacy_node.geometry.render_layers, 1);
        assert_eq!(legacy_node.geometry.material_override, None);
        assert_eq!(legacy_node.geometry.material_overlay, None);
        assert_eq!(legacy_node.camera.cull_mask, 0x000F_FFFF);
    }

    #[test]
    fn task5_geometry_properties_ui_and_sync_end_to_end() {
        let root = temp_storage_dir("task5_geom_ui");
        let mut studio = BbeStudioUi::new(root.clone());
        let project_name = "Task5GeomProj";
        let _ = studio.storage.create_project(project_name, "empty_3d");
        studio.open_project(project_name);
        let cube_id = studio.scene.add_node(NodeKind::Cube, None);
        let cam_id = studio.scene.add_node(NodeKind::Camera, None);

        if let Some(node) = studio.scene.node_by_id_mut(cube_id) {
            let mut ov = MaterialProps::default();
            ov.base_color = [0.9, 0.1, 0.2];
            ov.roughness = 0.15;
            ov.metallic = 0.85;
            ov.cull_mode = CullMode::Front;
            let mut ol = MaterialProps::default();
            ol.alpha_mode = 2;
            ol.opacity = 0.35;
            ol.shading_mode = ShadingMode::Unshaded;
            ol.emission_strength = 0.4;
            node.geometry.material_override = Some(ov);
            node.geometry.material_overlay = Some(ol);
            node.geometry.transparency = 0.25;
            node.geometry.visibility_range_begin = 1.5;
            node.geometry.visibility_range_end = 80.0;
            node.geometry.lod_bias = 2.0;
            node.geometry.extra_cull_margin = 3.0;
            node.geometry.render_layers = (1 << 0) | (1 << 3);
        }
        if let Some(cam) = studio.scene.node_by_id_mut(cam_id) {
            cam.camera.is_active = true;
            cam.camera.cull_mask = (1 << 0) | (1 << 3);
        }

        studio.playtest_running = true;
        let mut params = bbe_renderer::LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        let obj = params
            .objects
            .iter()
            .find(|o| o.id == cube_id as u64)
            .expect("cube object");
        assert_eq!(obj.base_color, [0.9, 0.1, 0.2]);
        assert!((obj.roughness - 0.15).abs() < 1e-6);
        assert!((obj.metallic - 0.85).abs() < 1e-6);
        assert_eq!(obj.cull_mode, bbe_renderer::MaterialCullMode::Front);
        assert_eq!(obj.alpha_mode, 2);
        assert!((obj.opacity - 0.75).abs() < 1e-6);
        assert!((obj.transparency - 0.25).abs() < 1e-6);
        assert!((obj.visibility_range_begin - 1.5).abs() < 1e-6);
        assert!((obj.visibility_range_end - 80.0).abs() < 1e-6);
        assert!((obj.lod_bias - 2.0).abs() < 1e-6);
        assert!((obj.extra_cull_margin - 3.0).abs() < 1e-6);
        assert_eq!(obj.render_layers, (1 << 0) | (1 << 3));
        assert_eq!(
            params.active_camera_override.unwrap().cull_mask,
            (1 << 0) | (1 << 3)
        );
        studio.playtest_running = false;

        studio.scene.select_node(Some(cube_id));
        studio.selected_node_id = Some(cube_id);
        let ctx = egui::Context::default();
        let _ = run_headless_frame(&mut studio, &ctx, [1280, 3200], 1.0);
        let (_, full) =
            run_headless_frame_with_events(&mut studio, &ctx, [1280, 3200], 1.0, Vec::new());
        let mut texts = Vec::new();
        collect_shape_texts(&full.shapes, &mut texts);
        for expected in [
            "Geometry",
            "Material Override",
            "Material Overlay",
            "Transparency",
            "Visibility Range Begin",
            "Visibility Range End",
            "LOD Bias",
            "Extra Cull Margin",
            "Render Layers",
        ] {
            assert!(
                texts.iter().any(|t| t == expected || t.ends_with(expected)),
                "expected '{expected}' in Geometry properties UI: {:?}",
                texts
            );
        }
        assert!(
            texts.iter().any(|t| t == "1") && texts.iter().any(|t| t == "20"),
            "expected layer toggle buttons 1..=20 in Geometry properties UI: {:?}",
            texts
        );

        studio.scene.select_node(Some(cam_id));
        studio.selected_node_id = Some(cam_id);
        let (_, cam_full) =
            run_headless_frame_with_events(&mut studio, &ctx, [1280, 2400], 1.0, Vec::new());
        let mut cam_texts = Vec::new();
        collect_shape_texts(&cam_full.shapes, &mut cam_texts);
        assert!(
            cam_texts.iter().any(|t| t == "Cull Mask"),
            "expected 'Cull Mask' in Camera3D properties UI: {:?}",
            cam_texts
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn animation_clip_ids_are_unique_permanent_and_retired_on_delete() {
        let mut scene = SceneDocument::default_3d();
        let root_id = scene.add_node_with_defaults(NodeKind::Node3D, None, false, false);
        let bone_id = scene.add_node_with_defaults(NodeKind::Bone3D, Some(root_id), false, false);

        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            let id = scene.generate_unique_anim_id();
            assert!(id.starts_with("anm_"));
            assert!(seen.insert(id.clone()), "collision detected: {id}");
        }

        let clip_id = scene.generate_unique_anim_id();
        let clip = AnimationClipEntry::new_empty(clip_id.clone(), "Walk");
        if let Some(root) = scene.node_by_id_mut(root_id) {
            root.has_animation_player = true;
            root.animation_player.active_clip = "Walk".to_string();
            root.animation_player.clips.push(clip);
        }

        assert_eq!(scene.resolve_animation_player_node(Some(root_id)), Some(root_id));
        assert_eq!(scene.resolve_animation_player_node(Some(bone_id)), Some(root_id));
        assert!(scene.is_valid_anim_id_for_node(root_id, &clip_id));

        if let Some(root) = scene.node_by_id_mut(root_id) {
            root.animation_player.clips.retain(|c| c.id != clip_id);
        }
        assert!(!scene.is_valid_anim_id_for_node(root_id, &clip_id));
        assert!(scene.occupied_anim_ids.contains(&clip_id));

        for _ in 0..50 {
            let next_id = scene.generate_unique_anim_id();
            assert_ne!(next_id, clip_id);
        }
    }

    #[test]
    fn anim_file_save_load_roundtrip_and_sampling() {
        let dir = temp_storage_dir("anim_roundtrip");
        let anim_path = dir.join("walk.anim");
        let mut clip = AnimationClipEntry::new_empty("anm_deadbeef".to_string(), "Walk");
        clip.fps = 30;
        clip.frame_count = 60;
        clip.is_temp = false;
        let mut track = AnimTrackData {
            target_node_id: None,
            target_name: "Torso".to_string(),
            expanded: true,
            keyframes: Vec::new(),
        };
        track.upsert_keyframe(AnimKeyframeData {
            frame: 0,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            easing: AnimEasing::Linear,
                    ..Default::default()
                });
        track.upsert_keyframe(AnimKeyframeData {
            frame: 30,
            position: [0.0, 2.0, 0.0],
            rotation_deg: [0.0, 90.0, 0.0],
            scale: [2.0, 2.0, 2.0],
            easing: AnimEasing::Linear,
                    ..Default::default()
                });
        clip.tracks.push(track);

        clip.save_anim_file(&anim_path).expect("save .anim");
        let loaded = AnimationClipEntry::load_anim_file(&anim_path).expect("load .anim");
        assert_eq!(loaded.id, "anm_deadbeef");
        assert_eq!(loaded.name, "Walk");
        assert_eq!(loaded.frame_count, 60);
        assert_eq!(loaded.tracks.len(), 1);
        let (pos, rot, scl) = loaded.tracks[0].sample_at_frame(15.0).expect("sampled");
        assert!((pos[1] - 1.0).abs() < 1e-4);
        assert!((rot[1] - 45.0).abs() < 1e-4);
        assert!((scl[0] - 1.5).abs() < 1e-4);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn selected_collider_enables_green_outline_flag_and_properties_render() {
        let root = temp_storage_dir("collider_green_outline");
        let mut studio = BbeStudioUi::new(root.clone());
        let _ = studio.storage.create_project("ColAnimProj", "empty_3d");
        studio.open_project("ColAnimProj");
        let cube_id = studio.scene.add_node_with_defaults(NodeKind::Cube, None, false, false);
        studio.scene.select_node(Some(cube_id));
        studio.selected_node_id = Some(cube_id);

        if let Some(n) = studio.scene.node_by_id_mut(cube_id) {
            n.collider.enabled = true;
            n.collider.shape = ColliderShapeKind::Box;
            n.has_animation_player = true;
            n.animation_player.clips.push(AnimationClipEntry::new_empty(
                "anm_11223344".to_string(),
                "Idle",
            ));
            n.animation_player.active_clip = "Idle".to_string();
        }

        let mut params = LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        assert!(params.selected_has_collider);

        if let Some(n) = studio.scene.node_by_id_mut(cube_id) {
            n.collider.enabled = false;
        }
        studio.sync_to_live_params(&mut params);
        assert!(!params.selected_has_collider);

        let ctx = egui::Context::default();
        let _ = run_headless_frame(&mut studio, &ctx, [1280, 3200], 1.0);
        let (_, full) =
            run_headless_frame_with_events(&mut studio, &ctx, [1280, 3200], 1.0, Vec::new());
        let mut texts = Vec::new();
        collect_shape_texts(&full.shapes, &mut texts);
        assert!(
            texts.iter().any(|t| t.contains("Animation Player")),
            "expected Animation Player section in Properties: {:?}",
            texts
        );
        assert!(
            texts.iter().any(|t| t.contains("anm_11223344")),
            "expected permanent animation clip ID in Properties: {:?}",
            texts
        );

        let _ = std::fs::remove_dir_all(&root);
    }


    #[test]
    fn animator_bottom_tab_split_mode_fullscreen_and_autokey_work() {
        let root = temp_storage_dir("animator_ui_e2e");
        let mut studio = BbeStudioUi::new(root.clone());
        let _ = studio.storage.create_project("AnimProj", "empty_3d");
        studio.open_project("AnimProj");

        let rig_id = studio
            .scene
            .add_node_with_defaults(NodeKind::Node3D, None, false, false);
        let bone_id = studio
            .scene
            .add_node_with_defaults(NodeKind::Bone3D, Some(rig_id), false, false);
        if let Some(b) = studio.scene.node_by_id_mut(bone_id) {
            b.name = "Torso".to_string();
        }
        let cid = studio.scene.generate_unique_anim_id();
        if let Some(r) = studio.scene.node_by_id_mut(rig_id) {
            r.name = "HeroRig".to_string();
            r.has_animation_player = true;
            r.animation_player.active_clip = "Idle".to_string();
            r.animation_player
                .clips
                .push(AnimationClipEntry::new_empty(cid, "Idle"));
        }

        studio.scene.select_node(Some(bone_id));
        studio.selected_node_id = Some(bone_id);
        studio.bottom_expanded = true;
        studio.bottom_tab = BottomTab::Animator;

        let ctx = egui::Context::default();
        let (_, dock_full) =
            run_headless_frame_with_events(&mut studio, &ctx, [1280, 720], 1.0, Vec::new());
        let mut dock_texts = Vec::new();
        collect_shape_texts(&dock_full.shapes, &mut dock_texts);
        assert!(
            dock_texts.iter().any(|t| t.contains("BludosMate")),
            "expected Animator tab in bottom dock: {:?}",
            dock_texts
        );
        assert!(
            dock_texts.iter().any(|t| t.contains("DopeSheet")),
            "expected DopeSheet pill in Animator: {:?}",
            dock_texts
        );

        studio.animator_split_mode = true;
        let split_out = run_headless_frame(&mut studio, &ctx, [1280, 720], 1.0);
        let vp_px = split_out.viewport_rect_px.expect("split viewport rect");
        assert!(vp_px[2] > 500.0 && vp_px[2] < 700.0, "expected ~50% width viewport, got {:?}", vp_px);

        if let Some(b) = studio.scene.node_by_id_mut(bone_id) {
            b.transform.position = [1.0, 2.0, 3.0];
        }
        studio.animator.current_frame = 10.0;
        assert!(capture_auto_keyframe_for_node(&mut studio, bone_id));
        studio.flush_pending_anim_saves();

        studio.animator.playing = true;
        assert!(studio.animator.tick(0.5, 30, 60));
        assert!((studio.animator.current_frame - 25.0).abs() < 1e-3);

        studio.animator_fullscreen = true;
        studio.animator_split_mode = false;
        let fs_out = run_headless_frame(&mut studio, &ctx, [1280, 720], 1.0);
        assert_eq!(fs_out.viewport_rect_px, Some([0.0, 0.0, 0.0, 0.0]));

        let _ = std::fs::remove_dir_all(&root);
    }


    #[test]
    fn close_animator_stops_playback_and_restores_rest_pose() {
        let root = std::env::temp_dir().join("bbe_close_anim_test");
        let _ = std::fs::remove_dir_all(&root);
        let mut studio = BbeStudioUi::new(root.clone());
        let skel_id = studio.scene.add_node(NodeKind::Skeleton3D, None);
        let bone_id = studio.scene.add_node(NodeKind::Bone3D, Some(skel_id));
        let prop_id = studio.scene.add_node(NodeKind::Mesh3D, Some(skel_id));
        if let Some(bone) = studio.scene.node_by_id_mut(bone_id) {
            bone.bone.bind_position = [1.0, 2.0, 3.0];
            bone.bone.bind_rotation_deg = [10.0, 20.0, 30.0];
            bone.bone.bind_scale = [1.0, 1.0, 1.0];
            bone.transform.position = [1.0, 2.0, 3.0];
            bone.transform.rotation_deg = [10.0, 20.0, 30.0];
            bone.transform.scale = [1.0, 1.0, 1.0];
        }
        if let Some(prop) = studio.scene.node_by_id_mut(prop_id) {
            prop.transform.position = [0.5, 1.5, -0.5];
            prop.transform.rotation_deg = [0.0, 45.0, 0.0];
        }
        studio.selected_node_id = Some(skel_id);
        studio.animator_split_mode = true;
        studio.animator.rest_pose_snapshots.insert(
            bone_id,
            ([1.0, 2.0, 3.0], [10.0, 20.0, 30.0], [1.0, 1.0, 1.0]),
        );
        studio.animator.rest_pose_snapshots.insert(
            prop_id,
            ([0.5, 1.5, -0.5], [0.0, 45.0, 0.0], [1.0, 1.0, 1.0]),
        );
        studio.animator.playing = true;
        studio.animator.current_frame = 22.5;
        if let Some(bone) = studio.scene.node_by_id_mut(bone_id) {
            bone.transform.position = [4.0, 5.0, 6.0];
            bone.transform.rotation_deg = [45.0, 90.0, 15.0];
        }
        if let Some(prop) = studio.scene.node_by_id_mut(prop_id) {
            prop.transform.position = [9.0, 9.0, 9.0];
        }
        studio.close_animator();
        assert!(!studio.animator_split_mode);
        assert!(!studio.animator.playing);
        assert_eq!(studio.animator.current_frame, 0.0);
        let bone = studio.scene.node_by_id(bone_id).unwrap();
        assert_eq!(bone.transform.position, [1.0, 2.0, 3.0]);
        assert_eq!(bone.transform.rotation_deg, [10.0, 20.0, 30.0]);
        let prop = studio.scene.node_by_id(prop_id).unwrap();
        assert_eq!(prop.transform.position, [0.5, 1.5, -0.5]);
        assert_eq!(prop.transform.rotation_deg, [0.0, 45.0, 0.0]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn character_body_cancels_generic_collider_and_emits_dedicated_wireframe() {
        let root = std::env::temp_dir().join("bbe_char_body_collider_test");
        let _ = std::fs::remove_dir_all(&root);
        let mut studio = BbeStudioUi::new(root.clone());
        let cube_id = studio.scene.add_node(NodeKind::Cube, None);
        {
            let node = studio.scene.node_by_id_mut(cube_id).unwrap();
            assert!(node.collider.enabled);
            node.physics.enabled = true;
            node.set_character_body_enabled(true);
            assert!(node.is_character_body());
            assert!(!node.collider.enabled);
            assert_eq!(node.collider.shape, ColliderShapeKind::None);
            assert!(!node.physics.enabled);
            node.character_body.collider_shape = crate::model::CharacterColliderShape::Sphere;
            node.character_body.capsule_radius = 0.6;
        }
        studio.selected_node_id = Some(cube_id);
        studio.settings.show_collider_wireframes = false;
        let mut params = bbe_renderer::LiveSceneParams::default();
        studio.sync_to_live_params(&mut params);
        assert!(params.selected_has_collider);
        let cb_wf = params
            .collider_wireframes
            .iter()
            .find(|w| w.shape == 1 && (w.color[0] - 1.0).abs() < 1e-3 && (w.color[1] - 0.88).abs() < 1e-3);
        assert!(cb_wf.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn playtest_multitouch_drives_joystick_lookpad_and_overlapping_jump_simultaneously() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_mt_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut studio = BbeStudioUi::new(dir.clone());
        let gui_id = studio.scene.add_node(NodeKind::Gui, Some(1));
        let look_id = studio.scene.add_node(NodeKind::UiFrame, Some(gui_id));
        if let Some(n) = studio.scene.node_by_id_mut(look_id) {
            n.ui.anchor_x = 0.5;
            n.ui.anchor_y = 0.5;
            n.ui.pos_x = 320.0;
            n.ui.pos_y = 0.0;
            n.ui.width = 640.0;
            n.ui.height = 720.0;
            n.ui.z_index = 0;
            n.ui.interactive = true;
            n.ui.pass_through = false;
        }
        let joy_id = studio.scene.add_node(NodeKind::UiJoyStick, Some(gui_id));
        if let Some(n) = studio.scene.node_by_id_mut(joy_id) {
            n.ui.anchor_x = 0.0;
            n.ui.anchor_y = 1.0;
            n.ui.pos_x = 40.0;
            n.ui.pos_y = -180.0;
            n.ui.width = 140.0;
            n.ui.height = 140.0;
            n.ui.z_index = 10;
        }
        let jump_id = studio.scene.add_node(NodeKind::UiTextButton, Some(gui_id));
        if let Some(n) = studio.scene.node_by_id_mut(jump_id) {
            n.ui.anchor_x = 1.0;
            n.ui.anchor_y = 1.0;
            n.ui.pos_x = -160.0;
            n.ui.pos_y = -140.0;
            n.ui.width = 120.0;
            n.ui.height = 70.0;
            n.ui.z_index = 20;
            n.ui.interactive = true;
            n.ui.pass_through = false;
        }

        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));

        studio.playtest_touches.insert(0, [40.0, 540.0]);
        studio.playtest_touches.insert(1, [800.0, 300.0]);
        studio.playtest_touches.insert(2, [1120.0, 580.0]);
        studio.playtest_touch_events.push((0, 0, [40.0, 540.0]));
        studio.playtest_touch_events.push((0, 2, [40.0, 480.0]));
        studio.playtest_touch_events.push((1, 0, [800.0, 300.0]));
        studio.playtest_touch_events.push((1, 2, [845.0, 320.0]));
        studio.playtest_touch_events.push((2, 0, [1120.0, 580.0]));

        let mut actions = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |c| {
            egui::CentralPanel::default().show(c, |ui| {
                crate::ui_mode::render_playtest_gui_overlay(&mut studio, ui, rect, &mut actions);
            });
        });

        assert_eq!(studio.playtest_touch_captures.get(&0), Some(&joy_id));
        assert_eq!(studio.playtest_touch_captures.get(&1), Some(&look_id));
        assert_eq!(studio.playtest_touch_captures.get(&2), Some(&jump_id));
        assert!(actions.iter().any(|a| matches!(a, StudioAction::UiJoystick { node_id, y, .. } if *node_id == joy_id && *y > 0.5)));
        assert!(actions.iter().any(|a| matches!(a, StudioAction::UiTouch { node_id, phase: 1, dx, dy, .. } if *node_id == look_id && (*dx - 45.0).abs() < 0.1 && (*dy - 20.0).abs() < 0.1)));
        assert!(actions.iter().any(|a| matches!(a, StudioAction::UiButton { node_id, pressed: true, .. } if *node_id == jump_id)));

        studio.playtest_touches.remove(&2);
        studio.playtest_touch_events.push((2, 1, [1120.0, 580.0]));
        actions.clear();
        let _ = ctx.run(egui::RawInput::default(), |c| {
            egui::CentralPanel::default().show(c, |ui| {
                crate::ui_mode::render_playtest_gui_overlay(&mut studio, ui, rect, &mut actions);
            });
        });
        assert!(actions.iter().any(|a| matches!(a, StudioAction::UiButton { node_id, pressed: false, clicked: true } if *node_id == jump_id)));
        assert_eq!(studio.playtest_touch_captures.get(&0), Some(&joy_id));
        assert_eq!(studio.playtest_touch_captures.get(&1), Some(&look_id));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_mode_auto_parenting_default_white_black_colors_and_mode_switch() {
        let root = temp_storage_dir("ui_mode_round4");
        let mut studio = BbeStudioUi::new(root.clone());
        let proj = studio
            .storage
            .create_project("UiModeProj", "empty_3d")
            .expect("create");
        studio.open_created_project(proj, "empty_3d");
        assert!(!studio.ui_mode_active);

        let frame_id = studio.add_ui_element_auto_parent(NodeKind::UiFrame);
        assert!(studio.ui_mode_active);
        let gui_id = studio
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Gui)
            .expect("GUI root auto-created")
            .id;
        let frame = studio.scene.node_by_id(frame_id).expect("frame");
        assert_eq!(frame.parent_id, Some(gui_id));
        assert_eq!(frame.ui.bg_color[0], 1.0);
        assert_eq!(frame.ui.bg_color[1], 1.0);
        assert_eq!(frame.ui.bg_color[2], 1.0);

        let btn_id = studio.add_ui_element_auto_parent(NodeKind::UiTextButton);
        let btn = studio.scene.node_by_id(btn_id).expect("btn");
        assert_eq!(btn.parent_id, Some(frame_id));
        assert_eq!(btn.ui.bg_color, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(btn.ui.text_color, [0.0, 0.0, 0.0, 1.0]);

        let tv_id = studio.add_ui_element_auto_parent(NodeKind::UiTextView);
        let tv = studio.scene.node_by_id(tv_id).expect("tv");
        assert_eq!(tv.parent_id, Some(frame_id));
        assert_eq!(tv.ui.text_color, [0.0, 0.0, 0.0, 1.0]);

        let joy_id = studio.add_ui_element_auto_parent(NodeKind::UiJoyStick);
        let joy = studio.scene.node_by_id(joy_id).expect("joy");
        assert_eq!(joy.ui.bg_color[0], 1.0);
        assert_eq!(joy.ui.bg_color[1], 1.0);
        assert_eq!(joy.ui.bg_color[2], 1.0);
        assert_eq!(joy.ui.joystick_knob_color[0], 1.0);

        let img_id = studio.add_ui_element_auto_parent(NodeKind::UiImageView);
        let img_btn_id = studio.add_ui_element_auto_parent(NodeKind::UiImageButton);
        assert!(studio.scene.node_by_id(img_id).is_some());
        assert!(studio.scene.node_by_id(img_btn_id).is_some());

        studio.ui_mode_active = false;
        studio.select_single_node(gui_id);
        assert!(studio.ui_mode_active);
        assert_eq!(studio.top_ribbon_tab, 1);

        // Selecting a UI node while on the Game tab must keep the user on the Game tab.
        studio.ui_mode_active = false;
        studio.game_mode_active = true;
        studio.top_ribbon_tab = 2;
        studio.select_single_node(btn_id);
        assert!(studio.game_mode_active);
        assert!(!studio.ui_mode_active);
        assert_eq!(studio.top_ribbon_tab, 2);
        studio.game_mode_active = false;
        studio.ui_mode_active = true;

        let ctx = egui::Context::default();
        let out = run_headless_frame(&mut studio, &ctx, [1280, 720], 1.0);
        assert_eq!(out.viewport_rect_px, Some([0.0, 0.0, 0.0, 0.0]));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_mode_creates_scripts_folder_with_no_premade_script_and_supports_undo_redo() {
        let root = temp_storage_dir("script_mode_round4");
        let mut studio = BbeStudioUi::new(root.clone());
        let proj = studio
            .storage
            .create_project("ScriptModeProj", "empty_3d")
            .expect("create");
        studio.open_created_project(proj, "empty_3d");
        assert!(studio.storage.list_project_scripts("ScriptModeProj").is_empty());

        let player_id = studio.add_node_and_select(NodeKind::CharacterBody3D);
        if let Some(n) = studio.scene.node_by_id_mut(player_id) {
            n.name = "Hero".to_string();
        }
        studio.create_and_attach_script_for_node(player_id);
        assert!(studio.script_mode_active);
        let scripts = studio.storage.list_project_scripts("ScriptModeProj");
        assert!(scripts.iter().any(|s| s == "Scripts/Hero.bb"), "scripts={:?}", scripts);
        let node = studio.scene.node_by_id(player_id).unwrap();
        assert_eq!(node.script_path.as_deref(), Some("Scripts/Hero.bb"));

        let initial = studio.active_script_file_buf.clone();
        studio.push_script_undo();
        studio.active_script_file_buf.push_str("
let x = 42;
");
        studio.sync_active_script_to_disk_and_nodes();
        studio.script_undo();
        assert_eq!(studio.active_script_file_buf, initial);
        studio.script_redo();
        assert!(studio.active_script_file_buf.contains("let x = 42;"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_mode_rename_delete_layout_and_builtin_parity() {
        let root = temp_storage_dir("script_mode_round5");
        let mut studio = BbeStudioUi::new(root.clone());
        let proj = studio
            .storage
            .create_project("ScriptVerifyProj", "empty_3d")
            .expect("create");
        studio.open_created_project(proj, "empty_3d");

        let player_id = studio.add_node_and_select(NodeKind::CharacterBody3D);
        if let Some(n) = studio.scene.node_by_id_mut(player_id) {
            n.name = "Hero".to_string();
        }
        studio.create_and_attach_script_for_node(player_id);
        assert_eq!(studio.active_script_file_path.as_deref(), Some("Scripts/Hero.bb"));

        studio.rename_script_file("Scripts/Hero.bb", "PlayerCtrl");
        assert_eq!(studio.active_script_file_path.as_deref(), Some("Scripts/PlayerCtrl.bb"));
        let node = studio.scene.node_by_id(player_id).unwrap();
        assert_eq!(node.script_path.as_deref(), Some("Scripts/PlayerCtrl.bb"));
        assert!(!studio
            .storage
            .list_project_scripts("ScriptVerifyProj")
            .iter()
            .any(|s| s == "Scripts/Hero.bb"));

        let ctx = egui::Context::default();
        let (_, _) = run_headless_frame_with_events(&mut studio, &ctx, [1600, 800], 2.0, Vec::new());

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn new_game_ui_elements_create_and_serialize_roundtrip() {
        let root = temp_storage_dir("new_game_ui");
        let mut studio = BbeStudioUi::new(root.clone());
        let kinds = [
            NodeKind::UiProgressBar,
            NodeKind::UiSlider,
            NodeKind::UiToggle,
            NodeKind::UiPanel,
        ];
        for k in kinds {
            assert!(k.is_ui_node());
            assert!(k.is_ui_element());
            let id = studio.scene.add_node(k, None);
            let node = studio.scene.node_by_id_mut(id).expect("node exists");
            node.ui.progress = 0.65;
            node.ui.checked = true;
            node.ui.image_fit = 2;
            node.ui.animation.kind = crate::model::UiAnimKind::SlideInBottom;
            node.ui.animation.duration = 0.8;
            node.ui.animation.looping = true;
        }
        let json = serde_json::to_string(&studio.scene).expect("serialize scene");
        let restored: crate::model::SceneDocument =
            serde_json::from_str(&json).expect("deserialize scene");
        for k in kinds {
            let found = restored.nodes.iter().find(|n| n.kind == k).expect("kind preserved");
            assert!((found.ui.progress - 0.65).abs() < 1e-5);
            assert!(found.ui.checked);
            assert_eq!(found.ui.image_fit, 2);
            assert_eq!(found.ui.animation.kind, crate::model::UiAnimKind::SlideInBottom);
            assert!(found.ui.animation.looping);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ui_animation_evaluator_produces_expected_motion_and_alpha() {
        let base = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(160.0, 48.0));

        let mut anim = crate::model::UiAnimationProps {
            kind: crate::model::UiAnimKind::FadeIn,
            duration: 1.0,
            delay: 0.2,
            intensity: 1.0,
            looping: false,
            auto_play: true,
            ease: 0,
        };
        let (_, a0) = crate::ui_mode::eval_ui_animation(&anim, 0.1, base, 1.0);
        let (_, a_mid) = crate::ui_mode::eval_ui_animation(&anim, 0.7, base, 1.0);
        let (_, a_end) = crate::ui_mode::eval_ui_animation(&anim, 1.5, base, 1.0);
        assert!(a0 < 0.01);
        assert!((a_mid - 0.5).abs() < 0.02);
        assert!((a_end - 1.0).abs() < 0.01);

        anim.kind = crate::model::UiAnimKind::SlideInLeft;
        anim.delay = 0.0;
        let (r_start, _) = crate::ui_mode::eval_ui_animation(&anim, 0.0, base, 1.0);
        let (r_done, _) = crate::ui_mode::eval_ui_animation(&anim, 1.0, base, 1.0);
        assert!(r_start.left() < base.left() - 50.0);
        assert!((r_done.left() - base.left()).abs() < 0.5);

        anim.kind = crate::model::UiAnimKind::Pulse;
        anim.looping = true;
        let (r_pulse, a_pulse) = crate::ui_mode::eval_ui_animation(&anim, 0.25, base, 1.0);
        assert!(r_pulse.width() > base.width());
        assert!((a_pulse - 1.0).abs() < 0.01);
    }

    #[test]
    fn ui_image_png_loads_from_project_root_and_renders_in_inspector_and_game_tab() {
        let root = temp_storage_dir("ui_png_preview");
        let tex_dir = root.join("textures");
        std::fs::create_dir_all(&tex_dir).expect("mkdir textures");
        let png_path = tex_dir.join("btn_play.png");
        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([40, 200, 120, 255]));
        img.save(&png_path).expect("save png");

        let mut studio = BbeStudioUi::new(root.clone());
        studio.active_project = Some("test_proj".to_string());
        studio.project_root_dir = Some(root.clone());
        studio.available_textures = vec!["textures/btn_play.png".to_string()];
        let btn_id = studio.scene.add_node(NodeKind::UiImageButton, None);
        if let Some(n) = studio.scene.node_by_id_mut(btn_id) {
            n.ui.image_path = Some("textures/btn_play.png".to_string());
            n.ui.image_fit = 1;
            n.ui.animation.kind = crate::model::UiAnimKind::ScalePop;
        }
        studio.select_single_node(btn_id);

        let ctx = egui::Context::default();
        let tex = crate::ui_mode::load_ui_image_texture_in_project(
            &ctx,
            "textures/btn_play.png",
            Some(&root),
        );
        assert!(tex.is_some(), "relative project PNG should load");
        assert_eq!(tex.unwrap().size(), [16, 16]);

        // Render both inspector and docked Game preview tab without panics
        studio.game_mode_active = true;
        studio.playtest_window_mode = PlaytestWindowMode::Windowed;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let _ = studio.update_frame(ctx, [1280, 720], 1.0, 60.0, "Vulkan", 0.0, 0.0);
        });

        // Switch to Fullscreen Game view and render top-right controls
        studio.playtest_window_mode = PlaytestWindowMode::Fullscreen;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let out = studio.update_frame(ctx, [1280, 720], 1.0, 60.0, "Vulkan", 0.0, 0.0);
            assert_eq!(out.viewport_rect_px, Some([0.0, 0.0, 1280.0, 720.0]));
        });

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn camera3d_properties_perspective_preview_renders_for_persp_and_ortho() {
        let root = temp_storage_dir("cam_preview");
        let mut studio = BbeStudioUi::new(root.clone());
        studio.active_project = Some("cam_proj".to_string());
        let cube_id = studio.scene.add_node(NodeKind::Cube, None);
        if let Some(c) = studio.scene.node_by_id_mut(cube_id) {
            c.transform.position = [0.0, 1.0, -5.0];
        }
        let cam_id = studio.scene.add_node(NodeKind::Camera, None);
        if let Some(cam) = studio.scene.node_by_id_mut(cam_id) {
            cam.camera.is_active = true;
            cam.camera.fov_deg = 65.0;
            cam.transform.position = [0.0, 2.0, 4.0];
        }
        studio.select_single_node(cam_id);

        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let _ = studio.update_frame(ctx, [1280, 720], 1.0, 60.0, "Vulkan", 0.0, 0.0);
        });

        if let Some(cam) = studio.scene.node_by_id_mut(cam_id) {
            cam.camera.orthographic = true;
            cam.camera.ortho_size = 8.0;
        }
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let _ = studio.update_frame(ctx, [1280, 720], 1.0, 60.0, "Vulkan", 0.0, 0.0);
        });

        let _ = std::fs::remove_dir_all(&root);
    }

}
