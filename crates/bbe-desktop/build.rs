fn main() {
    println!("cargo:rerun-if-changed=windows/bbe.manifest");
    println!("cargo:rerun-if-changed=windows/bbe.ico");

    // Build scripts compile for the host. winresource is only a dependency when
    // the target is Windows, and rust-host builds this crate for Linux.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").ok().as_deref() == Some("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_manifest_file("windows/bbe.manifest");
        if std::path::Path::new("windows/bbe.ico").is_file() {
            res.set_icon("windows/bbe.ico");
        }
        res.set("ProductName", "BludosBittenEngine");
        res.set("FileDescription", "BludosBittenEngine Desktop");
        res.set("CompanyName", "GoyDevv");
        if let Err(err) = res.compile() {
            println!("cargo:warning=failed to embed Windows resources: {err}");
        }
    }

    // StudioHost / LiveSceneParams are large; raise the Windows stack for desktop bins.
    if std::env::var("CARGO_CFG_TARGET_OS").ok().as_deref() == Some("windows") {
        match std::env::var("CARGO_CFG_TARGET_ENV").ok().as_deref() {
            Some("gnu") => println!("cargo:rustc-link-arg-bins=-Wl,--stack,16777216"),
            _ => println!("cargo:rustc-link-arg-bins=/STACK:16777216"),
        }
    }
}
