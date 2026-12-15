# BludosBittenEngine (BBE) Progress Log

## Current Status: M0 Complete (Local) & M1 Core Complete (`TESTED` on Host)

### Completed (`TESTED`)
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (Local): Initialized living docs (`AGENT_RULES.md`, `ROADMAP.md`, `DECISIONS.md`, `PROGRESS.md`, `BUGS.md`, `BENCHMARKS.md`, `SOURCES.md`, `LICENSES.md`, `LANGUAGE.md`).
- [x] `TESTED` (Local): Scaffolded 12-crate Rust workspace, `.cargo/config.toml` (16 KB ELF alignment), Android Gradle/Compose M3 Expressive app (`com.bludosdev.bbe`), and `.github/workflows/ci.yml`.
- [x] `TESTED` (Local): `bbe-core` (`glam`, `Handle<T>`, `FrameArena`, `JobSystem` big.LITTLE pool) — 2/2 unit tests passing.
- [x] `TESTED` (Local): `bbe-ecs` (hybrid Archetype SoA + SparseSet ECS, change-detection ticks, `CommandBuffer`) — 3/3 unit tests passing, 10k transform update at 12.99 µs.
- [x] `TESTED` (Local): `bbe-bb` (`.bb` lexer, Pratt/RD parser, static type checker, `ariadne` diagnostics, 32-bit register bytecode compiler, NaN-boxed `Value(u64)` + `[f32; 4]` SIMD VM, incremental tri-color GC, formatter, hot reload) — 3/3 unit tests passing.
- [x] `TESTED` (Local): `bbe-bb-bench` (`criterion` + `mlua` Lua 5.4) — 2/2 parity tests passing; benchmarked `vec3_10k` (239.10 µs vs 284.10 µs), `fib_24` (4.39 ms vs 2.89 ms), `sum_10k` (99.01 µs vs 35.40 µs), `ecs_transform_10k` (12.99 µs).

### Unverified / Blocked
- `UNVERIFIED`: GitHub MCP `ALLOWED_REPOS` rejects `/repos/GoyDevv/BludosBittenEngine/*` calls after repo creation (`BUG-000`), so commits are on local branches `main` and `feat/m1-core-ecs-bb-vm` awaiting push.
- `UNVERIFIED (No local Android SDK/NDK)`: `android/` Compose M3 Expressive app and `cargo-ndk` 16 KB `.so` build (requires GitHub Actions CI or local Android SDK).
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52 (M2+ Vulkan/GLES & M3 Filament benchmark).

### Exact Next Step
1. Optimize `.bb` VM `ForStepI` superinstruction & unsafe-checked register fast-path to close the `sum_10k` / `fib_24` gap against Lua 5.4.
2. Begin **M2**: Implement `crates/bbe-android` (`jni 0.22.5`, `ANativeWindow`, `AAssetManager`, `AChoreographer`) and `crates/bbe-renderer` (`ash` Vulkan 1.1+ with `gpu-allocator`, `VkRenderPass` subpasses, `DeviceQuirks`, and `glow`/`khronos-egl` GLES 3.0/3.2 fallback).
3. Push `main` and feature branches to `GoyDevv/BludosBittenEngine` once GitHub MCP `ALLOWED_REPOS` or git push credentials are enabled, and run `.github/workflows/ci.yml`.
