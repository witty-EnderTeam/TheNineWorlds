pub mod movement;
pub mod physics_state;
pub mod scene;
pub mod water;

include!(concat!(env!("OUT_DIR"), "/stable_ids.rs"));

pub use movement::{animate_avatar, control_camera, detect_interactions, flicker_fire_light};
pub use physics_state::{
    AvatarAnimation, CameraLook, FireLight, GodmodeFlight, MovementModifiers, PhysicsSettings,
    PlayerCameraMode, PlayerPhysics, PlayerRespawn, get_settings_path,
};
#[cfg(debug_assertions)]
pub use physics_state::{GODMODE, godmode_enabled};
pub use scene::{despawn_world_scene, spawn_world_scene, update_floor_physics_from_gltf};
pub use water::{WaterMaterial, WaterTime, apply_water_material, update_water_time};

use bevy::prelude::*;
use nw_core::{ActiveInteraction, Mana, PlayerStats, RuneKnowledge, WorldState};
use nw_midgardr::MidgardrPlugin;

/// System set for gameplay systems (camera, movement, physics, interactions).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GameControlSet;

/// Main renderer plugin: scene setup, player, camera, physics, world travel.
pub struct NineWorldsPlugin;

impl Plugin for NineWorldsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MidgardrPlugin)
            .add_plugins(nw_core::StableObjectIdsPlugin)
            .add_plugins(StableObjectIdsPlugin)
            .init_asset::<water::WaterMaterial>()
            .insert_resource(
                PlayerPhysics::new()
                    .unwrap_or_else(|error| panic!("Failed to initialize player physics: {error}")),
            )
            .init_resource::<CameraLook>()
            .init_resource::<AvatarAnimation>()
            .init_resource::<physics_state::PhysicsClock>()
            .init_resource::<physics_state::MovementModifiers>()
            .init_resource::<PlayerStats>()
            .init_resource::<Mana>()
            .init_resource::<ActiveInteraction>()
            .init_resource::<RuneKnowledge>()
            .init_resource::<WorldState>()
            .init_resource::<PlayerRespawn>()
            .init_resource::<nw_core::ChatState>()
            .init_resource::<water::WaterTime>()
            .init_resource::<scene::SpawnedWorld>()
            .init_resource::<physics_state::GodmodeFlight>()
            .insert_resource(PhysicsSettings::load_or_default());

        app.add_systems(Startup, scene::setup_player_animations)
            .add_systems(Update, movement::control_camera.in_set(GameControlSet))
            .add_systems(
                Update,
                scene::update_player_animation
                    .after(movement::control_camera)
                    .in_set(GameControlSet),
            )
            .add_systems(Update, movement::flicker_fire_light.in_set(GameControlSet))
            .add_systems(Update, movement::detect_interactions.in_set(GameControlSet))
            .add_systems(Update, scene::setup_scene.in_set(GameControlSet))
            .add_systems(
                Update,
                scene::update_floor_physics_from_gltf.in_set(GameControlSet),
            )
            .add_systems(Update, scene::apply_render_settings.in_set(GameControlSet))
            .add_systems(Update, water::update_water_time.in_set(GameControlSet))
            .add_systems(Update, water::apply_water_material.in_set(GameControlSet))
            .add_systems(
                Update,
                movement::animate_avatar
                    .after(movement::control_camera)
                    .in_set(GameControlSet),
            );
    }
}
