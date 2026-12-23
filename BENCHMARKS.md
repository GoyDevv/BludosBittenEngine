# BludosBittenEngine (BBE) Benchmarks

All benchmarks are strictly measured and reproducible. Entries without executed runs are marked `UNVERIFIED`.

## 1. `.bb` Scripting VM vs. Lua 5.4 (`mlua` vendored) — `VERIFIED_HOST` (Host x86_64)
- **Environment**: Linux x86_64, `rustc 1.100.1`, `mlua 0.10.5` (vendored Lua 5.4.7), Criterion (`--warm-up-time 1 --measurement-time 2 --sample-size 30`).
- **Command**: `cargo bench -p bbe-bb-bench --bench bb_vs_lua -- --warm-up-time 1 --measurement-time 2 --sample-size 30`

| Benchmark | `.bb` VM (Median) | Lua 5.4 (Median) | Ratio | Status / Notes |
| :--- | :--- | :--- | :--- | :--- |
| `vec3_10k` | **168.31 µs** | 264.73 µs | **1.57x faster (`.bb`)** | `VERIFIED_HOST` — Dual-bank `[f32; 4]` SIMD registers + fused `ForPrepI`/`ForStepI` loop + unchecked pointer dispatch (-29.82% vs prior 239.10 µs) |
| `fib_24` | **1.29 ms** | 2.97 ms | **2.30x faster (`.bb`)** | `VERIFIED_HOST` — Fused `LeImmJmpI`/`AddImmI` + inline frame stack + unchecked register pointers (-70.68% vs prior 4.39 ms) |
| `sum_10k` | **23.92 µs** | 40.38 µs | **1.69x faster (`.bb`)** | `VERIFIED_HOST` — Fused `ForPrepI`/`ForStepI` cuts loop to 2 ops/iter + unchecked register dispatch (-75.82% vs prior 99.01 µs) |
| `ecs_transform_10k` | **13.16 µs** | — | — | `VERIFIED_HOST` — `bbe-ecs` SoA 10,000-entity transform update (0.013 ms per frame) |

## 2. Vulkan 1.1+ Renderer Hardware Benchmarks (Android Devices)
- **Status**: `UNVERIFIED(no physical device)` — Headless Vulkan pipeline correctness is verified on Mesa Lavapipe (`VERIFIED_LAVAPIPE`), but physical mobile GPU frame times (burst 0–30s and sustained 120–180s P50/P95/P99 FPS, GPU memory, and thermal behavior on Mali-G52 / Adreno devices) have not yet been captured.
- **Protocol**: Standard glTF PBR test scene with Reverse-Z 4-cascade CSM, L1 SH GI probe volume, Rayleigh-Mie multi-scattering sky LUT, and AgX tonemapping; 120-frame warmup, 600-frame capture, locked brightness, airplane mode, and thermal cooldown between runs.
