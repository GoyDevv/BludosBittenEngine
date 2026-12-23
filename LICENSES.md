# BludosBittenEngine (BBE) Dependency Licenses

Policy: Strictly permissive licenses only (`MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`, `BSD-3-Clause`, `Zlib`, `ISC`, `Unicode-3.0`, `OFL-1.1`, `Ubuntu-font-1.0`, `Unlicense`, `0BSD`, `CC0-1.0`, `BSL-1.0`). Zero mandatory `GPL`, `AGPL`, `LGPL`, or `MPL` contamination. Verified automatically on every CI run against `cargo metadata --format-version 1` (`Cargo.lock`) and cross-checked against this file.

## Active Direct Rust Crates

| Crate | Version | License | Subsystem | Status |
| :--- | :--- | :--- | :--- | :--- |
| `glam` | `0.32.1` | `MIT OR Apache-2.0` | `bbe-core` / `bbe-editor-ui` | Active |
| `crossbeam-deque` | `0.8.8` | `MIT OR Apache-2.0` | `bbe-core` (`bbe-jobs`) | Active |
| `ariadne` | `0.5.1` | `MIT` | `bbe-bb` diagnostics | Active |
| `criterion` | `0.5.1` | `MIT OR Apache-2.0` | `bbe-bb-bench` (dev/bench) | Active |
| `mlua` (`lua54`, `vendored`) | `0.10.3` | `MIT` | `bbe-bb-bench` | Active |
| `ash` | `0.38.0` | `MIT OR Apache-2.0` | `bbe-renderer` (Vulkan 1.1+) | Active |
| `image` | `0.25` | `MIT OR Apache-2.0` | `bbe-renderer` / `bbe-assets` (PNG/JPEG/WebP) | Active |
| `libc` | `0.2` | `MIT OR Apache-2.0` | `bbe-android` / `bbe-audio` / `bbe-renderer` | Active |
| `libloading` | `0.8` | `ISC` | `bbe-renderer` (Vulkan loader) | Active |
| `naga` | `29.0` | `MIT OR Apache-2.0` | `bbe-renderer` (WGSL -> SPIR-V) | Active |
| `egui` | `0.31.1` | `MIT OR Apache-2.0` | `bbe-editor-ui` / `bbe-renderer` / `bbe-android` | Active |
| `serde` | `1.0` | `MIT OR Apache-2.0` | `bbe-editor-ui` | Active |
| `serde_json` | `1.0` | `MIT OR Apache-2.0` | `bbe-editor-ui` / `bbe-engine` | Active |
| `jni` | `0.22.5` | `MIT OR Apache-2.0` | `bbe-android` | Active |
| `ndk-sys` | `0.6.0` | `MIT OR Apache-2.0` | `bbe-android` (Android NDK) | Active |
| `rapier3d` | `0.36.1` | `Apache-2.0` | `bbe-physics` | Active |
| `rtrb` | `0.3.3` | `MIT OR Apache-2.0` | `bbe-audio` | Active |
| `hound` | `3.5.1` | `Apache-2.0` | `bbe-audio` (WAV) | Active |
| `lewton` | `0.10.2` | `MIT OR Apache-2.0` | `bbe-audio` (OGG Vorbis) | Active |
| `flate2` | `1.1` | `MIT OR Apache-2.0` | `bbe-assets` (DEFLATE/zlib) | Active |
| `gltf` | `1.4.1` | `MIT OR Apache-2.0` | `bbe-assets` (glTF/GLB) | Active |
| `ufbx` | `0.11.8` | `MIT OR Unlicense` | `bbe-assets` (FBX) | Active |

## Transitive License Notes
- `r-efi`: dual/triple-licensed `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; elected under `MIT` / `Apache-2.0`.
- `epaint_default_fonts`: `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0` (bundled `egui` fallback fonts).
- `glam` (`0.33.12`) is pulled transitively by `rapier3d 0.36.1` / `parry3d 0.31.1` / `glamx 0.3.1` / `nalgebra 0.35.0` alongside workspace `glam 0.32.1` (see `DECISIONS.md` ADR-007).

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
- Android platform SDK (`android.app.Activity`, `SurfaceView`, `AudioManager`, `Choreographer`, `PointerCapture` APIs) — zero Jetpack Compose, Material 3, or Filament dependencies are linked in `android/app/build.gradle.kts`.
