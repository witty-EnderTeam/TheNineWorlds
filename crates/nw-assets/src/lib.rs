//! Centralized asset management for The Nine Worlds.
//!
//! This crate provides a unified interface for loading, managing, and accessing
//! game assets (models, textures, audio, shaders) from anywhere in the workspace.
//! Assets are organized by category and can be scaled/transformed at load time.

use bevy::{
    asset::{AssetLoader, AssetPath, LoadContext, LoadedAsset},
    prelude::*,
    reflect::TypePath,
};
use bevy_gltf::{Gltf, GltfAssetLabel, GltfLoaderSettings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;
use walkdir::WalkDir;

/// Errors that can occur during asset management
#[derive(Error, Debug)]
pub enum AssetError {
    #[error("Asset not found: {0}")]
    NotFound(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Invalid asset configuration: {0}")]
    InvalidConfig(String),
}

/// Asset category for organization
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssetCategory {
    /// 3D models (GLB, GLTF, OBJ, FBX)
    Models,
    /// Textures and images
    Textures,
    /// Audio files (OGG, MP3, WAV)
    Audio,
    /// Shaders (WESL, WGSL)
    Shaders,
    /// Configuration files (RON, JSON, TOML)
    Config,
    /// Other assets
    Other,
}

impl AssetCategory {
    /// Returns the directory name for this category
    pub fn dir_name(&self) -> &'static str {
        match self {
            AssetCategory::Models => "models",
            AssetCategory::Textures => "textures",
            AssetCategory::Audio => "audio",
            AssetCategory::Shaders => "shaders",
            AssetCategory::Config => "config",
            AssetCategory::Other => "other",
        }
    }
}

/// Metadata for an asset entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetEntry {
    /// Relative path from the assets root
    pub path: String,
    /// Asset category
    pub category: AssetCategory,
    /// Optional display name
    pub name: Option<String>,
    /// Optional description
    pub description: Option<String>,
    /// Default scale to apply when loading (for models)
    pub default_scale: Option<Vec3>,
    /// Tags for filtering
    pub tags: Vec<String>,
    /// Whether this asset should be preloaded
    pub preload: bool,
}

impl AssetEntry {
    /// Creates a new asset entry
    pub fn new(path: impl Into<String>, category: AssetCategory) -> Self {
        Self {
            path: path.into(),
            category,
            name: None,
            description: None,
            default_scale: None,
            tags: Vec::new(),
            preload: false,
        }
    }

    /// Sets the display name
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Sets the description
    pub fn with_description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    /// Sets the default scale
    pub fn with_scale(mut self, scale: Vec3) -> Self {
        self.default_scale = Some(scale);
        self
    }

    /// Adds a tag
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// Marks for preloading
    pub fn preload(mut self) -> Self {
        self.preload = true;
        self
    }

    /// Returns the full asset path for Bevy's asset server
    pub fn asset_path(&self) -> String {
        self.path.clone()
    }

    /// Returns the asset label for GLTF scenes
    pub fn gltf_scene(&self, index: usize) -> GltfAssetLabel {
        GltfAssetLabel::Scene(index).from_asset(&self.path)
    }

    /// Returns the asset label for GLTF animations
    pub fn gltf_animation(&self, index: usize) -> GltfAssetLabel {
        GltfAssetLabel::Animation(index).from_asset(&self.path)
    }
}

/// Configuration for asset loading behavior
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetLoadConfig {
    /// Scale to apply to the asset
    pub scale: Vec3,
    /// Whether to load cameras from GLTF
    pub load_cameras: bool,
    /// Whether to load animations
    pub load_animations: bool,
    /// Custom GLTF loader settings
    pub gltf_settings: Option<GltfLoaderSettings>,
}

impl Default for AssetLoadConfig {
    fn default() -> Self {
        Self {
            scale: Vec3::ONE,
            load_cameras: false,
            load_animations: true,
            gltf_settings: None,
        }
    }
}

impl AssetLoadConfig {
    /// Creates a config with uniform scale
    pub fn with_scale(scale: f32) -> Self {
        Self {
            scale: Vec3::splat(scale),
            ..default()
        }
    }

    /// Creates a config with non-uniform scale
    pub fn with_scale_vec(scale: Vec3) -> Self {
        Self { scale, ..default() }
    }

    /// Disables camera loading
    pub fn no_cameras(mut self) -> Self {
        self.load_cameras = false;
        self
    }

    /// Enables camera loading
    pub fn with_cameras(mut self) -> Self {
        self.load_cameras = true;
        self
    }
}

