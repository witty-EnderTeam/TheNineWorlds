use crate::host::{GameHost, create_game_context};
use crate::manifest::{ModInfo, read_mod_info};
use anyhow::{Result as AnyResult, anyhow, bail};
use bevy::prelude::*;
use libloading::Library;
use nw_mod_api::{API_VERSION, ENTRY_POINT, IModDynMut, ModEntry, ModError, ModManifest, ModRef};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct LoadedMod {
    pub info: ModInfo,
    library: Arc<Library>,
    instance: ModRef,
    pub settings: HashMap<String, serde_json::Value>,
    initialized: bool,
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
    pub host: Option<GameHost>,
}

impl ModManager {
    pub fn new(mods_directory: PathBuf) -> Self {
        Self {
            loaded_mods: HashMap::new(),
            available_mods: Vec::new(),
            mods_directory,
            host: None,
        }
    }

    pub fn set_host(&mut self, host: GameHost) {
        self.host = Some(host);
    }

    pub fn install_mod_library(&mut self, source: &Path) -> AnyResult<String> {
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        if !extension.eq_ignore_ascii_case("dll") {
            bail!("Selected file is not a DLL: {}", source.display());
        }

        let file_name = source
            .file_name()
            .ok_or_else(|| anyhow!("Selected DLL has no file name: {}", source.display()))?;
        let source_manifest = source.with_extension("toml");
        if !source_manifest.is_file() {
            bail!(
                "Missing mod manifest {}; install the DLL with its matching TOML manifest",
                source_manifest.display()
            );
        }
        let manifest = ModManifest::from_path(&source_manifest)?;
        if manifest.api_version != API_VERSION {
            bail!(
                "Mod '{}' requires API version {}, but this game supports {}",
                manifest.name,
                manifest.api_version,
                API_VERSION
            );
        }
        if manifest.entry_point != ENTRY_POINT {
            bail!(
                "Mod '{}' must export the '{}' entry point",
                manifest.name,
                ENTRY_POINT
            );
        }

        anyhow::Context::with_context(fs::create_dir_all(&self.mods_directory), || {
            format!(
                "Failed to create mods directory {}",
                self.mods_directory.display()
            )
        })?;
        let destination = self.mods_directory.join(file_name);
        let destination_manifest = destination.with_extension("toml");
        let source_path = anyhow::Context::with_context(source.canonicalize(), || {
            format!("Failed to resolve selected DLL {}", source.display())
        })?;
        let destination_path = if destination.exists() {
            anyhow::Context::with_context(destination.canonicalize(), || {
                format!("Failed to resolve {}", destination.display())
            })?
        } else {
            destination.clone()
        };
        if source_path != destination_path
            && (destination.exists() || destination_manifest.exists())
        {
            bail!(
                "A mod DLL or manifest already exists at {}",
                destination.display()
            );
        }
        if source_path != destination_path {
            anyhow::Context::with_context(fs::copy(source, &destination), || {
                format!(
                    "Failed to install {} to {}",
                    source.display(),
                    destination.display()
                )
            })?;
            if let Err(error) = fs::copy(&source_manifest, &destination_manifest) {
                let mut message = format!(
                    "Failed to install manifest {}: {error}",
                    source_manifest.display()
                );
                for partial_file in [&destination, &destination_manifest] {
                    if partial_file.exists()
                        && let Err(cleanup_error) = fs::remove_file(partial_file)
                    {
                        message.push_str(&format!(
                            "; failed to remove partial file {}: {cleanup_error}",
                            partial_file.display()
                        ));
                    }
                }
                return Err(anyhow!(message));
            }
        }

        self.discover_mods()?;
        self.available_mods
            .iter()
            .find(|mod_info| mod_info.path == destination)
            .map(|mod_info| mod_info.name.clone())
            .ok_or_else(|| {
                anyhow!(
                    "Installed DLL was not discovered: {}",
                    destination.display()
                )
            })
    }

    fn enabled_mods_path(&self) -> PathBuf {
        self.mods_directory.join("enabled-mods.json")
    }

    fn read_enabled_mods(&self) -> AnyResult<HashSet<String>> {
        let path = self.enabled_mods_path();
        if !path.is_file() {
            return Ok(HashSet::new());
        }

        let content = fs::read_to_string(&path)
            .map_err(|error| anyhow!("Failed to read {}: {error}", path.display()))?;
        serde_json::from_str(&content)
            .map_err(|error| anyhow!("Invalid enabled-mod list {}: {error}", path.display()))
    }

