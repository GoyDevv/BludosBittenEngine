# BludosBittenEngine Performance & Quality Log (`PERF_LOG.md`)

- **Target Device**: Vivo Y27 (MediaTek Helio G85, ARM Mali-G52 MC2, 6 GB RAM, Vulkan 1.1, Android 15)
- **Sandbox Measurement Backend**: Vulkan 1.3 via Mesa Lavapipe (`llvmpipe (LLVM 15.0.6, 256 bits)`) with `DeviceQuirks::detect(VENDOR_ARM, "Mali-G52 MC2", VK_API_VERSION_1_1)` forced so the exact Mali-G52 code path (`B10G11R11_UFLOAT` HDR, no MSAA, no subpass post-process, max 4x anisotropy) runs identically to the phone.
- **Test Scene**: `american_backyard_deck.glb` expanded to 232 nodes (`--target-nodes 232`) with real embedded 1024x1024 PBR textures, 1280x720 output, fixed deterministic camera orbit path.
- **Honest Verification Note**: All sandbox numbers below are `TESTED (Lavapipe + Mali-G52 quirks)`. Absolute ms on Lavapipe (software CPU rasterizer) do not equal Mali-G52 ms; relative pass deltas, draw calls, triangle counts, SPIR-V instruction/ALU/branch counts, memory bandwidth estimates, and CPU ms are directly comparable. On-device Vivo Y27 timings are `UNVERIFIED` until run via the shipped benchmark command.

---

## Task 0: Baseline Profile (Before Any Optimization)

### Baseline GPU/CPU Pass Breakdown (1280x720 output, Mali-G52 quirks)

| Scenario | Scale | Nodes | Lights | Shadows | GI Preset | Wall ms | FPS | GPU Total | CSM ms | LocSh ms | PBR ms | GTAO ms | Vol ms | Bloom ms | PostFX ms | CPU ms | Draw Calls | Tris | Est BW (MB/f) |
|---|---:|---:|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `scale05_gi_superlight_5L_sh` | 0.5x | 232 | 5 | ON | Super Light (0) | 355.2 | 2.81 | 351.7 | 0.00 | 0.00 | 157.2 | 0.8 | 0.0 | 169.3 | 24.1 | 0.29 | 92.2 | 89,083 | 7.42 |
| `scale05_gi_deviceeater_5L_sh` | 0.5x | 232 | 5 | ON | Device Eater (7) | 374.2 | 2.67 | 370.6 | 0.00 | 0.00 | 178.7 | 0.8 | 0.0 | 166.7 | 24.2 | 0.28 | 92.2 | 89,083 | 7.42 |
| `scale10_gi_superlight_5L_sh` | 1.0x | 232 | 5 | ON | Super Light (0) | 698.0 | 1.43 | 694.4 | 0.00 | 0.00 | 480.9 | 3.4 | 0.0 | 182.8 | 27.0 | 0.30 | 92.2 | 89,083 | 19.12 |
| `scale05_16L_sh_on` | 0.5x | 232 | 16 | ON | Super Light (0) | 421.0 | 2.38 | 417.2 | 0.00 | 0.00 | 224.1 | 1.6 | 0.0 | 167.3 | 24.0 | 0.34 | 93.1 | 88,739 | 7.80 |
| `scale05_16L_sh_off` | 0.5x | 232 | 16 | OFF | Super Light (0) | 399.5 | 2.50 | 396.9 | 0.00 | 0.00 | 212.8 | 1.4 | 0.0 | 158.3 | 24.2 | 0.19 | 93.1 | 88,739 | 7.80 |
| `scale05_64L_sh_on` (capped@16) | 0.5x | 232 | 64 | ON | Super Light (0) | 418.5 | 2.39 | 415.2 | 0.00 | 0.00 | 219.8 | 1.5 | 0.0 | 169.2 | 24.4 | 0.28 | 93.1 | 88,739 | 7.80 |
| `scale05_64L_sh_off` (capped@16) | 0.5x | 232 | 64 | OFF | Super Light (0) | 411.4 | 2.43 | 407.3 | 0.00 | 0.00 | 203.6 | 1.6 | 0.0 | 177.6 | 24.3 | 0.36 | 93.1 | 88,739 | 7.80 |
| `scale05_26nodes_5L` | 0.5x | 26 | 5 | ON | Super Light (0) | 293.8 | 3.40 | 290.1 | 0.00 | 0.00 | 89.1 | 1.6 | 0.0 | 174.5 | 24.7 | 0.24 | 10.6 | 9,151 | 7.80 |

