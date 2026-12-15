# BludosBittenEngine (BBE) Benchmarks

All benchmarks are strictly measured and reproducible. Entries without executed runs are marked `UNVERIFIED`.

## 1. `.bb` Scripting VM vs. Lua 5.4 (`mlua` vendored) — `TESTED` (Host x86_64)
- **Environment**: Linux x86_64, `rustc 1.100.1`, `mlua 0.10.5` (vendored Lua 5.4.7), Criterion (`--warm-up-time 1 --measurement-time 2 --sample-size 30`).
- **Command**: `cargo bench -p bbe-bb-bench --bench bb_vs_lua -- --warm-up-time 1 --measurement-time 2 --sample-size 30`

| Benchmark | `.bb` VM (Median) | Lua 5.4 (Median) | Ratio | Status / Notes |
| :--- | :--- | :--- | :--- | :--- |
| `vec3_10k` | **168.31 µs** | 264.73 µs | **1.57x faster (`.bb`)** | `TESTED` — Dual-bank `[f32; 4]` SIMD registers + fused `ForPrepI`/`ForStepI` loop + unchecked pointer dispatch (-29.82% vs prior 239.10 µs) |
| `fib_24` | **1.29 ms** | 2.97 ms | **2.30x faster (`.bb`)** | `TESTED` — Fused `LeImmJmpI`/`AddImmI` + inline frame stack + unchecked register pointers (-70.68% vs prior 4.39 ms) |
| `sum_10k` | **23.92 µs** | 40.38 µs | **1.69x faster (`.bb`)** | `TESTED` — Fused `ForPrepI`/`ForStepI` cuts loop to 2 ops/iter + unchecked register dispatch (-75.82% vs prior 99.01 µs) |
| `ecs_transform_10k` | **13.16 µs** | — | — | `TESTED` — `bbe-ecs` SoA 10,000-entity transform update (0.013 ms per frame) |

## 2. BBE Renderer vs. Google Filament `v1.81.2`
- **Status**: `UNVERIFIED` (Pending M3 implementation and Vivo Y27 Helio G85 / Mali-G52 device run)
- **Protocol**: Matched backends (BBE Vulkan vs Filament `Backend.VULKAN`; BBE GLES vs Filament `Backend.OPENGL`), identical glTF scene, ASTC textures, IBL, shadow map resolution, ACES/AgX tone mapping, 120-frame warmup, 600-frame capture, A-B-B-A order with thermal cooldown.
