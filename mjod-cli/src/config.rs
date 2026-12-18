use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MjodConfig {
    pub mods_dir: Option<PathBuf>,
    pub game_exe: Option<PathBuf>,
    pub default_bevy_version: Option<String>,
    pub auto_deploy: bool,
}

impl MjodConfig {
    pub fn load() -> Result<Self> {
        let path = config_file()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read config {}", path.display()))?;
        serde_json::from_str(&contents)
            .with_context(|| format!("Invalid config {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = config_file()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create {}", parent.display()))?;
        }
        let contents = serde_json::to_string_pretty(self).context("Failed to serialize config")?;
        fs::write(&path, contents).with_context(|| format!("Failed to write {}", path.display()))
    }

    pub fn value(&self, key: &str) -> Result<String> {
        match key {
            "mods_dir" => Ok(self
                .mods_dir
                .as_deref()
                .map(|path| path.display().to_string())
                .unwrap_or(default_mods_dir()?.display().to_string())),
            "game_exe" => Ok(self
                .game_exe
                .as_deref()
                .map(|path| path.display().to_string())
                .unwrap_or_default()),
            "default_bevy_version" => Ok(self.default_bevy_version.clone().unwrap_or_default()),
            "auto_deploy" => Ok(self.auto_deploy.to_string()),
            _ => bail!("Unknown config key '{key}'"),
        }
    }

    pub fn set_value(&mut self, key: &str, value: &str) -> Result<()> {
        match key {
            "mods_dir" => self.mods_dir = nonempty_path(value),
            "game_exe" => self.game_exe = nonempty_path(value),
            "default_bevy_version" => {
                self.default_bevy_version = (!value.trim().is_empty()).then(|| value.to_owned())
            }
            "auto_deploy" => {
                self.auto_deploy = value
                    .parse::<bool>()
                    .with_context(|| format!("Expected 'true' or 'false', received '{value}'"))?
            }
            _ => bail!("Unknown config key '{key}'"),
        }
        Ok(())
    }
}

fn nonempty_path(value: &str) -> Option<PathBuf> {
    (!value.trim().is_empty()).then(|| PathBuf::from(value))
}

pub fn config_file() -> Result<PathBuf> {
    let root =
        dirs::config_dir().context("Could not determine the operating system config directory")?;
    Ok(root.join("mjod").join("config.json"))
}

pub fn default_mods_dir() -> Result<PathBuf> {
    let root =
        dirs::config_dir().context("Could not determine the operating system config directory")?;
    Ok(root.join("TheNineWorlds").join("mods"))
}

pub fn resolved_mods_dir(config: &MjodConfig) -> Result<PathBuf> {
    Ok(config.mods_dir.clone().unwrap_or(default_mods_dir()?))
}

pub fn path_is_absolute_or_resolve(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}
