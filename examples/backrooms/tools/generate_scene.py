#!/usr/bin/env python3
import json
import random
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CELL = 4.15
GRID = 12
WALL_H = 2.86
WALL_T = 0.18
SEED = 1994


def node(nid, name, kind, parent, **kwargs):
    n = {
        "id": nid,
        "name": name,
        "kind": kind,
        "visible": True,
        "transform": {
            "position": kwargs.pop("pos", [0.0, 0.0, 0.0]),
            "rotation_deg": kwargs.pop("rot", [0.0, 0.0, 0.0]),
            "scale": kwargs.pop("scale", [1.0, 1.0, 1.0]),
        },
        "material": kwargs.pop("material", {"base_color": [0.8, 0.8, 0.8], "roughness": 0.7, "metallic": 0.0}),
        "collider": kwargs.pop("collider", {"enabled": False, "shape": "None"}),
        "physics": kwargs.pop("physics", {"enabled": False, "is_static": True, "body_type": "Static"}),
        "light": kwargs.pop("light", {"color": [1.0, 0.96, 0.88], "intensity": 2.5, "range": 12.0, "cast_shadows": False, "enabled": True}),
        "camera": kwargs.pop("camera", {"fov_deg": 60.0, "near_clip": 0.08, "far_clip": 80.0, "is_active": False}),
        "trigger": kwargs.pop("trigger", {"half_extents": [1.5, 1.5, 1.5], "one_shot": False, "enabled": True}),
        "audio": kwargs.pop("audio", {"clip_name": "", "volume": 0.8, "pitch": 1.0, "looping": False, "spatial": False, "max_distance": 25.0, "play_on_start": False}),
    }
    if parent is not None:
        n["parent_id"] = parent
    n.update(kwargs)
    return n


def mat(tex, color, rough=0.82, metal=0.0, uv=(1.0, 1.0), emit=0.0, emit_col=(1.0, 0.95, 0.75), normal=None, rough_map=None):
    m = {
        "base_color": list(color),
        "metallic": metal,
        "roughness": rough,
        "albedo_texture": tex,
        "uv_scale": [uv[0], uv[1]],
        "texture_wrap_u": "Repeat",
        "texture_wrap_v": "Repeat",
        "normal_scale": 0.85,
    }
    if normal:
        m["normal_texture"] = normal
    if rough_map:
        m["roughness_map"] = rough_map
    if emit > 0.0:
        m["emission_color"] = list(emit_col)
        m["emission_strength"] = emit
        m["emissive"] = emit
    return m


def solid_collider():
    return {"enabled": True, "shape": "Box", "size": [1.0, 1.0, 1.0]}


def maze(rng):
    w = h = GRID
    visited = [[False] * w for _ in range(h)]
    walls_n = [[True] * w for _ in range(h)]
    walls_w = [[True] * w for _ in range(h)]
    stack = [(0, 0)]
    visited[0][0] = True
    while stack:
        x, z = stack[-1]
        opts = []
        if z + 1 < h and not visited[z + 1][x]:
            opts.append((x, z + 1, "n"))
        if z - 1 >= 0 and not visited[z - 1][x]:
            opts.append((x, z - 1, "s"))
        if x + 1 < w and not visited[z][x + 1]:
            opts.append((x + 1, z, "e"))
        if x - 1 >= 0 and not visited[z][x - 1]:
            opts.append((x - 1, z, "w"))
        if not opts:
            stack.pop()
            continue
        nx, nz, d = rng.choice(opts)
        if d == "n":
            walls_n[z][x] = False
        elif d == "s":
            walls_n[nz][nx] = False
        elif d == "e":
            walls_w[z][nx] = False
        else:
            walls_w[z][x] = False
        visited[nz][nx] = True
        stack.append((nx, nz))
    for _ in range(22):
        x = rng.randrange(w)
        z = rng.randrange(h)
        if rng.random() < 0.5 and z + 1 < h:
            walls_n[z][x] = False
        elif x + 1 < w:
            walls_w[z][x + 1] = False
    # Guarantee a long spawn corridor so the first view reads as Level 0.
    for x in range(0, 6):
        walls_w[0][x + 1] = False
    walls_n[0][3] = False
    walls_n[0][5] = False
    # Carve a few 2x2 rooms so the maze opens into liminal chambers.
    for rx, rz in ((2, 2), (5, 7), (8, 3), (3, 9), (9, 8)):
        if rx + 1 < w and rz + 1 < h:
            walls_w[rz][rx + 1] = False
            walls_w[rz + 1][rx + 1] = False
            walls_n[rz][rx] = False
            walls_n[rz][rx + 1] = False
    return walls_n, walls_w


