//! Windows resources for senseide.exe: the app icon, the version block Explorer shows, and
//! the manifest (runs as the invoking user, never asks for admin; per-monitor DPI aware).
fn main() {
    println!("cargo:rerun-if-changed=assets/senseide.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/senseide.ico")
        .set_manifest_file("app.manifest")
        .set("ProductName", "SenseiDE")
        .set("FileDescription", "SenseiDE")
        .set("InternalName", "senseide")
        .set("OriginalFilename", "senseide.exe");
    if let Err(e) = res.compile() {
        // No resource compiler: build without the icon rather than fail.
        println!("cargo:warning=no Windows resources: {e}");
    }
}
