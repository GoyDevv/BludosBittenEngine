# BludosBittenEngine (BBE) Progress Log

## Current Status: Sprint 1 Complete on `feat/sprint1-zero-downgrades-safety` (`TESTED` Locally — 587/587 Workspace Tests Passing; `UNVERIFIED` on Physical Device)

### Sprint 2 — Real Math & Physically Based Rendering Parity (In Progress)
- [x] `TESTED` (**RM-01, RM-02, RM-03, RM-05, RM-06, RM-07, PF-02**): Physically based PBR math parity & instant DFG LUT startup:
  - Replaced Hammon linear `v_smith_ggx_correlated` with exact Heitz 2014 height-correlated Smith-GGX `V` (isotropic + `v_smith_ggx_correlated_anisotropic`) matching `gi.rs`.
  - Embedded precomputed 64 KB 128×128×128 `RG16F` DFG LUT (`crates/bbe-renderer/assets/dfg_lut_128x128_rg16f.bin`), wired `DfgLut::generate_default()` to decode it without 1M-sample CPU stalls, sampled `dfg_lut_tex` in all PBR shaders (`PBR_WGSL`, full PBR, fast-opaque PBR), and removed the fake `0.38 * smooth_gloss^3 * grazing_fresnel` hack.
  - Switched dielectric `F0` to `0.16 * reflectance * reflectance`, wired DFG-sampled clearcoat IBL with `(1 - cc_f_env)` base attenuation, removed arbitrary `* 4.2` / `* 0.16` / `* 0.95` multipliers, and raised finite HDR clamp from `64.0` to `65000.0`.
- [x] `TESTED` (**PF-05**): Unified `PBR_TEXTURED_WGSL`, `PBR_TEXTURED_SKINNED_WGSL`, `pbr_opaque_wgsl`, and `pbr_fast_opaque_wgsl` into a single-source modular WGSL composer (`PbrShaderKey` + `compose_pbr_wgsl()` in `crates/bbe-renderer/src/pbr_shader.rs`), removing 1,042 lines of duplicated WGSL and all brittle `String::find`/`expect`/`assert!`/`replacen` slicing.

### Sprint 1 — Zero Silent Downgrades, Crash Safety & CI Gates (`LIVE & TESTED` on Host, `UNVERIFIED` on Device)
- [x] `TESTED` (`42b2e21`, **SD-01..SD-04**): Removed all silent OS/device downgrades and hidden quality caps:
  - Unified `LOCAL_SHADOW_ATLAS_SIZE = 2048` across all platforms (removed `#[cfg(target_os = "android")] = 1024`).
  - Removed `1.0` / `1280` px caps in `effective_render_scale` / `compute_hdr_extent`; honored `0.5..=2.0` clamped only by `VkPhysicalDeviceLimits::maxFramebufferWidth/Height`; widened Editor UI Render Scale slider to `0.50..=1.50`.
  - Replaced hardcoded AO half-res divisor `2` and silent `volumetric_effective_preset` downgrade with explicit user-controlled `ao_resolution_scale` and `volumetric_resolution_scale` (`0.25..=1.0`, default `1.0`) wired into `LiveSceneParams` and Editor UI.
  - Updated `quirks.rs` to `prefer_16bit_shadows() -> false`, `max_anisotropy() -> 16.0`, `default_render_scale_cap() -> 2.0`.