def open_dirs(walls_n, walls_w, x, z):
    opens = []
    if z + 1 < GRID and not walls_n[z][x]:
        opens.append((0, 1, 180.0))
    if z - 1 >= 0 and not walls_n[z - 1][x]:
        opens.append((0, -1, 0.0))
    if x + 1 < GRID and not walls_w[z][x + 1]:
        opens.append((1, 0, -90.0))
    if x - 1 >= 0 and not walls_w[z][x]:
        opens.append((-1, 0, 90.0))
    return opens


def corridor_run(walls_n, walls_w, x, z, dx, dz):
    length = 0
    cx, cz = x, z
    while True:
        nx, nz = cx + dx, cz + dz
        if not (0 <= nx < GRID and 0 <= nz < GRID):
            break
        if dx == 1 and walls_w[cz][nx]:
            break
        if dx == -1 and walls_w[cz][cx]:
            break
        if dz == 1 and walls_n[cz][cx]:
            break
        if dz == -1 and walls_n[nz][cx]:
            break
        length += 1
        cx, cz = nx, nz
        if length > 8:
            break
    return length


def spawn_yaw(walls_n, walls_w):
    best = (-1, -90.0)
    for dx, dz, yaw in open_dirs(walls_n, walls_w, 0, 0):
        run = corridor_run(walls_n, walls_w, 0, 0, dx, dz)
        if run > best[0]:
            best = (run, yaw)
    return best[1]


def patrol_cells(walls_n, walls_w):
    start = (4, 0)
    path = [start]
    seen = {start}
    cx, cz = start
    for _ in range(14):
        opts = []
        for dx, dz, _yaw in open_dirs(walls_n, walls_w, cx, cz):
            nxt = (cx + dx, cz + dz)
            if nxt not in seen:
                opts.append(nxt)
        if not opts:
            break
        cx, cz = opts[0]
        seen.add((cx, cz))
        path.append((cx, cz))
    if len(path) < 4:
        path = [(4, 4), (5, 4), (5, 5), (4, 5), (4, 4)]
    return path


def cell_center(x, z):
    ox = -(GRID * CELL) * 0.5 + CELL * 0.5
    oz = -(GRID * CELL) * 0.5 + CELL * 0.5
    return ox + x * CELL, oz + z * CELL


