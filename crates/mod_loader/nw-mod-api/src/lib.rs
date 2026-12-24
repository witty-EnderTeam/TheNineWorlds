//! Stable ABI between the game and native mod libraries.
//!
//! Mods are Rust `cdylib` libraries that speak through the Stabby ABI. The
//! game checks `API_VERSION` from the mod manifest before it loads the library,
//! so a mod never runs against a host with a different trait layout.

use serde::{Deserialize, Serialize};
use stabby::dynptr;

/// ABI version of this crate. Increase it when a trait or type layout changes.
pub const API_VERSION: u32 = 3;

/// Symbol every mod library must export.
pub const ENTRY_POINT: &str = "stabby_mod_entry";

/// The mod's side: what every mod must implement.
#[stabby::stabby]
pub trait IMod: Send + Sync {
    /// Called once when the mod is enabled.
    extern "C" fn init(&mut self, ctx: GameContext);
    /// Called every frame with the delta time in seconds.
    extern "C" fn on_tick(&mut self, dt: f32);
    /// Display name of the mod.
    extern "C" fn name(&self) -> stabby::string::String;
}

/// The game's side: what the game hands to mods.
///
/// Methods take `&self` because `GameContext` is an `Arc`. Host methods only
/// queue accepted changes; the game applies them on its main schedule. Invalid
/// input returns `false` and writes a warning to the game log. Every change is
/// owned by the calling mod and is undone when the mod is disabled.
#[stabby::stabby]
pub trait IGameHost: Send + Sync {
    /// Returns the host ABI version (`API_VERSION`).
    extern "C" fn api_version(&self) -> u32;
    /// Writes a message to the game log, tagged with the mod name.
    extern "C" fn log(&self, msg: stabby::string::String);
    /// Spawns a mod-owned entity. `object_id` must be `mod_namespace:snake_case`.
    /// The `tnw` and `ui` namespaces are reserved. The entity is despawned when
    /// the mod is disabled.
    extern "C" fn spawn_entity(&self, object_id: stabby::string::String) -> bool;
    /// Shows or hides the entity with this stable ID.
    extern "C" fn set_entity_visible(
        &self,
        object_id: stabby::string::String,
        visible: bool,
    ) -> bool;
    /// Sets the translation (position) of the entity with this stable ID.
    extern "C" fn set_entity_position(
        &self,
        object_id: stabby::string::String,
        x: f32,
        y: f32,
        z: f32,
    ) -> bool;
    /// Sets the entity rotation in degrees, in YXZ order (yaw, pitch, roll).
    extern "C" fn set_entity_rotation_deg(
        &self,
        object_id: stabby::string::String,
        yaw_deg: f32,
        pitch_deg: f32,
        roll_deg: f32,
    ) -> bool;
    /// Sets the scale of the entity with this stable ID.
    extern "C" fn set_entity_scale(
        &self,
        object_id: stabby::string::String,
        x: f32,
        y: f32,
        z: f32,
    ) -> bool;
}

/// Concrete handle passed to mods: a fat trait object, FFI-safe.
pub type GameContext = dynptr!(stabby::sync::Arc<dyn IGameHost + Send + Sync>);
pub type ModRef = dynptr!(stabby::boxed::Box<dyn IMod + Send + Sync>);

/// The entry point signature every mod exports as `ENTRY_POINT`.
pub type ModEntry = extern "C" fn() -> ModRef;

/// Mod manifest structure (stored in mod.toml alongside the DLL).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModManifest {
    pub name: String,
    pub version: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub entry_point: String,
    #[serde(default = "default_api_version")]
    pub api_version: u32,
}

fn default_author() -> String {
    "Unknown".to_string()
}

fn default_api_version() -> u32 {
    API_VERSION
}

impl Default for ModManifest {
    fn default() -> Self {
        Self {
            name: String::new(),
            version: String::new(),
            author: default_author(),
            description: String::new(),
            entry_point: String::new(),
            api_version: default_api_version(),
        }
    }
}

/// Mod error types.
#[derive(Debug, thiserror::Error)]
pub enum ModError {
    #[error("Mod version mismatch: expected API version {expected}, got {found} at {path}")]
    VersionMismatch {
        expected: u32,
        found: u32,
        path: std::path::PathBuf,
    },
    #[error("Failed to load mod library at {path}: {source}")]
    Load {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Missing entry point symbol in mod at {path}")]
    NoEntry { path: std::path::PathBuf },
    #[error("Failed to read manifest at {path}: {source}")]
    Manifest {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Invalid manifest format at {path}: {source}")]
    ManifestFormat {
        path: std::path::PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
}

impl ModManifest {
    pub fn from_path(path: &std::path::Path) -> Result<Self, ModError> {
        let content = std::fs::read_to_string(path).map_err(|source| ModError::Manifest {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&content).map_err(|source| ModError::ManifestFormat {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }
}
