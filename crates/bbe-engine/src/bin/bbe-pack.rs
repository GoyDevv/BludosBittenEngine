use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use bbe_engine::export::{
    infer_asset_kind, ExportConfig, ExtraPakAsset, export_project_bbpak_with_assets,
};

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    let _ = root;
    Ok(())
}

fn rel_path(root: &Path, path: &Path) -> Result<String, String> {
    let rel = path
        .strip_prefix(root)
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    Ok(rel)
}

fn main() {
    let mut args = env::args().skip(1);
    let Some(project) = args.next() else {
        eprintln!("usage: bbe-pack <project_dir> <output.bbpak>");
        std::process::exit(2);
    };
    let Some(output) = args.next() else {
        eprintln!("usage: bbe-pack <project_dir> <output.bbpak>");
        std::process::exit(2);
    };
    let root = PathBuf::from(project);
    let scene_path = root.join("scenes/main.bbscene");
    let script_path = root.join("scripts/main.bb");
    let scene_json = fs::read_to_string(&scene_path).unwrap_or_else(|e| {
        eprintln!("bbe-pack: {e}");
        std::process::exit(3);
    });
    let script = fs::read_to_string(&script_path).unwrap_or_else(|e| {
        eprintln!("bbe-pack: {e}");
        std::process::exit(3);
    });
    let manifest_path = root.join("manifest.json");
    let (app_name, package_id, version_name) = if manifest_path.is_file() {
        let raw = fs::read_to_string(&manifest_path).unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
        (
            v.get("app_name")
                .and_then(|x| x.as_str())
                .unwrap_or("BBE Game")
                .to_string(),
            v.get("package_id")
                .and_then(|x| x.as_str())
                .unwrap_or("com.bbe.game")
                .to_string(),
            v.get("version_name")
                .and_then(|x| x.as_str())
                .unwrap_or("0.1.0")
                .to_string(),
        )
    } else {
        (
            "BBE Game".to_string(),
            "com.bbe.game".to_string(),
            "0.1.0".to_string(),
        )
    };

    let mut files = Vec::new();
    if let Err(err) = collect_files(&root, &root, &mut files) {
        eprintln!("bbe-pack: {err}");
        std::process::exit(3);
    }
    files.sort();
    let mut extras = Vec::new();
    for path in files {
        let rel = match rel_path(&root, &path) {
            Ok(r) => r,
            Err(err) => {
                eprintln!("bbe-pack: {err}");
                std::process::exit(3);
            }
        };
        if rel == "scenes/main.bbscene"
            || rel == "scripts/main.bb"
            || rel == "manifest.json"
            || rel.ends_with(".bbpak")
            || rel.starts_with("tools/")
            || rel == "README.md"
            || rel == "CREDITS.md"
        {
            continue;
        }
        let bytes = fs::read(&path).unwrap_or_else(|e| {
            eprintln!("bbe-pack: {e}");
            std::process::exit(3);
        });
        extras.push(ExtraPakAsset {
            path: rel.clone(),
            kind: infer_asset_kind(&rel),
            bytes,
        });
    }

    let config = ExportConfig {
        app_name,
        package_id,
        version_name,
        target_abis: vec!["x86_64-linux".to_string(), "arm64-v8a".to_string()],
    };
    match export_project_bbpak_with_assets(&config, &scene_json, &script, &extras) {
        Ok((bytes, report)) => {
            if let Err(err) = fs::write(&output, bytes) {
                eprintln!("bbe-pack: {err}");
                std::process::exit(4);
            }
            println!(
                "packed {} assets, {} bytes, 16kb_aligned={}",
                report.asset_count, report.total_bytes, report.page_aligned_16kb
            );
        }
        Err(err) => {
            eprintln!("bbe-pack: {err}");
            std::process::exit(5);
        }
    }
}
