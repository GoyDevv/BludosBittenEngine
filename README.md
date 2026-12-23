[![Sponsor GoyDevv](https://img.shields.io/badge/Sponsor-GoyDevv-%23EA4AAA?style=for-the-badge&logo=githubsponsors&logoColor=white)](https://github.com/sponsors/GoyDevv)

<div align="center">

# BludosBittenEngine (BBE)

**A mobile-first 3D/2D/UI game engine and on-device editor written in pure Rust for Android.**

[![Platform](https://img.shields.io/badge/Android-11%20to%2017%20(API%2030–37)-3DDC84?style=flat-square&logo=android&logoColor=white)](https://developer.android.com)
[![Core](https://img.shields.io/badge/Core-Pure%20Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Renderer](https://img.shields.io/badge/Renderer-Vulkan%201.1%2B-AC162C?style=flat-square&logo=vulkan&logoColor=white)](https://www.vulkan.org)
[![Page Size](https://img.shields.io/badge/16%20KB%20ELF-Aligned-1E88E5?style=flat-square)](https://developer.android.com/guide/practices/page-sizes)
[![License](https://img.shields.io/badge/License-Source--Available%20(GoyDevv)-B71C1C?style=flat-square)](LICENSE)

</div>

---

BludosBittenEngine (`com.bludosdev.bbe`) combines a custom pure-Rust Vulkan 1.1+ PBR renderer, `3D | 2D | UI` workspace modes, a Godot-inspired scene hierarchy, an original beginner-friendly bytecode scripting language (**BludosBitten `.bb`**), and a pure-Rust `egui` landscape editor rendered directly on an Android Vulkan `SurfaceView`.

## Highlights

- **Pure-Rust Vulkan 1.1+ PBR & Dynamic Sky** — Custom `ash` + `naga` Vulkan 1.1+ renderer with audited slab sub-allocation, unified Reverse-Z 4-cascade CSM, Cook-Torrance GGX shading with multiscattering energy conservation, UV-derived cotangent frames, runtime octahedral reflection probes, Chebyshev L1 Spherical Harmonics GI probe volumes, Rayleigh-Mie multi-scattering sky LUT, GPU histogram auto-exposure, AgX/ACES tonemapping, and Custom PostFX shaders.
- **Unified `3D | 2D | UI` Editor** — Pure-Rust `egui` editor (`bbe-editor-ui`) switching seamlessly between 3D PBR scenes (`Environment`, `SunLight`, `PointLight`, `SpotLight`, `Camera`, `AudioSource`, `TriggerZone`, procedural meshes, 3D Translate/Rotate/Scale gizmos), 2D canvas (`Sprite2D`, `Camera2D`, interactive `Tilemap2D` paint/erase brush), and UI HUD layout (`Panel`, `Label`, `Button`, `ProgressBar`, `Joystick`).
- **2D/3D Physics, Real AAudio & `ParticleEmitter` System** — Rapier3D physics, 2D rigid-body simulation with `Tilemap2D` cell collisions, direct `libaaudio.so` low-latency audio mixing (WAV/OGG), and a live `ParticleEmitter` node supporting continuous emission, start/end color gradients, gravity, and script-triggered bursts in both 2D and 3D viewports.
- **BludosBitten (`.bb`) v1.0 Scripting** — Original, readable language (`on once`, `on repeat`, `on trigger`, per-node scripts, `act`, `bite`, `lock`, `give`, `elif`, `repeat N times`, clear `{ }` blocks) with live UI reactivity (`set_ui_value`, `set_ui_progress`), touch/joystick input, 2D/3D physics (`set_velocity`, `apply_impulse`), audio cues, and particle bursts (`emit_particles`) on a NaN-boxed bytecode VM (1.57×–2.30× faster than Lua 5.4 in host benchmarks).
- **Multi-Scene, Undo/Redo, Live Profiler & 16 KB `.bbpak` Export** — Manage multiple scenes per project, full Undo/Redo history, toggleable live FPS sparkline & engine Profiler HUD, on-device Playtest with automatic restore on Stop, and 16 KB page-aligned, FNV-1a verified `.bbpak` export.

## BludosBitten (`.bb`) at a Glance

```bb
# BludosBitten Script
on once {
    set_pos(0, 0.0, 1.0, 0.0)
}

on repeat(dt) {
    bite speed = 45.0
    rotate(0, 0.0, speed * dt, 0.0)
}

on trigger(other) {
    play_sound(1)
    emit_particles(0, 24)
}
```

See [`LANGUAGE.md`](LANGUAGE.md) for the full language specification and [`BENCHMARKS.md`](BENCHMARKS.md) for measured `.bb` vs. Lua 5.4 Criterion numbers.

## Workspace Layout

| Layer | Crates / Modules | Responsibility |
| :--- | :--- | :--- |
| **Core & ECS** | `bbe-core`, `bbe-ecs` | Frame arenas, job system, cache-friendly SoA archetype ECS |
| **Scripting** | `bbe-bb`, `bbe-bb-bench` | Lexer, parser, typechecker, bytecode compiler, VM, benchmarks |
| **Rendering** | `bbe-renderer` | Vulkan 1.1+ PBR/GI/SkyLUT/CSM/PostFX/Gizmos (`ash` + `naga`) |
| **Runtime** | `bbe-engine`, `bbe-physics`, `bbe-audio`, `bbe-anim`, `bbe-input`, `bbe-assets` | Scene tree, gizmo math, 2D/3D playtest, `.bbpak` exporter, Rapier3D, `libaaudio.so` mixer, skeletal animation |
| **Android Editor** | `bbe-editor-ui`, `bbe-android`, `android/` | Pure-Rust `egui` `3D \| 2D \| UI` landscape editor, native JNI bridge, Android Vulkan `SurfaceView` host |

## Building from Source

### Prerequisites
- Rust stable + `cargo-ndk 4.1.2` (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`)
- JDK 17, Gradle 9.9.4, Android SDK `platforms;android-37.2`, Build-Tools `36.0.0`, NDK `28.2.13676358`

### Host Tests
```bash
cargo test --workspace --all-targets
```

### Android Native Libraries & Signed Release APK
```bash
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 30 \
  -o android/app/src/main/jniLibs build --release -p bbe-android

cd android && gradle assembleRelease --no-daemon
```

## Documentation

- [`LANGUAGE.md`](LANGUAGE.md) — BludosBitten (`.bb`) syntax, types, and VM design
- [`ROADMAP.md`](ROADMAP.md) & [`PROGRESS.md`](PROGRESS.md) — Milestone plan and verified build status
- [`BENCHMARKS.md`](BENCHMARKS.md) — Reproducible VM and renderer timings
- [`DECISIONS.md`](DECISIONS.md) — Architecture decisions and driver mitigations
- [`LICENSES.md`](LICENSES.md) — Third-party open-source attributions

## License

Copyright © 2026 **GoyDevv**. All Rights Reserved.

BludosBittenEngine is source-available software governed by [`LICENSE`](LICENSE):
- **Allowed**: Forking to contribute improvements back to the project, privately using/modifying the engine for your own games, and distributing/publishing your compiled games.
- **Not Allowed**: Publishing or redistributing modified or unmodified versions of the engine itself, changing the engine/app name, removing the license or credits, or gating downloads behind ad-links or paywalls.
- **Contributions**: Community pull requests and patches are voluntary contributions licensed perpetually to GoyDevv to help grow BludosBittenEngine (see Section 5 of [`LICENSE`](LICENSE)).

Third-party open-source dependencies are attributed in [`LICENSES.md`](LICENSES.md).
