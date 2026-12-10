use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SettingType {
    Bool,
    Int,
    Float,
    String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModSetting {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(rename = "type")]
    pub setting_type: SettingType,
    pub default: serde_json::Value,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModInfo {
    pub name: String,
    pub version: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub entry_point: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub settings: Vec<ModSetting>,

    #[serde(skip)]
    pub path: PathBuf,
    #[serde(skip)]
    pub enabled: bool,
}

fn default_author() -> String {
    "Unknown".to_string()
}

pub fn read_mod_info(mjod_path: &Path) -> Result<ModInfo> {
    let file = File::open(mjod_path)
        .with_context(|| format!("Failed to open mod archive {}", mjod_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .with_context(|| format!("Failed to read zip archive {}", mjod_path.display()))?;

    let mut manifest_file = archive
        .by_name("mod.json")
        .with_context(|| format!("Missing mod.json in {}", mjod_path.display()))?;

    let mut raw = String::new();
    manifest_file
        .read_to_string(&mut raw)
        .with_context(|| format!("Failed to read mod.json in {}", mjod_path.display()))?;

    let mut info: ModInfo = serde_json::from_str(&raw)
        .with_context(|| format!("Invalid mod.json in {}", mjod_path.display()))?;
    info.path = mjod_path.to_path_buf();
    Ok(info)
}