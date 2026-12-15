# BludosBitten (`.bb`) Language Specification (v1.0)

BludosBitten (`.bb`) is an original, beginner-friendly game scripting language designed to be **easier to read and write than Luau**—clean `{ }` blocks so scopes are always clear, with no `local`, no `then`, no `do`, no `end` spam, no `mut`, and no mandatory type annotations—while compiling to a zero-overhead 32-bit register bytecode VM that runs fast on Android without JIT.

## 1. Why `.bb` Is Easier Than Luau

| Task | Luau | **BludosBitten (`.bb`)** |
| :--- | :--- | :--- |
| Mutable variable | `local speed = 45` | `bite speed = 45` |
| Constant | *(no built-in keyword)* | `lock MAX_HP = 100` |
| Game event hook | `function onUpdate(dt) ... end` | `on update(dt) { ... }` |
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
- **`on <event>(params) { ... }`** — lifecycle and gameplay hooks (`on update(dt)`, `on start()`, `on touch(other)`). Automatically binds to `on_<event>` in the engine.
- **`act <name>(params) { ... }`** — reusable helper actions.
- **Optional Types**: Unannotated parameters default to `num` (`f64`), and return types are automatically inferred from `give` statements. Add `: type` only when you want strict type checking (`int`, `num`, `bool`, `text`, `vec3`, `list<T>`, `none`).

### Control Flow & Logic
- **`if` / `elif` / `else` `{ ... }`** — clear curly-brace scopes with no `then` needed.
- **`repeat count times { ... }`** — lowers directly to the same zero-overhead `ForPrepI` / `ForStepI` integer loop bytecode as `for`.
- **`for i in start..end { ... }`** and **`while cond { ... }`** — no `do` keyword required.
- **Readable Logic**: `and`, `or`, `not`, `is` (`==`), `isnt` (`!=`) with short-circuit evaluation for `and` and `or`.
- **Compound Assignment**: `+=`, `-=`, `*=`, `/=`.
- **Data Shapes**: `shape Player { ... }` defines structured data.

## 3. Examples

### Frame Update Hook (`main.bb`)
```bb
# BludosBitten Script
on update(dt) {
    bite speed = 45.0
    bite spin = 0.0
    repeat 3 times {
        spin += speed * dt
    }
    give spin
}
```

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
