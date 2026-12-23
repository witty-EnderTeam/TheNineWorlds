
use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS")
        .or_else(|_| {
            let target = env::var("TARGET")?;
            Ok::<String, env::VarError>(
                target.split('-').last().unwrap_or("").to_string()
            )
        });

    if target_os.as_deref() == Ok("windows") {
        let manifest_dir = PathBuf::from(
            env::var("CARGO_MANIFEST_DIR").unwrap()
        );

        let icon_path = manifest_dir
            .join("../../assets/icon.ico");

        if !icon_path.exists() {
            panic!("Windows icon not found: {}", icon_path.display());
        }

        let mut res = winres::WindowsResource::new();
        res.set_icon(icon_path.to_str().unwrap());
        res.compile().expect("Failed to compile Windows resources");
    }
}
