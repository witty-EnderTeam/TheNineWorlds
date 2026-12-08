// Build script: embed Windows exe icon + stage assets into target/<profile>/payload/
//
// Runs BEFORE compilation. Copies the entire `assets/` directory next to the
// future executable so `cargo build` already produces a runnable payload folder.
// The executable itself is copied there by the custom runner (see .cargo/config.toml)
// on the next `cargo run` / `cargo test`.

use std::path::{Path, PathBuf};
use std::fs;

fn find_logo() -> Option<PathBuf> {
    [
        "assets/logo.png",
        "../assets/logo.png",
        "logo.png",
        "../logo.png",
    ]
    .iter()
    .map(Path::new)
    .find(|p| p.exists())
    .map(|p| p.to_path_buf())
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn write_ico_from_png(png_bytes: &[u8], size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(22 + png_bytes.len());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    let w = if size >= 256 { 0u8 } else { size as u8 };
    let h = if size >= 256 { 0u8 } else { size as u8 };
    out.push(w);
    out.push(h);
    out.push(0);
    out.push(0);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(22u16).to_le_bytes());
    out.extend_from_slice(png_bytes);
    out
}

fn stage_assets(_profile: &str) {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets_src = manifest_dir.join("assets");
    if !assets_src.exists() {
        return;
    }
    // target/<profile>/payload/assets
    let target_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_else(|_| "target".to_string()));
    // OUT_DIR is target/<profile>/build/<crate>-<hash>/out, so go up 4 levels to target/<profile>
    let profile_dir = target_dir.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).and_then(|p| p.parent());
    if let Some(profile_dir) = profile_dir {
        let payload_dir = profile_dir.join("payload").join("assets");
        if let Err(e) = copy_dir_all(&assets_src, &payload_dir) {
            eprintln!("warning: nw-game build.rs: failed to stage assets: {e}");
        } else {
            println!("cargo:warning=nw-game build.rs: staged assets to {}", payload_dir.display());
        }
    }
}

fn main() {
    // Re-run if assets change
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets_dir = manifest_dir.join("assets");
    if assets_dir.exists() {
        println!("cargo:rerun-if-changed=assets");
    }

    // Detect profile from OUT_DIR (contains "debug" or "release")
    let out_dir = std::env::var("OUT_DIR").unwrap_or_default();
    let profile = if out_dir.contains("\\release\\") || out_dir.contains("/release/") {
        "release"
    } else {
        "debug"
    };

    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=build.rs");

        if let Some(logo) = find_logo() {
            println!("cargo:rerun-if-changed={}", logo.display());

            if let Ok(img) = image::open(&logo) {
                let size = img.width().min(img.height()).min(256);
                let scaled = image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3);
                let mut png = std::io::Cursor::new(Vec::new());
                if scaled.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                    let png_bytes = png.into_inner();
                    let ico = write_ico_from_png(&png_bytes, size);
                    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_else(|_| "target".to_string()));
                    let ico_path = out_dir.join("nw_game_icon.ico");
                    if std::fs::write(&ico_path, &ico).is_ok() {
                        let mut res = winres::WindowsResource::new();
                        res.set_icon(&ico_path.to_string_lossy().to_string());
                        let _ = res.compile();
                    }
                }
            }
        }
    }

    // Stage assets for both debug and release
    stage_assets(profile);
}

// Silence unused-import warning on non-Windows targets where the body is a no-op.
#[cfg(not(target_os = "windows"))]
const _: fn() = || {
    let _ = (std::io::Write as _);
};