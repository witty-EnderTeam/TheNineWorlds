// Build script to embed the application icon into the Windows .exe.
//
// It reads logo.png, resizes it down to 256x256 (the largest size a classic
// ICO directory entry may reference), wraps the PNG data in a minimal
// PNG-compressed ICO container, and hands that .ico to `winres` so the linker
// bakes the icon into the executable (file icon + title bar + taskbar).

use std::path::{Path, PathBuf};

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

/// Builds a single-image, PNG-compressed .ico from the given RGBA pixels.
///
/// Layout:
///   ICONDIR  : u16 reserved=0, u16 type=1, u16 count=1
///   ICONDIRENTRY (16 bytes):
///     u8 width, u8 height (0 == 256), u8 colors=0, u8 reserved=0,
///     u16 planes=1, u16 bitcount=32, u32 bytes_in_res, u16 offset
///   image data : raw PNG bytes
fn write_ico_from_png(png_bytes: &[u8], size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(22 + png_bytes.len());
    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&1u16.to_le_bytes()); // count
    // ICONDIRENTRY
    let w = if size >= 256 { 0u8 } else { size as u8 };
    let h = if size >= 256 { 0u8 } else { size as u8 };
    out.push(w);
    out.push(h);
    out.push(0); // colors
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bitcount
    out.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes()); // bytes in res
    out.extend_from_slice(&(22u16).to_le_bytes()); // offset to image data
    // image data
    out.extend_from_slice(png_bytes);
    out
}

fn main() {
    // Only meaningful on Windows; keep the no-op path for other targets.
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=build.rs");

        let Some(logo) = find_logo() else {
            eprintln!("warning: nw-game build.rs: logo.png not found, skipping exe icon");
            return;
        };
        println!("cargo:rerun-if-changed={}", logo.display());

        // Decode + resize to a 256x256 (or smaller) square.
        let Ok(img) = image::open(&logo) else {
            eprintln!("warning: nw-game build.rs: failed to decode {}", logo.display());
            return;
        };
        let size = img.width().min(img.height()).min(256);
        let scaled = image::imageops::resize(
            &img,
            size,
            size,
            image::imageops::FilterType::Lanczos3,
        );

        // Encode to PNG, then wrap in an ICO container.
        let mut png = std::io::Cursor::new(Vec::new());
        if let Err(e) = scaled.write_to(&mut png, image::ImageFormat::Png) {
            eprintln!("warning: nw-game build.rs: PNG encode failed: {e}");
            return;
        }
        let png_bytes = png.into_inner();
        let ico = write_ico_from_png(&png_bytes, size);

        // Write the .ico into OUT_DIR so it doesn't clutter the repo.
        let out_dir = std::env::var("OUT_DIR").unwrap_or_else(|_| "target".to_string());
        let ico_path = Path::new(&out_dir).join("nw_game_icon.ico");
        if let Err(e) = std::fs::write(&ico_path, &ico) {
            eprintln!("warning: nw-game build.rs: could not write {}: {e}", ico_path.display());
            return;
        }

        // Bake the icon into the .exe via winres.
        let mut res = winres::WindowsResource::new();
        res.set_icon(&ico_path.to_string_lossy().to_string());
        if let Err(e) = res.compile() {
            eprintln!("warning: nw-game build.rs: failed to embed icon: {e}");
        } else {
            println!("cargo:warning=nw-game build.rs: embedded {} as exe icon", ico_path.display());
        }
    }
}

// Silence unused-import warning on non-Windows targets where the body is a no-op.
#[cfg(not(target_os = "windows"))]
const _: fn() = || {
    let _ = (std::io::Write as _);
};