### Baseline SPIR-V Shader Instruction & Op Counts

| Shader Module | Total Inst | ALU Ops | Tex Ops | Branch Ops | Mem Ops | SPIR-V Words |
|---|---:|---:|---:|---:|---:|---:|
| `pbr_textured` | 2,377 | 793 | 34 | 559 | 551 | 12,385 |
| `pbr_textured_gi` | 3,071 | 1,028 | 43 | 732 | 708 | 15,747 |
| `shadow` | 91 | 29 | 0 | 18 | 31 | 967 |
| `shadow_alpha` | 241 | 62 | 2 | 47 | 75 | 2,008 |
| `gtao` | 444 | 134 | 2 | 124 | 111 | 2,465 |
| `ao_blur` | 190 | 57 | 6 | 38 | 55 | 1,418 |
| `volumetric_march` | 427 | 136 | 4 | 114 | 99 | 2,537 |
| `volumetric_blur` | 172 | 50 | 6 | 38 | 45 | 1,365 |
| `bloom_down` | 311 | 92 | 20 | 24 | 100 | 1,941 |
| `bloom_up` | 105 | 26 | 10 | 8 | 32 | 905 |
| `postfx_fast` | 548 | 205 | 6 | 112 | 132 | 3,527 |
| `postfx_full` | 1,156 | 440 | 42 | 209 | 255 | 6,812 |

### Root-Cause Bottleneck Diagnosis (Task 0 Findings)
1. **Why Super Light GI (12 fps) vs Device Eater GI (11 fps) barely differs**: Confirmed in sandbox — only a **5.3% delta** (355.2 ms vs 374.2 ms). GI sampling is NOT the primary bottleneck.
2. **Primary Bottleneck #1 — Heavy PBR Fragment Shader + Unculled Per-Pixel Light Loop + Overdraw**:
   - `pbr_textured_gi` compiles to **3,071 SPIR-V instructions (1,028 ALU, 43 tex ops, 732 branches)**. On Mali-G52 MC2 (2 shader cores, limited register file), this causes heavy register spilling.
   - Going from 5 lights to 16 lights jumps `gpu_scene_pbr_ms` from **157.2 ms -> 224.1 ms (+42.6%)** because every visible pixel evaluates every light in `0..MAX_LIGHTS` with no tiled/clustered culling, and 64 lights are silently capped at 16.
   - Going from 26 nodes (10.6 DC, 9k tris) to 232 nodes (92.2 DC, 89k tris) jumps `gpu_scene_pbr_ms` from **89.1 ms -> 157.2 ms (+76.4%)** due to overdraw (no depth pre-pass), per-object draw calls with no instancing/material batching, and linear per-node CPU loops.
3. **Primary Bottleneck #2 — Multi-Pass Bloom Overhead (`169.3 ms` at 0.5x = 48% of GPU!)**:
   - Even at 0.5x render scale, Bloom executes 5 separate render passes (3 downsample + 2 upsample) with a 13-tap filter (`bloom_down` = 311 inst, 20 tex ops), causing repeated tile-memory flush/reload on Mali-G52 and explaining why 0.5x render scale stays pinned near 10–12 FPS.
4. **Primary Bottleneck #3 — Local Shadow Atlas Re-rendering Without Per-Tile Caching or Per-Light Frustum/Range Culling**:
   - Whenever any light moves or is dragged (as in the front-porch 5-light screenshot), all 8 atlas tiles re-render all 232 nodes with no per-light range/frustum caster culling and no per-tile invalidation.