    fn persist_enabled_mods(&self) -> AnyResult<()> {
        let mut enabled: Vec<&str> = self
            .available_mods
            .iter()
            .filter(|mod_info| mod_info.enabled)
            .map(|mod_info| mod_info.name.as_str())
            .collect();
        enabled.sort_unstable();
        let content = serde_json::to_string_pretty(&enabled)
            .map_err(|error| anyhow!("Failed to serialize enabled-mod list: {error}"))?;
        let path = self.enabled_mods_path();
        fs::create_dir_all(&self.mods_directory).map_err(|error| {
            anyhow!(
                "Failed to create mods directory {}: {error}",
                self.mods_directory.display()
            )
        })?;
        fs::write(&path, content)
            .map_err(|error| anyhow!("Failed to write {}: {error}", path.display()))
    }

    pub fn discover_mods(&mut self) -> AnyResult<()> {
        let previously_enabled: HashSet<String> = self
            .available_mods
            .iter()
            .filter(|mod_info| mod_info.enabled)
            .map(|mod_info| mod_info.name.clone())
            .collect();
        let persisted_enabled = self.read_enabled_mods()?;

        if !self.mods_directory.exists() {
            anyhow::Context::with_context(fs::create_dir_all(&self.mods_directory), || {
                format!(
                    "Failed to create mods directory: {}",
                    self.mods_directory.display()
                )
            })?;
            self.available_mods.clear();
            return Ok(());
        }

        let entries = anyhow::Context::with_context(fs::read_dir(&self.mods_directory), || {
            format!(
                "Failed to read mods directory: {}",
                self.mods_directory.display()
            )
        })?;
        let mut discovered = Vec::new();

        for entry in entries {
            let entry = anyhow::Context::with_context(entry, || "Failed to read directory entry")?;
            let path = entry.path();
            let is_dll = path.extension().and_then(|s| s.to_str()).map(|ext| {
                #[cfg(target_os = "windows")]
                {
                    ext.eq_ignore_ascii_case("dll")
                }
                #[cfg(target_os = "linux")]
                {
                    ext.eq_ignore_ascii_case("so")
                }
                #[cfg(target_os = "macos")]
                {
                    ext.eq_ignore_ascii_case("dylib")
                }
                #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
                {
                    false
                }
            }) == Some(true);

            if is_dll {
                match read_mod_info(&path) {
                    Ok(mut info) => {
                        if let Some(existing) = discovered
                            .iter()
                            .find(|existing: &&ModInfo| existing.name == info.name)
                        {
                            bail!(
                                "Duplicate mod name '{}' in {} and {}",
                                info.name,
                                existing.path.display(),
                                path.display()
                            );
                        }
                        info.enabled = previously_enabled.contains(&info.name)
                            || persisted_enabled.contains(&info.name)
                            || self.loaded_mods.contains_key(&info.name);
                        discovered.push(info);
                    }
                    Err(err) => {
                        warn!("Skipping invalid mod {}: {err:#}", path.display());
                    }
                }
            }
        }

        self.available_mods = discovered;
        Ok(())
    }

    fn load_dll(&self, mod_info: &ModInfo) -> AnyResult<(Arc<Library>, ModRef)> {
        let manifest_path = mod_info.path.with_extension("toml");
        let manifest = if manifest_path.exists() {
            ModManifest::from_path(&manifest_path)?
        } else {
            mod_info.manifest.clone()
        };

        if manifest.api_version != API_VERSION {
            return Err(anyhow!(ModError::VersionMismatch {
                expected: API_VERSION,
                found: manifest.api_version,
                path: mod_info.path.clone(),
            }));
        }
        if manifest.entry_point != ENTRY_POINT {
            bail!(
                "Mod '{}' declares unsupported entry point '{}'",
                manifest.name,
                manifest.entry_point
            );
        }

        let library_for_entry = unsafe { Library::new(&mod_info.path) }
            .map_err(|error| anyhow!("Failed to load DLL: {}: {error}", mod_info.path.display()))?;
        let entry: libloading::Symbol<ModEntry> =
            unsafe { library_for_entry.get(ENTRY_POINT.as_bytes()) }.map_err(|error| {
                anyhow!(
                    "Missing entry point in mod {}: {error}",
                    mod_info.path.display()
                )
            })?;
        let library = Arc::new(unsafe { Library::new(&mod_info.path) }.map_err(|error| {
            anyhow!("Failed to load DLL: {}: {error}", mod_info.path.display())
        })?);
        let instance = entry();

        Ok((library, instance))
    }

