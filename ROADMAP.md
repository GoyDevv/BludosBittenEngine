# BludosBittenEngine (BBE) Roadmap

## M0: Repository, Living Docs, CI & Workspace Skeleton
- [x] GitHub repo `GoyDevv/BludosBittenEngine` synced and active.
- [x] Living docs maintained (`AGENT_RULES.md`, `PROGRESS.md`, `ROADMAP.md`, `DECISIONS.md`, `BUGS.md`, `BENCHMARKS.md`, `SOURCES.md`, `LICENSES.md`).
- [x] Root Rust workspace (`Cargo.toml`) with 13 crates (`bbe-core`, `bbe-ecs`, `bbe-bb`, `bbe-bb-bench`, `bbe-renderer`, `bbe-physics`, `bbe-audio`, `bbe-assets`, `bbe-anim`, `bbe-input`, `bbe-engine`, `bbe-editor-ui`, `bbe-android`).
- [x] Android Gradle project (`android/`) with AGP `9.5.3`, Gradle `9.9.4`, Kotlin `2.5.0`, `minSdk 30`, `targetSdk 37`, 16 KB ELF alignment, and Vulkan 1.1+ `uses-feature`.
- [x] GitHub Actions CI (`.github/workflows/ci.yml`) running `AGENT_RULES.md` safety checks, `Cargo.lock`/`LICENSES.md` audit, strict lib Clippy, Lavapipe `cargo test --workspace --locked --all-targets`, SHA-256 verified Android cmdline-tools, `cargo-ndk` 16 KB `llvm-readelf`/`zipalign` checks, and Android lint/unit-test/APK builds.

## M1: `.bb` Scripting Language, Lua 5.4 Benchmarks, ECS & Job System
- [x] `bbe-core`: `glam` math, generational handles, frame bump/arena allocators, `bbe-jobs` thread pool (`crossbeam-deque`).
- [x] `bbe-ecs`: Hybrid Archetype SoA + Sparse-Set ECS, generational entity IDs, change-detection ticks, zero-alloc frame loop, deterministic stages.
- [x] `bbe-bb`: Lexer (byte spans), Pratt/RD parser, static type checker, `ariadne` diagnostics, formatter, 32-bit register bytecode compiler, NaN-boxed `Value(u64)` + dual-bank `[f32; 4]` SIMD VM, incremental tri-color GC, verified atomic `try_hot_reload`, `LANGUAGE.md`.
- [x] `bbe-bb-bench`: `criterion` benchmarks comparing `.bb` VM vs `mlua` (vendored Lua 5.4) across `vec3_10k`, `fib_24`, `sum_10k`, and `ecs_transform_10k`.

## M2: Android Surface, JNI Bridge & Vulkan 1.1+ Backend
- [x] `bbe-android`: `jni 0.22.5` bridge, `ANativeWindow`, `SurfaceView` on dedicated `HandlerThread("bbe-render")`, lock-free surface teardown, `onTrimMemory`, crash forensics.
- [x] `bbe-renderer` core: `ash` Vulkan 1.1+ with audited `VkSubAllocator`, `VkRenderPass` subpasses, `VkPipelineCache`, non-blocking `deferred_gpu_retires`, and `naga` WGSL-to-SPIR-V shader pipeline.

## M3: Realistic PBR, IBL, Single-Pass CSM, PostFX & Hardware Benchmarks
- [x] Cook-Torrance GGX PBR + multiscattering energy conservation + UV-derived Schüler/Kotajarvi cotangent frame + Lagarde specular occlusion + split-sum IBL (`R16G16_SFLOAT` DFG LUT, runtime octahedral reflection probes, Chebyshev L1 SH GI probe volume).
- [x] Unified true Reverse-Z 4-cascade CSM + volumetric fog marching + Hillaire 2020 Rayleigh-Mie multi-scattering sky LUT + GPU 256-bin log2-luminance histogram auto-exposure + AgX/ACES tonemapping + Custom PostFX shaders.
- [ ] Physical Android device hardware benchmarks (burst & sustained P50/P95/P99 frame times on Mali-G52 / Adreno) recorded in `BENCHMARKS.md` (`UNVERIFIED(no physical device)`).

## M4: Physics, AAudio, `.bbpak` Assets, Skeletal Animation & Input
- [x] `bbe-assets`: glTF/GLB/FBX (`ufbx` with vertex deduplication)/OBJ/STL/PLY import, bounded PNG/texture decoding, 16 KB-aligned `.bbpak` packaging.
- [x] `bbe-anim`: SoA skeletal hierarchy, STEP/LINEAR/CUBICSPLINE, retargeting, foot-grounding IK, `mat3x4` GPU skinning SSBO.
- [x] `bbe-physics`: `rapier3d 0.36.1` with SI densities, oriented slab hulls, breakable joints, character controller, buoyancy/wind volumes, navmesh/crowd.
- [x] `bbe-audio`: Direct `libaaudio.so` dynamic FFI backend (`AAUDIO_FORMAT_PCM_FLOAT`), `AudioRuntime` stereo/multichannel mixer, WAV + OGG Vorbis decoding, disconnect recovery, Android `AudioFocus`.
- [x] `bbe-input`: Multi-touch, keyboard/mouse/stylus input handling.

## M5: Pure-Rust `egui` Editor, Hot Reload, Modularization & Device Hardening
- [x] Landscape pure-Rust `egui` editor (`bbe-editor-ui`) rendered over Vulkan `SurfaceView` with Scene Hierarchy, Inspector, Asset Browser, Shader Studio, `.bb` Code Editor, and Profiler HUD.
- [x] Live atomic `.bb` hot reload + 16 KB aligned `.bbpak` & signed release APK CI pipeline.
- [ ] Post-Wave-4 architectural follow-ups: split the 6 monolithic god files per `DECISIONS.md` ADR-007, SAF `DocumentFile` storage migration (`SC-06`), Rust `!Send` Vulkan channel confinement (`SC-05`), and full on-device Android verification (`BBE-E08`/`E10`).
