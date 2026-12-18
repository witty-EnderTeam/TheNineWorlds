use crate::config::MjodConfig;
use crate::manifest::ModInfo;
use crate::profiles::ResolvedProject;
use crate::util::{
    archive_path, copy_archive, effective_release, package, resolve_project, selected_mods_dir,
};
use anyhow::{Context, Result, bail};
use clap::Args;
use std::path::PathBuf;
use std::process::Command;

#[derive(Args)]
pub struct BuildArgs {
    /// Build optimized release artifacts
    #[arg(long)]
    pub release: bool,
    /// Copy the resulting archive into the configured game mods directory
    #[arg(long)]
    pub deploy: bool,
    /// Archive output file, or directory when the path has no extension
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Use a saved profile for this invocation
    #[arg(long)]
    pub profile: Option<String>,
}

pub fn run(args: BuildArgs) -> Result<()> {
    let project = resolve_project(args.profile.as_deref())?;
    let release = effective_release(args.release, project.profile.as_ref());
    build_and_package(&project, release, args.out.as_deref(), args.deploy)
}

pub fn build_and_package(
    project: &ResolvedProject,
    release: bool,
    out: Option<&std::path::Path>,
    deploy: bool,
) -> Result<()> {
    if !project.path.join("Cargo.toml").is_file() {
        bail!(
            "{} is missing Cargo.toml; choose a buildable mod project",
            project.path.display()
        );
    }
    let manifest = ModInfo::load_project(&project.path)?;
    let mut command = Command::new("cargo");
    command.arg("build");
    command.arg("--target-dir").arg(project.path.join("target"));
    if release {
        command.arg("--release");
    }
    let status = command
        .current_dir(&project.path)
        .status()
        .context("Failed to start cargo build; ensure Rust is installed and cargo is on PATH")?;
    if !status.success() {
        bail!("cargo build failed with status {status}");
    }
    let output = archive_path(&project.path, &manifest.entry_point, out);
    package(&project.path, &manifest, release, &output)?;
    let config = MjodConfig::load()?;
    if deploy || config.auto_deploy {
        copy_archive(&output, &selected_mods_dir(project, &config)?)?;
    }
    Ok(())
}
