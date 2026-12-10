use crate::manifest::{ModInfo, read_mod_info};
use anyhow::{Result, anyhow};
use bevy::prelude::*;
use libloading::{Library, Symbol};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use zip::ZipArchive;

pub struct LoadedMod {
    pub info: ModInfo,
    pub library: Arc<Library>,
    pub extracted_dll_path: PathBuf,
    pub settings: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone)]
pub enum ModAction {
    Discover,
    LoadAllEnabled,
    LoadMod(String),
    UnloadMod(String),
    ToggleMod(String),
}

#[derive(Resource, Default)]
pub struct PendingModActions {
    pub queue: VecDeque<ModAction>,
}

impl PendingModActions {
    pub fn push(&mut self, action: ModAction) {
        self.queue.push_back(action);
    }
}

#[derive(Resource, Default)]
pub struct ModManager {
    pub loaded_mods: HashMap<String, LoadedMod>,
    pub available_mods: Vec<ModInfo>,
    pub mods_directory: PathBuf,
}

impl ModManager {
    pub fn new(mods_directory: PathBuf) -> Self {
        Self {
            loaded_mods: HashMap::new(),
            available_mods: Vec::new(),
            mods_directory,
        }
    }

    pub fn discover_mods(&mut self) -> Result<()> {
        let previously_enabled: HashMap<String, bool> = self
            .available_mods
            .iter()
            .map(|m| (m.name.clone(), m.enabled))
            .collect();

        self.available_mods.clear();

        if !self.mods_directory.exists() {
            anyhow::Context::with_context(fs::create_dir_all(&self.mods_directory), || {
                format!(
                    "Failed to create mods directory: {}",
                    self.mods_directory.display()
                )
            })?;
            return Ok(());
        }

        let entries = anyhow::Context::with_context(fs::read_dir(&self.mods_directory), || {
            format!(
                "Failed to read mods directory: {}",
                self.mods_directory.display()
            )
        })?;

        for entry in entries {
            let entry = anyhow::Context::context(entry, "Failed to read directory entry")?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("mjod") {
                match read_mod_info(&path) {
                    Ok(mut info) => {
                        if let Some(&was_enabled) = previously_enabled.get(&info.name) {
                            info.enabled = was_enabled || self.loaded_mods.contains_key(&info.name);
                        }
                        self.available_mods.push(info);
                    }
                    Err(err) => {
                        warn!("Skipping invalid mod {}: {err:#}", path.display());
                    }
                }
            }
        }

        Ok(())
    }

    fn extract_dll(&self, mod_info: &ModInfo) -> Result<PathBuf> {
        let file = anyhow::Context::with_context(File::open(&mod_info.path), || {
            format!("Failed to open {}", mod_info.path.display())
        })?;
        let mut archive =
            anyhow::Context::context(ZipArchive::new(file), "Failed to open .mjod archive")?;

        let dll_name = format!("{}.dll", mod_info.entry_point);
        let mut dll_entry = anyhow::Context::with_context(archive.by_name(&dll_name), || {
            format!(
                "Entry DLL '{dll_name}' not found in {}",
                mod_info.path.display()
            )
        })?;

        let temp_dir = std::env::temp_dir()
            .join("nineworlds_mods")
            .join(&mod_info.name)
            .join(&mod_info.version);
        anyhow::Context::context(
            fs::create_dir_all(&temp_dir),
            "Failed to create temporary mod extraction dir",
        )?;

        let dll_path = temp_dir.join(&dll_name);
        let mut out_file = anyhow::Context::with_context(File::create(&dll_path), || {
            format!("Failed to create DLL at {}", dll_path.display())
        })?;
        anyhow::Context::context(
            io::copy(&mut dll_entry, &mut out_file),
            "Failed to extract DLL from .mjod",
        )?;

        Ok(dll_path)
    }

