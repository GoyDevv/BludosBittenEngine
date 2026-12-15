# BludosBitten (`.bb`) Language Specification (v0.1)

BludosBitten (`.bb`) is designed to read like clean, playful English while compiling to a statically typed, zero-overhead 32-bit register VM that runs fast on Android without JIT.

## 1. Execution Model & Android Compliance
- **Register-Based 32-bit Bytecode VM**: Pure-Rust interpreter (`crates/bbe-bb`) using fixed-width 32-bit instructions (`ABC`, `ABx`, `AsBx`), avoiding runtime JIT/`execmem` to remain 100% compliant with Android 10–17 W^X and SELinux policies.
- **Dual-Bank Register File**:
  - Scalar bank: 64-bit NaN-boxed `Value(u64)` (`f64`, `i32`, `bool`, `nil`, `ObjHandle`).
  - SIMD bank: 16-bite aligned `[f32; 4]` registers for zero-allocation `Vec3` math.
- **Memory Management**: Generational arena (`Heap`) with string interning and time-budgeted incremental tri-color mark-sweep GC (`write_barrier` on container mutation).

## 2. Types, Bindings & Operators
- **Primitives**: `i32`, `f64`, `bool`, `str`, `void`, `Vec3`, `List<T>`, user-defined `struct`.
- **Canonical Bindings**:
  - `bite name = value` — immutable binding with local type inference.
  - `bite mut name = value` — mutable binding.
  - Legacy aliases `let`, `let mut`, and `var` remain accepted by the parser for compatibility; the canonical formatter normalizes them to `bite` and `bite mut`.
- **English-Like Logic**:
  - `and` (`&&`), `or` (`||`), and `not` (`!`) operate on `bool` values with short-circuit evaluation for `and` and `or`.
  - The canonical formatter emits `and`, `or`, and `not`.
- **Functions**: `fn name(param: Type) -> RetType { ... }`.
- **Control Flow**:
  - `if` / `else`
  - `while cond { ... }`
  - `for i in start..end { ... }`
  - `repeat count times { ... }` — lowers directly to the same zero-overhead `ForPrepI` / `ForStepI` integer loop bytecode as `for`.
  - `return`

## 3. Examples

### Bindings & Readable Logic
```bb
fn can_dash(stamina: i32, on_ground: bool, stunned: bool) -> bool {
    bite min_stamina = 25
    bite has_energy = stamina >= min_stamina
    return has_energy and (on_ground or stamina >= 50) and not stunned
}
```

### Mutable State & `repeat N times`
```bb
fn charge_combo(hits: i32, base_damage: i32) -> i32 {
    bite mut total = 0
    bite mut bonus = base_damage
    repeat hits times {
        total = total + bonus
        bonus = bonus + 5
    }
    return total
}
```

### SIMD `Vec3` Motion Step
```bb
fn step_patrol(steps: i32) -> f64 {
    bite mut pos = Vec3(0.0, 1.0, 0.0)
    bite velocity = Vec3(0.5, 0.0, 0.25)
    repeat steps times {
        pos = pos + velocity * 0.016
    }
    return vec3_dot(pos, Vec3(1.0, 0.0, 0.0))
}
```

## 4. Built-in Intrinsics
- `sqrt(x: f64) -> f64`, `abs(x: f64) -> f64`
- `Vec3(x: f64, y: f64, z: f64)`, `vec3_dot(a: Vec3, b: Vec3) -> f64`, `.x` / `.y` / `.z`
- `list_len(list: List<T>) -> i32`

## 5. Diagnostics & Hot Reload
- Every token and AST node tracks bite `Span { start, end }`, resolved to `(line, col)` via binary search in `LineIndex` and rendered with `ariadne` in CLI/CI or serialized to the Jetpack Compose editor.
- `Vm::hot_reload(new_module)` swaps bytecode atomically between frames without restarting the engine.
