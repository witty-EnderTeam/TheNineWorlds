use crate::commands::build::build_and_package;
use crate::config::{MjodConfig, path_is_absolute_or_resolve};
use crate::util::{build_profile, effective_release, resolve_project};
use anyhow::{Context, Result, bail};
use clap::Args;
use std::path::PathBuf;
use std::process::Command;

#[derive(Args)]
pub struct RunArgs {
    /// Build and launch optimized release artifacts
    #[arg(long)]
    pub release: bool,
    /// Launch the game without building/deploying the current mod
    #[arg(long)]
    pub no_build: bool,
    /// Explicit path to nw-game.exe
    #[arg(long)]
    pub game_exe: Option<PathBuf>,
    /// Use a saved profile for this invocation
    #[arg(long)]
    pub profile: Option<String>,
}

pub fn run(args: RunArgs) -> Result<()> {
    let project = resolve_project(args.profile.as_deref())?;
    let release = effective_release(args.release, project.profile.as_ref());
    if !args.no_build {
        build_and_package(&project, release, None, true)?;
    }
    let config = MjodConfig::load()?;
    let configured_exe = args.game_exe.or(config.game_exe);
    let game_exe = match configured_exe {
        Some(path) => path_is_absolute_or_resolve(&project.path, &path),
        None => project
            .path
            .join("target")
            .join(build_profile(release))
            .join("nw-game.exe"),
    };
    if !game_exe.is_file() {
        bail!(
            "TheNineWorlds executable not found at {}. Pass --game-exe or set it with 'mjod config set game_exe <path>'.",
            game_exe.display()
        );
    }
    let status = Command::new(&game_exe)
        .current_dir(&project.path)
        .status()
        .with_context(|| format!("Failed to launch {}", game_exe.display()))?;
    if !status.success() {
        bail!("TheNineWorlds exited with status {status}");
    }
    Ok(())
}
