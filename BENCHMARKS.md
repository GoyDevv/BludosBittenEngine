# BludosBittenEngine (BBE) Benchmarks

All benchmarks are strictly measured and reproducible. Entries without executed runs are marked `UNVERIFIED`.

## 1. `.bb` Scripting VM vs. Lua 5.4 (`mlua` vendored)
- **Status**: `UNVERIFIED` (Pending M1 implementation of `crates/bbe-bb-bench`)
- **Suites**: `fib(35)`, `nbody` (50k steps), `binary_trees` (depth 14), `spectral_norm` (N=500), `ecs_transform_10k` (1000 frames).

## 2. BBE Renderer vs. Google Filament `v1.81.2`
- **Status**: `UNVERIFIED` (Pending M3 implementation and Vivo Y27 Helio G85 / Mali-G52 device run)
- **Protocol**: Matched backends (BBE Vulkan vs Filament `Backend.VULKAN`; BBE GLES vs Filament `Backend.OPENGL`), identical glTF scene, ASTC textures, IBL, shadow map resolution, ACES/AgX tone mapping, 120-frame warmup, 600-frame capture, A-B-B-A order with thermal cooldown.
