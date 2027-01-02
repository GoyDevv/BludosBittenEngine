[![Sponsor GoyDevv](https://img.shields.io/badge/Sponsor-GoyDevv-%23EA4AAA?style=for-the-badge&logo=githubsponsors&logoColor=white)](https://github.com/sponsors/GoyDevv)

<div align="center">

# BludosBittenEngine (BBE)

**A 3D/2D/UI game engine and editor written in pure Rust for Android, Linux, and desktop hosts.**

[![Platform](https://img.shields.io/badge/Android-11%20to%2017%20(API%2030–37)-3DDC84?style=flat-square&logo=android&logoColor=white)](https://developer.android.com)
[![Core](https://img.shields.io/badge/Core-Pure%20Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Renderer](https://img.shields.io/badge/Renderer-Vulkan%201.1%2B%20%7C%20GLES%203.0-AC162C?style=flat-square&logo=vulkan&logoColor=white)](https://www.vulkan.org)
[![Page Size](https://img.shields.io/badge/16%20KB%20ELF-Aligned-1E88E5?style=flat-square)](https://developer.android.com/guide/practices/page-sizes)
[![License](https://img.shields.io/badge/License-Source--Available%20(GoyDevv)-B71C1C?style=flat-square)](LICENSE)

</div>

---

BludosBittenEngine (`com.bludosdev.bbe`) combines a custom pure-Rust Vulkan PBR renderer, `3D | 2D | UI` workspace modes, a Godot-inspired scene hierarchy, an original beginner-friendly bytecode scripting language (**BludosBitten `.bb`**), and a Material 3 landscape editor designed to run smoothly on everyday Android GPUs—from entry-level Mali-G52 devices up to flagship tablets.

## Highlights

- **Pure-Rust PBR & Dynamic Sky** — Vulkan 1.1+ primary renderer with automatic GLES 3.0 fallback, Cook-Torrance GGX shading, L2 Spherical Harmonics global illumination, 64×32 Rayleigh-Mie sky LUT, AgX tonemapping, and real-time shadows.
- **Unified `3D | 2D | UI` Editor** — Switch seamlessly between 3D PBR scenes (`Environment`, `SunLight`, `PointLight`, `SpotLight`, `Camera`, `AudioSource`, `TriggerZone`, procedural meshes, 3D Translate/Rotate/Scale gizmos), 2D canvas (`Sprite2D`, `Camera2D`, interactive `Tilemap2D` paint/erase brush), and UI HUD layout (`Panel`, `Label`, `Button`, `ProgressBar`, `Joystick`).
- **2D/3D Physics & `ParticleEmitter` System** — Rapier3D physics, 2D rigid-body simulation with `Tilemap2D` cell collisions, and a live 60 FPS `ParticleEmitter` node supporting continuous emission, start/end color gradients, gravity, and script-triggered bursts in both 2D and 3D viewports.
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

See [`LANGUAGE.md`](LANGUAGE.md) for the language specification, [`docs/BB_API.md`](docs/BB_API.md) for the `.bb` runtime API, and [`BENCHMARKS.md`](BENCHMARKS.md) for measured `.bb` vs. Lua 5.4 Criterion numbers.

## Workspace Layout

| Layer | Crates / Modules | Responsibility |
| :--- | :--- | :--- |
| **Core & ECS** | `bbe-core`, `bbe-ecs` | Frame arenas, job system, cache-friendly SoA archetype ECS |
| **Scripting** | `bbe-bb`, `bbe-bb-bench` | Lexer, parser, typechecker, bytecode compiler, VM, benchmarks |
| **Rendering** | `bbe-renderer` | Vulkan 1.1+ PBR/GI/SkyLUT/CSM/Gizmos (`ash` + `naga`) & GLES 3.0 fallback |
| **Runtime** | `bbe-engine`, `bbe-physics`, `bbe-audio`, `bbe-anim`, `bbe-input`, `bbe-assets` | Scene tree, gizmo math, 2D/3D playtest, `.bbpak` exporter, Rapier3D, lock-free audio, skeletal animation |
| **Android Editor** | `bbe-android`, `android/` | Native JNI bridge + Jetpack Compose Material 3 `3D | 2D | UI` landscape editor & live particle overlay |

## Building from Source

### Prerequisites
- Rust 1.90 or newer (`rust-version` in `Cargo.toml`, pinned by `rust-toolchain.toml`) + `cargo-ndk 4.1.2` (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`)
- JDK 17, Gradle 9.9.4, Android SDK `platforms;android-37.2`, Build-Tools `36.0.0`, NDK `28.2.13676358`

### Host Tests
```bash
cargo test --workspace
```

### Linux Desktop
```bash
sudo apt-get update && sudo apt-get install -y \
  libvulkan1 mesa-vulkan-drivers libvulkan-dev \
  libx11-dev libxkbcommon-dev libwayland-dev \
  libasound2-dev libudev-dev pkg-config

cargo build --release -p bbe-desktop --bins
./target/release/bbe-studio
./target/release/bbe-game examples/physics_demo.bbpak
```

Optional flags: `--width`, `--height`, `--frames N`, `--project NAME`, `--fullscreen`. `F11` or `Alt+Enter` toggles borderless fullscreen. If the default audio device cannot open, the player tries the other output devices and stays silent when none work.

`examples/physics_demo.bbpak` is the built-in 3D physics template (ground, falling crate, and bouncing sphere). To regenerate it from that template:

```bash
cargo run --release -p bbe-desktop --bin bbe-game -- --export-sample examples/physics_demo.bbpak
```

### Game Export
Export uses prebuilt player templates. No Rust toolchain is required on the machine that exports a game. CI builds Android, Windows, and Linux templates on every run, bundles them into the editor APK and Linux tarball, and attaches them to GitHub Releases on version tags.

```bash
./target/release/bbe-studio --export android --project path/to/MyGame --out path/to/MyGame.apk
./target/release/bbe-studio --export windows --project path/to/MyGame --out path/to/MyGame-win64.zip
./target/release/bbe-studio --export linux --project path/to/MyGame --out path/to/MyGame-linux-x86_64.tar.gz
```

In the editor, open **Export Game**, pick Android / Windows / Linux, set the output path, and export. Android APKs are signed with the BBE debug key by default. Use signing mode `project` for a unique per-game key, or `keystore` with a user keystore and `BBE_EXPORT_KEYSTORE_PASSWORD`.

Projects, settings, and crash logs live under XDG directories (`~/.local/share/BludosBittenEngine`, `~/.config/BludosBittenEngine`, `~/.cache/BludosBittenEngine`).

### Android Native Libraries & Signed Release APK
```bash
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 30 \
  -o android/app/src/main/jniLibs build --release -p bbe-android

cd android && gradle assembleEditorRelease --no-daemon
```

## Documentation

- [`LANGUAGE.md`](LANGUAGE.md) — BludosBitten (`.bb`) syntax, types, and VM design
- [`docs/BB_API.md`](docs/BB_API.md) — `.bb` runtime API, input, project settings, and host functions
- [`ROADMAP.md`](ROADMAP.md) & [`PROGRESS.md`](PROGRESS.md) — Milestone plan and verified build status
- [`BENCHMARKS.md`](BENCHMARKS.md) — Reproducible VM and renderer timings
- [`LICENSES.md`](LICENSES.md) — Third-party open-source attributions

## License

Copyright © 2026 **GoyDevv**. All Rights Reserved.

BludosBittenEngine is source-available software governed by [`LICENSE`](LICENSE):
- **Allowed**: Forking to contribute improvements back to the project, privately using/modifying the engine for your own games, and distributing/publishing your compiled games.
- **Not Allowed**: Publishing or redistributing modified or unmodified versions of the engine itself, changing the engine/app name, removing the license or credits, or gating downloads behind ad-links or paywalls.
- **Contributions**: Community pull requests and patches are voluntary contributions licensed perpetually to GoyDevv to help grow BludosBittenEngine (see Section 5 of [`LICENSE`](LICENSE)).

Third-party open-source dependencies are attributed in [`LICENSES.md`](LICENSES.md).
