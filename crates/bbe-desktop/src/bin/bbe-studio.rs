fn main() {
    let opts = bbe_desktop::parse_launch_options("BludosBittenEngine Studio");
    if let Err(err) = bbe_desktop::run_desktop(opts) {
        eprintln!("bbe-studio: {err}");
        std::process::exit(1);
    }
}