    pub fn load_mod(&mut self, mod_name: &str) -> AnyResult<()> {
        if self.loaded_mods.contains_key(mod_name) {
            return Ok(());
        }

        let mod_info = self
            .available_mods
            .iter()
            .find(|m| m.name == mod_name)
            .cloned()
            .ok_or_else(|| anyhow!("Mod not found: {mod_name}"))?;

        let (library, instance) = self.load_dll(&mod_info)?;

        let mut settings = HashMap::new();
        for setting in &mod_info.settings {
            settings.insert(setting.key.clone(), setting.default.clone());
        }

        self.loaded_mods.insert(
            mod_name.to_string(),
            LoadedMod {
                info: mod_info,
                library,
                instance,
                settings,
                initialized: false,
            },
        );

        if let Some(m) = self.available_mods.iter_mut().find(|m| m.name == mod_name) {
            m.enabled = true;
        }

        info!("Loaded mod: {mod_name}");
        Ok(())
    }

    pub fn init_all(&mut self) -> AnyResult<()> {
        let names: Vec<String> = self.loaded_mods.keys().cloned().collect();
        for name in names {
            self.init_mod(&name)?;
        }
        Ok(())
    }

    pub fn init_mod(&mut self, mod_name: &str) -> AnyResult<()> {
        let host = self
            .host
            .as_ref()
            .ok_or_else(|| anyhow!("Game host not set - call set_host() before initializing mods"))?
            .for_mod(mod_name);
        let loaded = self
            .loaded_mods
            .get_mut(mod_name)
            .ok_or_else(|| anyhow!("Mod not loaded: {mod_name}"))?;
        if loaded.initialized {
            return Ok(());
        }

        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            loaded.instance.init(create_game_context(host));
        }))
        .map_err(|_| anyhow!("Mod {mod_name} panicked during init"))?;
        loaded.initialized = true;
        Ok(())
    }

    pub fn enable_mod(&mut self, mod_name: &str) -> AnyResult<()> {
        self.load_mod(mod_name)?;
        if let Err(error) = self.init_mod(mod_name) {
            self.unload_mod(mod_name)?;
            return Err(error);
        }
        self.persist_enabled_mods()
    }

    pub fn toggle_mod(&mut self, mod_name: &str) -> AnyResult<()> {
        if self.loaded_mods.contains_key(mod_name) {
            self.unload_mod(mod_name)
        } else {
            self.enable_mod(mod_name)
        }
    }

    pub fn tick_all(&mut self, dt: f32) {
        for loaded in self.loaded_mods.values_mut() {
            if !loaded.initialized {
                continue;
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                loaded.instance.on_tick(dt);
            }));
            if result.is_err() {
                error!("Mod {} panicked during tick", loaded.info.name);
            }
        }
    }

    pub fn unload_mod(&mut self, mod_name: &str) -> AnyResult<()> {
        if let Some(loaded) = self.loaded_mods.remove(mod_name) {
            let LoadedMod {
                instance, library, ..
            } = loaded;
            drop(instance);
            drop(library);
        }

        if let Some(host) = &self.host {
            host.remove_mod_contributions(mod_name);
        }

        if let Some(m) = self.available_mods.iter_mut().find(|m| m.name == mod_name) {
            m.enabled = false;
        }

        self.persist_enabled_mods()?;
        info!("Unloaded mod: {mod_name}");
        Ok(())
    }

    pub fn load_all_enabled_mods(&mut self) {
        let names: Vec<String> = self
            .available_mods
            .iter()
            .filter(|m| m.enabled)
            .map(|m| m.name.clone())
            .collect();

        for name in names {
            if let Err(err) = self.load_mod(&name) {
                error!("Failed to load mod '{name}': {err:#}");
            }
        }
    }

    pub fn set_mod_setting(
        &mut self,
        mod_name: &str,
        key: impl Into<String>,
        value: serde_json::Value,
    ) -> AnyResult<()> {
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

pub fn process_pending_mod_actions(
    mut pending: ResMut<PendingModActions>,
    mut manager: ResMut<ModManager>,
) {
    let actions: Vec<ModAction> = pending.queue.drain(..).collect();
    for action in actions {
        match action {
            ModAction::Discover => {
                if let Err(err) = manager.discover_mods() {
                    error!("Failed to discover mods: {err:#}");
                }
            }
            ModAction::LoadAllEnabled => {
                if let Err(err) = manager.discover_mods() {
                    error!("Failed to discover mods before loading: {err:#}");
                }
                manager.load_all_enabled_mods();
                if let Err(err) = manager.init_all() {
                    error!("Failed to initialize mods: {err:#}");
                }
            }
            ModAction::LoadMod(name) => {
                if let Err(err) = manager.enable_mod(&name) {
                    error!("Failed to enable mod '{name}': {err:#}");
                }
            }
            ModAction::UnloadMod(name) => {
                if let Err(err) = manager.unload_mod(&name) {
                    error!("Failed to unload mod '{name}': {err:#}");
                }
            }
            ModAction::ToggleMod(name) => {
                if let Err(err) = manager.toggle_mod(&name) {
                    error!("Failed to toggle mod '{name}': {err:#}");
                }
            }
        }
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
                manager.load_all_enabled_mods();
                if let Err(err) = manager.init_all() {
                    error!("Failed to initialize mods: {err:#}");
                }
            }
            ModAction::LoadMod(name) => {
                if let Err(err) = manager.enable_mod(&name) {
                    error!("Failed to enable mod '{name}': {err:#}");
                }
            }
            ModAction::UnloadMod(name) => {
                if let Err(err) = manager.unload_mod(&name) {
                    error!("Failed to unload mod '{name}': {err:#}");
                }
            }
            ModAction::ToggleMod(name) => {
                if let Err(err) = manager.toggle_mod(&name) {
                    error!("Failed to toggle mod '{name}': {err:#}");
                }
            }
        }
    }

    app.world_mut().insert_resource(manager);
}

