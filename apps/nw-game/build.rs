
use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    let target = env::var("TARGET").expect("TARGET not set");

    if !target.contains("windows") {
        return;
    }

    let host = env::var("HOST").expect("HOST not set");

    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set")
    );

    let icon = manifest_dir.join("../../assets/icon.ico");

    if !icon.is_file() {
        panic!("Icon not found: {}", icon.display());
    }

    let mut res = winres::WindowsResource::new();

    // Linux host: use MinGW tools provided through PATH.
    // Windows host: let winres discover the Windows SDK.
    if host.contains("linux") {
        // Do not set toolkit_path here.
        // winres will find windres and ar through PATH.
    }

    res.set_icon(icon.to_str().expect("Invalid icon path"));

    res.compile()
        .expect("Failed to compile Windows resources");
}
