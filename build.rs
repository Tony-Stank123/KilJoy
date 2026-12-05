fn main() {
    println!("cargo:rerun-if-changed=assets/kiljoy.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // Always run elevated: the HP BIOS interface only accepts calls from administrators.
    // Applied to the app binary only, so `cargo test` still runs unelevated.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='requireAdministrator'");
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/kiljoy.ico")
        .set("ProductName", "KilJoy")
        .set("FileDescription", "KilJoy - HP Victus Control Center");
    if let Err(e) = res.compile() {
        // Without a resource compiler the app still works, just without an icon.
        println!("cargo:warning=could not embed icon: {e}");
    }
}
