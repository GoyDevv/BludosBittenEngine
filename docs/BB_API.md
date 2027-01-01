# BludosBitten `.bb` API Reference

This is the runtime API available to `.bb` scripts during Playtest and exported games.

## Lifecycle hooks

| Hook | When it runs |
| :--- | :--- |
| `on once` / `on start` / `on ready` | Once when Playtest starts |
| `on repeat(dt)` / `on update(dt)` | Every frame |
| `on fixed_update(dt)` | Every physics step |
| `on trigger(other)` / `on trigger_stay` / `on trigger_exit` | Trigger volumes |
| `on collision(other)` | Physics contacts |
| `on collision_enter(other)` / `on collision_exit(other)` | Contact start and end |
| `on physics_update(dt)` | Alias of `on fixed_update` |
| `on trigger_enter(other)` | Alias of `on trigger` |
| `on destroy` | When the node is deleted or Playtest stops |
| `on input(x, y)` | After input is synced each frame |
| `on signal(name, value)` | When a script signal is pending |
| `on click` / `on slider_change` / `on toggle_change` / `on joystick` | Game UI nodes |
| `on touch_down` / `on touch_drag` / `on touch_up` | Touch on UI nodes |

## Variables, exports, enums, shapes, maps

```bb
export bite speed: num = 4.5 range(0.0, 12.0)
export bite mode: int = 0 enum("Idle", "Walk", "Run")
export bite skin: text = "hero.png" file("png")
lock MAX_HP = 100

enum Mode { Idle, Walk, Run }

shape Actor {
    hp: num
    name: text
}

on once {
    bite hero = Actor(100.0, "Ada")
    bite bag = { "coins": 3.0 }
    bag["coins"] = 7.0
    hero.hp -= 10.0
}
```

Inspector hints: `range(min, max)`, `enum(...)`, `file("ext")`, `color`, `node`.

## Transform, hierarchy, scenes

`get_self_id`, `find_node`, `get_parent`, `set_parent`, `get_child_count`, `get_child`, `move`, `set_pos`, `get_pos_x/y/z`, `rotate`, `set_rot`, `get_rot_x/y/z`, `set_scale`, `get_scale_x/y/z`, `look_at`, `set_visible`, `get_visible`, `spawn_primitive`, `create_node(kind, name)`, `clone_node`, `destroy_node`, `load_scene`, `load_scene_name`, `instance_scene`, `restart_scene`.

Generic component access: `get_prop_num(id, key)`, `set_prop_num(id, key, value)`, `get_prop_text(id, key)`, `set_prop_text(id, key, value)`.

Keys include `position.x/y/z`, `rotation.x/y/z`, `scale.x/y/z`, `visible`, `camera.fov`, `light.intensity`, `light.range`, `audio.volume`, `material.metallic`, `material.roughness`.

Runtime `set_collider_shape`, `set_collider_size_*`, `set_collider_mass`, and `set_collider_body_type` rebuild the live Rapier collider and body.

Dedicated collider/rigidbody accessors: `get/set_collider_enabled`, `body_type`, `mass`, `restitution`, `gravity_scale`, `friction`, `linear_damping`, `angular_damping`, `ccd`, `lock_rotation`, `freeze_position_x/y/z`, `freeze_rotation_x/y/z`, `can_sleep`, `dominance`, `shape_enabled`, `shape`, `size_x/y/z`, `radius`, `height`, `offset_x/y/z`, `layer`, `mask`, `sensor`, `character`, `character_shape`, `character_radius`, `character_height`, `character_offset_x/y/z`, `slope_limit`, `step_height`, `snap_distance`, `skin_width`, `push_force`.

Dedicated particle accessors: `get/set_particle_emission_rate`, `lifetime`, `speed`, `size`, `spread`, `gravity`, `color_r/g/b/a`, `burst_count`, `playing`, `flipbook_enabled`, `flipbook_columns`, `flipbook_rows`, `flipbook_fps`, `flipbook_loop`, `emitter_shape`, `local_space`, `blend_mode`, `max_particles`, `shape_radius`, `end_color_r/g/b/a`, `end_size_scale`, `drag`, `turbulence`, `wind_influence`, `spin_speed`, `collision_bounce`, plus `get/set_particle_flipbook_texture`.