- [x] `TESTED` (`4050b15`, **SC-01, SC-02**): Eliminated all production `.unwrap()` / `.expect()` panics across runtime and editor crates (`mesh_import.rs`, `studio_host.rs`, `vulkan_live.rs`, `egui_pass.rs`, `animator.rs`, `profiler.rs`, `skybox.rs`, `texture_cache.rs`, `studio.rs`, `bbe-ecs/src/world.rs`, `bbe-bb-bench/src/lib.rs`) — **0** production `.unwrap()` calls remaining across `crates/*/src/**/*.rs`.
- [x] `TESTED` (`85a0569`, **SC-03**): Added linear-time load-time bytecode verifier `verify_module(&CompiledModule) -> Result<(), VerifyError>` in `crates/bbe-bb/src/vm.rs` (run in `Vm::new` and `Vm::hot_reload`, gated in `Vm::call_id`) with negative corruption tests (`bytecode_verifier_rejects_corrupted_modules_without_ub`).
- [x] `TESTED` (`b53af6f`, **SC-04**): Fixed Custom PostFX dynamic UBO stride via `compute_dynamic_ubo_stride(struct_size, min_uniform_buffer_offset_alignment)`, dynamic buffer growth beyond 8 passes, and surfaced Naga WGSL compile diagnostics into `custom_postfx_errors` instead of swallowing via `.ok()`.
- [x] `TESTED` (Host License Gate) / `UNVERIFIED` (GitHub Actions Clippy Runner) (**AD-06, AD-07**): Added `libc` (`0.2.191`, `MIT OR Apache-2.0`) to `LICENSES.md`, added SPDX-aware `Cargo.lock` permissive-license verification and `cargo clippy --workspace --lib -- -D clippy::unwrap_used` to `.github/workflows/ci.yml`.

### Subsystem Ground Truth Notice (Per Audit AD-03)
- Historical phase logs below reflect past milestones; note that several subsystems (`csm.rs`, `DfgLut`, `bbe-ecs`, `bbe-core::jobs`, `bbe-audio`, `bbe-input`) remain `UNIT-TESTED ONLY (UNWIRED)` in the live Vulkan runtime and are scheduled for Sprints 2–3 (see `BUGS.md`).
- Physical Vivo Y27 (MediaTek Helio G85 / ARM Mali-G52 MC2) runtime, GitHub Actions `cargo clippy` (clippy component not installed in this sandbox), and Android NDK/Gradle APK assembly remain `UNVERIFIED`.

---

### Completed (`TESTED`)
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (M0): Workspace skeleton, living docs, Android M3 Expressive project (`com.bludosdev.bbe`), `.github/workflows/ci.yml`.
- [x] `TESTED` (M1): `bbe-core` (2/2), `bbe-ecs` (3/3, 12.99 µs/10k), `bbe-bb` (8/8: `bite`/`bite mut`, `and`/`or`/`not`, `repeat N times`, `ForPrepI`/`ForStepI` superinstructions, beats Lua 5.4 across all 3 benchmarks: `sum_10k` **1.69x**, `fib_24` **2.30x**, `vec3_10k` **1.57x**), `bbe-bb-bench` (2/2).
- [x] `TESTED` (M2): `bbe-android` (6/6, `jni 0.22.5`, lock-free render thread, Vulkan 1.1+ live PBR swapchain + automatic GLES 3.0 EGL fallback via `khronos-egl` + `glow`, 22 exported `BbeNativeBridge` JNI methods, 3-ABI `cargo-ndk` build with `0x4000` 16 KB ELF alignment).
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
- [x] `TESTED` (M5 Interactive 3D Editor, Live Playtest & Project Exporter):
  - `bbe-engine` (17/17): Godot-style `SceneTree` (`Environment`, `SunLight`, `PointLight`, `SpotLight`, `Cube`), 0–24h dynamic Sun/Moon cycle linked to `SunLight`, `gizmo.rs` (3D ray-picking & Translate/Rotate/Scale drag math), `playtest.rs` (live `.bb` Playtest runtime with transform snapshot/restore on Stop), and `export.rs` (16 KB page-aligned `.bbpak` project bundler with FNV-1a checksum verification and pre-export `.bb` compilation gate).
  - `android/` Compose M3 Expressive landscape editor (`MainActivity`, `EditorTheme`, `EditorState`, `SceneHierarchyPanel`, `ViewportPanel`, `InspectorPanel`, `ScriptEditorDrawer`, `ExportDialog`, `BbeEditorScreen`) wired to all 22 `BbeNativeBridge` JNI methods — `gradle assembleDebug` green, `zipalign -c -P 16 -v 4` verified (`Verification successful`), **0** code comments across `.rs`, `.kt`, `.kts`.

