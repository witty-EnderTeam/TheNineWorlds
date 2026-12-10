pub mod manifest;
pub mod runtime;
pub mod ui;

use crate::runtime::{
    ModAction, ModManager, PendingModActions, default_mods_dir, flush_pending_mod_actions,
};
use crate::ui::ModUiPlugin;
use bevy::prelude::*;
use std::path::PathBuf;

#[derive(Resource, Clone)]
pub struct ModLoaderConfig {
    pub mods_directory: PathBuf,
    pub auto_load_enabled: bool,
}

impl Default for ModLoaderConfig {
    fn default() -> Self {
        Self {
            mods_directory: default_mods_dir(),
            auto_load_enabled: true,
        }
    }
}

pub struct ModLoaderPlugin;

impl Plugin for ModLoaderPlugin {
    fn build(&self, app: &mut App) {
        let config = app
            .world()
            .get_resource::<ModLoaderConfig>()
            .cloned()
            .unwrap_or_default();

        let mut manager = ModManager::new(config.mods_directory.clone());
        if let Err(err) = manager.discover_mods() {
            warn!("Initial mod discovery failed: {err:#}");
        }

        let mut pending = PendingModActions::default();
        if config.auto_load_enabled {
            pending.push(ModAction::LoadAllEnabled);
        }

        app.insert_resource(config)
            .insert_resource(manager)
            .insert_resource(pending)
            .add_plugins(ModUiPlugin);
    }

    fn finish(&self, app: &mut App) {
        flush_pending_mod_actions(app);
    }
}