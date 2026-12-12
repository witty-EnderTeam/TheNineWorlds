pub mod movement;
pub mod physics_state;
pub mod scene;

pub use movement::{animate_avatar, control_camera, detect_interactions, flicker_fire_light};
pub use physics_state::{
    AvatarAnimation, CameraLook, FireLight, PhysicsSettings, PlayerCameraMode, PlayerPhysics,
    WorldNeedsReload, PlayerRespawn, get_settings_path,
};
pub use scene::{despawn_and_reload_system, handle_world_travel, setup_scene, spawn_world_scene};

use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use nw_core::{ActiveInteraction, PlayerStats, RuneKnowledge, WorldState};
use nw_midgardr::MidgardrPlugin;

/// System set for gameplay systems (camera, movement, physics, interactions).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GameControlSet;

/// Main renderer plugin: scene setup, player, camera, physics, world travel.
pub struct NineWorldsPlugin;

impl Plugin for NineWorldsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default())
            .add_plugins(MidgardrPlugin)
            .insert_resource(
                PlayerPhysics::new()
                    .unwrap_or_else(|error| panic!("Failed to initialize player physics: {error}")),
            )
            .init_resource::<CameraLook>()
            .init_resource::<AvatarAnimation>()
            .init_resource::<physics_state::PhysicsClock>()
            .init_resource::<PlayerStats>()
            .init_resource::<ActiveInteraction>()
            .init_resource::<RuneKnowledge>()
            .init_resource::<WorldState>()
            .init_resource::<WorldNeedsReload>()
            .init_resource::<PlayerRespawn>()
            .insert_resource(PhysicsSettings::load_or_default())
            .add_systems(Startup, scene::setup_player_animations)
            .add_systems(
                Update,
                (
                    movement::control_camera,
                    movement::animate_avatar,
                    scene::update_player_animation,
                    movement::flicker_fire_light,
                    movement::detect_interactions,
                    handle_world_travel,
                    despawn_and_reload_system,
                )
                    .chain()
                    .in_set(GameControlSet),
            );
    }
}

// Renderer plugin: configures physics, camera, movement, scene setup, and world travel.
