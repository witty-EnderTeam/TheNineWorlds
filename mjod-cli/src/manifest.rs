use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModInfo {
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub entry_point: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default = "empty_settings")]
    pub settings: Value,
}

#[derive(Debug, Deserialize)]
pub struct NativeModManifest {
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub entry_point: String,
}

fn empty_settings() -> Value {
    Value::Object(Default::default())
}

impl ModInfo {
    pub fn load(path: &Path) -> Result<Self> {
        let contents = fs::read_to_string(path)
            .with_context(|| format!("Failed to read manifest {}", path.display()))?;
        let info: Self = serde_json::from_str(&contents)
            .with_context(|| format!("Invalid mod manifest {}", path.display()))?;
        info.validate()?;
        Ok(info)
    }

    pub fn load_project(project: &Path) -> Result<Self> {
        if project.join("mod.json").is_file() {
            return Self::load(&project.join("mod.json"));
        }

        let path = project.join("mod.toml");
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read manifest {}", path.display()))?;
        let native: NativeModManifest = toml::from_str(&contents)
            .with_context(|| format!("Invalid mod.toml in {}", path.display()))?;
        let info = Self {
            name: native.name,
            version: native.version,
            author: native.author.unwrap_or_else(|| "Unknown".to_owned()),
            description: native.description.unwrap_or_default(),
            entry_point: native.entry_point,
            icon: None,
            changelog: None,
            settings: Value::Object(Default::default()),
        };
        info.validate()?;
        Ok(info)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let contents =
            serde_json::to_string_pretty(self).context("Failed to serialize manifest")?;
        fs::write(path, contents).with_context(|| format!("Failed to write {}", path.display()))
    }

    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            bail!("mod.json field 'name' must not be empty");
        }
        if self.version.trim().is_empty() {
            bail!("mod.json field 'version' must not be empty");
        }
        if self.entry_point.is_empty()
            || !self.entry_point.chars().all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
            })
            || !self
                .entry_point
                .chars()
                .next()
                .is_some_and(|character| character.is_ascii_alphabetic() || character == '_')
        {
            bail!("mod.json field 'entry_point' must be a valid snake_case crate name");
        }
        if !self.settings.is_object() && !self.settings.is_array() {
            bail!("mod.json field 'settings' must be a JSON object or array");
        }
        Ok(())
    }
}