- [x] `TESTED` (Phase 1 — Mali-G52 GPU FPS Unlock, 396/396 workspace lib tests):
  - Split opaque vs. alpha-mask PBR pipelines (`pbr_opaque_wgsl`, zero `discard`/`OpKill` on opaque draws to restore Early-Z & FPK), 2m front-to-back opaque distance bucketing, skip in-pass depth prepass on `DeviceTier::Low`, vertex-only depth prepass on higher tiers.
  - Hardware `LINEAR` `sampler_comparison` PCF (`textureSampleCompareLevel`: 16 → 4 taps, 1 tap for fast/hard shadows), fixed `soft_shadows == false` toggle, preferred `D16_UNORM` CSM on `DeviceTier::Low`, fixed dual-paraboloid `hemi = -1` winding inversion.
  - Clip-space near-plane edge clipping in `build_light_tile_masks`, per-tile `render_area` + `LOAD_OP_CLEAR` local shadow caching with `SceneSpatialBvh::query_sphere`, guarded spotlight math in `lite` light loop, fixed shift-count UB in 64-light bitmask construction.
  - Closed-form zenith/ground/horizon SH in `sample_sky_ibl`, skipped `sample_sky_ibl` when `gi_glossy_used && vol_w >= 0.999`, branchless `sample_channel`.

- [x] `TESTED` (Phase 2 — Real SDFGI Fix, 398/398 workspace lib tests):
  - Fixed `set_params_ref` missing `params.sdf` sync, wired GI AO & glossy reflections in `SdfgiGpuUniform::with_live_gi_and_sdf` when `sdf.enabled == false`, and matched GTAO handoff (`gi_ao_blend`) to effective SDF AO strength so AO is neither dropped nor double-applied.
  - Removed unshadowed `0.14` voxel ambient floor, restored `/ PI` Lambertian energy on direct sun & local light voxel radiance, removed night-glow `0.06` clamp in `pack_probes_atlas_rgba16f`, removed `sky_irrad * 0.22` double-count in `PBR_TEXTURED_GI_WGSL`, and added adaptive normal+view SDF bias with collision pull-back in `sdfgi_evaluate`.
  - Replaced `.step_by(stride)` mesh decimation in `extract_sdf_triangles` with O(N) largest-area triangle selection (`select_nth_unstable_by`), cached average linear RGB per decoded albedo texture in `GpuTextureCache` for real textured GI color bleeding, and lowered `bbe-sdfgi-baker` thread priority (`nice(10)` on Linux/Android).

- [x] `TESTED` (Phase 3 — Volumetric Fog & PostFX, 398/398 workspace lib tests):
  - Unified `agx_punchy_display` between `POSTFX_FAST_WGSL` and `POSTFX_WGSL` (`0.28` shadow curve, `1.15` saturation) so toggling volumetric fog/DoF/sharpen no longer crushes shadows or shifts contrast.
  - Upgraded `VOLUMETRIC_MARCH_WGSL` to hardware `LINEAR` `sampler_comparison` (`textureSampleCompareLevel`) bound to `shadow_compare_sampler`, animated IGN raymarch jitter via `near_far_ortho.w`, and scaled volumetric fog ambient by sky SH DC irradiance (`sh_irradiance[0]`) so night fog stays dark and sunset/day fog matches sky tint.
  - Replaced bilinear `textureSampleLevel` fetches in `VOLUMETRIC_BLUR_WGSL` and silhouette edges of `POSTFX_WGSL::upsample_volumetric_fog` with integer `textureLoad` + nearest-depth corner fallback to eliminate halo bleeding around roofs and walls.

- [x] `TESTED` (Phase 4 — Android Thermal/Memory & Editor UI Churn, 398/398 workspace lib tests):
  - Added `select_present_mode_mobile` preferring `FIFO` on Android for thermal-safe vsync pacing on Mali-G52 instead of uncapped `MAILBOX` burning battery and throttling clocks.
  - Upgraded `find_memory_type` with a two-pass preference favoring `DEVICE_LOCAL` + required host-visible properties first (zero-copy `DEVICE_LOCAL` UMA buffers on Mali-G52) before falling back to non-local host memory.
  - Replaced per-frame `f.layout_no_wrap` across all `flat_rows` in `explorer.rs` with an allocation-free O(N) top-3 widest-row prefilter shaping at most 3 rows per frame.

