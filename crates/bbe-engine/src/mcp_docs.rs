//! Complete built-in BludosBittenEngine + `.bb` Script documentation delivered immediately
//! to MCP clients via `initialize.result.instructions`, `resources/read` (`bbe://docs/*`),
//! and the `get_engine_docs` tool.

/// Delivered automatically in `initialize.result.instructions` the moment Claude / Cursor /
/// Gemini CLI connects so the AI immediately knows the exact `.bb` script language, tools,
/// animation/import pipelines, and verification workflow without guessing.
pub const MCP_INITIALIZE_INSTRUCTIONS: &str = r#"# BludosBittenEngine Live MCP Server

You are connected in real time to a running **BludosBittenEngine** Studio instance (Rust + Vulkan 1.1+).
Every tool call mutates the live scene, project files, animations, or playtest runtime on the very next frame.

## CRITICAL `.bb` SCRIPT LANGUAGE RULES (READ FIRST!)
`.bb` is BludosBittenEngine's statically typed bytecode scripting language (NOT GDScript, NOT Rust, NOT Lua):
1. **Types**: Numbers are `f64` (floats like `1.0`) and `i32` (integers/node IDs like `42`), plus `bool` (`true`/`false`) and `str` (`"hello"`).
   - **NEVER** write `: f32` or `: float` — use type inference (`let speed = 5.0;`) or `: f64` / `: i32` / `: bool` / `: str`.
2. **Lifecycle Hooks** (top-level `fn`):
   - `fn on_start()` (or `fn on_once()`) — runs once when playtest starts.
   - `fn on_update(dt: f64)` — runs every frame with delta time in seconds.
   - `fn on_fixed_update(dt: f64)` — runs on the fixed physics step.
   - `fn on_trigger(other: i32)`, `fn on_trigger_stay(other: i32)`, `fn on_trigger_exit(other: i32)`, `fn on_collision(other: i32)`.
   - Game UI hooks (on UI nodes): `fn on_click()`, `fn on_slider_change(val: f64)`, `fn on_toggle_change(checked: i32)`, `fn on_joystick(x: f64, y: f64)`, `fn on_touch_down(x: f64, y: f64)`, `fn on_touch_drag(dx: f64, dy: f64)`, `fn on_touch_up(x: f64, y: f64)`.
3. **Always Verify Before Saving/Running**:
   - Call `validate_bb_script` on any `.bb` code to get exact line/column compiler diagnostics before attaching it.
   - Call `verify_project_files` to compile EVERY `.bb` script and verify every referenced model/texture/UI PNG/audio file exists.

## Full Capabilities Available Over MCP
- **Read full docs anytime**: Call `get_engine_docs(topic="all"|"bb_script"|"nodes"|"animation"|"workflow")` or read MCP resources `bbe://docs/bb-script-reference`, `bbe://docs/node-kinds-and-properties`, `bbe://docs/animation-and-import-guide`, `bbe://docs/mcp-workflow`.
- **Import your own 3D models & assets**: Use `import_asset_base64` (upload `.glb`, `.gltf`, `.obj`, `.fbx`, `.png`, `.jpg`, `.wav`, `.ogg`, `.bbpak` as base64; set `auto_import_model: true` for 3D models to immediately parse meshes/textures/skeletons/animations into the scene) or `import_3d_model`, and poll `get_import_status`.
- **Animate in real time**: Use `create_animation_clip`, `add_animation_keyframe`, `play_animation`, `stop_animation`, `scrub_animation`, and `get_animation_state` (plus `set_ui_properties` for UI animations like `Pulse`, `FadeIn`, `Bounce`, `Shake`, `ScalePop`).
- **Watch in real time**: Call `observe_live_scene` to inspect live camera pose, all node world transforms, UI states, animation frame, playtest state, FPS, and console logs; call `step_and_observe` to advance animations or playtest by N frames and watch the live trajectory & runtime logs!
"#;

pub const DOC_BB_SCRIPT_REFERENCE: &str = r#"# BludosBittenEngine `.bb` Script Language — Complete Reference

## 1. Syntax & Types
- **Primitive Types**:
  - `f64` — floating-point numbers (e.g. `let speed = 5.0;`, `let x: f64 = 0.0;`)
  - `i32` — 32-bit signed integers & scene Node IDs (e.g. `let id = find_node("HeroCube");`)
  - `bool` — `true` / `false`
  - `str` — UTF-8 strings (e.g. `"Idle"`, `"Hello"`)
  - **Note**: Do NOT annotate with `f32` or `float`; `.bb` floats are `f64`.