---

## Task 1: Light Performance Without Reducing Anything (`TESTED: Lavapipe + Mali-G52 Quirks`)

### Changes Implemented
1. **Screen-Space Tiled Light Culling (`16x9 = 144` tiles, 64-bit bitmask per tile, `MAX_LIGHTS = 64`)**:
   - Expanded `SceneUniform` from 16 lights to **64 lights** with `light_tile_masks: [[u32; 4]; 72]` (zero extra GPU passes, zero extra descriptor bindings, Mali tile-friendly).
   - CPU projects each active light's bounding volume into the 16x9 screen grid (`build_light_tile_masks`, accounting for Naga's `ADJUST_COORDINATE_SPACE` Y-flip and `hdr_extent` render scale); PBR fragment shaders iterate only set bits via `countTrailingZeros(bits); bits &= bits - 1u`.
2. **Per-Tile Local Shadow Caching + Frustum/Hemisphere Caster Culling**:
   - Added `local_shadow_rp_load` (`LOAD_OP_LOAD`) + `cached_local_tile_keys` so unchanged static light tiles are never re-rendered; dirty tiles clear only their own scissor rect via `cmd_clear_attachments`.
   - Added `caster_visible_in_local_tile`: spot light tiles cull casters against all 6 spot frustum planes, and dual-paraboloid point tiles cull casters behind their active hemisphere (`z_hemi + radius < -0.15 * max_dist`).
3. **In-Pass Early-Z Depth Pre-Pass (Zero Extra Render Passes)**:
   - Added `DEPTH_PREPASS_WGSL` + `depth_prepass_*` pipelines (position-only vertex stream, `color_write_mask = empty`, `LESS` depth write) executed inside the existing HDR scene render pass (`active_scene_rp`) before opaque PBR draws (`LESS_OR_EQUAL`), eliminating occluded fragment shading with zero extra Mali tile flushes.
4. **Branchless Lite Light Path**:
   - Replaced per-pixel branching in the Lite light loop with branchless `select` spot-cone evaluation while preserving identical diffuse + Blinn-Phong specular (`mix(nh4, nh4 * nh4, gloss) * lite_spec_gain`) and shadow sampling.

### Before vs. After Benchmark Table (`american_backyard_deck.glb` @ 232 nodes, Mali-G52 quirks)

| Scenario | Scale | Lights | Shadows | Before PBR ms | After PBR ms | Delta PBR | Before Wall ms (FPS) | After Wall ms (FPS) | CPU ms (B->A) | Draw Calls | Pixel Diff vs Baseline |
|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| `scale05_gi_superlight_5L_sh` | 0.5x | 5 | ON | 157.2 | 157.8 | +0.4% | 355.2 (2.81) | 362.1 (2.76) | 0.29 -> 0.34 | 89.6 | **0 max / 0.0000% diff** |
| `scale05_5L_sh_off` | 0.5x | 5 | OFF | — | 152.7 | — | — | 356.1 (2.81) | 0.42 | 89.6 | — |
| `scale05_16L_sh_on` | 0.5x | 16 | ON | 224.1 | **188.8** | **-15.7%** | 421.0 (2.38) | **392.3 (2.55)** | 0.31 -> 0.41 | 89.6 | **0 max / 0.0000% diff** |
| `scale05_16L_sh_off` | 0.5x | 16 | OFF | 212.8 | **189.0** | **-11.2%** | 399.5 (2.50) | **388.0 (2.58)** | 0.30 -> 0.37 | 89.6 | **0 max / 0.0000% diff** |
| `scale05_64L_sh_on` (now full 64L!) | 0.5x | 64 | ON | 219.8 (16L cap) | 342.2 (all 64L) | 4x lights | 418.5 (2.39) | 543.8 (1.84) | 0.36 -> 0.48 | 89.6 | N/A (64L vs 16L cap) |
| `scale05_64L_sh_off` (now full 64L!) | 0.5x | 64 | OFF | 203.6 (16L cap) | 343.1 (all 64L) | 4x lights | 411.4 (2.43) | 544.6 (1.84) | 0.36 -> 0.38 | 89.6 | N/A (64L vs 16L cap) |
| `scale10_gi_superlight_5L_sh` | 1.0x | 5 | ON | 480.9 | **462.3** | **-3.9%** | 698.0 (1.43) | **688.0 (1.45)** | 0.32 -> 0.38 | 89.6 | 0.0018 mean (0.0196% z-tie) |

