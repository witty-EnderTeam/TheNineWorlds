pub mod host;
pub mod manifest;
pub mod runtime;
pub mod ui;

include!(concat!(env!("OUT_DIR"), "/stable_ids.rs"));

use crate::host::{
    HostCommandQueue, ModObjectVisibility, apply_entity_overrides, apply_host_commands,
};
use crate::runtime::{
    ModAction, PendingModActions, default_mods_dir, flush_pending_mod_actions,
    process_pending_mod_actions,
};
use crate::ui::ModUiPlugin;
use bevy::app::App;
use bevy::prelude::*;
use nw_core::ModEntityOverrides;
use std::path::PathBuf;

pub use crate::host::{GameHost, ModSpawnedEntity, create_game_context};
pub use crate::runtime::ModManager;
pub use nw_mod_api::GameContext;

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

/// Raw App pointer storage for game host initialization
#[derive(Resource)]
pub struct GameAppPtr(pub *mut std::ffi::c_void);
unsafe impl Send for GameAppPtr {}
unsafe impl Sync for GameAppPtr {}

pub struct ModLoaderPlugin;

impl Plugin for ModLoaderPlugin {
    fn build(&self, app: &mut App) {
        let config = app
            .world()
            .get_resource::<ModLoaderConfig>()
            .cloned()
            .unwrap_or_default();

        let mut manager = ModManager::new(config.mods_directory.clone());
        let host_commands = HostCommandQueue::default();
        manager.set_host(GameHost::new(host_commands.clone()));

        let mut pending = PendingModActions::default();
        if config.auto_load_enabled {
            pending.push(ModAction::LoadAllEnabled);
        }

        app.insert_resource(config)
            .insert_resource(manager)
            .insert_resource(host_commands)
            .init_resource::<ModObjectVisibility>()
            .init_resource::<ModEntityOverrides>()
            .insert_resource(pending)
            .insert_resource(GameAppPtr(std::ptr::null_mut()))
            .add_plugins(StableObjectIdsPlugin)
            .add_plugins(ModUiPlugin)
            .add_systems(
                Update,
                (
                    process_pending_mod_actions,
                    apply_host_commands,
                    apply_entity_overrides,
                )
                    .chain(),
            );
    }

    fn finish(&self, app: &mut App) {
        flush_pending_mod_actions(app);
    }
}