- **Variables & Control Flow**:
  - `let x = 1.0;` / `let mut hp = 100.0;`
  - `if cond { ... } else { ... }`, `while cond { ... }`, `for i in 0..10 { ... }`
  - `fn helper(a: f64, b: f64) -> f64 { return a + b; }`
  - Comments: `// single-line`

## 2. Lifecycle & Event Hooks
- `fn on_start()` / `fn on_once()` — called once on playtest start
- `fn on_update(dt: f64)` — called every frame
- `fn on_fixed_update(dt: f64)` — called every fixed physics tick
- `fn on_repeat()` — called every frame (legacy alias)
- `fn on_trigger(other: i32)` / `fn on_trigger_stay(other: i32)` / `fn on_trigger_exit(other: i32)`
- `fn on_collision(other: i32)`
- **UI Node Callbacks**:
  - `fn on_click()` — UiTextButton / UiImageButton clicked
  - `fn on_slider_change(value: f64)` — UiSlider dragged
  - `fn on_toggle_change(checked: i32)` — UiToggle toggled (1 = true, 0 = false)
  - `fn on_joystick(x: f64, y: f64)` — UiJoyStick moved (`-1.0..1.0`)
  - `fn on_touch_down(x: f64, y: f64)` / `fn on_touch_drag(dx: f64, dy: f64)` / `fn on_touch_up(x: f64, y: f64)`

## 3. Complete Built-In Host Functions

### Transform & Hierarchy
- `get_self_id() -> i32`
- `find_node(name: str) -> i32` (returns `-1` if not found)
- `get_parent(id: i32) -> i32`, `set_parent(child: i32, parent: i32)`
- `get_child_count(id: i32) -> i32`, `get_child(id: i32, index: i32) -> i32`
- `move(id: i32, dx: f64, dy: f64, dz: f64)`
- `set_pos(id: i32, x: f64, y: f64, z: f64)`
- `get_pos_x(id: i32) -> f64`, `get_pos_y(id: i32) -> f64`, `get_pos_z(id: i32) -> f64`
- `rotate(id: i32, rx: f64, ry: f64, rz: f64)` (degrees)
- `set_rot(id: i32, rx: f64, ry: f64, rz: f64)` (degrees)
- `get_rot_x(id: i32) -> f64`, `get_rot_y(id: i32) -> f64`, `get_rot_z(id: i32) -> f64`
- `set_scale(id: i32, sx: f64, sy: f64, sz: f64)`
- `get_scale_x(id: i32) -> f64`, `get_scale_y(id: i32) -> f64`, `get_scale_z(id: i32) -> f64`
- `get_forward_x/y/z(id: i32) -> f64`, `get_right_x/y/z(id: i32) -> f64`, `get_up_x/y/z(id: i32) -> f64`
- `look_at(id: i32, tx: f64, ty: f64, tz: f64)`
- `set_visible(id: i32, visible: i32)` (`1` = visible, `0` = hidden)
- `spawn_primitive(kind: str, x: f64, y: f64, z: f64, sx: f64, sy: f64, sz: f64) -> i32`
- `clone_node(id: i32, x: f64, y: f64, z: f64) -> i32`
- `destroy_node(id: i32)`

### Physics, CharacterBody & Raycasting
- `move_and_slide(id: i32, vx: f64, vy: f64, vz: f64)`
- `is_on_floor(id: i32) -> f64`, `is_on_wall(id: i32) -> f64`, `is_on_ceiling(id: i32) -> f64`
- `set_velocity(id: i32, vx: f64, vy: f64, vz: f64)`
- `get_vel_x(id: i32) -> f64`, `get_vel_y(id: i32) -> f64`, `get_vel_z(id: i32) -> f64`
- `apply_impulse(id: i32, ix: f64, iy: f64, iz: f64)`
- `apply_force(id: i32, fx: f64, fy: f64, fz: f64)`
- `apply_torque(id: i32, tx: f64, ty: f64, tz: f64)`
- `set_angular_velocity(id: i32, ax: f64, ay: f64, az: f64)`
- `raycast_dist(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, max_dist: f64) -> f64`
- `raycast_node(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, max_dist: f64) -> i32`
- `spherecast_dist(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, radius: f64, max_dist: f64) -> f64`
- `physics_explosion(x: f64, y: f64, z: f64, radius: f64, force: f64, upward: f64)`
- `joint_set_motor(id: i32, target_vel: f64, max_force: f64)`
- `grab_prop(id: i32, ox: f64, oy: f64, oz: f64)`, `update_held_prop(px, py, pz, fx, fy, fz)`, `release_prop(fx, fy, fz, throw_flag: i32)`