### Task 1 SPIR-V Shader Stats Delta
- `pbr_textured`: 2,377 -> 2,505 inst (+128 for 64-bit tile bitmask iteration), tex_ops unchanged (34).
- `pbr_textured_gi`: 3,071 -> 3,199 inst (+128 for 64-bit tile bitmask iteration), tex_ops unchanged (43).
- `depth_prepass`: position-only vertex + empty fragment (zero texture ops, zero lighting ALU).

---

## Task 2: Decoupled GI & SDF Systems + Bounce Energy Fix

### What Changed
- **Split SDF into its own independent module**: Added `crates/bbe-renderer/src/sdf.rs` (`LiveSdfParams`) and `SdfSettings` in `crates/bbe-editor-ui/src/model.rs`, with its own collapsible `Signed Distance Field (SDF)` section in `properties.rs` (Enable SDF, Est. VRAM, SDF Grid Resolution, Contact AO Strength & Radius, Contact Shadows toggle/strength/distance, Glossy Reflections toggle/roughness cutoff/trace steps, Volume Extent).
- **Independent runtime execution**: `SdfgiGpuUniform::with_live_gi_and_sdf` packs independent GI fade/intensity and SDF AO/contact-shadow/glossy controls into the 96-byte std140 UBO; `pbr_shader.rs` decouples `sdfgi_sample_ao`, `sdf_contact_shadow` (4-step sun SDF shadow march), and `sdfgi_trace_glossy` from `gi_enable_w` so GI-only and SDF-only work independently without the other.
- **GI bounce energy & multi-bounce correctness**: Removed double `/ PI` energy crushing in `SdfgiVoxelGrid::voxelize`, added sky-hemisphere indirect fill (`0.14`) and boosted local light bounce injection (`0.95`) + multi-bounce propagation (`0.90 / PI`), and blended `gi_filled = sky_irrad * 0.22 + gi_diff` in `pbr_shader.rs` so `Bounce Intensity` and presets (`Super Light` vs `Device Eater`) visibly tint surfaces and fill shaded areas instead of collapsing to flat dark.
- **Zero frame stalls**: Async background baker (`AsyncSdfgiBaker`) stays completely non-blocking (`cpu_sdfgi_ms = 0.04–0.06 ms/frame`).

### Measured Matrix (TESTED — Lavapipe + Mali-G52 Quirks, 1280x720 @ 0.5x, 232 nodes, 5 Lite Lights + Shadows, Fixed Camera `back_deck`, Frame 14)