#[cfg(test)]
mod tests {
    use super::{API_VERSION, ModManager};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn installing_dll_creates_manifest_and_persists_enabled_state() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "nine-worlds-mod-loader-{}-{nonce}",
            std::process::id()
        ));
        let source_dir = temp_dir.join("source");
        let install_dir = temp_dir.join("installed");
        fs::create_dir_all(&source_dir).unwrap();
        let source_dll = source_dir.join("test_mod.dll");
        fs::write(&source_dll, b"not a real dll").unwrap();
        fs::write(
            source_dll.with_extension("toml"),
            format!(
                "name = \"test_mod\"\nversion = \"0.1.0\"\nentry_point = \"stabby_mod_entry\"\napi_version = {API_VERSION}\n"
            ),
        )
        .unwrap();

        let mut manager = ModManager::new(install_dir.clone());
        assert_eq!(
            manager.install_mod_library(&source_dll).unwrap(),
            "test_mod"
        );
        assert_eq!(manager.available_mods.len(), 1);
        assert_eq!(manager.available_mods[0].manifest.api_version, API_VERSION);

        manager.available_mods[0].enabled = true;
        manager.persist_enabled_mods().unwrap();
        let mut reloaded = ModManager::new(install_dir);
        reloaded.discover_mods().unwrap();
        assert!(reloaded.available_mods[0].enabled);

        fs::remove_dir_all(temp_dir).unwrap();
    }

    #[test]
    fn installing_dll_rejects_missing_or_incompatible_manifest() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "nine-worlds-invalid-mod-loader-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir).unwrap();
        let source_dll = temp_dir.join("test_mod.dll");
        fs::write(&source_dll, b"not a real dll").unwrap();

        let mut manager = ModManager::new(temp_dir.join("installed"));
        let error = manager.install_mod_library(&source_dll).unwrap_err();
        assert!(error.to_string().contains("Missing mod manifest"));

        let manifest_path = source_dll.with_extension("toml");
        for (api_version, entry_point, expected_error) in [
            (API_VERSION + 1, "stabby_mod_entry", "requires API version"),
            (API_VERSION, "unsupported_entry", "must export"),
        ] {
            fs::write(
                &manifest_path,
                format!(
                    "name = \"test_mod\"\nversion = \"0.1.0\"\nentry_point = \"{entry_point}\"\napi_version = {api_version}\n"
                ),
            )
            .unwrap();
            let error = manager.install_mod_library(&source_dll).unwrap_err();
            assert!(error.to_string().contains(expected_error));
        }

        assert!(!manager.mods_directory.exists());
        fs::remove_dir_all(temp_dir).unwrap();
    }
}
