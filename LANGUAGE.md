# BludosBitten (`.bb`) Language Specification (v0.1)

## 1. Execution Model & Android Compliance
- **Register-Based 32-bit Bytecode VM**: Pure-Rust interpreter (`crates/bbe-bb`) using fixed-width 32-bit instructions (`ABC`, `ABx`, `AsBx`), avoiding runtime JIT/`execmem` to remain 100% compliant with Android 10–17 W^X and SELinux policies.
- **Dual-Bank Register File**:
  - Scalar bank: 64-bit NaN-boxed `Value(u64)` (`f64`, `i32`, `bool`, `nil`, `ObjHandle`).
  - SIMD bank: 16-byte aligned `[f32; 4]` registers for zero-allocation `Vec3` math.
- **Memory Management**: Generational arena (`Heap`) with string interning and time-budgeted incremental tri-color mark-sweep GC (`write_barrier` on container mutation).

## 2. Types & Bindings
- Primitives: `i32`, `f64`, `bool`, `str`, `void`, `Vec3`, `List<T>`, user-defined `struct`.
- Bindings: `let` (immutable) and `var` (mutable) with local type inference.
- Functions: `fn name(param: Type) -> RetType { ... }`.
- Control flow: `if` / `else`, `while`, `for i in start..end`, `return`.

## 3. Built-in Intrinsics
- `sqrt(x: f64) -> f64`, `abs(x: f64) -> f64`
- `Vec3(x: f64, y: f64, z: f64)`, `vec3_dot(a: Vec3, b: Vec3) -> f64`, `.x` / `.y` / `.z`
- `list_len(list: List<T>) -> i32`

## 4. Diagnostics & Hot Reload
- Every token and AST node tracks byte `Span { start, end }`, resolved to `(line, col)` via binary search in `LineIndex` and rendered with `ariadne` in CLI/CI or serialized to the Jetpack Compose editor.
- `Vm::hot_reload(new_module)` swaps bytecode atomically between frames without restarting the engine.
