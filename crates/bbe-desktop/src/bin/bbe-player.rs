//! Windows export-template alias for `bbe-game`.

fn main() {
    let mut opts = bbe_desktop::parse_launch_options("BludosBittenEngine Player");
    if opts.play_pak.is_none() {
        opts.play_pak = bbe_desktop::locate_bbpak();
    }
    if opts.play_pak.is_none() && opts.demo {
        match bbe_desktop::write_demo_pak() {
            Ok(path) => opts.play_pak = Some(path),
            Err(err) => {
                eprintln!("bbe-player: {err}");
                std::process::exit(5);
            }
        }
    }
    let Some(pak) = opts.play_pak.clone() else {
        eprintln!(
            "bbe-player: could not find game.bbpak (place game.bbpak next to this executable or pass its path as an argument)."
        );
        std::process::exit(2);
    };
    let bytes = match std::fs::read(&pak) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("bbe-player: failed to read {}: {err}", pak.display());
            std::process::exit(3);
        }
    };
    if let Err(err) = bbe_assets::BbpakArchive::from_bytes(&bytes) {
        eprintln!(
            "bbe-player: invalid .bbpak archive {}: {err}",
            pak.display()
        );
        std::process::exit(4);
    }
    opts.start_playtest = true;
    opts.title = "BludosBittenEngine Player".to_string();
    if let Err(err) = bbe_desktop::run_desktop(opts) {
        eprintln!("bbe-player: {err}");
        std::process::exit(1);
    }
}
