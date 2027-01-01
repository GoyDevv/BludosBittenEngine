# Backrooms Level 0

First-person liminal maze built as a BludosBittenEngine project: `.bbscene` + `.bb` scripts, packed to `.bbpak`.

Lighting is live voxel GI. Flickering fluorescent panels drive the bounce, and some fixtures fade out and come back. The same package is meant for the Linux desktop player, the Windows desktop player when that runtime is built, and Android.

## Build and run on Linux

```bash
cargo build --release -p bbe-desktop --bins
cargo build --release -p bbe-engine --bin bbe-pack
python3 examples/backrooms/tools/prepare_assets.py
python3 examples/backrooms/tools/generate_scene.py
./target/release/bbe-pack examples/backrooms examples/backrooms/backrooms.bbpak
./target/release/bbe-game examples/backrooms/backrooms.bbpak --width 1280 --height 720
```

Headless capture:

```bash
xvfb-run -a -s "-screen 0 1280x720x24" ./target/release/bbe-game examples/backrooms/backrooms.bbpak --width 1280 --height 720
```

## Controls

- **WASD** / left stick / on-screen joystick: walk
- **Mouse** / right stick / right-side look pad: look
- **Shift**, **F**, gamepad **West**, or **SPRINT**: sprint
- **E**, **Space**, gamepad **South**, or **USE**: open the exit door when close
- **Esc**: release the cursor / quit

Android uses the same `.bbpak`: left virtual joystick, right-side look drag, SPRINT and USE buttons. `cargo check -p bbe-android --target aarch64-linux-android` covers the Android runtime. Assemble the APK with the repository Android export flow.

Find the metal exit door in the far corner of the maze. A dark wanderer patrols the halls.