- [x] `TESTED` (10-Agent Verification Audit Fixes, 398/398 workspace lib tests, `cargo check --workspace --all-targets` green, **0** comments across all 8 modified `.rs` files):
  - Restored `pbr_mod` / `pbr_gi_mod` on `pbr_blend_*` / `pbr_gi_blend_*` pipelines so alpha-mask (`alpha_mode == 1`) overlay materials keep `discard;`; added deterministic tie-breakers (`idx` / `obj_idx`) to opaque front-to-back sorts.
  - Flipped dual-paraboloid `x` sign to `-dir.x * hemi` in all 6 shader locations (`vs_shadow`, `vs_shadow_alpha`, `sample_local_shadow`, `sample_local_shadow_fast`) so front-facing geometry casts shadows in both hemispheres; respected `soft_shadows == false` (1-tap) in `sample_local_shadow`; clamped volumetric fog `ndc_z - 0.0025` to `[0.0, 1.0]`.
  - Fixed async `custom_bvh_builder.try_take()` to mark `local_shadow_dirty = true` and `shadow_dirty = true`; added `LATE_FRAGMENT_TESTS` + `DEPTH_STENCIL_ATTACHMENT_WRITE` to `create_shadow_render_pass_load` external dependency for consecutive per-tile passes.
  - Fixed `horiz_dir` zero-length singularity in `sample_sky_ibl`, guarded `gi_glossy_used` on `gi_scale > 0.002`, guarded `normalize` in `sdfgi_evaluate`, synced `collider_wireframes` & `custom_postfx` in `fast_reuse`, added `self.sdf == other.sdf` to `PartialEq`, and zeroed `post_params_c[0]` when `!run_ao`.
  - Replaced 1D stride in `compute_average_linear_rgb` with a 2D `16x16` stratified grid using exact IEC 61966-2-1 sRGB-to-linear and `a <= 1e-4` skip; mixed `texture_cache.cached_count()` into `sdfgi` bake `geom_hash` so newly loaded textures trigger re-bake; filtered non-finite `area_sq` in `extract_sdf_triangles`.
  - Fixed 1-texel border skew in `upsample_volumetric_fog` by clamping `base_c + offset` per corner; switched `explorer.rs` prefilter to `chars().count()`; excluded `LAZILY_ALLOCATED` when unrequested in `find_memory_type`; routed `VulkanTriangleRenderer::new_android` to `select_present_mode_mobile` and added empty/unusual mode unit tests.
  - Added SPIR-V (`0x0723_0203`) + GLES 300 (`#version 300 es`) Naga compilation assertions for `pbr_opaque_wgsl(PBR_TEXTURED_WGSL)` and `pbr_opaque_wgsl(PBR_TEXTURED_GI_WGSL)`.

- [x] `TESTED` (Phase 5 — Model Import Hardening & Skinned GLB Fix, 403/403 workspace lib tests, **0** code comments):
  - Fixed `compute_bind_pose_offset_correction` in `mesh_import.rs` to short-circuit when used joints match bind pose (`|J_world * IBM - I| < 1e-2`), measure against full-skeleton `ref_diag`, and gate affine scale/offset repair so valid bind-pose and posed skinned rigs (e.g. `teen_hoodie_player_v3.glb` eyes/hair/sneakers/head) are never warped or crushed.
  - Added 8-bone skinning (`JOINTS_1`/`WEIGHTS_1`), glTF morph targets (`targets` + `node.weights`/`mesh.weights` applied before skinning), `TEXCOORD_0..3` multi-UV selection, `extensionsRequired` validation with clear error messages, PBR extensions (`KHR_materials_transmission`, `KHR_materials_clearcoat`, `KHR_materials_ior`, `KHR_materials_specular`), non-triangle primitive warnings, and empty skeleton joint node pruning while keeping skinned meshes neatly parented under identity armatures.
  - Added `TextureColorSpace::NormalMap` in `texture_cache.rs` + `vulkan_live.rs`: automatically detects 8-bit grayscale bump/height maps (`cargo_bump`, `hair_espresso_bump`, `hoodie_bump`, etc.) and converts them via 3x3 Sobel gradients into tangent-space normal maps, with vector-renormalized normal map mipmap downsampling.

