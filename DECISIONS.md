# BludosBittenEngine (BBE) Architecture Decisions & Mitigations

## ADR-001: Primary Renderer (`ash` Vulkan 1.1+) + GLES 3.0/3.2 Fallback (`glow` + `khronos-egl`)
- **Decision**: Use `ash` + `gpu-allocator` directly instead of `wgpu` or `vulkano`, paired with `glow` + `khronos-egl` for GLES fallback and offline `naga` shader compilation.
- **Reason**: Mobile TBDR performance requires explicit control over `VkRenderPass` subpasses, `LAZILY_ALLOCATED` transient attachments, `preTransform` rotation, `VkPipelineCache`, and vendor-specific `DeviceQuirks` without abstraction overhead.

## ADR-002: Mali-G52 (Helio G85) & Adreno 6xx Driver Mitigations
- **Mali-G52 MSAA + Subpass Post-Process Hang**: Ban chaining MSAA with multi-subpass post-processing on Bifrost (`0x58 DATA_INVALID_FAULT`). Default low/mid tiers to `1x` MSAA + FXAA/TAA in a separate pass.
- **Bifrost 180 MB Binning Cap**: Enforce indexed draws, `meshopt` vertex cache optimization, tight 16-byte vertex packing, and CPU frustum culling.
- **Pipeline Stutter**: `VK_EXT_graphics_pipeline_library` is flagship-only; serialize `VkPipelineCache` keyed by `(vendorID, deviceID, driverVersion, pipelineCacheUUID, shaderHash)` and pre-warm core PSOs on background threads.
- **Adreno 6xx**: Disable `VK_EXT_extended_dynamic_state` on Adreno 6xx and prohibit monolithic ubershaders (use small specialized SPIR-V permutations).
- **Depth & HDR Precision**: Use Reverse-Z (`near = 1.0`, `far = 0.0`, `GREATER_OR_EQUAL`), probing `D32_SFLOAT` -> `D24_UNORM_S8_UINT` -> `D16_UNORM`. Apply blue-noise dithering when `R11G11B10F` is used on bandwidth-constrained tiers.

## ADR-003: Filament v1.81.2 Fair Benchmark Protocol
- **Matched Backends**: Compare BBE Vulkan vs Filament `Backend.VULKAN`, and BBE GLES vs Filament `Backend.OPENGL`.
- **Parity**: Identical glTF geometry, ASTC texture resolution, IBL cubemap, shadow map resolution, and ACES/AgX tone mapping.
- **Thermal Control**: Mandatory cooldown between runs, A-B-B-A ordering, locked brightness, airplane mode, and reporting both burst (0–30s) and sustained (120–180s) P50/P95/P99 frame times.

## ADR-004: Android 11–17 Compliance, 16 KB Pages & Compose Lifecycle
- **16 KB Page Alignment**: `android:extractNativeLibs="false"`, `-Wl,-z,max-page-size=16384`, and CI verification via `readelf -l` (`0x4000`) and `zipalign -c -P 16 -v 4`.
- **Safer Native DCL (API 37)**: Bundle native `.so` in read-only APK `jniLibs` via `System.loadLibrary`; any dynamically loaded `.so` must be `chmod 0444`.
- **Android 17 Orientation Exemption**: Exported games set `android:appCategory="game"` for landscape lock; the BBE Editor uses Material 3 Adaptive `WindowSizeClass` so it functions cleanly if resized on API 37+ tablets.
- **Deadlock-Free `AndroidExternalSurface` Teardown**: Prohibit synchronous JNI calls from the Rust render thread to the Android main thread. Teardown uses lock-free commands so `onDestroyed` never deadlocks.

## ADR-005: `.bb` Scripting Language Execution Model
- **Register Bytecode VM**: Pure-Rust 32-bit register bytecode VM (W^X/SELinux compliant on Android 10–17; no runtime JIT/`execmem`).
- **Dual-Bank Registers + NaN-Boxing**: Scalar bank uses 64-bit NaN-boxed `Value(u64)` (`f64`, `i32`, `bool`, `nil`, `Entity`, `ObjHandle`); SIMD math bank uses `[f32; 4]` for zero-allocation `Vec2`/`Vec3`/`Vec4`/`Quat` operations. Value-type SIMD structs stay unboxed in ECS SoA columns; managed objects live in generational arenas with `gc.write_barrier(parent, child)` on every mutation.

## ADR-006: Zero-Comment Safety Invariants
- All `.rs` and `.kt` files contain zero comments. Every `unsafe` block is wrapped in a typed boundary with explicit `assert!`/`debug_assert!` precondition checks and documented here.
