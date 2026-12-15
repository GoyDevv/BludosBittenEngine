# BludosBittenEngine (BBE) Progress Log

## Current Status: M3 PBR, Atmospheric Skybox, L2 SH GI, Reverse-Z CSM & `.bb` VM Optimization (`TESTED` Locally)

### Completed (`TESTED`)
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (Local): M0 workspace, living docs, Android M3 Expressive project (`com.bludosdev.bbe`), `.github/workflows/ci.yml`.
- [x] `TESTED` (Local): M1 `bbe-core` (2/2), `bbe-ecs` (3/3, 12.99 µs/10k), `bbe-bb` (4/4), `bbe-bb-bench` (2/2).
- [x] `TESTED` (Local `.bb` VM Optimization): Added `ForPrepI`, fused `ForStepI`, `AddImmI`, and fused compare-and-jump (`LtJmpI`, `LeJmpI`, `EqJmpI`, `LtImmJmpI`, `LeImmJmpI`) + local-state dispatch loop. `.bb` now beats Lua 5.4 across all 3 benchmarks (`sum_10k` **1.69x faster** at 23.92 µs, `fib_24` **2.30x faster** at 1.29 ms, `vec3_10k` **1.57x faster** at 168.31 µs).
- [x] `TESTED` (Local): M2 `bbe-renderer` + `bbe-android` (`jni 0.22.5` `EnvUnowned`, dedicated lock-free render thread, Vulkan 1.1+ swapchain + automatic GLES 3.0 EGL fallback via `khronos-egl` + `glow`).
- [x] `TESTED` (Local Android Toolchain): Cross-compiled `libbbe_android.so` via `cargo-ndk 4.1.2` + NDK `28.2.13676358` for `arm64-v8a`, `armeabi-v7a`, and `x86_64`, verified `0x4000` (16 KB) ELF `LOAD` alignment, and built `app-debug.apk` (46 MB, `zipalign -c -P 16 -v 4` verified).
- [x] `TESTED` (Local M3 Renderer):
  - `pbr.rs` + `pbr_shader.rs` + `mesh.rs`: Split position-only & attribute streams, 2048x2048 PCF shadow pass, Cook-Torrance GGX + multiscattering energy compensation, hemisphere IBL, AgX tonemapping. Steady-state 1280x720 on CPU `llvmpipe`: **64.21 ms avg (15.57 FPS)**, min 62.98 ms.
  - `gi.rs`: Pure-Rust L2 Spherical Harmonics (`ShL2`), 3D `IrradianceProbeGrid` with trilinear interpolation, and 128x128 importance-sampled GGX split-sum DFG BRDF LUT (`RGBA16F` / `RGBA32F`).
  - `skybox.rs`: Physical Rayleigh + Mie atmospheric skybox WGSL shader (`ATMOSPHERIC_SKYBOX_WGSL`, verified SPIR-V + GLES 3.00) + `bake_sky_sh`.
  - `csm.rs`: 2-cascade Reverse-Z Cascaded Shadow Maps with practical splits and origin-anchored texel snapping (`< 1e-3` texel shimmer).
  - **26/26** host workspace tests passing (`cargo test --workspace`), **0** code comments across `.rs`, `.kt`, and `.kts`.

### Unverified / Blocked
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52 (APK built locally, not yet installed on hardware).
- `UNVERIFIED`: GitHub push from sandbox is blocked because Rostudio GitHub MCP `ALLOWED_REPOS` excludes `GoyDevv/BludosBittenEngine` and sandbox bash policy blocks raw `ghp_` tokens in shell commands.

### Exact Next Step
1. Wire `gi.rs` (SH irradiance probes + 128x128 DFG LUT), `skybox.rs` (Rayleigh-Mie skybox), and `csm.rs` (2-cascade Reverse-Z CSM) directly into `VulkanPbrOffscreenRenderer` and Android's live `VulkanTriangleRenderer` / `GlesFallbackRenderer` so the Android app renders the full PBR + GI + atmospheric skybox scene on-device.
2. Build updated 3-ABI `.so` + `app-debug.apk` for Helio G85 / Mali-G52 testing.
3. Begin M4 (`bbe-assets` `.bbpak` zero-copy cooker, `bbe-anim` GPU skinning, `bbe-physics` `rapier3d`, `bbe-audio` `libaaudio.so`, `bbe-input`).
