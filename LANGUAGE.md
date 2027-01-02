# BludosBitten (`.bb`) Language Specification (v1.1)

BludosBitten (`.bb`) is an original, beginner-friendly game scripting language designed to be **easier to read and write than Luau**—clean `{ }` blocks so scopes are always clear, with no `local`, no `then`, no `do`, no `end` spam, no `mut`, and no mandatory type annotations—while compiling to a zero-overhead 32-bit register bytecode VM that runs fast on Android without JIT.

## 1. Why `.bb` Is Easier Than Luau

| Task | Luau | **BludosBitten (`.bb`)** |
| :--- | :--- | :--- |
| Mutable variable | `local speed = 45` | `bite speed = 45` |
| Constant | *(no built-in keyword)* | `lock MAX_HP = 100` |
| Run on world launch | `function onStart() ... end` | `on once { ... }` |
| Run every frame | `function onUpdate(dt) ... end` | `on repeat(dt) { ... }` |
| Function | `local function jump(p) ... end` | `act jump(p) { ... }` |
| Return value | `return boost` | `give boost` |
| Branching | `if a then ... elseif b then ... end` | `if a { ... } elif b { ... }` |
| Repeat N times | `for i = 1, 5 do ... end` | `repeat 5 times { ... }` |
| While / For | `while hp > 0 do ... end` | `while hp > 0 { ... }` |
| Equality / Not equal | `==` / `~=` | `is` / `isnt` (or `==` / `!=`) |
| Comments | `-- comment` | `# comment` (or `//`) |

## 2. Core Syntax

### Variables & Constants
- **`bite name = value`** — declares a variable (mutable by default—just reassign with `name = new_value` or `+=`, `-=`, `*=`, `/=`).
- **`lock name = value`** — declares a read-only constant. Trying to modify it produces a friendly compile-time error.

### Game Hooks & Actions (Functions)
- **`on once { ... }`** — runs once automatically when the world launches.
- **`on repeat(dt) { ... }`** (or `on repeat { ... }`) — runs every frame while the world is playing (receives `dt` in seconds).
- **`on <custom>(params) { ... }`** — add any custom event hook (`on trigger()`, `on hit(dmg)`). Automatically binds to `on_<name>` in the engine.
- **`act <name>(params) { ... }`** — reusable helper actions.
- **Optional Types**: Unannotated parameters default to `num` (`f64`), and return types are automatically inferred from `give` statements. Add `: type` only when you want strict type checking (`int`, `num`, `bool`, `text`, `vec3`, `list<T>`, `none`).

### Control Flow & Logic
- **`if` / `elif` / `else` `{ ... }`** — clear curly-brace scopes with no `then` needed.
- **`repeat count times { ... }`** — lowers directly to the same zero-overhead `ForPrepI` / `ForStepI` integer loop bytecode as `for`.
- **`for i in start..end { ... }`** and **`while cond { ... }`** — no `do` keyword required.
- **Readable Logic**: `and`, `or`, `not`, `is` (`==`), `isnt` (`!=`) with short-circuit evaluation for `and` and `or`.
- **Compound Assignment**: `+=`, `-=`, `*=`, `/=`.
- **Data Shapes**: `shape Player { ... }` defines structured data. Construct with `Player(...)` and read/write fields with `p.hp`.
- **Methods and inheritance**: `shape Player : Entity { act damage(amount) { ... } }` and call `p.damage(10.0)`. Child constructors take parent fields first. Inside a child method, `super.damage(amount)` calls the parent implementation.
- **Top-level state**: `bite` / `lock` / `export` declarations persist across hooks.
- **Enums**: `enum Mode { Idle, Walk, Run }` exposes `Mode.Idle` and bare variant names.
- **Maps**: `{ "coins": 3.0 }` plus `bag["coins"]`, `map_len`, `map_keys`.
- **Vectors and colors**: `vec2`, `vec3`, `color(r, g, b, a)`.
- **Exports**: `export bite speed = 4.5 range(0.0, 12.0)` appears in the Inspector.
- **Wait**: `wait(seconds)` yields the current hook until the timer elapses.

## 3. Examples

### World Launch & Per-Frame Loop (`main.bb`)
```bb
# BludosBitten Script
on once {
    set_pos(0, 0.0, 1.0, 0.0)
}

on repeat(dt) {
    bite speed = 45.0
    rotate(0, 0.0, speed * dt, 0.0)
}
```

