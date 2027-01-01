fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--export-sample") {
        let out = args
            .get(2)
            .cloned()
            .unwrap_or_else(|| "examples/physics_demo.bbpak".to_string());
        if let Err(err) = export_sample(&out) {
            eprintln!("bbe-game: {err}");
            std::process::exit(1);
        }
        println!("wrote {out}");
        return;
    }
    let mut opts = bbe_desktop::parse_launch_options("BludosBittenEngine Player");
    if opts.play_pak.is_none() {
        opts.play_pak = bbe_desktop::locate_bbpak();
    }
    let Some(pak) = opts.play_pak.clone() else {
        eprintln!(
            "bbe-game: could not find game.bbpak (place game.bbpak next to this executable or pass its path as an argument)."
        );
        std::process::exit(2);
    };
    let bytes = match std::fs::read(&pak) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("bbe-game: failed to read {}: {err}", pak.display());
            std::process::exit(3);
        }
    };
    if let Err(err) = bbe_assets::BbpakArchive::from_bytes(&bytes) {
        eprintln!("bbe-game: invalid .bbpak archive {}: {err}", pak.display());
        std::process::exit(4);
    }
    opts.start_playtest = true;
    opts.title = "BludosBittenEngine Player".to_string();
    if let Err(err) = bbe_desktop::run_desktop(opts) {
        eprintln!("bbe-game: {err}");
        std::process::exit(1);
    }
}

fn export_sample(out: &str) -> Result<(), String> {
    let scene = bbe_editor_ui::SceneDocument::from_template("Main", "3d_physics");
    let json = scene
        .to_json_pretty()
        .map_err(|err| format!("failed to serialize physics template: {err}"))?;
    let cfg = bbe_engine::ExportConfig {
        app_name: "PhysicsDemo".to_owned(),
        package_id: "com.bludosdev.physicsdemo".to_owned(),
        version_name: "0.1.0".to_owned(),
        target_abis: vec!["x86_64".to_owned()],
    };
    let (pak, _) = bbe_engine::export_project_bbpak(&cfg, &json, &scene.main_script)
        .map_err(|err| format!("failed to export sample pak: {err}"))?;
    if let Some(parent) = std::path::Path::new(out).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    std::fs::write(out, pak).map_err(|err| format!("failed to write {out}: {err}"))?;
    Ok(())
}