### Animation & Tweens (from `.bb` script!)
- `play_anim(id: i32, clip_name: str, looping: bool)`
- `stop_anim(id: i32)`
- `set_anim_speed(id: i32, speed: f64)`
- `tween_pos(id: i32, x: f64, y: f64, z: f64, duration: f64, ease: i32)`
- `tween_rot(id: i32, rx: f64, ry: f64, rz: f64, duration: f64, ease: i32)`
- `tween_scale(id: i32, sx: f64, sy: f64, sz: f64, duration: f64, ease: i32)`
- `stop_tweens(id: i32)`
- `anim_create(clip_name: str)`
- `anim_add_key_pos(clip_name: str, time_secs: f64, x: f64, y: f64, z: f64)`
- `anim_add_key_rot(clip_name: str, time_secs: f64, rx: f64, ry: f64, rz: f64)`
- `anim_add_key_scale(clip_name: str, time_secs: f64, sx: f64, sy: f64, sz: f64)`
- `anim_play_scripted(id: i32, clip_name: str, looping: i32)`

### Game UI & UI Animations
- `set_ui_text(id: i32, text: str)`
- `set_ui_value(id: i32, value: f64)` / `set_ui_progress(id: i32, progress: f64)` / `get_ui_progress(id: i32) -> f64`
- `get_ui_checked(id: i32) -> f64` / `set_ui_checked(id: i32, checked: i32)`
- `set_ui_color(id: i32, r: f64, g: f64, b: f64, a: f64)`
- `set_ui_pos(id: i32, x: f64, y: f64)`
- `play_ui_anim(id: i32, anim_name: str)` (`"FadeIn"`, `"FadeOut"`, `"Pulse"`, `"SlideInLeft"`, `"SlideInRight"`, `"SlideInTop"`, `"SlideInBottom"`, `"Bounce"`, `"Shake"`, `"ScalePop"`)
- `stop_ui_anim(id: i32)`
- `get_joystick_x(id: i32) -> f64`, `get_joystick_y(id: i32) -> f64`
- `is_button_pressed(id: i32) -> f64`, `is_button_clicked(id: i32) -> f64`

### Camera, Materials, Lights, Particles & PostFX
- `set_active_camera(id: i32)`, `set_fov(id: i32, fov_deg: f64)`, `camera_shake(intensity: f64, duration: f64)`
- `set_material_color(id: i32, r: f64, g: f64, b: f64, a: f64)`
- `set_material_pbr(id: i32, metallic: f64, roughness: f64)`
- `set_emissive(id: i32, r: f64, g: f64, b: f64, strength: f64)`
- `set_light_enabled(id: i32, enabled: i32)`, `set_light_intensity(id: i32, intensity: f64)`, `set_light_color(id: i32, r, g, b)`, `set_light_range(id: i32, range: f64)`
- `set_fog(enabled: i32, r: f64, g: f64, b: f64, density: f64)`, `set_sky_exposure(ev: f64)`, `set_postfx_param(param_id: i32, val: f64)`
- Live Global Illumination: `set_gi_enabled(0|1)`, `get_gi_enabled() -> i32`, `set_gi_preset("studio"|"outdoor"|"indoor"|"torchlight"|"cinematic"|"performance"|"off")`, `set_gi_intensity(f64)`/`get_gi_intensity()`, `set_gi_bounce(f64)`/`get_gi_bounce()`, `set_gi_multi_bounce(0|1)`/`get_gi_multi_bounce()`, `set_gi_sky(f64)`/`get_gi_sky()`, `set_gi_sun_bounce(f64)`/`get_gi_sun_bounce()`, `set_gi_ground(f64)`/`get_gi_ground()`, `set_gi_albedo(f64)`/`get_gi_albedo()`, `set_gi_ambient(f64)`/`get_gi_ambient()`, `set_gi_range(f64)`/`get_gi_range()`
- `emit_particles(id: i32, count: i32)`

