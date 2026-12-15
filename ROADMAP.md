# BludosBittenEngine (BBE) Roadmap

## M0: Repository, Living Docs, CI & Workspace Skeleton
- [ ] Private GitHub repo `GoyDevv/BludosBittenEngine` verified private and synced.
- [ ] Living docs initialized (`AGENT_RULES.md`, `PROGRESS.md`, `ROADMAP.md`, `DECISIONS.md`, `BUGS.md`, `BENCHMARKS.md`, `SOURCES.md`, `LICENSES.md`).
- [ ] Root Rust workspace (`Cargo.toml`) with all 12 crates (`bbe-core`, `bbe-ecs`, `bbe-bb`, `bbe-bb-bench`, `bbe-renderer`, `bbe-physics`, `bbe-audio`, `bbe-assets`, `bbe-anim`, `bbe-input`, `bbe-engine`, `bbe-android`).
- [ ] Android Gradle project (`android/`) with AGP `9.5.3`, Gradle `9.9.4`, Kotlin `2.5.0`, Compose BOM `2026.12.00`, `material3:1.5.0`, `minSdk 30`, `targetSdk 37`, 16 KB ELF alignment.
- [ ] GitHub Actions CI (`.github/workflows/ci.yml`) running `cargo test --workspace`, license audit, `cargo-ndk` build, 16 KB `readelf`/`zipalign` check, and `assembleDebug`.

## M1: `.bb` Scripting Language, Lua 5.4 Benchmarks, ECS & Job System
- [ ] `bbe-core`: `glam` math, generational handles, frame bump/arena allocators, `bbe-jobs` big.LITTLE thread pool (`crossbeam-deque`).
- [ ] `bbe-ecs`: Hybrid Archetype SoA + Sparse-Set ECS, generational entity IDs, change-detection ticks, zero-alloc frame loop, deterministic stages.
- [ ] `bbe-bb`: Lexer (byte spans), Pratt/RD parser, static type checker, `ariadne` diagnostics, formatter, 32-bit register bytecode compiler, NaN-boxed `Value(u64)` + dual-bank `[f32; 4]` SIMD VM, incremental tri-color GC, atomic hot reload, `LANGUAGE.md`.
- [ ] `bbe-bb-bench`: `criterion` benchmarks comparing `.bb` VM vs `mlua` (vendored Lua 5.4) across `fib(35)`, `nbody`, `binary_trees`, `spectral_norm`, and `ecs_transform_10k`.

## M2: Android Surface, JNI Bridge & Dual Vulkan/GLES Backend
- [ ] `bbe-android`: `jni 0.22.5` bridge, `ANativeWindow`, `AAssetManager`, `AChoreographer`, lock-free teardown (no main-thread deadlock), `onTrimMemory`.
- [ ] `bbe-renderer` core: `ash` Vulkan 1.1+ with `gpu-allocator`, `VkRenderPass` subpasses, `LAZILY_ALLOCATED` depth/transient, `DeviceQuirks` (Mali-G52 & Adreno 6xx mitigations), `VkPipelineCache` disk persistence, `glow` + `khronos-egl` GLES 3.0/3.2 fallback, offline `naga` shader pipeline.
- [ ] First working triangle & indexed 3D mesh on both Vulkan and forced-GLES paths.

## M3: Realistic PBR, IBL, Single-Pass CSM, TAA & Filament v1.81.2 Benchmark
- [ ] Split position-only vertex stream + packed attributes.
- [ ] Cook-Torrance GGX PBR + multiscattering energy compensation + split-sum IBL (DFG LUT, prefiltered cubemap, SH irradiance).
- [ ] Single-pass atlas CSM (Reverse-Z) + mobile TAA/FXAA + ACES/AgX tone mapping + scalable device tiers.
- [ ] Side-by-side Google Filament `v1.81.2` benchmark activity (matched Vulkan-vs-Vulkan and GLES-vs-GLES, thermal cooldown protocol) with results in `BENCHMARKS.md`.

## M4: Physics, AAudio, `.bbpak` Assets, Skeletal Animation & Input
- [ ] `bbe-assets`: Offline glTF/GLB cooker (`gltf`, `meshopt`, `bevy_mikktspace`, `ktx2`/ASTC), 16 KB-aligned `.bbpak` with `rkyv` + `memmap2` zero-copy loading.
- [ ] `bbe-anim`: SoA skeletal hierarchy, STEP/LINEAR/CUBICSPLINE, blend trees, `mat3x4` GPU skinning SSBO, morph targets.
- [ ] `bbe-physics`: `rapier3d 0.36.1` with P-core thread pool + `.bb` callbacks.
- [ ] `bbe-audio`: Direct `libaaudio.so` (`ndk::audio`), `rtrb` SPSC ring buffer, `hound` WAV + `lewton` OGG Vorbis, 3D spatial panning, disconnect recovery.
- [ ] `bbe-input`: Multi-touch, Paddleboat gamepad, keyboard/mouse capture, NDK sensors.

## M5: Compose M3 Expressive Editor, Hot Reload & APK/AAB Export
- [ ] Landscape Material 3 Expressive editor (`AndroidExternalSurface`, `FloatingToolbar`, `ButtonGroup`, `SplitButton`, `LoadingIndicator`, adaptive `WindowSizeClass`).
- [ ] Scene Hierarchy, Inspector, Asset Browser, `.bb` Code Editor (`BasicTextField` + Rust lexer highlighting + `ariadne` diagnostics), 2–4 Hz Profiler HUD.
- [ ] Live atomic `.bb` hot reload + standalone signed APK/AAB export pipeline (16 KB aligned).