    pub fn load_mod_with_app(&mut self, mod_name: &str, app: &mut App) -> Result<()> {
        if self.loaded_mods.contains_key(mod_name) {
            return Ok(());
        }

        let mod_info = self
            .available_mods
            .iter()
            .find(|m| m.name == mod_name)
            .cloned()
            .ok_or_else(|| anyhow!("Mod not found: {mod_name}"))?;

        let dll_path = self.extract_dll(&mod_info)?;

        // SAFETY: Keep `Arc<Library>` alive inside `LoadedMod` for the entire mod lifetime.
        let library = anyhow::Context::with_context(unsafe { Library::new(&dll_path) }, || {
            format!("Failed to load DLL: {}", dll_path.display())
        })?;
        let library = Arc::new(library);

        // SAFETY: Target `.mjod` DLL exports `mod_init(app_ptr: *mut App)`.
        let mod_init: Symbol<unsafe extern "C" fn(*mut App)> = anyhow::Context::context(
            unsafe { library.get(b"mod_init\0") },
            "Missing `mod_init` symbol in mod DLL",
        )?;

        // SAFETY: `app` is valid for the synchronous duration of `mod_init`.
        unsafe { mod_init(app as *mut App) };

        let mut settings = HashMap::new();
        for setting in &mod_info.settings {
            settings.insert(setting.key.clone(), setting.default.clone());
        }

        self.loaded_mods.insert(
            mod_name.to_string(),
            LoadedMod {
                info: mod_info,
                library,
                extracted_dll_path: dll_path,
                settings,
            },
        );

        if let Some(m) = self.available_mods.iter_mut().find(|m| m.name == mod_name) {
            m.enabled = true;
        }

        info!("Loaded mod: {mod_name}");
        Ok(())
    }

    pub fn unload_mod(&mut self, mod_name: &str) -> Result<()> {
        if let Some(loaded) = self.loaded_mods.remove(mod_name) {
            let dll_path = loaded.extracted_dll_path.clone();
            drop(loaded.library);
            let _ = fs::remove_file(&dll_path);
        }

        if let Some(m) = self.available_mods.iter_mut().find(|m| m.name == mod_name) {
            m.enabled = false;
        }

        info!("Unloaded mod: {mod_name}");
        Ok(())
    }

    pub fn load_all_enabled_mods(&mut self, app: &mut App) {
        let names: Vec<String> = self
            .available_mods
            .iter()
            .filter(|m| m.enabled)
            .map(|m| m.name.clone())
            .collect();

        for name in names {
            if let Err(err) = self.load_mod_with_app(&name, app) {
                error!("Failed to load mod '{name}': {err:#}");
            }
        }
    }

    pub fn set_mod_setting(
        &mut self,
        mod_name: &str,
        key: impl Into<String>,
        value: serde_json::Value,
    ) -> Result<()> {
        let loaded = self
            .loaded_mods
            .get_mut(mod_name)
            .ok_or_else(|| anyhow!("Mod not loaded: {mod_name}"))?;
        loaded.settings.insert(key.into(), value);
        Ok(())
    }

    pub fn get_mod_setting(&self, mod_name: &str, key: &str) -> Option<&serde_json::Value> {
        self.loaded_mods.get(mod_name)?.settings.get(key)
    }
}

pub fn default_mods_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("TheNineWorlds")
        .join("mods")
}

pub fn flush_pending_mod_actions(app: &mut App) {
    let actions: Vec<ModAction> = {
        let Some(mut pending) = app.world_mut().get_resource_mut::<PendingModActions>() else {
            return;
        };
        pending.queue.drain(..).collect()
    };

    if actions.is_empty() {
        return;
    }

    let Some(mut manager) = app.world_mut().remove_resource::<ModManager>() else {
        warn!("ModManager resource missing during action flush");
        return;
    };

    for action in actions {
        match action {
            ModAction::Discover => {
                if let Err(err) = manager.discover_mods() {
                    warn!("Failed to discover mods: {err:#}");
                }
            }
            ModAction::LoadAllEnabled => {
                if let Err(err) = manager.discover_mods() {
                    warn!("Failed to discover mods before loading: {err:#}");
                }
                manager.load_all_enabled_mods(app);
            }
            ModAction::LoadMod(name) => {
                if let Err(err) = manager.load_mod_with_app(&name, app) {
                    error!("Failed to load mod '{name}': {err:#}");
                }
            }
            ModAction::UnloadMod(name) => {
                if let Err(err) = manager.unload_mod(&name) {
                    error!("Failed to unload mod '{name}': {err:#}");
                }
            }
            ModAction::ToggleMod(name) => {
                let is_loaded = manager.loaded_mods.contains_key(&name);
                if is_loaded {
                    if let Err(err) = manager.unload_mod(&name) {
                        error!("Failed to unload mod '{name}': {err:#}");
                    }
                } else if let Err(err) = manager.load_mod_with_app(&name, app) {
                    error!("Failed to load mod '{name}': {err:#}");
                }
            }
        }
    }

    app.world_mut().insert_resource(manager);
}