/// Asset registry - centralized storage for all asset metadata
#[derive(Resource, Debug, Default, Clone)]
pub struct AssetRegistry {
    /// All registered assets by ID
    assets: HashMap<String, AssetEntry>,
    /// Assets grouped by category
    by_category: HashMap<AssetCategory, Vec<String>>,
    /// Assets grouped by tag
    by_tag: HashMap<String, Vec<String>>,
    /// Base assets directory
    assets_dir: Option<PathBuf>,
}

impl AssetRegistry {
    /// Creates a new empty registry
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an asset entry
    pub fn register(&mut self, id: impl Into<String>, entry: AssetEntry) {
        let id = id.into();
        let category = entry.category;
        let tags = entry.tags.clone();

        self.by_category
            .entry(category)
            .or_default()
            .push(id.clone());

        for tag in tags {
            self.by_tag.entry(tag).or_default().push(id.clone());
        }

        self.assets.insert(id, entry);
    }

    /// Gets an asset entry by ID
    pub fn get(&self, id: &str) -> Option<&AssetEntry> {
        self.assets.get(id)
    }

    /// Gets an asset entry mutably
    pub fn get_mut(&mut self, id: &str) -> Option<&mut AssetEntry> {
        self.assets.get_mut(id)
    }

    /// Returns all asset IDs
    pub fn all_ids(&self) -> Vec<&String> {
        self.assets.keys().collect()
    }

    /// Returns asset IDs for a category
    pub fn by_category(&self, category: AssetCategory) -> Vec<&String> {
        self.by_category
            .get(&category)
            .map(|v| v.iter().collect())
            .unwrap_or_default()
    }

    /// Returns asset IDs with a tag
    pub fn by_tag(&self, tag: &str) -> Vec<&String> {
        self.by_tag
            .get(tag)
            .map(|v| v.iter().collect())
            .unwrap_or_default()
    }

    /// Sets the base assets directory
    pub fn set_assets_dir(&mut self, path: impl Into<PathBuf>) {
        self.assets_dir = Some(path.into());
    }

    /// Gets the base assets directory
    pub fn assets_dir(&self) -> Option<&PathBuf> {
        self.assets_dir.as_ref()
    }

    /// Resolves a relative asset path to an absolute path
    pub fn resolve_path(&self, relative: &str) -> Option<PathBuf> {
        self.assets_dir.as_ref().map(|dir| dir.join(relative))
    }

    /// Loads asset definitions from a directory (scans for asset.toml files)
    pub fn load_from_directory(&mut self, dir: impl AsRef<Path>) -> Result<(), AssetError> {
        self.set_assets_dir(dir.as_ref());

        for entry in WalkDir::new(dir.as_ref())
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name() == "asset.toml" || e.file_name() == "asset.json")
        {
            let content = std::fs::read_to_string(entry.path())?;
            let asset_entry: AssetEntry = if entry.path().extension().map_or(false, |e| e == "toml") {
                toml::from_str(&content)?
            } else {
                serde_json::from_str(&content)?
            };
            let id = entry
                .path()
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();
            self.register(id, asset_entry);
        }

        Ok(())
    }

    /// Preloads all assets marked for preloading
    pub fn preload_all(&self, asset_server: &AssetServer) {
        for (id, entry) in &self.assets {
            if entry.preload {
                asset_server.load(entry.asset_path());
                debug!("Preloaded asset: {}", id);
            }
        }
    }
}

/// Plugin for asset management
#[derive(Default)]
pub struct NwAssetsPlugin;

impl Plugin for NwAssetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AssetRegistry>()
            .add_systems(Startup, setup_asset_registry);
    }
}

/// Sets up the asset registry on startup
fn setup_asset_registry(mut registry: ResMut<AssetRegistry>) {
    // Try to find and load the assets directory
    let assets_dir = find_assets_directory();
    if let Err(e) = registry.load_from_directory(&assets_dir) {
        warn!("Failed to load asset registry from {}: {}", assets_dir.display(), e);
    }
    registry.set_assets_dir(assets_dir);
}

/// Locates the assets directory
fn find_assets_directory() -> PathBuf {
    let mut candidates = Vec::new();

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("assets"));
        candidates.push(cwd.join("../assets"));
        candidates.push(cwd.join("../../assets"));
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..6 {
            if let Some(parent) = dir {
                candidates.push(parent.join("assets"));
                dir = parent.parent();
            }
        }
    }

    for candidate in candidates {
        if candidate.join("models/library.glb").is_file() {
            return candidate;
        }
    }

    // Fallback to ./assets
    std::env::current_dir().unwrap_or_default().join("assets")
}