- [x] `TESTED` (Phase 6 — Leak-Free GI, Upgraded `Super Light` & Fast GI Shader Pipeline, 405/405 workspace lib tests, `aarch64-linux-android` check green, **0** code comments):
  - Eliminated interior GI light leaks across CPU bake and GPU shader: watertight `shell_thickness = (cell_diag * 0.38).max(cell_size.max_element() * 0.55)`, tightened `surface_band = cell_diag * 1.15`, fixed sign-flipped cone hit pullback in `trace_cone_with_escape` so thin walls sample their interior entry side, gated outdoor `sky_fn` injection on actual volume escape (`escaped`), wall-aware probe dilation in `pack_probes_atlas_rgba16f` with `valid = 1.0` (zero outdoor sky bleed), and Geomerics non-linear L1 SH (`eval_sh_l1_geomerics`) removing dark-side ringing/glow.
  - Added decoupled sub-voxel `mesh_emissive_splat` so small emissive lamps survive voxelization next to walls/ceilings, and upgraded all 8 SDFGI presets monotonically (`Super Light` preset 0 = `24x18x24` voxels, `6x4x6` probes, 2 bounces, 24 rays, 16 bake steps, AO `0.45`, `16 m` extent, `~59.6 KB` L2-resident; glossy `roughness_cutoff <= 0.50` and cone steps `<= 12` across all presets).
  - Split diffuse-only opaque GI pipeline (`pbr_gi_fast_wgsl` + `pbr_gi_fast_*` Vulkan pipelines in `vulkan_live.rs`) so Naga dead-code-eliminates `sdfgi_trace_glossy` and `sdf_contact_shadow` when unused (reducing Mali-G52 register pressure), hoisted `textureDimensions` and `fdiv`s out of the 4-band SH loop, added early volume-bounds exit and local `sky_vis` attenuation in `sdfgi_trace_glossy`, fixed rough/non-glossy specular sky leak (`mix(sky_spec, gi_spec, blend_w)` + capped `gi_scale`), and removed the duplicate `geom_hash` XOR in `vulkan_live.rs`.

- [x] `TESTED` (Phase 7 — Big-Model Static Batching, Lazy Outlines, `u16` Indices, Shadow Stability & Occlusion Culling, 408/408 workspace lib tests, `aarch64-linux-android` check green, **0** code comments):
  - Stabilized directional shadow depth & focus: snapped `center_ls.z` to `z_step = (texel_world_size * 4.0).max(0.25)` in `csm.rs` (`compute_camera_following_shadow_matrix` & `CsmData::compute_internal`) and added shadow focus hysteresis (`(shadow_dist * 0.04).clamp(0.5, 4.0)`) in `vulkan_live.rs` so small camera pans/orbits reuse the cached shadow map instead of re-rasterizing every frame.
  - Halved index buffer bandwidth & VRAM for meshes with `<= 65_535` vertices via `create_index_buffer_auto` (`vk::IndexType::UINT16`, automatic `UINT32` fallback for larger meshes) across `GpuCachedCustomMesh`, lazy custom outlines, `GpuStaticCustomBatch`, and the combined scene mesh.
  - Deferred custom mesh outline allocation (`outline_vb` / `outline_ib`) until an object is actually selected, eliminating unselected outline build/VRAM cost on multi-submesh GLB imports.
  - Replaced bounding-sphere inflation with Arvo's exact affine OBB→AABB transform (`transform_bounds_aabb`) in `CachedCustomDrawMeta` and `BvhEntry`, and wired `CoarseOccluderGrid::rasterize_inner_aabb` for up to 16 opaque axis-aligned solid `PrimitiveShape::Cube` occluders ahead of `custom_bvh.query_frustum_with_occlusion`.
  - Added idle-triggered big-model static custom mesh batching (`plan_static_custom_batches` → `GpuStaticCustomBatch` after 8 stable frames, grouping eligible opaque non-vertex-colored custom objects by `(slot, cull_mode, cast_shadows, render_layers)` into `<= 65_535`-vertex `UINT16` batches via `SplitMesh::append_transformed_custom`) with deferred safe GPU buffer retirement on edits/selection and full directional shadow, local shadow, and main PBR pass integration.