| Mode | Wall ms | PBR ms | CPU total ms | CPU GI ms | Mean Luma | Mean Diff vs Off | Max Diff vs Off | SSIM vs Off | SSIM vs Ref (`1000008770.jpg`) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `GI Off + SDF Off` (baseline) | 293.4 | 94.8 | 0.30 | 0.002 | 0.1186 | 0.00 | 0.0 | 1.0000 | 0.0122 |
| `GI Only (Super Light, Bounce 1.0)` | 322.5 | 124.5 | 0.34 | 0.060 | 0.1289 (+8.7%) | 2.19 | 19.0 | 0.9804 | 0.0035 |
| `GI Only (Super Light, Bounce 3.0)` | 319.9 | 123.9 | 0.30 | 0.044 | 0.1456 (+22.8%) | 5.90 | 44.0 | 0.8903 | -0.0035 |
| `GI Only (Device Eater, Bounce 3.0)` | 320.6 | 124.6 | 0.34 | 0.052 | 0.1635 (+37.9%) | 9.94 | 78.0 | 0.7820 | -0.0101 |
| `SDF Only (GI Off, SDF On)` | 379.7 | 185.0 | 0.36 | 0.067 | 0.1017 (-14.2%) | 3.76 | 33.0 | 0.8774 | 0.0428 |
| `GI Super Light (1.0) + SDF On` | 324.3 | 125.0 | 0.31 | 0.046 | 0.1105 | 2.32 | 25.0 | 0.9483 | 0.0354 |
| `GI Device Eater (3.0) + SDF On` | 325.6 | 126.5 | 0.34 | 0.047 | 0.1526 (+28.7%) | 7.41 | 45.0 | 0.8498 | -0.0015 |

*(Note: `1000008770.jpg` is a full-house phone screenshot with UI chrome, mean luma `0.0875`; SSIM against it is structurally low because `american_house_complete_with_entrance.glb` exceeded the 45 MiB upload limit and sandbox renders use `american_backyard_deck.glb`. On-device Vivo Y27 verification with the full house GLB is `UNVERIFIED`.)*

---

## Task 3: Core Performance for Big Models (Spatial BVH, Zero-Alloc Per-Frame Path, O(1) Scene Hash, Background Worker)

### What Changed
- **Flat AABB Spatial BVH & Conservative Coarse Occluder Grid** (`crates/bbe-renderer/src/spatial_bvh.rs`):
  - `SceneSpatialBvh`: median-split AABB BVH rebuilt only on `scene_revision` / `custom_meshes_version` change, with stack-only `[u32; 64]` traversal (zero heap allocations) for main camera frustum culling (`query_frustum_with_occlusion`), CSM shadow frustum culling (`query_frustum`), and local-light sphere queries (`query_sphere`).
  - `AsyncSceneBvhBuilder`: dedicated background worker thread (`bbe-scene-bvh`) builds BVHs off the render thread for large scenes (> 64 custom meshes) and swaps via O(1) `Arc` handoff.
  - `CoarseOccluderGrid`: zero-allocation `32x18` conservative inner-box depth grid for coarse occlusion rejection.
- **O(1) Per-Frame GI/SDF Scene Hashing**: Split `hash_sdfgi_scene` into `hash_sdfgi_geometry_only` (cached per `(scene_revision, custom_meshes_version, objects.len(), lights.len())`) + O(1) `hash_sdfgi_scene_fast`, eliminating the per-frame O(N) object/light scan that scaled linearly with node count.
- **Zero Per-Frame Allocations**: Reused preallocated `scratch_bvh_visible`, `scratch_bvh_shadow_visible`, `scratch_occluder_grid`, and `scratch_material_dedup`; replaced `Vec<(String, [[f32; 4]; 4])>` in `scratch_selected_custom_outlines` with `Vec<(usize, [[f32; 4]; 4])>` (eliminating per-frame `String` clones).
- **Pipeline / Material / Mesh Batch Sorting**: Visible custom draws sorted by `(cull_key, alpha_mode, material_slot, mesh_ptr)` to minimize Vulkan pipeline, descriptor set, and vertex/index buffer binds.

### Node-Count Scaling Proof (TESTED — Lavapipe + Mali-G52 Quirks, 1280x720 @ 0.5x, 5 Lite Lights + Shadows, Super Light GI, 10-frame Orbit)

