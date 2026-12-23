# BludosBittenEngine (BBE) Architecture Decisions & Mitigations

## ADR-001: Primary Renderer (`ash` Vulkan 1.1+ Only + Audited `VkSubAllocator`)
- **Decision**: Use `ash` Vulkan 1.1+ directly with a zero-dependency audited free-list slab sub-allocator (`crates/bbe-renderer/src/vk_allocator.rs`) and `naga` WGSL-to-SPIR-V shader compilation. Do **not** maintain a parallel GLES/EGL (`glow`/`khronos-egl`) or `gpu-allocator` backend.
- **Reason**: Mobile TBDR performance requires explicit control over `VkRenderPass` subpasses, `LAZILY_ALLOCATED` transient attachments, `preTransform` rotation, `VkPipelineCache`, `bufferImageGranularity`-safe `SlabKind::{Buffer, Image}` sub-allocation, and non-blocking `deferred_gpu_retires` without abstraction overhead. Android 11+ (API 30+) mandates Vulkan 1.1+, declared via `<uses-feature android:name="android.hardware.vulkan.version" android:version="0x401000" android:required="true" />`.

## ADR-002: Zero-Downgrade Hardware Limits & Driver Mitigations
- **Zero-Downgrade Rule**: Never hardcode device-name/SoC heuristics or silent quality caps (e.g., silent `1024px` texture downscales, forced `R11G11B10F`, or silent `336px` shadow caps). Query actual `VkPhysicalDeviceLimits` (`maxImageDimension2D`, VRAM budget) and expose all quality toggles explicitly in Editor Settings.
- **Depth & HDR Precision**: Unified true Reverse-Z (`near = 1.0`, `far = 0.0`, `GREATER_OR_EQUAL`), preferring `D32_SFLOAT`, with `R16G16B16A16_SFLOAT` HDR offscreen targets by default and optional `R11G11B10F` + blue-noise dithering when explicitly enabled.
- **Pipeline Stutter**: Serialize `VkPipelineCache` keyed by `(vendorID, deviceID, driverVersion, pipelineCacheUUID, shaderHash)` and keep SPIR-V shaders specialized by material/alpha/skinning permutation rather than monolithic branching ubershaders.

## ADR-003: Honest Benchmark Protocol (Host VM & On-Device Vulkan)
- **Scripting VM**: Reproducible Criterion benchmarks (`bbe-bb-bench`) comparing `.bb` VM vs vendored Lua 5.4 (`mlua`) on host x86_64.
- **Renderer Hardware Benchmarks**: Measured directly on physical Android hardware using identical glTF scenes, matched shadow/IBL/tonemapping settings, 120-frame warmup, 600-frame capture, locked brightness, airplane mode, and thermal cooldown reporting burst (0–30s) and sustained (120–180s) P50/P95/P99 frame times. Unmeasured device metrics are marked `UNVERIFIED(no physical device)` in `BENCHMARKS.md`.

## ADR-004: Android 11–17 Compliance, 16 KB Pages, `SurfaceView` + `egui` & `libaaudio.so`
- **16 KB Page Alignment**: `android:extractNativeLibs="false"`, `-Wl,-z,max-page-size=16384`, and CI verification via `llvm-readelf -W -l` (`0x4000`) and `zipalign -c -P 16 -v 4`.
- **Safer Native DCL (API 37)**: Bundle native `.so` in read-only APK `jniLibs` via `System.loadLibrary`; any dynamically loaded `.so` must be `chmod 0444`.
- **UI & Surface Lifecycle**: The BBE Editor UI is pure-Rust `egui` (`bbe-editor-ui`) rendered directly onto a Vulkan `SurfaceView` managed by `MainActivity.kt` on a dedicated `HandlerThread("bbe-render")` with lock-free surface teardown and `android:resizeableActivity="true"` + `density` `configChanges` for API 37 large-screen/foldable compliance.
- **Audio Backend**: Real `bbe-audio` stereo mixer wired to Android via dynamic `libaaudio.so` FFI (`crates/bbe-audio/src/aaudio.rs`) with `AAUDIO_FORMAT_PCM_FLOAT`, panic-guarded zero-alloc callbacks, disconnect recovery, and Android `AudioFocus` ducking/pause/resume.