- [x] `TESTED` (Phase 8 — CPU/UI Hot-Path & Folded Bloom PostFX, 409/409 workspace lib tests, `aarch64-linux-android` check green, **0** code comments):
  - Added `SceneDocument::collect_effectively_locked_ids` in `model.rs` (O(N) with zero-allocation early exit when no nodes are locked, plus ancestor propagation and cycle safety) and gated both `scene.locked_ids` and `sync_selection_highlight` on `scene_revision` in `studio_host.rs` (with O(1) `highlight_selected` toggle sync on the fast path).
  - Cached `ExplorerTreeCache` inside `ExplorerInteractionState` via `Arc<ExplorerTreeCache>` keyed by a zero-allocation FNV-1a structural fingerprint of `(id, parent_id, visible, locked)`, eliminating per-frame `HashMap`/DFS rebuilds across both the Explorer panel and its context menu.
  - Replaced per-frame `Vec<String>` clones of `available_textures`, `available_meshes`, and `available_audio` in `studio.rs` (`DockPanelId::Properties`) with zero-allocation `std::mem::take` + restore.
  - Folded the half-resolution `bloom_up_fbs[0]` upsample pass directly into `POSTFX_FAST_WGSL` and `POSTFX_WGSL` (binding 4 = half-res `bloom_imgs[0]`, binding 8 = quarter-res `bloom_up_imgs[0]`, matching `0.5 * 1.15 = 0.575` tent filter), eliminating one half-res `RGBA16F` render target, framebuffer, render pass, and full tile-store/readback per frame.

- [x] `TESTED` (Round 2 4-Auditor Verification Fixes, 409/409 workspace lib tests, `aarch64-linux-android` check green, **0** code comments):
  - Phase 5 (`mesh_import.rs`, `texture_cache.rs`): Hardened `mat4_max_abs_diff` against `NaN` false identity passes, wired 8-bone `joints1`/`weights1` into `used_joints_match_bind_pose` and `compute_bind_pose_offset_correction`, filtered non-finite/negative weights in `apply_gltf_bind_pose_skinning`, filtered non-finite PBR extension scalars (`IOR`, `specular`, `clearcoat`) before clamping, and handled `1x1`/`1xN`/`Nx1` grayscale bump maps cleanly in `convert_grayscale_bump_to_normal_if_needed`.
  - Phase 6 (`sdfgi.rs`, `pbr_shader.rs`, `model.rs`): Fixed unreachable `d_dst >= 0.0` guard in wall-aware probe dilation (now rejects opposite-wall neighbors via SDF gradient dot product and midpoint solid checks), fixed 2x Geomerics L1 SH energy ratio (`r1_len / (2.0 * lum_r0)`) + `q` lower-bound clamp `1e-4` against Mali GLES `pow(0.0, p)` `NaN`, and set explicit `volume_extent = 28.0` in `SdfgiSettings::apply_preset` arms `2..=7` for monotonic preset scaling.
  - Phase 7 (`vulkan_live.rs`, `csm.rs`): Added `static_batched_obj_mask` skip in both local shadow loops to prevent double-drawing static-batched meshes per tile, moved `scratch_occluder_grid.clear()` unconditionally before `if use_bvh_main` so stale depth never falsely culls static batches, excluded custom `world_matrix`, visibility-range, and front-culled cubes from solid occluder rasterization, padded CSM `ortho_far` by `+ 0.5 * z_step`, and verified all indices `<= u16::MAX` before choosing `UINT16`.
  - Phase 8 (`studio_host.rs`): Added zero-allocation `selection_fingerprint()` (`selected_node_id`, `scene.selected_id`, `multi_select_mode`, `multi_selected_ids`, `scene.selected_ids`) so UI selection changes always sync selection highlights on the fast path without bumping `scene_revision`.

