fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match bbe_engine::game_export::run_cli_export(&args) {
        Ok(Some(result)) => {
            println!("{}", result.message);
            return;
        }
        Ok(None) => {}
        Err(err) => {
            if let Some(urls) = err.strip_prefix("DRYRUN\n") {
                println!("{urls}");
                return;
            }
            eprintln!("bbe-studio: {err}");
            eprintln!("{}", bbe_engine::game_export::cli_help());
            std::process::exit(1);
        }
    }
    let opts = bbe_desktop::parse_launch_options("BludosBittenEngine Studio");
    if let Err(err) = bbe_desktop::run_desktop(opts) {
        eprintln!("bbe-studio: {err}");
        std::process::exit(1);
    }
}
