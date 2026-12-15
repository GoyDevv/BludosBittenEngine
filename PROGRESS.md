# BludosBittenEngine (BBE) Progress Log

## Current Status: M0–M4 Core Crates & M5 Interactive 3D Gizmo / Multi-Touch / Dynamic Scene Editor (`TESTED` Locally — 69/69 Tests)

### Completed (`TESTED`)
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (M0): Workspace skeleton, living docs, Android M3 Expressive project (`com.bludosdev.bbe`), `.github/workflows/ci.yml`.
- [x] `TESTED` (M1): `bbe-core` (2/2), `bbe-ecs` (3/3, 12.99 µs/10k), `bbe-bb` (8/8: `bite`/`bite mut`, `and`/`or`/`not`, `repeat N times`, `ForPrepI`/`ForStepI` superinstructions, beats Lua 5.4 across all 3 benchmarks: `sum_10k` **1.69x**, `fib_24` **2.30x**, `vec3_10k` **1.57x**), `bbe-bb-bench` (2/2).
- [x] `TESTED` (M2): `bbe-android` (4/4, `jni 0.22.5`, lock-free render thread, Vulkan 1.1+ live PBR swapchain + automatic GLES 3.0 EGL fallback via `khronos-egl` + `glow`, 18 exported `BbeNativeBridge` JNI methods, 3-ABI `cargo-ndk` build with `0x4000` 16 KB ELF alignment).
- [x] `TESTED` (M3): `bbe-renderer` (24/24):
  - Split position-only & attribute streams, 2048x2048 PCF shadow pass, 2-cascade Reverse-Z CSM (`csm.rs`), Cook-Torrance GGX + multiscattering + 128x128 `R16G16B16A16_SFLOAT` DFG LUT + L2 SH GI probes (`gi.rs`), Rayleigh-Mie atmospheric skybox baked into 64x32 `R16G16B16A16_SFLOAT` `SkyLut` (`skybox.rs`), AgX tonemapping.
  - `gizmo_mesh.rs` + Vulkan Gizmo Overlay Pipeline (`GIZMO_WGSL`, depth-test disabled): procedural 3D Translate (arrows/cones), Rotate (YZ/XZ/XY torus rings), and Scale (shafts/cube tips) handles with active-axis highlighting.
  - Dynamic `SplitMesh::build_from_objects` (Cube, Sphere, Plane with TRS & material properties) + up to 4 dynamic local Point/Spot lights in `PBR_WGSL` with inverse-square attenuation.
  - Steady-state 1280x720 on CPU `llvmpipe`: **74.69 ms avg (13.39 FPS)** — **4.0x faster** than per-pixel raymarched sky (299.68 ms).
- [x] `TESTED` (M4 — All 5 Crates):
  - `bbe-assets` (5/5): 16 KB page-aligned zero-copy `.bbpak` archive + FNV-1a 64-bit checksums.
  - `bbe-anim` (4/4): SoA skeletal hierarchy, STEP/LINEAR/CUBICSPLINE, pose blending, `mat3x4` GPU skinning palette.
  - `bbe-physics` (4/4): `rapier3d 0.36.1` rigid bodies, colliders, fixed-timestep accumulator, raycast.
  - `bbe-audio` (4/4): Lock-free `rtrb` SPSC queue, `hound` WAV + `lewton` OGG Vorbis, 3D spatial stereo panning.
  - `bbe-input` (4/4): 10-pointer multi-touch, virtual stick, gamepad deadzone, frame-edge transitions.
- [x] `TESTED` (M5 Interactive 3D Editor & Gizmos):
  - `bbe-engine` (7/7): Godot-style `SceneTree` (`Environment`, `SunLight`, `PointLight`, `SpotLight`, `Cube`), 0–24h dynamic Sun/Moon cycle linked to `SunLight`, plus `gizmo.rs` (`camera_ray_from_norm`, `pick_gizmo_axis`, `pick_scene_node` ray-AABB, `drag_gizmo` Translate/Rotate/Scale math).
  - `android/` Compose M3 Expressive landscape editor wired to all 18 `BbeNativeBridge` JNI methods: 1-finger gizmo drag vs orbit, 1-finger tap-to-select ray-picking, 2-finger pinch-to-zoom & centroid pan, active X/Y/Z axis HUD pill, and live `SceneTree` node/light sync — `gradle assembleDebug` green, `zipalign -c -P 16 -v 4` verified (`Verification successful`), **0** code comments across `.rs`, `.kt`, `.kts`.

### Unverified / Remaining
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52.
- `UNVERIFIED`: Remote GitHub push from sandbox (blocked by MCP `ALLOWED_REPOS` and shell token policy).
- **Next**: Standalone `.bbpak` project bundler + 16 KB-aligned standalone Android APK/AAB exporter, plus `.bb` script-to-scene live playtest loop.
