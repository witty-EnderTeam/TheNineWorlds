
use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    let target = env::var("TARGET").unwrap();

    if target.contains("windows") {
        let manifest_dir = PathBuf::from(
            env::var("CARGO_MANIFEST_DIR").unwrap()
        );

        let icon = manifest_dir.join("../../assets/icon.ico");

        if !icon.exists() {
            panic!("Icon not found: {}", icon.display());
        }

        let mut res = winres::WindowsResource::new();

        res.set_toolkit_path("/usr/bin");
        res.set_icon(icon.to_str().unwrap());

        res.compile()
            .expect("Failed to compile Windows resources");
    }
}
