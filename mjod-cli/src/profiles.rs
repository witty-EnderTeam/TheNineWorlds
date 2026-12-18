use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProfileStore {
    pub active: Option<String>,
    pub profiles: BTreeMap<String, ProjectProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectProfile {
    pub path: PathBuf,
    pub mods_dir: Option<PathBuf>,
    pub release: bool,
}

impl Default for ProjectProfile {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            mods_dir: None,
            release: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedProject {
    pub path: PathBuf,
    pub profile: Option<ProjectProfile>,
}

impl ProfileStore {
    pub fn load() -> Result<Self> {
        let path = profiles_file()?;
        if !path.is_file() {
            return Ok(Self::default());
        }
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read profiles file {}", path.display()))?;
        serde_json::from_str(&contents)
            .with_context(|| format!("Invalid profiles file {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = profiles_file()?;
        let parent = path
            .parent()
            .context("Profiles file path has no parent directory")?;
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create profiles directory {}", parent.display()))?;
        let contents =
            serde_json::to_string_pretty(self).context("Failed to serialize project profiles")?;
        fs::write(&path, contents)
            .with_context(|| format!("Failed to write profiles file {}", path.display()))
    }
}

pub fn profiles_file() -> Result<PathBuf> {
    let root =
        dirs::config_dir().context("Could not determine the operating system config directory")?;
    Ok(root.join("mjod").join("profiles.json"))
}

pub fn validate_project_path(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("Mod project path does not exist: {}", path.display());
    }
    if !path.is_dir() {
        anyhow::bail!("Mod project path is not a directory: {}", path.display());
    }
    if !path.join("mod.json").is_file() && !path.join("mod.toml").is_file() {
        anyhow::bail!(
            "{} is missing mod.json or mod.toml; choose the root of a mod project",
            path.display()
        );
    }
    if !path.join("Cargo.toml").is_file() {
        anyhow::bail!(
            "{} is missing Cargo.toml; choose the root of a buildable mod project",
            path.display()
        );
    }
    Ok(())
}