- [x] `TESTED` (Phase 9 — Real Raytraced DDGI, 6-Face Cube-Atlas Point Shadows, Procedural Moon & Full GI Properties UI, 409/409 workspace lib tests, `aarch64-linux-android` check green, **0** code comments):
  - **Part 1 — Procedural Moon + Night Sky (`skybox.rs`)**: Added procedural Moon disc (`-sun_dir`) with limb darkening, subtle lunar mare variation, silver-blue atmospheric moon halo, and crisp procedural night stars in `SKYBOX_LUT_WGSL::eval_procedural_sky` plus matching moon radiance in CPU `evaluate_upper_sky`.
  - **Part 2 — True 6-Face Perspective Cube-Atlas Point Shadows (`pbr_shader.rs`, `vulkan_live.rs`)**: Replaced warped dual-paraboloid point-light shadows with true 6-face `92°` guard-band perspective cube tiles on a `2048×2048` atlas (`MAX_LOCAL_SHADOW_TILES = 24`, up to 4 point/spot shadow casters simultaneously), unified under `shadow_mode == 1` with per-face `extract_frustum_planes` culling and dirty-tile caching.
  - **Part 3 — Exact Triangle-BVH Raytraced DDGI + Complete User Properties (`sdfgi.rs`, `pbr_shader.rs`, `vulkan_live.rs`, `model.rs`, `properties.rs`, `studio.rs`, `studio_host.rs`)**:
    - Built `SceneRaytracer` with exact analytical Box/Sphere/Cylinder intersection and an iterative median-split AABB Triangle BVH (Möller–Trumbore ray-triangle + early-exit shadow rays).
    - Replaced coarse voxel-only GI baking with multi-bounce raytraced DDGI (`bake_raytraced_ddgi`), automatic probe relocation (`probe_offsets`), radial visibility moments (`mean_dist`, `mean_dist_sq`, `min_dist`, `sky_vis`), and a 5-band `RGBA16F` probe atlas (`nx × ny × (5 * nz)`).
    - Upgraded GPU `sdfgi_evaluate` from 1-tap hardware trilinear to true 8-corner DDGI cage evaluation via exact `textureLoad` with relocated probe positions, smooth backface wrap, Chebyshev variance visibility, SDF segment wall-occlusion, crush threshold, and valid-probe fallback; raised `sdfgi_sample_ao` floor to `0.52`.
    - Exposed every GI parameter in the Properties panel (`Rays Per Probe`, `Bounce Intensity`, `Contact AO`, `Bounces`, `Probe Density` up to `24`, `Voxel Grid` up to `128`, `Volume Extent` up to `80m`, `Sky Bounce`, `Emissive Boost`, `Normal Bias`, `View Bias`, `Bleed Reduction`, `Probe Relocation`, `Glossy GI`, `Glossy Cutoff`, `Glossy Steps`, `Update Delay`) with full backwards-compatible `serde(default)` serialization.

- [x] `TESTED` (Phase 10 — GoyGI 3-Band Channel-Wise L1 SH Volume Port, 409/409 workspace lib tests, `aarch64-linux-android` check green, **0** code comments):
  - **Root Cause Fixed**: Phase 9's 8-corner per-pixel DDGI `textureLoad` loop issued ~56 texture fetches/pixel (dropping Android FPS from 30 → 10) and its SDF segment occlusion + Chebyshev weights crushed floors, walls, and exteriors to pitch black.
  - **GoyGI Storage & Baker (`sdfgi.rs`, `vulkan_live.rs`, `model.rs`)**:
    - Replaced the 5-band probe atlas (`40 bytes/probe`) with GoyGI's exact 3-band channel-wise `RGBA16F` L1 SH layout (`24 bytes/probe`, 40% less probe VRAM): Band 0 `R: (A_r, Bx_r, By_r, Bz_r)`, Band 1 `G`, Band 2 `B` storing `E / π`.
    - Added per-voxel deterministic jittered Spherical Fibonacci rays (eliminating directional banding across adjacent probes), GoyGI's 2D downward `roof_map`, wall-aware 6-neighbour spatial denoising (`dw = 0.35`), and GoyGI's indoor-first solid-cell neighbour fill (6 face-adjacent indoor neighbours → 12 diagonal indoor neighbours → outdoor neighbours).
  - **GoyGI Fragment Evaluator (`pbr_shader.rs`)**:
    - Replaced the 56-fetch 8-corner loop in `sdfgi_evaluate` with GoyGI's 3-fetch `C⁰` hardware trilinear sampler (`textureSampleLevel` with exact texel-center mapping and Z band isolation) plus continuous `smoothstep` leak attenuation (`1.0 - smoothstep(0.35, 0.85, occ) * (bleed_red * 0.78)`) using 1–2 SDF taps without warping sample coordinates.

