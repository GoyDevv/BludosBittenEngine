# BludosBittenEngine (BBE) Progress Log

## Current Status: M0–M4 Core Crates & M5 Live Vulkan PBR + JNI Editor (`TESTED` Locally — 61/61 Tests)

### Completed (`TESTED`)
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (M0): Workspace skeleton, living docs, Android M3 Expressive project (`com.bludosdev.bbe`), `.github/workflows/ci.yml`.
- [x] `TESTED` (M1): `bbe-core` (2/2), `bbe-ecs` (3/3, 12.99 µs/10k), `bbe-bb` (8/8: `bite`/`bite mut`, `and`/`or`/`not`, `repeat N times`, `ForPrepI`/`ForStepI` superinstructions, beats Lua 5.4 across all 3 benchmarks: `sum_10k` **1.69x**, `fib_24` **2.30x**, `vec3_10k` **1.57x**), `bbe-bb-bench` (2/2).
- [x] `TESTED` (M2): `bbe-android` (2/2, `jni 0.22.5`, lock-free render thread, Vulkan 1.1+ live PBR swapchain + automatic GLES 3.0 EGL fallback via `khronos-egl` + `glow`, 9 exported `BbeNativeBridge` JNI methods, 3-ABI `cargo-ndk` build with `0x4000` 16 KB ELF alignment).
- [x] `TESTED` (M3): `bbe-renderer` (20/20):
  - Split position-only & attribute streams, 2048x2048 PCF shadow pass, 2-cascade Reverse-Z CSM (`csm.rs`), Cook-Torrance GGX + multiscattering + 128x128 `R16G16B16A16_SFLOAT` DFG LUT + L2 SH GI probes (`gi.rs`), Rayleigh-Mie atmospheric skybox baked into 64x32 `R16G16B16A16_SFLOAT` `SkyLut` (`skybox.rs`), AgX tonemapping.
  - `vulkan_live.rs`: Live Android Vulkan 1.1+ swapchain PBR + GI + SkyLUT + Shadow renderer with dynamic Time-of-Day celestial arc and orbit camera.
  - Steady-state 1280x720 on CPU `llvmpipe`: **74.69 ms avg (13.39 FPS)** — **4.0x faster** than per-pixel raymarched sky (299.68 ms).
- [x] `TESTED` (M4 — All 5 Crates):
  - `bbe-assets` (5/5): 16 KB page-aligned zero-copy `.bbpak` archive + FNV-1a 64-bit checksums.
  - `bbe-anim` (4/4): SoA skeletal hierarchy, STEP/LINEAR/CUBICSPLINE, pose blending, `mat3x4` GPU skinning palette.
  - `bbe-physics` (4/4): `rapier3d 0.36.1` rigid bodies, colliders, fixed-timestep accumulator, raycast.
  - `bbe-audio` (4/4): Lock-free `rtrb` SPSC queue, `hound` WAV + `lewton` OGG Vorbis, 3D spatial stereo panning.
  - `bbe-input` (4/4): 10-pointer multi-touch, virtual stick, gamepad deadzone, frame-edge transitions.
- [x] `TESTED` (M5 Scene & Live JNI Compose Editor):
  - `bbe-engine` (3/3): Godot-style `SceneTree` (`Environment`, `SunLight`, `PointLight`, `SpotLight`, `Cube`), 0–24h dynamic Sun/Moon cycle linked to `SunLight`.
  - `android/` Compose M3 Expressive landscape editor (`MainActivity`, `EditorTheme`, `EditorState`, `SceneHierarchyPanel`, `ViewportPanel`, `InspectorPanel`, `ScriptEditorDrawer`, `BbeEditorScreen`) wired to `BbeNativeBridge` (`updateEnvironment`, `updateSunLight`, `orbitCamera`, `activeBackendName`, `runBbScript`) — `gradle assembleDebug` green, `zipalign -c -P 16 -v 4` verified (`Verification successful`), **0** code comments across `.rs`, `.kt`, `.kts`.

### Unverified / Remaining
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52.
- `UNVERIFIED`: Remote GitHub push from sandbox (blocked by MCP `ALLOWED_REPOS` and shell token policy).
- **Next**: Real 3D transform gizmos (Translate / Rotate / Scale handles rendered in Vulkan + ray-axis / ray-plane drag math), multi-touch pinch-to-zoom / pan / tap-to-select ray-picking in the 3D viewport, dynamic `SceneTree` mesh & PointLight/SpotLight sync into the live Vulkan renderer, and standalone `.bbpak` / APK export pipeline.
