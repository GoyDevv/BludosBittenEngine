# BludosBittenEngine (BBE) Benchmarks

All benchmarks are strictly measured and reproducible. Entries without executed runs are marked `UNVERIFIED`.

## 1. `.bb` Scripting VM vs. Lua 5.4 (`mlua` vendored) — `TESTED` (Host x86_64)
- **Environment**: Linux x86_64, `rustc 1.100.1`, `mlua 0.10.5` (vendored Lua 5.4.7), Criterion (`--warm-up-time 1 --measurement-time 2 --sample-size 30`).
- **Command**: `cargo bench -p bbe-bb-bench --bench bb_vs_lua -- --warm-up-time 1 --measurement-time 2 --sample-size 30`

| Benchmark | `.bb` VM (Median) | Lua 5.4 (Median) | Ratio | Status / Notes |
| :--- | :--- | :--- | :--- | :--- |
| `vec3_10k` | **239.10 µs** | 284.10 µs | **1.19x faster (`.bb`)** | `TESTED` — Dual-bank `[f32; 4]` SIMD registers avoid Lua table/scalar overhead |
| `fib_24` | 4.39 ms | **2.89 ms** | 1.52x slower (`.bb`) | `TESTED` — Lua 5.4 uses C computed-goto; `.bb` needs unsafe-checked register indexing & inline frame stack |
| `sum_10k` | 99.01 µs | **35.40 µs** | 2.80x slower (`.bb`) | `TESTED` — `.bb` currently dispatches 4 ops/iter vs Lua 5.4's fused `FORLOOP` superinstruction |
| `ecs_transform_10k` | **12.99 µs** | — | — | `TESTED` — `bbe-ecs` SoA 10,000-entity transform update (0.013 ms per frame) |

## 2. BBE Renderer vs. Google Filament `v1.81.2`
- **Status**: `UNVERIFIED` (Pending M3 implementation and Vivo Y27 Helio G85 / Mali-G52 device run)
- **Protocol**: Matched backends (BBE Vulkan vs Filament `Backend.VULKAN`; BBE GLES vs Filament `Backend.OPENGL`), identical glTF scene, ASTC textures, IBL, shadow map resolution, ACES/AgX tone mapping, 120-frame warmup, 600-frame capture, A-B-B-A order with thermal cooldown.
