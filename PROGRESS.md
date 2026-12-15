# BludosBittenEngine (BBE) Progress Log

## Current Status: M2 Renderer, Android JNI & Local APK Build (`TESTED` Locally)

### Completed (`TESTED`)
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (Local): M0 workspace, living docs, Android M3 Expressive project (`com.bludosdev.bbe`), `.github/workflows/ci.yml`.
- [x] `TESTED` (Local): M1 `bbe-core` (2/2), `bbe-ecs` (3/3, 12.99 µs/10k), `bbe-bb` (3/3), `bbe-bb-bench` (2/2 + Criterion vs Lua 5.4).
- [x] `TESTED` (Local): M2 `bbe-renderer` (`naga` WGSL -> SPIR-V + GLES 3.00 compiler, `DeviceQuirks` for Mali-G52 & Adreno 6xx, `VulkanTriangleRenderer` with Vulkan 1.1+, `VK_KHR_android_surface`, `preTransform`, per-image `render_finished` semaphores, `VkRenderPass`, pipeline, command buffers, fences, `glow` GLES fallback) — 3/3 tests passing, 13/13 workspace tests passing.
- [x] `TESTED` (Local): M2 `bbe-android` (`jni 0.22.5` `EnvUnowned` surface lifecycle exports, dedicated lock-free render thread, `ANativeWindow_fromSurface` / `ANativeWindow_release`, `VulkanTriangleRenderer::new_android`).
- [x] `TESTED` (Local Android Toolchain): Cross-compiled `libbbe_android.so` via `cargo-ndk 4.1.2` + NDK `28.2.13676358` for `arm64-v8a` (2.2 MB), `armeabi-v7a` (1.5 MB), and `x86_64` (2.5 MB). Verified all `LOAD` segments aligned to `0x4000` (16 KB) via `llvm-readelf`.
- [x] `TESTED` (Local Gradle): Built `app-debug.apk` (46 MB) with AGP `9.5.3`, Gradle `9.9.4`, Kotlin `2.5.0`, Android SDK `37.2`, Compose BOM `2026.12.00`, Material 3 `1.5.0`, Filament `1.81.2`. Verified 16 KB APK alignment via `zipalign -c -P 16 -v 4` (`Verification successful`).
- [x] `TESTED` (Local Hygiene): Zero code comments across all `.rs`, `.kt`, and `.kts` files.

### Unverified / Blocked
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52 (APK built locally, not yet installed on hardware).
- `UNVERIFIED`: GitHub push from sandbox is blocked because Rostudio GitHub MCP `ALLOWED_REPOS` excludes `GoyDevv/BludosBittenEngine` and sandbox bash policy blocks raw `ghp_` tokens in shell commands.

### Exact Next Step
1. Start M3: PBR Cook-Torrance GGX + split-sum IBL + 2-cascade CSM + Vulkan `gpu-allocator` mesh/texture buffers + side-by-side Filament `v1.81.2` benchmark Activity (`Sponza` / PBR stress scene).
2. Optimize `.bb` VM (`ForStepI` fused loop superinstruction + fast register dispatch) to beat Lua 5.4 on scalar loops as well as `vec3`.
3. Add GLES 3.0 EGL fallback path to `bbe-android` render thread for devices without Vulkan 1.1.
