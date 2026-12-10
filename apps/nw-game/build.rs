// Build script: embed the Windows exe icon and stage runtime assets alongside
// the executable in Cargo's configured target profile directory.

use std::fs;
use std::path::{Path, PathBuf};

fn find_logo() -> Option<PathBuf> {
    [
        "assets/logo.png",
        "../assets/logo.png",
        "./logo.png",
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

fn stage_assets() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(&manifest_dir);

    let mut assets_src = repo_root.join("assets");
    if !assets_src.exists() {
        assets_src = manifest_dir.join("assets");
    }
    if !assets_src.exists() {
        return;
    }

    let profile = std::env::var_os("PROFILE");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let profile_dir = out_dir
        .ancestors()
        .find(|ancestor| ancestor.file_name() == profile.as_deref());

    let Some(profile_dir) = profile_dir else {
        eprintln!("warning: nw-game build.rs: could not locate Cargo profile directory");
        return;
    };

    let assets_dst = profile_dir.join("assets");
    if let Err(e) = copy_dir_all(&assets_src, &assets_dst) {
        eprintln!("warning: nw-game build.rs: failed to stage assets: {e}");
    }
}

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(&manifest_dir);
    println!(
        "cargo:rerun-if-changed={}",
        repo_root.join("assets").display()
    );
    println!("cargo:rerun-if-changed=assets");

    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=build.rs");

        if let Some(logo) = find_logo() {
            println!("cargo:rerun-if-changed={}", logo.display());

            if let Ok(img) = image::open(&logo) {
                let size = img.width().min(img.height()).min(256);
                let scaled = image::imageops::resize(
                    &img,
                    size,
                    size,
                    image::imageops::FilterType::Lanczos3,
                );
                let mut png = std::io::Cursor::new(Vec::new());
                if scaled.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                    let png_bytes = png.into_inner();
                    let ico = write_ico_from_png(&png_bytes, size);
                    let out_dir = PathBuf::from(
                        std::env::var("OUT_DIR").unwrap_or_else(|_| "target".to_string()),
                    );
                    let ico_path = out_dir.join("nw_game_icon.ico");
                    if std::fs::write(&ico_path, &ico).is_ok() {
                        let mut res = winres::WindowsResource::new();
                        res.set_icon(&ico_path.to_string_lossy());
                        let _ = res.compile();
                    }
                }
            }
        }
    }

    // Stage assets for both debug and release
    stage_assets();
}

// Silence unused-import warning on non-Windows targets where the body is a no-op.
#[cfg(not(target_os = "windows"))]
const _: fn() = || {
    let _ = (std::io::Write as _);
};
