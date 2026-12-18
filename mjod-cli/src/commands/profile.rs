use crate::profiles::{ProfileStore, ProjectProfile, profiles_file, validate_project_path};
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Args)]
pub struct ProfileArgs {
    #[command(subcommand)]
    command: ProfileCommand,
}

#[derive(Subcommand)]
enum ProfileCommand {
    /// Save a mod project path and optional build/deployment settings
    Add {
        name: String,
        path: PathBuf,
        #[arg(long)]
        mods_dir: Option<PathBuf>,
        #[arg(long)]
        release: bool,
    },
    /// Set the active profile
    Use { name: String },
    /// List saved profiles
    List,
    /// Remove a saved profile
    Remove { name: String },
    /// Show the active profile details
    Current,
}

pub fn run(args: ProfileArgs) -> Result<()> {
    match args.command {
        ProfileCommand::Add {
            name,
            path,
            mods_dir,
            release,
        } => add(&name, &path, mods_dir.as_deref(), release),
        ProfileCommand::Use { name } => use_profile(&name),
        ProfileCommand::List => list(),
        ProfileCommand::Remove { name } => remove(&name),
        ProfileCommand::Current => current(),
    }
}

fn add(name: &str, path: &Path, mods_dir: Option<&Path>, release: bool) -> Result<()> {
    if name.trim().is_empty() {
        bail!("Profile name must not be empty");
    }
    let project_path = absolute_existing_path(path)?;
    validate_project_path(&project_path)?;
    let cwd = std::env::current_dir().context("Failed to read current working directory")?;
    let mods_dir = mods_dir.map(|directory| {
        if directory.is_absolute() {
            directory.to_path_buf()
        } else {
            cwd.join(directory)
        }
    });

    let mut store = ProfileStore::load()?;
    if store.profiles.contains_key(name) {
        bail!("Profile '{name}' already exists; remove it before adding it again");
    }
    store.profiles.insert(
        name.to_owned(),
        ProjectProfile {
            path: project_path,
            mods_dir,
            release,
        },
    );
    if store.active.is_none() {
        store.active = Some(name.to_owned());
    }
    store.save()?;
    println!("Added profile '{name}'.");
    if store.active.as_deref() == Some(name) {
        println!("Profile '{name}' is active.");
    }
    println!("Profiles saved to {}", profiles_file()?.display());
    Ok(())
}

fn use_profile(name: &str) -> Result<()> {
    let mut store = ProfileStore::load()?;
    let profile = store
        .profiles
        .get(name)
        .with_context(|| format!("Profile '{name}' does not exist; run 'mjod profile list'"))?;
    validate_project_path(&profile.path)
        .with_context(|| format!("Profile '{name}' points to an unavailable mod project"))?;
    store.active = Some(name.to_owned());
    store.save()?;
    println!("Active profile: {name}");
    Ok(())
}

fn list() -> Result<()> {
    let store = ProfileStore::load()?;
    if store.profiles.is_empty() {
        println!("No profiles saved. Add one with 'mjod profile add <name> <path>'.");
        return Ok(());
    }
    for (name, profile) in &store.profiles {
        let active = if store.active.as_deref() == Some(name.as_str()) {
            " (active)"
        } else {
            ""
        };
        let availability = if profile.path.is_dir() {
            ""
        } else {
            " [path missing]"
        };
        println!("{name}{active}{availability}: {}", profile.path.display());
    }
    Ok(())
}

fn remove(name: &str) -> Result<()> {
    let mut store = ProfileStore::load()?;
    if store.profiles.remove(name).is_none() {
        bail!("Profile '{name}' does not exist; run 'mjod profile list'");
    }
    if store.active.as_deref() == Some(name) {
        store.active = None;
    }
    store.save()?;
    println!("Removed profile '{name}'.");
    if store.active.is_none() {
        println!("No active profile. Set one with 'mjod profile use <name>'.");
    }
    Ok(())
}

fn current() -> Result<()> {
    let store = ProfileStore::load()?;
    let name = store.active.context(
        "No active profile. Add one with 'mjod profile add <name> <path>' or select one with 'mjod profile use <name>'.",
    )?;
    let profile = store
        .profiles
        .get(&name)
        .with_context(|| format!("Active profile '{name}' is missing from profiles.json"))?;
    println!("name={name}");
    println!("path={}", profile.path.display());
    println!(
        "mods_dir={}",
        display_optional_path(profile.mods_dir.as_deref())
    );
    println!(
        "build_mode={}",
        if profile.release { "release" } else { "debug" }
    );
    Ok(())
}

fn absolute_existing_path(path: &Path) -> Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .context("Failed to read current working directory")?
            .join(path)
    };
    if !path.exists() {
        bail!("Mod project path does not exist: {}", path.display());
    }
    Ok(path)
}

fn display_optional_path(path: Option<&Path>) -> String {
    path.map(|path| path.display().to_string())
        .unwrap_or_else(|| "(default)".to_owned())
}