Dedicated UI accessors: `get/set_ui_anchor_x/y`, `pivot_x/y`, `pos_x/y`, `width`, `height`, `rotation`, `z_index`, `opacity`, `bg_r/g/b/a`, `corner_radius`, `stroke_width`, `stroke_r/g/b/a`, `padding_l/t/r/b`, `clip_children`, `interactive`, `pass_through`, `text_r/g/b/a`, `font_size`, `text_align`, `image_tint_r/g/b/a`, joystick radii/deadzone/knob color, `image_fit`, hover/pressed/fill colors, `min_value`, `max_value`, `show_value_text`, animation duration/delay/intensity/looping/auto_play/ease, plus `get_ui_text`, `get/set_ui_image_path`.

## Physics

`set_velocity`, `get_vel_x/y/z`, `apply_impulse`, `apply_force`, `apply_torque`, `set_angular_velocity`, `move_and_slide`, `is_on_floor/wall/ceiling`, `raycast_dist`, `raycast_node`, `spherecast_dist`, `overlap_sphere_count`, `overlap_sphere_node`, `overlap_box_count`, `overlap_box_node`, `physics_explosion`, `joint_set_motor`.

## Input

Keyboard: `is_key_down`, `is_key_just_pressed`, `is_action_down`, `is_action_just_pressed`, `action_strength`.

Mouse: `mouse_x`, `mouse_y`, `mouse_dx`, `mouse_dy`, `is_mouse_down(button)`, `is_mouse_just_pressed(button)` (`0` left, `1` right, `2` middle).

Gamepad: `gamepad_axis_x`, `gamepad_axis_y`, `is_gamepad_pressed(name)`, `gamepad_connected`.

Touch and virtual sticks: `touch_count`, `touch_x(i)`, `touch_y(i)`, `touch_down(i)`, `touch_just_pressed(i)`, `input_x`, `input_y`, `get_joystick_x/y`, `is_button_pressed`, `is_button_clicked`.

## Rendering, GI, camera, audio, UI

Lights: `set_light_enabled`, `get_light_enabled`, `set_light_intensity`, `get_light_intensity`, `set_light_color`, `set_light_range`, `get_light_range`.

Materials: `set_material_color`, `set_material_pbr`, `get_material_metallic`, `get_material_roughness`, `set_emissive`.

GI: `set_gi_enabled`, `get_gi_enabled`, `set_gi_preset`, `set_gi_intensity`, `get_gi_intensity`, bounce/sky/sun/ground/albedo/ambient/range getters and setters.

Camera: `set_active_camera`, `set_fov`, `get_fov`, `camera_shake`.

Audio: `play_sound`, `stop_sound`, `play_sound_3d`, `set_bus_volume`, `get_bus_volume`, `set_node_audio_volume`, `get_audio_volume`.

Animation: `get_anim_playing`. Signals: `emit_signal`, `has_signal`, `connect_signal(name, handler)`.

UI: `set_ui_text`, `get_ui_text`, `set_ui_value`, `set_ui_progress`, `get_ui_progress`, `set_ui_color`, `set_ui_pos`, `set_ui_checked`, `get_ui_checked`, `play_ui_anim`, `stop_ui_anim`, plus the dedicated `get/set_ui_*` field accessors above.

## Project settings from scripts

`project_get_num(key)`, `project_get_text(key)`, `project_set_num(key, value)`, `project_set_text(key, value)`.

Keys include `app_name`, `version_name`, `target_fps`, `gravity_y`, `window_width`, `window_height`, `vsync`, `gi_quality`.

## Time, random, save, debug

`wait(seconds)`, `timer_set`, `timer_left`, `timer_done`, `elapsed`, `get_dt`, `rand`, `rand_range`, `rand_int`, `save_var`, `load_var`, `has_save_var`, `delete_save_var`, `save_str`, `load_str`, `user_data_path`, `log`, `log_text`.

Saves go to the user data directory (`~/.local/share/bbe/<project>/` on Linux, or `BBE_USER_DATA`). Runtime errors include the file name, hook, function, and source line, and Playtest writes them to the editor console.

## Math

`sin`, `cos`, `tan`, `asin`, `acos`, `atan2`, `sqrt`, `abs`, `floor`, `ceil`, `round`, `min`, `max`, `clamp`, `lerp`, `pow`, `deg_to_rad`, `rad_to_deg`, `sign`, `dist_3d`, `vec3_len`, `vec2`, `vec3`, `color`.
