use nw_mod_api::{ModError, ModManifest};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingType {
    Bool,
    Int,
    Float,
    String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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
    #[serde(skip)]
    pub manifest: ModManifest,
}

fn default_author() -> String {
    "Unknown".to_string()
}

impl ModInfo {
    pub fn from_manifest(manifest: ModManifest, dll_path: &Path) -> Self {
        Self {
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            author: manifest.author.clone(),
            description: manifest.description.clone(),
            entry_point: manifest.entry_point.clone(),
            icon: None,
            changelog: None,
            settings: Vec::new(),
            path: dll_path.to_path_buf(),
            enabled: false,
            manifest,
        }
    }
}

pub fn read_mod_manifest(mod_dir: &Path) -> Result<ModManifest, ModError> {
    let manifest_path = mod_dir.with_extension("toml");
    ModManifest::from_path(&manifest_path)
}

pub fn read_mod_info(dll_path: &Path) -> Result<ModInfo, ModError> {
    let manifest = read_mod_manifest(dll_path)?;
    Ok(ModInfo::from_manifest(manifest, dll_path))
}