### Input, Audio, AI, NavMesh, Persistence, Timers & Signals
- `input_x() -> f64`, `input_y() -> f64`, `is_pressed(code: i32) -> f64`
- `is_action_down(name: str) -> f64`, `is_action_just_pressed(name: str) -> f64`, `action_strength(name: str) -> f64`
- `is_key_down(key: str) -> f64`, `is_key_just_pressed(key: str) -> f64`
- Mouse: `mouse_x()`, `mouse_y()`, `mouse_dx()`, `mouse_dy()`, `is_mouse_down(btn)`, `is_mouse_just_pressed(btn)`
- Gamepad: `gamepad_axis_x()`, `gamepad_axis_y()`, `is_gamepad_pressed(name)`, `gamepad_connected()`
- Touch: `touch_count()`, `touch_x(i)`, `touch_y(i)`, `touch_down(i)`, `touch_just_pressed(i)`
- Overlaps: `overlap_sphere_count/node`, `overlap_box_count/node`
- Project: `project_get_num/text`, `project_set_num/text`
- Audio buses: `set_bus_volume(name, vol)`, `get_bus_volume(name)`
- `wait(seconds)` yields the current hook
- `get_mouse_dx() -> f64`, `get_mouse_dy() -> f64` — mouse look delta accumulated since the previous frame
- `play_sound(id: i32)`, `stop_sound(id: i32)`, `play_sound_3d(id: i32, x, y, z, vol)`, `vibrate(ms: i32, amp: f64)`
- `nav_move_to(id: i32, x, y, z, speed)`, `nav_stop(id: i32)`, `nav_remaining(id: i32) -> f64`, `nav_add_link(ax, ay, az, bx, by, bz, bidir: i32)`
- `ai_register(id: i32, sight_range: f64, hear_range: f64)`, `ai_notify_sound(x, y, z, loudness)`, `ai_set_peek(id, x, y, z)`, `ai_get_state(id: i32) -> i32`
- `set_var(k: str, v: f64)`, `get_var(k: str) -> f64`
- `save_var(k: str, v: f64)`, `load_var(k: str, default: f64) -> f64`, `has_save_var(k: str) -> f64`, `delete_save_var(k: str)`
- `save_str(k: str, v: str)`, `load_str(k: str, default: str) -> str`, `user_data_path() -> str`
- `get_prop_num/set_prop_num`, `get_prop_text/set_prop_text`, `create_node(kind, name)`
- Shape methods: `shape Child : Parent { act name(...) { ... } }`
- `timer_set(name: str, secs: f64)`, `timer_left(name: str) -> f64`, `timer_done(name: str) -> f64`
- `emit_signal(name: str, val: f64)`, `has_signal(name: str) -> f64`, `get_signal(name: str) -> f64`
- `elapsed() -> f64`, `get_dt() -> f64`, `set_time(hours: f64)`, `load_scene(index: i32)`, `restart_scene()`
- `log(val: f64)`, `log_text(msg: str)`, `to_str(val: f64) -> str`, `str_contains(hay: str, needle: str) -> f64`
- Math: `sin`, `cos`, `tan`, `asin`, `acos`, `atan2`, `floor`, `ceil`, `round`, `min`, `max`, `clamp`, `lerp`, `pow`, `deg_to_rad`, `rad_to_deg`, `sign`, `dist_3d`, `rand`, `rand_range`
"#;

pub const DOC_NODES_AND_PROPERTIES: &str = r#"# BludosBittenEngine Node Kinds & Live Properties

## Supported `create_node` Kinds
- **3D Geometry**: `Node3D`, `Cube`, `Sphere`, `Plane`, `Cylinder`, `Capsule`, `Cone`, `Torus`, `Mesh3D`
- **Cameras & Lights**: `Camera`, `SunLight`, `PointLight`, `SpotLight`, `AreaLight`, `Environment`, `ReflectionProbe`
- **Physics & Navigation**: `TriggerZone`, `Joint3D`, `SpawnPoint`, `NavigationRegion3D`, `Occluder3D`
- **Animation & Rigging**: `Skeleton3D`, `Bone3D`, `AnimationPlayer`
- **FX & World**: `ParticleEmitter`, `AudioSource`, `AudioListener3D`, `Decal3D`, `Billboard3D`, `WaterVolume3D`, `Spline3D`, `FogVolume3D`, `VolumetricCloud3D`, `WindZone3D`
- **2D & Game UI**: `Node2D`, `Sprite2D`, `Tilemap2D`, `UiPanel`, `UiTextView`, `UiTextButton`, `UiImageView`, `UiImageButton`, `UiProgressBar`, `UiSlider`, `UiToggle`, `UiJoyStick`

## Editing ANY Property in Real Time
1. Call `get_node(node_id)` to inspect the exact JSON schema of any node (including `transform`, `material`, `camera`, `light`, `physics`, `collider`, `character_body`, `animation_player`, `ui`, `particles`, `audio`, `custom_properties`).
2. Use specialized tools (`set_node_transform`, `set_camera_properties`, `set_material_properties`, `set_ui_properties`, `set_light_and_environment`) OR `patch_node_json(node_id, patch)` to deep-merge ANY field in real time.
"#;

pub const DOC_ANIMATION_AND_IMPORT: &str = r#"# Importing 3D Models/Assets & Real-Time Animation Guide