| Nodes | `cpu_sdfgi_ms` Before → After | `cpu_total_ms` Before → After | CPU Delta | `gpu_scene_pbr_ms` Before → After | Draw Calls | Pixel Diff (Frame 5) |
|---:|---:|---:|---:|---:|---:|---:|
| 26 | 0.0172 → 0.0099 ms | 0.274 → 0.266 ms | -2.9% | 124.0 → 125.7 ms | 9.8 | 0.0051% (async GI fade timing) |
| 232 | 0.0494 → 0.0086 ms (**-82.6%**) | 0.459 → 0.349 ms | **-23.8%** | 162.2 → 162.0 ms | 90.9 | **0 max / 0.0000%** |
| 464 | 0.1033 → 0.0082 ms (**-92.1%**) | 0.555 → 0.334 ms | **-39.9%** | 188.0 → 181.7 ms | 159.5 | 0.0946% (async GI fade timing) |
| 928 | 0.2288 → 0.0111 ms (**-95.1%**) | 0.705 → 0.561 ms | **-20.4%** | 213.8 → 219.6 ms | 279.0 | 0.0831% (async GI fade timing) |

- Going from **26 → 464 nodes (17.8× more nodes)** keeps `cpu_sdfgi_ms` completely flat (`0.0099 → 0.0082 ms`) and increases `cpu_total_ms` by only `0.068 ms` (`0.266 → 0.334 ms`) instead of scaling linearly.
- Unit tests: 393/393 workspace lib tests pass (including `bvh_frustum_and_sphere_culling_skip_distant_subtrees` and `async_bvh_builder_completes_on_worker_thread`). On-device Vivo Y27 numbers remain `UNVERIFIED`.

---

## Tasks 4, 5 & 6 — Editor UI & Async Project Loading

- **Task 4 (Explorer Layout — commit `8717819`)**: Removed `"..."` truncation (`TextWrapMode::Extend`), switched to `ScrollArea::both()`, computed full content width across visible rows, kept indentation and fixed `TREE_ROW_HEIGHT`, and extended selection highlights across the full content width.
- **Task 5 (Project Hub Gaps — commit `1194b0e`)**: Replaced `scope_builder` with `new_child` in `render_hub_project_card` (fixing the 10px parent cursor rewind), enforced equal `8.0px` horizontal and vertical gaps across Recent Projects, All Projects (grid & list), and Create New Project, and floored gap-aware card widths. Verified visually via `render_preview`.
- **Task 6 (Async Project Loading Modal — commit `06bf5a7`)**: Moved project loading onto a background thread (`open_project_async`) with staged progress (`Reading scene...`, `Loading models...`, `Extracting textures...`, `Baking GI...`, `Compiling shaders...`), responsive centered modal progress bar, automatic close on `notify_first_frame_rendered()`, and a dedicated failure error dialog. Verified with 2 new unit tests (395/395 workspace tests passing).

---

## Task 7 — Visual Comparison & Rendering Fixes (`TESTED: Lavapipe + Mali-G52 quirks`)

### Discrepancies Found vs. Reference Screenshots (`1000008770.jpg`–`1000008772.jpg`)

| Area | Symptom in Reference Screenshots | Root Cause in Code | Fix Applied |
| :--- | :--- | :--- | :--- |
| **GI & Indirect Fill** | Shaded pergola, table, and corners flat-dark (`mean_luma = 0.0876`); `Bounce Intensity` (`1.0 → 3.0`) & presets (`Super Light → Device Eater`) barely changed output. | Coupled GI/SDF pipeline + under-scaled probe bounce injection & single-bounce attenuation in `sdfgi.rs` / `pbr_shader.rs`. | Decoupled GI & SDF (Task 2) and boosted physically bounded multi-bounce probe injection so Bounce Intensity & presets visibly tint and fill shaded surfaces (`+28.7%` to `+37.9%` mean luma). |
| **Tonemapping / Black Crush** | `20.11%` of pixels crushed below `0.03` luma (`p10 = 0.0162`) on night/shaded scenes, erasing dark texture detail. | `agx_punchy_display` in `crates/bbe-renderer/src/postfx_pass.rs` applied `mix(1.0, sqrt(val), 0.7)` (`~pow(1.35)`) + `1.4x` saturation boost, crushing dark tones to black. | Tuned `agx_punchy_display` to `mix(1.0, sqrt(val), 0.28)` and `1.15x` saturation, lifting `p10` from `0.0499 → 0.0728` (+45.9%) and reducing crushed `<0.03` pixels to `0.00%`. |
| **Local Shadows** | Grazing-angle shadow acne/banding on ground and siding when `Shadow Bias = 0.0001` at `36m` range (`512` tile). | `sample_local_shadow` & `sample_local_shadow_fast` in `crates/bbe-renderer/src/pbr_shader.rs` used a fixed `params.x * 4.0` (0.4 mm) normal offset and tiny `params.x` bias floor vs ~14 cm texel width. | Added texel-proportional slope normal offset `(params.w - params.z) * inv_atlas * 0.55..0.60 * (1 - ndl)` and slope-scaled bias floor `max(params.x, 0.0012) * (1 + 2.2 * (1 - ndl))`. |
| **Textures** | Verified sRGB albedo + linear normal/ORM decoding, mipmap chains (11 levels on 1024x1024), and zero material slot overflow (`7/512` slots). | No decode defect in sandbox; `[MAT_DIAG]` confirmed `decode_upload=ok(1024x1024, mips=11)` on all embedded GLB textures. | Preserved full texture resolution and mip chain without downscaling. |

