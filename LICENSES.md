# BludosBittenEngine (BBE) Dependency Licenses

Policy: Strictly permissive licenses only (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `Zlib`, `ISC`, `Unicode-3.0`). Zero `GPL`, `AGPL`, or `LGPL` contamination.

## Rust Crates (Planned & Active)

| Crate | Version | License | Subsystem | Status |
| :--- | :--- | :--- | :--- | :--- |
| `glam` | `0.32.1` | `MIT OR Apache-2.0` | `bbe-core` | Active |
| `crossbeam-deque` | `0.8.8` | `MIT OR Apache-2.0` | `bbe-core` (`bbe-jobs`) | Active |
| `ariadne` | `0.5` | `MIT` | `bbe-bb` diagnostics | Active |
| `criterion` | `0.5` | `MIT OR Apache-2.0` | `bbe-bb-bench` | Active |
| `mlua` (`lua54`, `vendored`) | `0.10` | `MIT` | `bbe-bb-bench` | Active |
| `ash` | `0.38.0+1.3.281` | `MIT OR Apache-2.0` | `bbe-renderer` (Vulkan) | Planned (M2) |
| `gpu-allocator` | `0.28.0` | `MIT OR Apache-2.0` | `bbe-renderer` (Vulkan) | Planned (M2) |
| `glow` | `0.18.0` | `MIT OR Apache-2.0 OR Zlib` | `bbe-renderer` (GLES) | Planned (M2) |
| `khronos-egl` | `6.0.0` | `MIT OR Apache-2.0` | `bbe-renderer` (EGL) | Planned (M2) |
| `naga` | `31.x` | `MIT OR Apache-2.0` | `bbe-renderer` (offline shaders) | Planned (M2) |
| `jni` | `0.22.5` | `MIT OR Apache-2.0` | `bbe-android` | Planned (M2) |
| `rapier3d` | `0.36.1` | `Apache-2.0` | `bbe-physics` | Planned (M4) |
| `ndk` | `0.9.0` | `MIT OR Apache-2.0` | `bbe-audio` / `bbe-android` | Planned (M4) |
| `rtrb` | `0.3.3` | `MIT OR Apache-2.0` | `bbe-audio` | Planned (M4) |
| `hound` | `3.5.1` | `Apache-2.0` | `bbe-audio` (WAV) | Planned (M4) |
| `lewton` | `0.10.2` | `MIT OR Apache-2.0` | `bbe-audio` (OGG) | Planned (M4) |
| `gltf` | `1.4` | `MIT OR Apache-2.0` | `bbe-assets` | Planned (M4) |
| `meshopt` | `0.4` | `MIT OR Apache-2.0` | `bbe-assets` | Planned (M4) |
| `ktx2` | `0.4` | `Apache-2.0` | `bbe-assets` | Planned (M4) |
| `rkyv` | `0.8` | `MIT` | `bbe-assets` | Planned (M4) |
| `memmap2` | `0.9` | `MIT OR Apache-2.0` | `bbe-assets` | Planned (M4) |

## Rejected Dependencies
- `symphonia` (`MPL-2.0`) — Rejected (weak copyleft).
- `sora-editor` (`LGPL-2.1-or-later`) — Rejected (copyleft).

## Android / JVM Dependencies
| Artifact | Version | License | Role |
| :--- | :--- | :--- | :--- |
| `androidx.compose:compose-bom` | `2026.12.00` | `Apache-2.0` | Compose UI |
| `androidx.compose.material3:material3` | `1.5.0` | `Apache-2.0` | Material 3 Expressive |
| `com.google.android.filament:filament-android` | `1.81.2` | `Apache-2.0` | Benchmark reference |
