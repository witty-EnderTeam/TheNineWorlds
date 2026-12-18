use serde::{Deserialize, Serialize};
use stabby::dynptr;

/// The mod's side: what every mod must implement
#[stabby::stabby]
pub trait IMod: Send + Sync {
    extern "C" fn init(&mut self, ctx: GameContext);
    extern "C" fn on_tick(&mut self, dt: f32);
    extern "C" fn name(&self) -> stabby::string::String;
}

/// The game's side: what the game hands to mods
/// Methods take &self (not &mut self) because GameContext is an Arc
/// Implementations should use interior mutability (RefCell/Mutex) for mutable state
#[stabby::stabby]
pub trait IGameHost: Send + Sync {
    extern "C" fn log(&self, msg: stabby::string::String);
    extern "C" fn spawn_entity(&self, name: stabby::string::String) -> bool;
    extern "C" fn set_object_enabled(
        &self,
        object_id: stabby::string::String,
        enabled: bool,
    ) -> bool;
    extern "C" fn register_tick_handler(&self);
}

/// Concrete handle passed to mods — a fat trait object, FFI-safe
pub type GameContext = dynptr!(stabby::sync::Arc<dyn IGameHost + Send + Sync>);
pub type ModRef = dynptr!(stabby::boxed::Box<dyn IMod + Send + Sync>);

/// The entry point signature every mod exports
pub type ModEntry = extern "C" fn() -> ModRef;

pub const API_VERSION: u32 = 2;

/// Mod manifest structure (stored in mod.toml alongside the DLL)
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

/// Mod error types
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
