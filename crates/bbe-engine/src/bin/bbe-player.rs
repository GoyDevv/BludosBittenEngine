//! Standalone desktop/Windows export template runner (`bbe-player`).
//!
//! When a game is exported for Windows from BludosBittenEngine Studio, this
//! executable is copied alongside `game.bbpak` and `bbe_export_meta.json` in
//! `<project_dir>/exports/windows/`. On launch it locates and validates the
//! adjacent `game.bbpak` archive and prints/boots the packaged project.

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bbe_assets::BbpakArchive;

fn locate_bbpak() -> Option<PathBuf> {
    if let Some(arg) = env::args_os().nth(1) {
        let p = PathBuf::from(arg);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("game.bbpak");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    let cwd = Path::new("game.bbpak");
    if cwd.is_file() {
        return Some(cwd.to_path_buf());
    }
    None
}

fn main() -> ExitCode {
    let Some(pak_path) = locate_bbpak() else {
        eprintln!(
            "bbe-player: could not find game.bbpak (place game.bbpak next to this executable or pass its path as an argument)."
        );
        return ExitCode::from(2);
    };

    let bytes = match std::fs::read(&pak_path) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("bbe-player: failed to read {}: {err}", pak_path.display());
            return ExitCode::from(3);
        }
    };

    let archive = match BbpakArchive::from_bytes(&bytes) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("bbe-player: invalid .bbpak archive {}: {err}", pak_path.display());
            return ExitCode::from(4);
        }
    };

    let manifest_info = archive
        .get_asset("manifest.json")
        .and_then(|rec| std::str::from_utf8(rec.data).ok())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .and_then(|v| v.get("app_name").and_then(|n| n.as_str()).map(str::to_owned))
        .unwrap_or_else(|| "BBE Game".to_string());

    println!(
        "BludosBittenEngine Player loaded {} ({} assets, {} bytes)",
        manifest_info,
        archive.len(),
        bytes.len()
    );
    ExitCode::SUCCESS
}
