#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/dist/templates}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
mkdir -p "$OUT"

echo "Building Linux export template"
cargo build --release -p bbe-desktop --bin bbe-game --manifest-path "$ROOT/Cargo.toml"
cp "$ROOT/target/release/bbe-game" "$OUT/bbe-linux-template"
chmod +x "$OUT/bbe-linux-template"

if [[ "${BBE_SKIP_WINDOWS_TEMPLATE:-0}" != "1" ]]; then
  echo "Building Windows export template"
  if [[ "${BBE_WINDOWS_TEMPLATE_NATIVE:-0}" == "1" ]]; then
    cargo build --release -p bbe-desktop --bin bbe-game --manifest-path "$ROOT/Cargo.toml"
    cp "$ROOT/target/release/bbe-game.exe" "$OUT/bbe-windows-template.exe"
  else
    rustup target add x86_64-pc-windows-gnu >/dev/null
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-x86_64-w64-mingw32-gcc}"
    cargo build --release -p bbe-desktop --bin bbe-game --target x86_64-pc-windows-gnu --manifest-path "$ROOT/Cargo.toml"
    cp "$ROOT/target/x86_64-pc-windows-gnu/release/bbe-game.exe" "$OUT/bbe-windows-template.exe"
  fi
fi

if [[ "${BBE_SKIP_ANDROID_TEMPLATE:-0}" != "1" ]]; then
  echo "Building Android export templates"
  SDK_ROOT="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
  if [[ -z "$SDK_ROOT" ]]; then
    echo "ANDROID_HOME is required to build Android templates" >&2
    exit 1
  fi
  export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$SDK_ROOT/ndk/28.2.13676358}"
  cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 30 \
    -o "$ROOT/android/app/src/main/jniLibs" build --release -p bbe-android --manifest-path "$ROOT/Cargo.toml"
  (
    cd "$ROOT/android"
    gradle assemblePlayerDebug --no-daemon
    cp app/build/outputs/apk/player/debug/app-player-debug.apk "$OUT/bbe-android-template.apk"
    for ABI in arm64-v8a armeabi-v7a x86_64; do
      gradle assemblePlayerDebug --no-daemon -PbbeAbi="$ABI"
      cp app/build/outputs/apk/player/debug/app-player-debug.apk "$OUT/bbe-android-template-${ABI}.apk"
    done
  )
fi

python3 - "$OUT" "$VERSION" <<'PY'
import json, os, sys
out, version = sys.argv[1], sys.argv[2]
templates = sorted(
    name for name in os.listdir(out)
    if name.startswith("bbe-") and name != "bbe-templates.json"
)
with open(os.path.join(out, "bbe-templates.json"), "w", encoding="utf-8") as fh:
    json.dump({"engine_version": version, "templates": templates}, fh, indent=2)
    fh.write("\n")
PY

echo "Export templates written to $OUT"
ls -la "$OUT"