## 1. Importing Your Own 3D Models & Assets Over MCP
- **From Base64 (direct upload from AI)**:
  Call `import_asset_base64(path="models/monster.glb", base64_data="...", auto_import_model=true)`.
  - Works for `.glb`, `.gltf`, `.obj`, `.fbx`, `.png`, `.jpg`, `.wav`, `.ogg`, `.bbpak`, shaders, etc.
  - When `auto_import_model: true` (for `.glb`/`.gltf`/`.obj`/`.fbx`), the engine immediately runs its full background model pipeline (extracts PBR textures, builds `Skeleton3D`/`Bone3D`, imports embedded `AnimationPlayer` clips, and spawns the nodes into the live scene).
- **From an existing file in the project**:
  Call `import_3d_model(path="models/hero.glb")`.
- **Track progress**:
  Call `get_import_status()` until `completed: true` (or check `get_scene_tree()` for the spawned nodes).

## 2. Creating & Watching Animations in Real Time
1. Call `create_animation_clip(node_id, clip_name="BounceLoop", duration_secs=2.0, fps=30, looping=true)` — automatically enables `has_animation_player = true` on `node_id` and creates/selects the clip.
2. Add keyframes for any target node(s):
   - `add_animation_keyframe(player_node_id, clip_name="BounceLoop", target_node_id=hero_id, frame=0, position=[0, 0.5, 0], rotation_deg=[0, 0, 0], scale=[1, 1, 1], easing="EaseInOut")`
   - `add_animation_keyframe(player_node_id, clip_name="BounceLoop", target_node_id=hero_id, frame=30, position=[0, 2.5, 0], rotation_deg=[0, 180, 0], scale=[1.2, 0.9, 1.2], easing="EaseInOut")`
   - `add_animation_keyframe(player_node_id, clip_name="BounceLoop", target_node_id=hero_id, frame=60, position=[0, 0.5, 0], rotation_deg=[0, 360, 0], scale=[1, 1, 1], easing="EaseInOut")`
3. **Watch & verify in real time**:
   - `play_animation(player_node_id, clip_name="BounceLoop", looping=true, speed=1.0)` — starts live viewport playback immediately!
   - `scrub_animation(player_node_id, frame=15.0)` — jumps to frame 15, applies the pose live, and returns every animated node's exact world transform.
   - `step_and_observe(mode="animation", frames=10)` or `step_and_observe(mode="playtest", frames=30)` — steps forward and returns sampled transforms + console logs so you can verify motion mathematically!
   - `observe_live_scene()` — full real-time snapshot of camera, nodes, UI values, animation state, playtest state, FPS, and logs.
"#;

pub const DOC_MCP_WORKFLOW: &str = r#"# Recommended Real-Time AI Workflow

1. **Inspect first**: Call `get_engine_status()` and `get_scene_tree()` (or `list_project_files()`).
2. **Verify scripts before attaching**: Write `.bb` scripts using `f64`/`i32`/`bool`/`str` (never `f32`), call `validate_bb_script(source=...)` until `ok: true`, then `write_project_file` / `attach_script_to_node`.
3. **Build & animate**: Create nodes, import `.glb`/`.obj`/`.png` assets via `import_asset_base64`, keyframe animations via `create_animation_clip` + `add_animation_keyframe`.
4. **Watch live**: Switch to `game` tab (`set_workspace_mode(tab="game")`), start playtest (`control_playtest(action="start")`) or animation (`play_animation`), and call `observe_live_scene()` / `step_and_observe()` + `get_console_logs()` to confirm zero runtime errors.
5. **Final audit & save**: Call `verify_project_files()` (checks every `.bb` script and every asset reference) and `save_scene()`.
"#;

pub fn get_doc_by_topic(topic: &str) -> (&'static str, String) {
    match topic.trim().to_ascii_lowercase().as_str() {
        "bb_script" | "bb" | "script" | "scripting" => ("bb_script", DOC_BB_SCRIPT_REFERENCE.to_string()),
        "nodes" | "properties" => ("nodes", DOC_NODES_AND_PROPERTIES.to_string()),
        "animation" | "import" | "models" => ("animation", DOC_ANIMATION_AND_IMPORT.to_string()),
        "workflow" => ("workflow", DOC_MCP_WORKFLOW.to_string()),
        _ => (
            "all",
            format!(
                "{DOC_BB_SCRIPT_REFERENCE}\n\n{DOC_NODES_AND_PROPERTIES}\n\n{DOC_ANIMATION_AND_IMPORT}\n\n{DOC_MCP_WORKFLOW}"
            ),
        ),
    }
}
