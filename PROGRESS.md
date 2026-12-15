# BludosBittenEngine (BBE) Progress Log

## Current Status: M2 Renderer & Android JNI Foundation (`TESTED` on Host)

### Completed (`TESTED`)
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (Local): M0 workspace, living docs, Android M3 Expressive project (`com.bludosdev.bbe`), `.github/workflows/ci.yml`.
- [x] `TESTED` (Local): M1 `bbe-core` (2/2), `bbe-ecs` (3/3, 12.99 µs/10k), `bbe-bb` (3/3), `bbe-bb-bench` (2/2 + Criterion vs Lua 5.4).
- [x] `TESTED` (Local): M2 `bbe-renderer` (`naga` WGSL -> SPIR-V + GLES 3.00 compiler, `DeviceQuirks` for Mali-G52 & Adreno 6xx, Vulkan TBDR helpers, `glow` GLES fallback) — 3/3 tests passing.
- [x] `TESTED` (Local): M2 `bbe-android` (`jni 0.22.5` `EnvUnowned` surface lifecycle exports, `ndk` `0.9.0` gated to `target_os = "android"`).

### Unverified / Blocked
- `UNVERIFIED`: GitHub push from sandbox is blocked because Rostudio GitHub MCP `ALLOWED_REPOS` excludes `GoyDevv/BludosBittenEngine` and sandbox bash policy blocks raw `ghp_` tokens in shell commands.
- `UNVERIFIED`: Android `cargo-ndk` 16 KB `.so` build and Gradle `assembleDebug` (requires GitHub Actions CI or local Android SDK/NDK).
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52.

### Exact Next Step
1. Complete `bbe-renderer` Vulkan swapchain/renderpass/command-buffer triangle + `bbe-android` `ANativeWindow_fromSurface` render thread loop.
2. Push local branches (`main`, `feat/m1-core-ecs-bb-vm`, `feat/m2-renderer-android`) to `GoyDevv/BludosBittenEngine` once `ALLOWED_REPOS` is updated or from a local machine, and run `.github/workflows/ci.yml`.
3. Optimize `.bb` VM `ForStepI` superinstruction & unsafe-checked register fast-path.
