use anyhow::{Context, Result, bail};
use clap::Args;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Args)]
pub struct ExtractArgs {
    /// Path to the .mjod archive to extract
    pub archive: PathBuf,
    /// Destination directory (defaults to archive stem without extension)
    #[arg(short, long)]
    pub out: Option<PathBuf>,
}

pub fn run(args: ExtractArgs) -> Result<()> {
    if !args.archive.is_file() {
        bail!("Archive file not found: {}", args.archive.display());
    }

    let out_dir = match args.out {
        Some(path) => path,
        None => {
            let stem = args
                .archive
                .file_stem()
                .context("Archive path has no file name")?;
            args.archive
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(stem)
        }
    };

    fs::create_dir_all(&out_dir)
        .with_context(|| format!("Failed to create output directory {}", out_dir.display()))?;

    let file = fs::File::open(&args.archive)
        .with_context(|| format!("Failed to open archive {}", args.archive.display()))?;
    let mut zip = ZipArchive::new(file)
        .with_context(|| format!("Failed to read zip archive {}", args.archive.display()))?;

    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .with_context(|| format!("Failed to read entry {i} in archive"))?;
        let entry_path = match entry.enclosed_name() {
            Some(path) => path.to_owned(),
            None => continue,
        };

        let destination = out_dir.join(entry_path);
        if entry.is_dir() {
            fs::create_dir_all(&destination).with_context(|| {
                format!("Failed to create directory {}", destination.display())
            })?;
        } else {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("Failed to create parent directory {}", parent.display())
                })?;
            }
            let mut outfile = fs::File::create(&destination)
                .with_context(|| format!("Failed to create file {}", destination.display()))?;
            io::copy(&mut entry, &mut outfile).with_context(|| {
                format!("Failed to extract file to {}", destination.display())
            })?;
        }
    }

    println!(
        "Extracted {} to {}",
        args.archive.display(),
        out_dir.display()
    );
    Ok(())
}