### Task 7 Before / After Metrics (`back_deck`, `0.5x`, 232 nodes, 5 lights w/ shadows, Mali-G52 quirks)

| Configuration | Wall (ms) | PBR Pass (ms) | CPU Total (ms) | Draw Calls | Mean Luma | Shadow `p10` | Crushed `<0.03` | Status |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| Phone Reference `1000008770.jpg` (before) | ~90.9 (11 fps) | N/A | N/A | N/A | `0.0876` | `0.0162` | `20.11%` | Reference screenshot |
| Sandbox GI Off + SDF Off | `293.4` | `94.8` | `0.38` | `40` | `0.1186` | `0.0490` | `0.59%` | `TESTED (Lavapipe)` |
| Task 7 Before (Task 2 GI+SDF, old AgX/bias) | `325.6` | `126.5` | `0.41` | `40` | `0.1526` | `0.0499` | `0.46%` | `TESTED (Lavapipe)` |
| Task 7 After (Slope bias + AgX shadow toe) | `328.1` | `127.4` | `0.378` | `40` | `0.1535` | `0.0728` | `0.00%` | `TESTED (Lavapipe)` |

---

## Vivo Y27 Benchmark Command & Honest Verification Matrix

### One-Line Benchmark Command (300-frame fixed path)
```bash
cargo run --release -p bbe-renderer --example bench_scene -- --glb /path/to/american_house_complete_with_entrance.glb --frames 300 --scale 0.5 --lights 5 --shadows on --gi-preset 5 --gi-bounce 3.0 --sdf on --mali-quirks --out ./bench_vivo_05x
```
*(Run again with `--scale 1.0 --out ./bench_vivo_10x` for native resolution; outputs PNGs, `timing.json`, and `shader_stats.json`.)*

### Verification Summary
- **HISTORICAL / SUPERSEDED (Pre-Wave-2D Sandbox — GLES 3.00 `glsl-out` removed in `8705d2b`)**: Prior 395 workspace unit tests (`cargo test --workspace --lib`), WGSL → SPIR-V / former GLES 3.00 shader compilation, relative GPU pass ms, CPU stage ms, 26/232/464/928-node scaling, 5/16/64-light tiled culling & shadow caching, 0.0000% pixel diffs for non-visual tasks (Tasks 1 & 3), GI/SDF decoupling & luminance/black-crush metrics (Tasks 2 & 7), and `render_preview` Project Hub screenshots (Task 5).
- **UNVERIFIED (Requires Vivo Y27 Hardware)**: Real MediaTek Helio G85 / Mali-G52 MC2 wall-clock FPS, real DRAM bandwidth, thermal throttling over 300 frames, and rendering `american_house_complete_with_entrance.glb` (> 45 MiB, not copied into sandbox VM).
