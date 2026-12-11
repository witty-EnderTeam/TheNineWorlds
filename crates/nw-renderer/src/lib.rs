pub mod movement;
pub mod physics_state;
pub mod scene;

pub use movement::{animate_avatar, control_camera, detect_interactions, flicker_fire_light};
pub use physics_state::{
    AvatarAnimation, CameraLook, FireLight, PhysicsSettings, PlayerPhysics, WorldNeedsReload,
    get_settings_path,
};
pub use scene::{despawn_and_reload_system, handle_world_travel, setup_scene, spawn_world_scene};

use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use nw_core::{ActiveInteraction, PlayerStats, RuneKnowledge, WorldState};
use nw_midgardr::MidgardrPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GameControlSet;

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
            .insert_resource(PhysicsSettings::load_or_default())
            .add_systems(Update, movement::control_camera.in_set(GameControlSet))
            .add_systems(Update, movement::animate_avatar.in_set(GameControlSet))
            .add_systems(Update, movement::flicker_fire_light.in_set(GameControlSet))
            .add_systems(Update, movement::detect_interactions.in_set(GameControlSet))
            .add_systems(Update, handle_world_travel.in_set(GameControlSet))
            .add_systems(Update, despawn_and_reload_system.in_set(GameControlSet));
    }
}
