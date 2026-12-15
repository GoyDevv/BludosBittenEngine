<div align="center">

# BludosBittenEngine (BBE)

**A mobile-first 3D game engine and on-device editor written in pure Rust for Android.**

[![Platform](https://img.shields.io/badge/Android-11%20to%2017%20(API%2030–37)-3DDC84?style=flat-square&logo=android&logoColor=white)](https://developer.android.com)
[![Core](https://img.shields.io/badge/Core-Pure%20Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Renderer](https://img.shields.io/badge/Renderer-Vulkan%201.1%2B%20%7C%20GLES%203.0-AC162C?style=flat-square&logo=vulkan&logoColor=white)](https://www.vulkan.org)
[![Page Size](https://img.shields.io/badge/16%20KB%20ELF-Aligned-1E88E5?style=flat-square)](https://developer.android.com/guide/practices/page-sizes)
[![License](https://img.shields.io/badge/License-Proprietary%20(All%20Rights%20Reserved)-B71C1C?style=flat-square)](LICENSE)

</div>

---

BludosBittenEngine (`com.bludosdev.bbe`) combines a custom pure-Rust Vulkan PBR renderer, a Godot-inspired scene hierarchy, an original beginner-friendly bytecode scripting language (**BludosBitten `.bb`**), and a Material 3 landscape editor designed to run smoothly on everyday Android GPUs—from entry-level Mali-G52 devices up to flagship tablets.

## Highlights

- **Pure-Rust PBR & Dynamic Sky** — Vulkan 1.1+ primary renderer with automatic GLES 3.0 fallback, Cook-Torrance GGX shading, L2 Spherical Harmonics global illumination, 64×32 Rayleigh-Mie sky LUT, AgX tonemapping, and real-time shadows.
- **Scene-Driven Lighting & Gizmos** — `Environment`, `SunLight`, `PointLight`, `SpotLight`, `Camera`, `AudioSource`, `TriggerZone`, and 5 procedural PBR mesh types live directly in the scene tree, with live 0–24h sun/moon cycles, 3D Translate/Rotate/Scale gizmos, ray-picked tap selection, and multi-touch orbit/pan/zoom.
- **BludosBitten (`.bb`) Scripting** — Original, readable language easier to learn than Luau (`on once`, `on repeat`, `act`, `bite`, `lock`, `give`, `elif`, `repeat N times`, clear `{ }` blocks—no `local`, no `then`/`do`, no `mut`, no mandatory types) running on a NaN-boxed bytecode VM with zero JIT/W^X issues and verified 1.57×–2.30× speedups over Lua 5.4 in host benchmarks.
- **On-Device Playtest & 16 KB `.bbpak` Export** — Run `.bb` scripts and Rapier3D physics live on the active scene with automatic transform restore on Stop, and package projects into 16 KB page-aligned, FNV-1a verified `.bbpak` bundles.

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
```

See [`LANGUAGE.md`](LANGUAGE.md) for the full language specification and [`BENCHMARKS.md`](BENCHMARKS.md) for measured `.bb` vs. Lua 5.4 Criterion numbers.

## Workspace Layout

| Layer | Crates / Modules | Responsibility |
| :--- | :--- | :--- |
| **Core & ECS** | `bbe-core`, `bbe-ecs` | Frame arenas, job system, cache-friendly SoA archetype ECS |
| **Scripting** | `bbe-bb`, `bbe-bb-bench` | Lexer, parser, typechecker, bytecode compiler, VM, benchmarks |
| **Rendering** | `bbe-renderer` | Vulkan 1.1+ PBR/GI/SkyLUT/CSM/Gizmos (`ash` + `naga`) & GLES 3.0 fallback |
| **Runtime** | `bbe-engine`, `bbe-physics`, `bbe-audio`, `bbe-anim`, `bbe-input`, `bbe-assets` | Scene tree, gizmo math, playtest, `.bbpak` exporter, Rapier3D, lock-free audio, skeletal animation |
| **Android Editor** | `bbe-android`, `android/` | Native JNI bridge + Jetpack Compose Material 3 landscape editor |

## Building from Source

### Prerequisites
- Rust stable + `cargo-ndk 4.1.2` (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`)
- JDK 17, Gradle 9.9.4, Android SDK `platforms;android-37.2`, Build-Tools `36.0.0`, NDK `28.2.13676358`

### Host Tests
```bash
cargo test --workspace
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
- [`LICENSES.md`](LICENSES.md) — Third-party open-source attributions

## License

Copyright © 2026 **GoyDevv**. All Rights Reserved.

BludosBittenEngine is proprietary software governed by [`LICENSE`](LICENSE). Forking, creating derivative versions, unauthorized redistribution, or gating downloads behind ad-links or paywalls is strictly prohibited. Third-party open-source dependencies are attributed in [`LICENSES.md`](LICENSES.md).