### Built-in Engine Functions
| Function | Description |
| :--- | :--- |
| `move(id, dx, dy, dz)` | Move a node by a delta offset (`0` = all scene nodes) |
| `set_pos(id, x, y, z)` | Set a node's local position (`0` = all scene nodes) |
| `rotate(id, rx, ry, rz)` | Add rotation in degrees (`0` = all scene nodes) |
| `set_rot(id, rx, ry, rz)` | Set a node's local rotation in degrees (`0` = all scene nodes) |
| `set_scale(id, sx, sy, sz)` | Set a node's local scale (`0` = all scene nodes) |
| `set_velocity(id, vx, vy, vz)` | Set linear velocity on a 3D or 2D physics body (`0` = owner node in per-node scripts, or all bodies) |
| `apply_impulse(id, ix, iy, iz)` | Apply an instant linear impulse to a 3D or 2D physics body (`0` = owner node in per-node scripts, or all bodies) |
| `get_pos_x(id)`, `get_pos_y(id)`, `get_pos_z(id)` | Read a node's current position |
| `set_time(hours)` | Set the world's sky time of day (`0.0`–`24.0`) |
| `log(value)` | Print a numeric value to the Playtest console |
| `play_sound(id)` | Trigger a sound effect cue |
| `emit_particles(id, count)` | Emit a particle burst (`count` clamped to `1`–`256`; `0` = owner node in per-node scripts) |
| `load_scene(index)` | Switch to another scene by zero-based index during Playtest |
| `set_visible(id, visible)` | Show (`visible != 0`) or hide (`0`) a node during Playtest (`0` = owner node in per-node scripts) |
| `elapsed()` | Read elapsed Playtest time in seconds |
| `rand()` | Generate a pseudo-random number in `[0.0, 1.0)` |
| `input_x()`, `input_y()` | Read `-1.0`..`1.0` axes from any user-placed `Joystick` in UI Mode |
| `is_pressed(action_id)` | Returns `1.0` while a user-placed `Button` with `action_id` is held |
| `get_mouse_dx()`, `get_mouse_dy()` | Read this frame's mouse-look delta in pixels |
| `set_ui_value(node_id, val)` | Live-updates a `UiLabel` numeric display during Playtest |
| `set_ui_progress(node_id, 0..1)` | Live-updates a `UiProgressBar` fill during Playtest |
| `sin(rad)`, `cos(rad)` | Trigonometric helpers |
| `mouse_x()`, `mouse_y()`, `touch_count()` | Mouse and multi-touch queries |
| `project_get_num(key)`, `project_get_text(key)` | Read project settings |
| `wait(seconds)` | Yield the current hook until the timer elapses |
| `overlap_sphere_count(x, y, z, r)` | Count overlapping colliders |

### Readable Conditions & `elif`
```bb
act dash_power(stamina: int, on_ground: bool, stunned: bool) {
    lock min_stamina = 25
    if stunned or stamina < min_stamina {
        give 0
    } elif on_ground and stamina >= 50 {
        give 100
    } else {
        give 50
    }
}
```

### SIMD `vec3` Motion Step
```bb
act step_patrol(steps: int) {
    bite pos = vec3(0.0, 1.0, 0.0)
    lock velocity = vec3(0.5, 0.0, 0.25)
    repeat steps times {
        pos += velocity * 0.016
    }
    give vec3_dot(pos, vec3(1.0, 0.0, 0.0))
}
```

## 4. Built-in Intrinsics
- `sqrt(x)` — square root
- `abs(x)` — absolute value
- `vec3(x, y, z)`, `vec3_dot(a, b)`, `.x` / `.y` / `.z`
- `list_len(items)` — list length

## 5. Execution Model & Android Compliance
- **Register-Based 32-bit Bytecode VM**: Pure-Rust interpreter (`crates/bbe-bb`) using fixed-width 32-bit instructions (`ABC`, `ABx`, `AsBx`), avoiding runtime JIT/`execmem` to stay 100% compliant with Android 10–17 W^X and SELinux policies.
- **Dual-Bank Register File**: 64-bit NaN-boxed scalar registers (`num`, `int`, `bool`, `none`, `ObjHandle`) + 16-byte aligned `[f32; 4]` SIMD registers for zero-allocation `vec3` math.
- **Memory Management**: Generational arena (`Heap`) with string interning and time-budgeted incremental tri-color mark-sweep GC.
- **Hot Reload & Diagnostics**: Every token tracks exact byte spans resolved to `(line, col)` with `ariadne` hints, and `Vm::hot_reload(new_module)` swaps bytecode atomically between frames.