/// Helper trait for loading assets with configuration
pub trait AssetLoaderExt {
    /// Loads a GLTF scene with the given configuration
    fn load_gltf_scene(&self, path: &str, config: AssetLoadConfig) -> Handle<WorldAsset>;
    /// Loads a GLTF model with the given configuration
    fn load_gltf(&self, path: &str, config: AssetLoadConfig) -> Handle<Gltf>;
    /// Loads an audio source
    fn load_audio(&self, path: &str) -> Handle<AudioSource>;
    /// Loads an image
    fn load_image(&self, path: &str) -> Handle<Image>;
    /// Loads a shader
    fn load_shader(&self, path: &str) -> Handle<Shader>;
}

impl AssetLoaderExt for AssetServer {
    fn load_gltf_scene(&self, path: &str, config: AssetLoadConfig) -> Handle<WorldAsset> {
        let mut loader = self.load_builder();
        if let Some(settings) = config.gltf_settings {
            loader = loader.with_settings(settings);
        } else {
            let mut settings = GltfLoaderSettings::default();
            settings.load_cameras = config.load_cameras;
            loader = loader.with_settings(settings);
        }
        loader.load(GltfAssetLabel::Scene(0).from_asset(path))
    }

    fn load_gltf(&self, path: &str, config: AssetLoadConfig) -> Handle<Gltf> {
        let mut loader = self.load_builder();
        if let Some(settings) = config.gltf_settings {
            loader = loader.with_settings(settings);
        } else {
            let mut settings = GltfLoaderSettings::default();
            settings.load_cameras = config.load_cameras;
            loader = loader.with_settings(settings);
        }
        loader.load(path)
    }

    fn load_audio(&self, path: &str) -> Handle<AudioSource> {
        self.load(path)
    }

    fn load_image(&self, path: &str) -> Handle<Image> {
        self.load(path)
    }

    fn load_shader(&self, path: &str) -> Handle<Shader> {
        self.load(path)
    }
}

/// A handle to a loaded world asset (GLTF scene)
#[derive(Asset, TypePath, Debug, Clone)]
pub struct WorldAsset {
    pub scene: Handle<Scene>,
    pub gltf: Handle<Gltf>,
}

/// System to apply scale transforms to spawned WorldAssets
pub fn apply_asset_scale(
    mut commands: Commands,
    query: Query<(Entity, &WorldAssetRoot, &Transform), Added<WorldAssetRoot>>,
    world_assets: Res<Assets<WorldAsset>>,
    scenes: Res<Assets<Scene>>,
) {
    for (entity, root, transform) in &query {
        if let Some(world_asset) = world_assets.get(&root.0) {
            if let Some(scene) = scenes.get(&world_asset.scene) {
                // Apply the scale from the root transform to all children
                // This is handled by Bevy's hierarchy automatically
                // but we can add additional logic here if needed
                commands.entity(entity).insert(AssetScaleApplied);
            }
        }
    }
}

/// Marker component indicating asset scale has been applied
#[derive(Component)]
pub struct AssetScaleApplied;

/// Root component for world assets
#[derive(Component, Debug, Clone)]
pub struct WorldAssetRoot(pub Handle<WorldAsset>);

/// Extension trait for commands to spawn assets with configuration
pub trait SpawnAssetExt {
    /// Spawns a GLTF scene with scale configuration
    fn spawn_gltf_scene(
        &mut self,
        asset_server: &AssetServer,
        path: &str,
        config: AssetLoadConfig,
    ) -> EntityCommands;
    /// Spawns a GLTF model with scale configuration
    fn spawn_gltf(
        &mut self,
        asset_server: &AssetServer,
        path: &str,
        config: AssetLoadConfig,
    ) -> EntityCommands;
}

impl<'w, 's, 'a> SpawnAssetExt for Commands<'w, 's, 'a> {
    fn spawn_gltf_scene(
        &mut self,
        asset_server: &AssetServer,
        path: &str,
        config: AssetLoadConfig,
    ) -> EntityCommands {
        let scene_handle = asset_server.load_gltf_scene(path, config.clone());
        let gltf_handle = asset_server.load_gltf(path, config.clone());

        let world_asset = WorldAsset {
            scene: scene_handle,
            gltf: gltf_handle,
        };

        let world_asset_handle = self.spawn(WorldAssetRoot(asset_server.add(world_asset))).id();

        self.entity(world_asset_handle)
            .insert(Transform::from_scale(config.scale))
    }

    fn spawn_gltf(
        &mut self,
        asset_server: &AssetServer,
        path: &str,
        config: AssetLoadConfig,
    ) -> EntityCommands {
        let gltf_handle = asset_server.load_gltf(path, config.clone());

        self.spawn((
            WorldAssetRoot(
                asset_server.add(WorldAsset {
                    scene: asset_server.load_gltf_scene(path, config.clone()),
                    gltf: gltf_handle.clone(),
                }),
            ),
            Transform::from_scale(config.scale),
        ))
    }
}

