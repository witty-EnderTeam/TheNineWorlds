use crate::config::{MjodConfig, resolved_mods_dir};
use crate::manifest::ModInfo;
use crate::util::read_zip_entry;
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use std::fs::{self, File};
use std::path::PathBuf;
use zip::ZipArchive;

#[derive(Args)]
pub struct IndexArgs {
    #[command(subcommand)]
    command: IndexCommand,
}

#[derive(Subcommand)]
enum IndexCommand {
    /// Validate archive entries and mod.json
    Validate { path: PathBuf },
    /// Print manifest, settings, and DLL details
    Inspect { path: PathBuf },
    /// List archives in the configured game mods directory
    ListLocal,
}

pub fn run(args: IndexArgs) -> Result<()> {
    match args.command {
        IndexCommand::Validate { path } => validate(&path, false),
        IndexCommand::Inspect { path } => validate(&path, true),
        IndexCommand::ListLocal => list_local(),
    }
}

fn validate(path: &PathBuf, inspect: bool) -> Result<()> {
    let file = File::open(path).with_context(|| format!("Failed to open {}", path.display()))?;
    let mut archive = ZipArchive::new(file)
        .with_context(|| format!("{} is not a valid zip archive", path.display()))?;
    let manifest_bytes = read_zip_entry(&mut archive, "mod.json")?;
    let manifest: ModInfo = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("Invalid mod.json in {}", path.display()))?;
    manifest.validate()?;
    let dll_name = format!("{}.dll", manifest.entry_point);
    let dll = archive
        .by_name(&dll_name)
        .with_context(|| format!("Archive is missing root DLL '{dll_name}'"))?;
    if dll.is_dir() {
        bail!("Archive entry '{dll_name}' is a directory, not a DLL");
    }
    let dll_size = dll.size();
    drop(dll);
    if inspect {
        println!("{}", serde_json::to_string_pretty(&manifest)?);
        println!("dll={dll_name}");
        println!("dll_size={dll_size} bytes");
        println!("archive={}", path.display());
    } else {
        println!("Valid .mjod archive: {}", path.display());
        println!("Manifest: {}", manifest.name);
        println!("DLL: {dll_name} ({dll_size} bytes)");
    }
    Ok(())
}

fn list_local() -> Result<()> {
    let config = MjodConfig::load()?;
    let directory = resolved_mods_dir(&config)?;
    if !directory.is_dir() {
        println!("Mods directory does not exist: {}", directory.display());
        return Ok(());
    }
    let entries = fs::read_dir(&directory)
        .with_context(|| format!("Failed to read mods directory {}", directory.display()))?;
    let mut archives = Vec::new();
    for entry in entries {
        let entry =
            entry.with_context(|| format!("Failed to read an entry in {}", directory.display()))?;
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension == "mjod")
        {
            archives.push(path);
        }
    }
    archives.sort();
    if archives.is_empty() {
        println!("No .mjod archives found in {}", directory.display());
    } else {
        for archive in archives {
            println!("{}", archive.display());
        }
    }
    Ok(())
}