## ADR-005: `.bb` Scripting Language Execution Model
- **Register Bytecode VM**: Pure-Rust 32-bit register bytecode VM (W^X/SELinux compliant on Android 10–17; no runtime JIT/`execmem`).
- **Dual-Bank Registers + NaN-Boxing**: Scalar bank uses 64-bit NaN-boxed `Value(u64)` (`f64`, `i32`, `bool`, `nil`, `Entity`, `ObjHandle`); SIMD math bank uses `[f32; 4]` for zero-allocation `Vec2`/`Vec3`/`Vec4`/`Quat` operations. Value-type SIMD structs stay unboxed in ECS SoA columns; managed objects live in generational arenas with `gc.write_barrier(parent, child)` on every mutation and atomic verified `try_hot_reload`.

## ADR-006: Amended `AGENT_RULES.md` Safety Comments & Panic Policy
- **Safety & Formula Documentation**: Every `unsafe` block carries a concise `// SAFETY:` proof, every `pub unsafe fn` carries a `# Safety` rustdoc section (enforced in CI), and non-obvious math/physics formulas carry concise citations. Noise comments and CI-evasion tricks (`concat!("/", "/")`) remain banned and enforced in CI.
- **Panic Strategy**: Keep `panic = "unwind"` in release profiles (required for `std::panic::catch_unwind` JNI/audio crash guards).

## ADR-007: Forced `glam 0.32.1` / `0.33.12` Split & Deferred God-File Modularization Boundaries
- **Forced `glam` Split**: Active workspace crates pin `glam = "0.32.1"`, while `rapier3d 0.36.1` (`parry3d 0.31.1` / `glamx 0.3.1` / `nalgebra 0.35.0`) transitively pulls `glam 0.33.12`. Upgrading workspace `glam` to `0.33.12` triggers 20 deprecation errors (`Mat4::look_at_rh`, `Mat4::perspective_rh`, `Mat4::orthographic_rh`) under `#![deny(warnings)]`. Keep `0.32.1` until a dedicated math-migration commit updates all 20 call sites.
- **Deferred God-File Split Boundaries (76,582 LOC across 6 files)**: Deferred until Android NDK/device verification is available to avoid unverified churn; target module boundaries are fixed as:
  1. `crates/bbe-renderer/src/vulkan_live.rs` (22,779 LOC) -> `vk_device.rs`, `vk_swapchain.rs`, `vk_targets.rs`, `vk_pipelines.rs`, `vk_custom_postfx.rs`, `vk_frame.rs`, `vk_probes.rs`.
  2. `crates/bbe-assets/src/mesh_import.rs` (14,550 LOC) -> `mesh_types.rs`, `mesh_dedup.rs`, `obj_loader.rs`, `stl_ply_loader.rs`, `tex_decode.rs`.
  3. `crates/bbe-android/src/studio_host.rs` (12,564 LOC) -> `host_state.rs`, `host_commands.rs`, `host_scene_sync.rs`, `host_input.rs`, `host_playtest.rs`.
  4. `crates/bbe-editor-ui/src/studio.rs` (9,209 LOC) -> `studio_layout.rs`, `studio_toolbar.rs`, `studio_menus.rs`, `studio_dialogs.rs`.
  5. `crates/bbe-editor-ui/src/properties.rs` (9,126 LOC) -> `prop_transform.rs`, `prop_material.rs`, `prop_lighting.rs`, `prop_physics.rs`, `prop_ui_2d.rs`.
  6. `crates/bbe-editor-ui/src/model.rs` (8,354 LOC) -> `model_nodes.rs`, `model_materials.rs`, `model_env.rs`, `model_undo.rs`.