def main():
    rng = random.Random(SEED)
    walls_n, walls_w = maze(rng)
    nodes = []
    nid = 1
    env = nid
    nodes.append(node(env, "Environment", "Environment", None))
    nid += 1

    extent = GRID * CELL
    floor_id = nid
    nodes.append(
        node(
            floor_id,
            "DampCarpet",
            "Cube",
            env,
            pos=[0.0, -0.08, 0.0],
            scale=[extent + 0.4, 0.16, extent + 0.4],
            material=mat("textures/carpet.jpg", [0.90, 0.84, 0.68], 0.94, uv=(extent / 1.35, extent / 1.35), normal="textures/carpet_n.jpg", rough_map="textures/carpet_r.jpg"),
            collider=solid_collider(),
        )
    )
    nid += 1
    nodes.append(
        node(
            nid,
            "DropCeiling",
            "Cube",
            env,
            pos=[0.0, WALL_H + 0.08, 0.0],
            scale=[extent + 0.4, 0.16, extent + 0.4],
            material=mat("textures/ceiling.jpg", [0.86, 0.84, 0.74], 0.78, uv=(extent / 1.22, extent / 1.22), normal="textures/ceiling_n.jpg", rough_map="textures/ceiling_r.jpg"),
            collider=solid_collider(),
        )
    )
    nid += 1

    wall_mat = mat("textures/wallpaper.jpg", [0.96, 0.90, 0.72], 0.88, uv=(2.15, 1.35), normal="textures/wallpaper_n.jpg", rough_map="textures/wallpaper_r.jpg")
    trim_mat = mat("textures/trim.jpg", [0.92, 0.86, 0.68], 0.68, uv=(2.0, 0.4), normal="textures/trim_n.jpg", rough_map="textures/trim_r.jpg")

    def add_wall(name, pos, scale):
        nonlocal nid
        nodes.append(
            node(
                nid,
                name,
                "Cube",
                env,
                pos=pos,
                scale=scale,
                material=wall_mat,
                collider=solid_collider(),
            )
        )
        nid += 1
        nodes.append(
            node(
                nid,
                name + "Base",
                "Cube",
                env,
                pos=[pos[0], 0.12, pos[2]],
                scale=[scale[0] + 0.02, 0.24, scale[2] + 0.02],
                material=trim_mat,
                collider={"enabled": False, "shape": "None"},
            )
        )
        nid += 1

    half = extent * 0.5
    for z in range(GRID):
        for x in range(GRID):
            cx, cz = cell_center(x, z)
            if walls_w[z][x]:
                add_wall(f"WallW_{x}_{z}", [cx - CELL * 0.5, WALL_H * 0.5, cz], [WALL_T, WALL_H, CELL + WALL_T])
            if walls_n[z][x]:
                add_wall(f"WallN_{x}_{z}", [cx, WALL_H * 0.5, cz + CELL * 0.5], [CELL + WALL_T, WALL_H, WALL_T])
            if x == GRID - 1:
                add_wall(f"WallE_{x}_{z}", [cx + CELL * 0.5, WALL_H * 0.5, cz], [WALL_T, WALL_H, CELL + WALL_T])
            if z == 0:
                add_wall(f"WallS_{x}_{z}", [cx, WALL_H * 0.5, cz - CELL * 0.5], [CELL + WALL_T, WALL_H, WALL_T])

    light_ids = []
    lamp_ids = []
    for z in range(0, GRID, 2):
        for x in range(0, GRID, 2):
            cx, cz = cell_center(x, z)
            lamp = nid
            nodes.append(
                node(
                    lamp,
                    f"FluoroPanel_{x}_{z}",
                    "Cube",
                    env,
                    pos=[cx, WALL_H - 0.04, cz],
                    scale=[2.7, 0.08, 0.78],
                    material=mat("textures/lamp.jpg", [1.0, 0.98, 0.88], 0.12, emit=14.0),
                    collider={"enabled": False, "shape": "None"},
                )
            )
            nid += 1
            lid = nid
            flicker = (x + z) % 4 == 0
            nodes.append(
                node(
                    lid,
                    f"FluoroLight_{x}_{z}",
                    "PointLightLite",
                    env,
                    pos=[cx, WALL_H - 0.22, cz],
                    light={
                        "color": [1.0, 0.96, 0.82],
                        "intensity": 6.8 if not flicker else 4.2,
                        "range": 12.0,
                        "cast_shadows": False,
                        "enabled": True,
                        "is_lite": True,
                    },
                )
            )
            nid += 1
            light_ids.append(lid)
            lamp_ids.append(lamp)

    spawn_x, spawn_z = cell_center(0, 0)
    spawn_face = spawn_yaw(walls_n, walls_w)
    player = nid
    nodes.append(
        node(
            player,
            "Player",
            "CharacterBody3D",
            env,
            pos=[spawn_x, 0.92, spawn_z],
            rot=[0.0, spawn_face, 0.0],
            has_character_body=True,
            character_body={
                "collider_shape": "Capsule",
                "capsule_radius": 0.32,
                "capsule_height": 1.72,
                "collider_offset": [0.0, 0.0, 0.0],
                "move_speed": 3.4,
                "sprint_multiplier": 1.55,
                "jump_velocity": 0.0,
                "gravity_scale": 1.0,
                "max_slope_deg": 50.0,
                "step_height": 0.3,
                "ground_snap": True,
                "push_force": 4.0,
            },
        )
    )
    nid += 1
    cam = nid
    nodes.append(
        node(
            cam,
            "FpsCamera",
            "Camera",
            player,
            pos=[0.0, 0.70, 0.0],
            rot=[-2.0, 0.0, 0.0],
            camera={"fov_deg": 72.0, "near_clip": 0.05, "far_clip": 64.0, "is_active": True},
        )
    )
    nid += 1

    exit_x, exit_z = cell_center(GRID - 1, GRID - 1)
    door = nid
    nodes.append(
        node(
            door,
            "ExitDoor",
            "Cube",
            env,
            pos=[exit_x, 1.15, exit_z + CELL * 0.42],
            scale=[1.15, 2.3, 0.12],
            material=mat("textures/door.jpg", [0.35, 0.38, 0.32], 0.45, metal=0.55, uv=(1.0, 1.6), normal="textures/door_n.jpg", rough_map="textures/door_r.jpg"),
            collider=solid_collider(),
        )
    )
    nid += 1
    trigger = nid
    nodes.append(
        node(
            trigger,
            "ExitTrigger",
            "TriggerZone",
            env,
            pos=[exit_x, 1.1, exit_z + 0.6],
            trigger={"half_extents": [1.1, 1.3, 1.1], "one_shot": False, "enabled": True},
        )
    )
    nid += 1

    wanderer = nid
    patrol = patrol_cells(walls_n, walls_w)
    wx, wz = cell_center(*patrol[0])
    nodes.append(
        node(
            wanderer,
            "Wanderer",
            "Capsule",
            env,
            pos=[wx, 0.95, wz],
            scale=[0.55, 1.7, 0.55],
            material={"base_color": [0.07, 0.07, 0.06], "roughness": 0.92, "metallic": 0.0},
            collider={"enabled": False, "shape": "None"},
        )
    )
    nid += 1
    nodes.append(
        node(
            nid,
            "WandererHead",
            "Sphere",
            wanderer,
            pos=[0.0, 1.05, 0.0],
            scale=[0.42, 0.42, 0.42],
            material={"base_color": [0.05, 0.05, 0.045], "roughness": 0.88, "metallic": 0.0},
            collider={"enabled": False, "shape": "None"},
        )
    )
    nid += 1

    hum = nid
    nodes.append(
        node(
            hum,
            "HumSource",
            "AudioSource",
            env,
            pos=[spawn_x, 2.4, spawn_z],
            audio={
                "clip_name": "audio/fluorescent_hum.wav",
                "volume": 0.55,
                "pitch": 1.0,
                "looping": True,
                "spatial": False,
                "max_distance": 40.0,
                "play_on_start": True,
            },
        )
    )
    nid += 1
    step_ids = []
    for i in range(4):
        sid = nid
        nodes.append(
            node(
                sid,
                f"Footstep{i}",
                "AudioSource",
                player,
                pos=[0.0, 0.1, 0.0],
                audio={
                    "clip_name": f"audio/footstep_{i}.wav",
                    "volume": 0.7,
                    "pitch": 1.0,
                    "looping": False,
                    "spatial": False,
                    "max_distance": 12.0,
                    "play_on_start": False,
                },
            )
        )
        nid += 1
        step_ids.append(sid)
    door_sfx = nid
    nodes.append(
        node(
            door_sfx,
            "DoorSound",
            "AudioSource",
            env,
            pos=[exit_x, 1.2, exit_z],
            audio={
                "clip_name": "audio/door.wav",
                "volume": 0.9,
                "pitch": 0.85,
                "looping": False,
                "spatial": True,
                "max_distance": 18.0,
                "play_on_start": False,
            },
        )
    )
    nid += 1

    gui = nid
    nodes.append(node(gui, "Hud", "Gui", None))
    nid += 1
    hud = nid
    nodes.append(
        node(
            hud,
            "Objective",
            "UiTextView",
            gui,
            ui={
                "pos_x": 36.0,
                "pos_y": 28.0,
                "anchor_x": 0.0,
                "anchor_y": 0.0,
                "width": 280.0,
                "height": 44.0,
                "bg_color": [0.08, 0.07, 0.04, 0.55],
                "text": "LEVEL 0",
                "text_color": [0.93, 0.88, 0.62, 0.95],
                "font_size": 20.0,
                "interactive": False,
            },
        )
    )
    nid += 1
    joy = nid
    nodes.append(
        node(
            joy,
            "MoveStick",
            "UiJoyStick",
            gui,
            ui={
                "anchor_x": 0.14,
                "anchor_y": 0.78,
                "pos_x": 0.0,
                "pos_y": 0.0,
                "width": 156.0,
                "height": 156.0,
                "bg_color": [0.18, 0.16, 0.08, 0.42],
                "joystick_outer_radius": 72.0,
                "joystick_knob_radius": 28.0,
                "joystick_knob_color": [0.95, 0.88, 0.55, 0.92],
                "interactive": True,
            },
        )
    )
    nid += 1
    look = nid
    nodes.append(
        node(
            look,
            "LookPad",
            "UiFrame",
            gui,
            ui={
                "anchor_x": 0.72,
                "anchor_y": 0.52,
                "pos_x": 0.0,
                "pos_y": 0.0,
                "width": 420.0,
                "height": 520.0,
                "bg_color": [0.0, 0.0, 0.0, 0.0],
                "interactive": True,
                "stroke_width": 0.0,
                "text": "",
            },
            script_source=(
                "on touch_drag(dx, dy) {\n"
                "    bite yaw = get_var(\"yaw\") - dx * 0.18\n"
                "    bite pitch = clamp(get_var(\"pitch\") - dy * 0.14, -78.0, 78.0)\n"
                "    set_var(\"yaw\", yaw)\n"
                "    set_var(\"pitch\", pitch)\n"
                f"    set_rot({player}, 0.0, yaw, 0.0)\n"
                f"    set_rot({cam}, pitch, 0.0, 0.0)\n"
                "}\n"
            ),
        )
    )
    nid += 1
    sprint_btn = nid
    nodes.append(
        node(
            sprint_btn,
            "SprintBtn",
            "UiTextButton",
            gui,
            ui={
                "anchor_x": 0.88,
                "anchor_y": 0.78,
                "pos_x": 0.0,
                "pos_y": 0.0,
                "width": 120.0,
                "height": 56.0,
                "bg_color": [0.22, 0.18, 0.08, 0.72],
                "text": "SPRINT",
                "text_color": [0.96, 0.90, 0.62, 1.0],
                "font_size": 18.0,
                "interactive": True,
            },
        )
    )
    nid += 1
    interact_btn = nid
    nodes.append(
        node(
            interact_btn,
            "InteractBtn",
            "UiTextButton",
            gui,
            ui={
                "anchor_x": 0.88,
                "anchor_y": 0.64,
                "pos_x": 0.0,
                "pos_y": 0.0,
                "width": 120.0,
                "height": 56.0,
                "bg_color": [0.22, 0.18, 0.08, 0.72],
                "text": "USE",
                "text_color": [0.96, 0.90, 0.62, 1.0],
                "font_size": 18.0,
                "interactive": True,
            },
        )
    )
    nid += 1

    waypoints = []
    for z in range(1, GRID - 1, 2):
        for x in range(1, GRID - 1, 3):
            cx, cz = cell_center(x, z)
            waypoints.append((cx, cz))

    scene = {
        "name": "BackroomsLevel0",
        "next_node_id": nid,
        "main_script": "",
        "environment": {
            "sky_mode": 0,
            "time_of_day": 2.0,
            "turbidity": 8.0,
            "atmosphere": 0.05,
            "sun_angle": 8.0,
            "exposure": 1.06,
            "fog_enabled": True,
            "fog_color": [0.55, 0.50, 0.34],
            "fog_density": 0.009,
            "global_illumination": {
                "enabled": True,
                "intensity": 1.22,
                "bounce_strength": 1.15,
                "multi_bounce": True,
                "sky_strength": 0.01,
                "sun_bounce": 0.04,
                "ground_factor": 0.42,
                "bounce_albedo": 0.86,
                "ambient": 0.018,
                "ambient_color": [0.72, 0.66, 0.42],
                "probe_range": 16.0,
            },
        },
        "post_process": {
            "tonemap_mode": 0,
            "exposure": 1.02,
            "contrast": 1.18,
            "saturation": 1.02,
            "bloom_enabled": True,
            "bloom_intensity": 0.34,
            "bloom_threshold": 0.62,
            "vignette_enabled": True,
            "vignette_intensity": 0.32,
            "vignette_smoothness": 0.52,
            "ao_enabled": True,
            "ao_intensity": 0.62,
            "grain_enabled": True,
            "grain_intensity": 0.045,
        },
        "nodes": nodes,
    }

    (ROOT / "scenes").mkdir(parents=True, exist_ok=True)
    (ROOT / "scenes" / "main.bbscene").write_text(json.dumps(scene, indent=2), encoding="utf-8")

    lights_lit = ", ".join(str(i) for i in light_ids)
    lamps_lit = ", ".join(str(i) for i in lamp_ids)
    patrol_pts = [cell_center(x, z) for x, z in patrol]
    if len(patrol_pts) < 2:
        patrol_pts = [cell_center(4, 4), cell_center(5, 4)]
    wander_lines = [
        '    bite wander_t = get_var("wander_t") + dt * 0.55',
        '    bite wi = get_var("wander_i")',
        "    bite wx = %.3f" % patrol_pts[0][0],
        "    bite wz = %.3f" % patrol_pts[0][1],
        "    bite nx = %.3f" % patrol_pts[1][0],
        "    bite nz = %.3f" % patrol_pts[1][1],
    ]
    for i, ((x0, z0), (x1, z1)) in enumerate(zip(patrol_pts, patrol_pts[1:] + patrol_pts[:1])):
        wander_lines.append(f"    if wi > {i - 0.5:.1f} and wi < {i + 0.5:.1f} {{")
        wander_lines.append(f"        wx = {x0:.3f}")
        wander_lines.append(f"        wz = {z0:.3f}")
        wander_lines.append(f"        nx = {x1:.3f}")
        wander_lines.append(f"        nz = {z1:.3f}")
        wander_lines.append("    }")
    wander_lines.extend(
        [
            "    if wander_t >= 1.0 {",
            "        wander_t = wander_t - 1.0",
            "        wi = wi + 1.0",
            f"        if wi >= {len(patrol_pts):.1f} {{",
            "            wi = 0.0",
            "        }",
            '        set_var("wander_i", wi)',
            "    }",
            '    set_var("wander_t", wander_t)',
            "    wx = wx + (nx - wx) * wander_t",
            "    wz = wz + (nz - wz) * wander_t",
            f"    set_pos({wanderer}, wx, 0.92, wz)",
            "    set_rot(%d, 0.0, rad_to_deg(atan2(nx - wx, nz - wz)), 0.0)" % wanderer,
        ]
    )
    wander_block = "\n".join(wander_lines)
    script = f"""# Backrooms Level 0
on once {{
    set_var("yaw", {spawn_face:.1f})
    set_var("pitch", -2.0)
    set_var("step_timer", 0.0)
    set_var("step_i", 0.0)
    set_var("won", 0.0)
    set_var("wander_t", 0.0)
    set_var("wander_i", 0.0)
    set_var("flicker_t", 0.0)
    set_active_camera({cam})
    set_fov({cam}, 72.0)
    set_fog(1, 0.55, 0.50, 0.34, 0.009)
    set_sky_exposure(1.06)
    set_gi_preset("indoor")
    set_gi_enabled(1)
    set_gi_intensity(1.22)
    set_gi_bounce(1.15)
    set_gi_multi_bounce(1)
    set_gi_sky(0.01)
    set_gi_sun_bounce(0.04)
    set_gi_albedo(0.86)
    set_gi_ambient(0.018)
    set_gi_range(16.0)
    play_sound({hum})
    set_rot({player}, 0.0, {spawn_face:.1f}, 0.0)
    set_rot({cam}, -2.0, 0.0, 0.0)
    set_ui_text({hud}, "LEVEL 0")
}}

on repeat(dt) {{
    bite yaw = get_var("yaw")
    bite pitch = get_var("pitch")
    bite mx = get_mouse_dx()
    bite my = get_mouse_dy()
    yaw = yaw - mx * 0.14
    pitch = clamp(pitch - my * 0.12, -78.0, 78.0)
    set_var("yaw", yaw)
    set_var("pitch", pitch)
    set_rot({player}, 0.0, yaw, 0.0)
    set_rot({cam}, pitch, 0.0, 0.0)

    bite ix = get_joystick_x({joy})
    bite iz = get_joystick_y({joy})
    if is_key_down("A") > 0.5 {{
        ix = ix - 1.0
    }}
    if is_key_down("D") > 0.5 {{
        ix = ix + 1.0
    }}
    if is_key_down("W") > 0.5 {{
        iz = iz + 1.0
    }}
    if is_key_down("S") > 0.5 {{
        iz = iz - 1.0
    }}
    bite mag = sqrt(ix * ix + iz * iz)
    if mag > 1.0 {{
        ix = ix / mag
        iz = iz / mag
    }}
    bite speed = 3.35
    if is_key_down("Shift") > 0.5 or is_key_down("F") > 0.5 or is_key_down("West") > 0.5 or is_button_pressed({sprint_btn}) > 0.5 {{
        speed = 5.1
    }}
    bite fx = get_forward_x({player})
    bite fz = get_forward_z({player})
    bite rx = get_right_x({player})
    bite rz = get_right_z({player})
    bite vx = (rx * ix + fx * iz) * speed
    bite vz = (rz * ix + fz * iz) * speed
    bite vy = -9.8
    if is_on_floor({player}) > 0.5 {{
        vy = -1.2
    }}
    move_and_slide({player}, vx * dt, vy * dt, vz * dt)

    bite moving = abs(ix) + abs(iz)
    bite step_timer = get_var("step_timer")
    bite step_i = get_var("step_i")
    if moving > 0.1 and is_on_floor({player}) > 0.5 {{
        step_timer = step_timer + dt
        bite pace = 0.46
        if speed > 4.0 {{
            pace = 0.32
        }}
        if step_timer >= pace {{
            step_timer = 0.0
            if step_i < 0.5 {{
                play_sound({step_ids[0]})
            }} elif step_i < 1.5 {{
                play_sound({step_ids[1]})
            }} elif step_i < 2.5 {{
                play_sound({step_ids[2]})
            }} else {{
                play_sound({step_ids[3]})
            }}
            step_i = step_i + 1.0
            if step_i >= 4.0 {{
                step_i = 0.0
            }}
        }}
    }} else {{
        step_timer = 0.4
    }}
    set_var("step_timer", step_timer)
    set_var("step_i", step_i)

    bite flicker_t = get_var("flicker_t") + dt
    set_var("flicker_t", flicker_t)
    bite lights = [{lights_lit}]
    bite lamps = [{lamps_lit}]
    bite nlights = list_len(lights)
    bite lf = 0.0
    for li in 0..nlights {{
        bite wave = sin(flicker_t * (6.4 + lf * 0.31) + lf)
        bite buzz = 6.2 + wave * 1.05
        bite cycle = sin(flicker_t * 0.31 + lf * 1.7)
        if cycle < -0.72 {{
            bite fade = clamp((cycle + 1.0) / 0.28, 0.0, 1.0)
            buzz = buzz * fade
        }}
        if wave < -0.86 {{
            buzz = buzz * 0.18
        }}
        set_light_intensity(lights[li], buzz)
        set_emissive(lamps[li], 1.0, 0.96, 0.78, buzz * 2.1)
        lf = lf + 1.0
    }}

{wander_block}

    bite won = get_var("won")
    bite near = 0.0
    bite ex = get_pos_x({player})
    bite ez = get_pos_z({player})
    bite ddx = get_pos_x({door}) - ex
    bite ddz = get_pos_z({door}) - ez
    if elapsed() > 1.0 and sqrt(ddx * ddx + ddz * ddz) < 1.85 and abs(ex) + abs(ez) > 1.0 {{
        near = 1.0
    }}
    if won < 0.5 and near > 0.5 and (is_key_down("E") > 0.5 or is_key_down("Space") > 0.5 or is_key_down("South") > 0.5 or is_button_pressed({interact_btn}) > 0.5 or is_button_clicked({interact_btn}) > 0.5) {{
        won = 1.0
        play_sound({door_sfx})
        set_visible({door}, 0)
        set_ui_text({hud}, "EXIT FOUND")
    }}
    set_var("won", won)
}}

on trigger(other) {{
    if get_var("won") < 0.5 {{
        set_ui_text({hud}, "LEVEL 0")
    }}
}}
"""
    (ROOT / "scripts").mkdir(parents=True, exist_ok=True)
    (ROOT / "scripts" / "main.bb").write_text(script, encoding="utf-8")
    meta = {
        "player": player,
        "camera": cam,
        "lights": light_ids,
        "exit": [exit_x, exit_z],
        "spawn": [spawn_x, spawn_z],
        "node_count": len(nodes),
    }
    (ROOT / "tools" / "scene_meta.json").write_text(json.dumps(meta, indent=2), encoding="utf-8")
    print(f"generated {len(nodes)} nodes, player={player}, cam={cam}")


if __name__ == "__main__":
    main()
