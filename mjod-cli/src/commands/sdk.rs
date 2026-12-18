use crate::config::{MjodConfig, config_file};
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Args)]
pub struct SdkArgs {
    #[command(subcommand)]
    command: SdkCommand,
}

#[derive(Subcommand)]
enum SdkCommand {
    /// Initialize local SDK reference metadata
    Install,
    /// Refresh local SDK reference metadata from current configuration
    Update,
    /// Show installed SDK references
    List,
    /// Print the expected local SDK directory
    Path,
    /// Check Rust tools and local SDK metadata
    Check,
}

#[derive(Serialize, Deserialize)]
struct SdkMetadata {
    name: String,
    bevy_version: Option<String>,
    config_file: String,
}

pub fn run(args: SdkArgs) -> Result<()> {
    match args.command {
        SdkCommand::Install | SdkCommand::Update => install_or_update(),
        SdkCommand::List => list(),
        SdkCommand::Path => {
            println!("{}", sdk_dir()?.display());
            Ok(())
        }
        SdkCommand::Check => check(),
    }
}

fn sdk_dir() -> Result<PathBuf> {
    let root = dirs::data_local_dir()
        .context("Could not determine the local application data directory")?;
    Ok(root.join("TheNineWorlds").join("mjod-sdk"))
}

fn metadata_path() -> Result<PathBuf> {
    Ok(sdk_dir()?.join("sdk.json"))
}

fn install_or_update() -> Result<()> {
    let config = MjodConfig::load()?;
    let path = metadata_path()?;
    let parent = path.parent().context("SDK metadata path has no parent")?;
    fs::create_dir_all(parent).with_context(|| format!("Failed to create {}", parent.display()))?;
    let metadata = SdkMetadata {
        name: "TheNineWorlds mod SDK reference".to_owned(),
        bevy_version: config.default_bevy_version,
        config_file: config_file()?.display().to_string(),
    };
    let content =
        serde_json::to_string_pretty(&metadata).context("Failed to serialize SDK metadata")?;
    fs::write(&path, content).with_context(|| format!("Failed to write {}", path.display()))?;
    println!("Initialized SDK reference metadata at {}", path.display());
    println!(
        "This does not install game binaries or engine headers; those locations are game-build specific."
    );
    Ok(())
}

fn list() -> Result<()> {
    let path = metadata_path()?;
    if !path.is_file() {
        println!("No local SDK reference is installed. Run 'mjod sdk install'.");
        return Ok(());
    }
    let content = fs::read_to_string(&path)
        .with_context(|| format!("Failed to read SDK metadata {}", path.display()))?;
    let metadata: SdkMetadata = serde_json::from_str(&content)
        .with_context(|| format!("Invalid SDK metadata {}", path.display()))?;
    println!("{} ({})", metadata.name, path.display());
    println!(
        "default_bevy_version={}",
        metadata
            .bevy_version
            .unwrap_or_else(|| "(not configured)".to_owned())
    );
    Ok(())
}

fn check() -> Result<()> {
    let cargo = Command::new("cargo")
        .arg("--version")
        .output()
        .context("Could not run cargo; install Rust and add cargo to PATH")?;
    let rustc = Command::new("rustc")
        .arg("--version")
        .output()
        .context("Could not run rustc; install Rust and add rustc to PATH")?;
    if !cargo.status.success() || !rustc.status.success() {
        bail!("Rust toolchain check failed (cargo and rustc must both be available)");
    }
    println!("{}", String::from_utf8_lossy(&cargo.stdout).trim());
    println!("{}", String::from_utf8_lossy(&rustc.stdout).trim());
    let path = metadata_path()?;
    if path.is_file() {
        println!("SDK reference metadata: {}", path.display());
    } else {
        println!("SDK reference metadata is missing; run 'mjod sdk install'.");
    }
    Ok(())
}
