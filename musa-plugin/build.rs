fn main() {
    println!("cargo:rerun-if-changed=icono.ico");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows");
    if windows && std::env::var_os("CARGO_FEATURE_STANDALONE").is_some() {
        winresource::WindowsResource::new()
            .set_icon("icono.ico")
            .set("ProductName", "Harmony Musa")
            .set("FileDescription", "Harmony Musa")
            .compile_for("musa")
            .expect("no se pudo incrustar el ícono");
    }
}
