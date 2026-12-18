use crate::manifest::{ModInfo, NativeModManifest};
use crate::util::{archive_path, effective_release, package, resolve_project};
use anyhow::{Context, Result};
use clap::Args;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

#[derive(Args)]
pub struct PackArgs {
    /// Use the release build directory
    #[arg(long)]
    pub release: bool,
    /// Archive output file, or directory when the path has no extension
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Use a saved profile for this invocation
    #[arg(long)]
    pub profile: Option<String>,
}

pub fn run(args: PackArgs) -> Result<()> {
    let project = resolve_project(args.profile.as_deref())?;
    let release = effective_release(args.release, project.profile.as_ref());
    let manifest = ModInfo::load_project(&project.path)?;

    // Ensure mod.json exists (generate from mod.toml if needed)
    let manifest_path = project.path.join("mod.json");
    if !manifest_path.is_file() {
        let native_manifest_path = project.path.join("mod.toml");
        if native_manifest_path.is_file() {
            let contents = fs::read_to_string(&native_manifest_path)
                .with_context(|| format!("Failed to read manifest {}", native_manifest_path.display()))?;
            let native: NativeModManifest = toml::from_str(&contents)
                .with_context(|| format!("Invalid mod.toml in {}", native_manifest_path.display()))?;
            let mod_info = ModInfo {
                name: native.name,
                version: native.version,
                author: native.author.unwrap_or_else(|| "Unknown".to_owned()),
                description: native.description.unwrap_or_default(),
                entry_point: native.entry_point,
                icon: None,
                changelog: None,
                settings: Value::Object(Default::default()),
            };
            mod_info.save(&manifest_path)?;
        }
    }

    let output = match args.out.as_deref() {
        Some(path) => archive_path(&project.path, &manifest.entry_point, Some(path)),
        None => match project
            .profile
            .as_ref()
            .and_then(|profile| profile.mods_dir.as_ref())
        {
            Some(directory) => directory.join(format!("{}.mjod", manifest.entry_point)),
            None => archive_path(&project.path, &manifest.entry_point, None),
        },
    };
    package(&project.path, &manifest, release, &output)
}