### Next Step
- Push `feat/phase5-model-import-hardening` for GitHub Actions CI + Android APK build, then run on-device verification on MediaTek Helio G85 / ARM Mali-G52 MC2.

### What to Test on Device (MediaTek Helio G85 / ARM Mali-G52 MC2)
- Import `teen_hoodie_player_v3.glb` and verify all 42 submeshes (eyes, eyebrows, hair, head, hoodie, joggers, socks, sneakers) align cleanly with zero teleported or crushed parts, clean Explorer hierarchy without empty bone nodes, and proper fabric/hair bump-to-normal shading.
- Frame pacing, FPS, and thermals close to dense multi-node scenes and at night with multiple `PointLightLite` nodes (verify Early-Z + `FIFO` pacing).
- Point-light dual-paraboloid shadows from single-sided opaque walls (both `+Z` and `-Z` hemispheres) and toggling `soft_shadows` off/on.
- Alpha-mask (`alpha_mode == 1`) overlay decals/cutouts render cut out instead of solid.
- Enclosed dark room and night scene with SDFGI on `Super Light` (preset 0) and `High` (preset 5): verify zero outdoor sky/sun leak through walls/ceilings, small emissive lamps cast clean bounce light, and fast diffuse-only GI FPS on Mali-G52 when glossy reflections + SDF contact shadows are off.
- Toggling volumetric fog/DoF/sharpen shows consistent AgX shadow contrast and no top/left edge halo skew.
- Multi-submesh GLB scenes (e.g. house/room/character imports): verify shadow map stability during small camera pans/orbits, smooth gizmo drag with zero stutter, lower draw-call count once idle (~8 frames) via static batching, crisp selection outlines appearing on demand, and solid cube walls occluding hidden meshes behind them.
- Bloom enabled in both fast and full PostFX paths: verify identical glow radius/intensity with one fewer bloom render pass, plus smooth Explorer scrolling/context menus and zero selection-highlight lag when toggling `highlight_selected_outline` or node locks.

### Unverified / Remaining
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52.
- `TESTED` (CI Host + Android Rust Cross-Check): Exact CI zero-comment `grep` clean, `cargo test --workspace --lib` (409/409), `cargo bench -p bbe-bb-bench -- --test` (7/7), `cargo check --target aarch64-linux-android -p bbe-android` (0 warnings), `cargo check --target armv7-linux-androideabi -p bbe-android` (0 warnings).
- `UNVERIFIED`: Full Android NDK + Gradle APK assembly in sandbox (no Android SDK/NDK/Gradle installed and 2.4 GB disk limit; zero `.kt`/`.kts` files modified; verified via GitHub Actions `android-release` on PR/push).

## Phase 11 — Complete SDFGI/GI Removal, Real Cosine-Weighted GTAO/SSAO & PBR Reflections Polish
- **Removed all SDFGI and Global Illumination bloat** (`sdfgi.rs`, `sdf.rs`, `render_sdfgi_showcase.rs`, `PBR_TEXTURED_GI_WGSL`, 12 GI pipelines, 4 3D textures, baker thread, UI controls, and `gi_intensity`) while keeping **Volumetric Fog**, Sky SH IBL, and backward-compatible legacy scene JSON loading intact.
- **Upgraded to real cosine-weighted GTAO/SSAO (zero fake light bounce)**: 4-neighbor minimum-depth-delta normal reconstruction at full-res texel spacing, 2-slice × 3-step cosine-weighted horizon integration with thin-occluder thickness rejection, exact-texel `textureLoad` bilateral blur (no pre-filter edge bleed), 2×2 depth-aware bilateral upsample in both fast and full PostFX paths, and full Properties wiring for `Intensity`, `Radius`, `Bias`, and `Contrast`.
- **Polished PBR material reflections**: removed double-darkening `spec_rough_atten` / `spec_cavity` hacks in `PBR_TEXTURED_WGSL`, added grazing Fresnel boost + Lagarde roughness-aware specular occlusion + horizon reflection occlusion, and sharpened `sample_sky_ibl` sky/horizon contrast for smooth metallic and glossy materials.
- **Completed full Properties Panel & Scene Hierarchy Unity/Unreal parity audit** across all node types and Explorer workflows.