/// Predefined asset IDs for common game assets
pub mod predefined {
    use super::*;

    /// Player character model
    pub const PLAYER_MODEL: &str = "player_model";
    /// Floor model
    pub const FLOOR_MODEL: &str = "floor_model";
    /// Wood house model
    pub const WOOD_HOUSE: &str = "wood_house";
    /// Viking character model
    pub const VIKING_RIGGED: &str = "viking_rigged";
    /// Library model (testing)
    pub const LIBRARY: &str = "library";

    /// Registers all predefined assets in the registry
    pub fn register_all(registry: &mut AssetRegistry) {
        registry.register(
            PLAYER_MODEL,
            AssetEntry::new("models/characters/viking-rigged.glb", AssetCategory::Models)
                .with_name("Player Character")
                .with_description("Rigged viking character with animations")
                .with_scale(Vec3::splat(1.0))
                .with_tag("character")
                .with_tag("animated")
                .preload(),
        );

        registry.register(
            FLOOR_MODEL,
            AssetEntry::new("models/floor.glb", AssetCategory::Models)
                .with_name("World Floor")
                .with_description("Base floor mesh for physics collision")
                .with_scale(Vec3::splat(300.0))
                .with_tag("environment")
                .with_tag("physics")
                .preload(),
        );

        registry.register(
            WOOD_HOUSE,
            AssetEntry::new("models/WoodHouse.glb", AssetCategory::Models)
                .with_name("Wood House")
                .with_description("Detailed wooden house structure")
                .with_scale(Vec3::splat(2.3))
                .with_tag("building")
                .with_tag("midgard"),
        );

        registry.register(
            VIKING_RIGGED,
            AssetEntry::new("models/characters/viking-rigged.glb", AssetCategory::Models)
                .with_name("Viking Rigged")
                .with_description("Fully rigged viking character")
                .with_scale(Vec3::splat(1.0))
                .with_tag("character")
                .with_tag("npc"),
        );

        registry.register(
            LIBRARY,
            AssetEntry::new("models/library.glb", AssetCategory::Models)
                .with_name("Library")
                .with_description("Test library model")
                .with_scale(Vec3::splat(1.0))
                .with_tag("test"),
        );

        // Audio assets
        registry.register(
            "menu_music_1",
            AssetEntry::new("audio/music/1514566_Creo---Marine-Snow.mp3", AssetCategory::Audio)
                .with_name("Marine Snow")
                .with_description("Menu background music")
                .with_tag("music")
                .with_tag("menu")
                .preload(),
        );

        registry.register(
            "menu_music_2",
            AssetEntry::new("audio/music/768489_Spaze---Dreams.mp3", AssetCategory::Audio)
                .with_name("Dreams")
                .with_description("Menu background music")
                .with_tag("music")
                .with_tag("menu")
                .preload(),
        );

        // Shaders
        registry.register(
            "house_wood_shader",
            AssetEntry::new("shaders/house_wood.wesl", AssetCategory::Shaders)
                .with_name("House Wood Shader")
                .with_description("Custom shader for wood house materials")
                .with_tag("material")
                .with_tag("building"),
        );

        registry.register(
            "water_shader",
            AssetEntry::new("shaders/water.wesl", AssetCategory::Shaders)
                .with_name("Water Shader")
                .with_description("Water surface shader")
                .with_tag("material")
                .with_tag("environment"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asset_entry_creation() {
        let entry = AssetEntry::new("models/test.glb", AssetCategory::Models)
            .with_name("Test Model")
            .with_scale(Vec3::splat(2.0))
            .with_tag("test");

        assert_eq!(entry.path, "models/test.glb");
        assert_eq!(entry.category, AssetCategory::Models);
        assert_eq!(entry.name, Some("Test Model".to_string()));
        assert_eq!(entry.default_scale, Some(Vec3::splat(2.0)));
        assert_eq!(entry.tags, vec!["test"]);
    }

    #[test]
    fn test_asset_registry() {
        let mut registry = AssetRegistry::new();
        let entry = AssetEntry::new("models/test.glb", AssetCategory::Models).with_tag("building");

        registry.register("test_model", entry);

        assert!(registry.get("test_model").is_some());
        assert_eq!(registry.by_category(AssetCategory::Models).len(), 1);
        assert_eq!(registry.by_tag("building").len(), 1);
    }

    #[test]
    fn test_asset_load_config() {
        let config = AssetLoadConfig::with_scale(2.0).no_cameras();
        assert_eq!(config.scale, Vec3::splat(2.0));
        assert!(!config.load_cameras);
    }
}