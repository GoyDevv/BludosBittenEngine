# BludosBittenEngine (BBE) Dependency Licenses

Policy: Strictly permissive licenses only (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `Zlib`, `ISC`, `Unicode-3.0`, `OFL-1.1`, `Unlicense`, `0BSD`, `CC0-1.0`, `BSL-1.0`). Zero mandatory `GPL`, `AGPL`, `LGPL`, or `MPL` contamination. Verified automatically on every CI run against `cargo metadata --format-version 1` (`Cargo.lock`).

## Rust Crates (Active & Planned)

| Crate | Version | License | Subsystem | Status |
| :--- | :--- | :--- | :--- | :--- |
| `glam` | `0.32.1` | `MIT OR Apache-2.0` | `bbe-core` | Active |
| `crossbeam-deque` | `0.8.8` | `MIT OR Apache-2.0` | `bbe-core` (`bbe-jobs`) | Active |
| `ariadne` | `0.5.1` | `MIT` | `bbe-bb` diagnostics | Active |
| `criterion` | `0.5.1` | `MIT OR Apache-2.0` | `bbe-bb-bench` | Active |
| `mlua` (`lua54`, `vendored`) | `0.10.3` | `MIT` | `bbe-bb-bench` | Active |
| `ash` | `0.38.0` | `MIT OR Apache-2.0` | `bbe-renderer` (Vulkan) | Active |
| `gpu-allocator` | `0.28.0` | `MIT OR Apache-2.0` | `bbe-renderer` (Vulkan) | Active |
| `glow` | `0.18.0` | `MIT OR Apache-2.0 OR Zlib` | `bbe-renderer` (GLES) | Active |
| `image` | `0.25` | `MIT OR Apache-2.0` | `bbe-renderer` (PNG/JPEG/WebP) | Active |
| `khronos-egl` | `6.0.0` | `MIT OR Apache-2.0` | `bbe-renderer` (EGL) | Active |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | `bbe-android` / `bbe-renderer` | Active |
| `libloading` | `0.8.9` | `ISC` | `bbe-renderer` (dynamic loader) | Active |
| `naga` | `29.0.1` | `MIT OR Apache-2.0` | `bbe-renderer` (shaders) | Active |
| `egui` | `0.31.1` | `MIT OR Apache-2.0` | `bbe-editor-ui` / `bbe-renderer` / `bbe-android` | Active |
| `serde` | `1.0` | `MIT OR Apache-2.0` | `bbe-editor-ui` | Active |
| `serde_json` | `1.0` | `MIT OR Apache-2.0` | `bbe-editor-ui` | Active |
| `jni` | `0.22.5` | `MIT OR Apache-2.0` | `bbe-android` | Active |
| `ndk-sys` | `0.6.0` | `MIT OR Apache-2.0` | `bbe-android` (Android NDK) | Active |
| `rapier3d` | `0.36.1` | `Apache-2.0` | `bbe-physics` | Active |
| `rtrb` | `0.3.3` | `MIT OR Apache-2.0` | `bbe-audio` | Active |
| `hound` | `3.5.1` | `Apache-2.0` | `bbe-audio` (WAV) | Active |
| `lewton` | `0.10.2` | `MIT OR Apache-2.0` | `bbe-audio` (OGG) | Active |
| `flate2` | `1.1` | `MIT OR Apache-2.0` | `bbe-assets` (DEFLATE/zlib) | Active |
| `ndk` | `0.9.0` | `MIT OR Apache-2.0` | `bbe-audio` / `bbe-android` | Planned (M4) |
| `gltf` | `1.4.1` | `MIT OR Apache-2.0` | `bbe-assets` (glTF/GLB) | Active |
| `ufbx` | `0.11.8` | `MIT OR Unlicense` | `bbe-assets` (FBX) | Active |
| `meshopt` | `0.4` | `MIT OR Apache-2.0` | `bbe-assets` | Planned (M4) |
| `ktx2` | `0.4` | `Apache-2.0` | `bbe-assets` | Planned (M4) |
| `rkyv` | `0.8` | `MIT` | `bbe-assets` | Planned (M4) |
| `memmap2` | `0.9` | `MIT OR Apache-2.0` | `bbe-assets` | Planned (M4) |

## Transitive License Notes
- `r-efi` (`7.2.0`): dual/triple-licensed `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; elected under `MIT` / `Apache-2.0`.
- `epaint_default_fonts` (`0.31.1`): `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0` (bundled egui fallback fonts).

## Embedded Fonts & Icon Assets

| Asset | File | License | Subsystem | Status |
| :--- | :--- | :--- | :--- | :--- |
| `Plus Jakarta Sans` | `plus_jakarta_sans.ttf` | `OFL-1.1` | `bbe-editor-ui` (UI typography) | Active |
| `Inter` | `inter.ttf` | `OFL-1.1` | `bbe-editor-ui` (UI typography) | Active |
| `Lucide` | `lucide.ttf` | `ISC` | `bbe-editor-ui` (editor icons) | Active |

## Rejected Dependencies
- `symphonia` (`MPL-2.0`) — Rejected (weak copyleft).
- `sora-editor` (`LGPL-2.1-or-later`) — Rejected (copyleft).

## Android / JVM Dependencies
| Artifact | Version | License | Role |
| :--- | :--- | :--- | :--- |
| `androidx.compose:compose-bom` | `2026.12.00` | `Apache-2.0` | Compose UI |
| `androidx.compose.material3:material3` | `1.5.0` | `Apache-2.0` | Material 3 Expressive |
| `com.google.android.filament:filament-android` | `1.81.2` | `Apache-2.0` | Benchmark reference |
