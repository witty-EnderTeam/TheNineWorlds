use crate::physics_state::{PlayerPhysics, WorldNeedsReload};
use bevy::{
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
};
use nw_core::{AvatarBone, AvatarPart, NineWorld, PlayerCamera, WorldState};
use nw_midgardr::WorldEntity;

pub fn setup_scene(
    mut initialized: Local<bool>,
    commands: Commands,
    meshes: ResMut<Assets<Mesh>>,
    materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
) {
    if *initialized && world_state.travel_request.is_none() {
        return;
    }
    *initialized = true;
    spawn_world_scene(commands, meshes, materials, world_state, asset_server);
}

/// Handles world travel requests from the teleport menu.
pub fn handle_world_travel(
    mut world_state: ResMut<WorldState>,
    mut world_needs_reload: ResMut<WorldNeedsReload>,
    mut physics: ResMut<PlayerPhysics>,
) {
    let Some(target_world) = world_state.travel_request.take() else {
        return;
    };

    if target_world == world_state.current_world {
        return;
    }

    let Ok(current_pos) = physics.0.player_position() else {
        return;
    };

    let spawn_pos = glam::Vec3::new(current_pos.x, current_pos.y, current_pos.z);

    if let Err(e) = physics.0.teleport(spawn_pos) {
        error!("Failed to teleport player for world travel: {}", e);
        return;
    }

    world_state.current_world = target_world;
    world_needs_reload.pending = Some(target_world);
}

/// Despawns all entities tagged with WorldEntity and spawns the new world scene.
pub fn despawn_and_reload_system(
    mut commands: Commands,
    mut world_needs_reload: ResMut<WorldNeedsReload>,
    world_entities: Query<Entity, With<WorldEntity>>,
    world_state: Res<WorldState>,
    meshes: ResMut<Assets<Mesh>>,
    materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
) {
    let Some(_target_world) = world_needs_reload.pending.take() else {
        return;
    };

    for entity in &world_entities {
        commands.entity(entity).despawn();
    }

    spawn_world_scene(commands, meshes, materials, world_state, asset_server);

    info!("Despawned old world entities and spawned new world scene");
}

/// Spawns the scene for the current world with world-specific atmospheric settings.
pub fn spawn_world_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
) {
    match world_state.current_world {
        NineWorld::Midgard => {
            commands.insert_resource(bevy::light::GlobalAmbientLight {
                color: Color::srgb(0.32, 0.42, 0.55),
                brightness: 260.0,
                ..default()
            });
            commands.insert_resource(ClearColor(Color::srgb(0.12, 0.16, 0.24)));
        }
        NineWorld::Asgard => {
            commands.insert_resource(bevy::light::GlobalAmbientLight {
                color: Color::srgb(0.95, 0.88, 0.72),
                brightness: 420.0,
                ..default()
            });
            commands.insert_resource(ClearColor(Color::srgb(0.65, 0.58, 0.48)));
        }
        _ => {}
    }

    nw_midgardr::spawn_scene(&mut commands, &mut meshes, &mut materials, &asset_server);
    spawn_midgard_player_scene(&mut commands, &mut meshes, &mut materials);
}

/// Spawns the player camera and avatar used in the Midgardr scene.
fn spawn_midgard_player_scene(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 3.6, 12.8).looking_at(Vec3::new(0.0, 1.2, 8.0), Vec3::Y),
        DistanceFog {
            color: Color::srgba(0.18, 0.25, 0.32, 1.0),
            directional_light_color: Color::srgba(0.98, 0.88, 0.68, 0.5),
            directional_light_exponent: 12.0,
            falloff: FogFalloff::Linear {
                start: 18.0,
                end: 90.0,
            },
        },
        PlayerCamera,
        WorldEntity,
    ));

    let tunic_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.28, 0.38),
        perceptual_roughness: 0.8,
        ..default()
    });
    let skin_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.70, 0.56),
        perceptual_roughness: 0.6,
        ..default()
    });
    let cowl_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.20, 0.25),
        perceptual_roughness: 0.9,
        ..default()
    });
    let trousers_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.16, 0.20),
        perceptual_roughness: 0.85,
        ..default()
    });
    let amulet_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.66, 0.28),
        metallic: 0.8,
        perceptual_roughness: 0.3,
        ..default()
    });

    macro_rules! spawn_part {
        ($mesh:expr, $mat:expr, $offset:expr, $bone:expr) => {
            commands.spawn((
                Mesh3d(meshes.add($mesh)),
                MeshMaterial3d($mat),
                Transform::default(),
                AvatarPart {
                    offset: $offset,
                    bone: $bone,
                },
                WorldEntity,
            ));
        };
    }

    spawn_part!(
        Cylinder::new(0.32, 0.75),
        tunic_mat.clone(),
        Vec3::new(0.0, 0.05, 0.0),
        AvatarBone::Torso
    );
    spawn_part!(
        Sphere::new(0.22),
        skin_mat,
        Vec3::new(0.0, 0.70, 0.0),
        AvatarBone::Head
    );
    spawn_part!(
        Sphere::new(0.25),
        cowl_mat,
        Vec3::new(0.0, 0.74, -0.04),
        AvatarBone::Cowl
    );
    spawn_part!(
        Cylinder::new(0.12, 0.05),
        amulet_mat,
        Vec3::new(0.0, 0.35, 0.32),
        AvatarBone::Torso
    );
    spawn_part!(
        Cylinder::new(0.10, 0.65),
        tunic_mat.clone(),
        Vec3::new(-0.42, 0.08, 0.0),
        AvatarBone::LeftArm
    );
    spawn_part!(
        Cylinder::new(0.10, 0.65),
        tunic_mat,
        Vec3::new(0.42, 0.08, 0.0),
        AvatarBone::RightArm
    );
    spawn_part!(
        Cylinder::new(0.13, 0.68),
        trousers_mat.clone(),
        Vec3::new(-0.16, -0.58, 0.0),
        AvatarBone::LeftLeg
    );
    spawn_part!(
        Cylinder::new(0.13, 0.68),
        trousers_mat,
        Vec3::new(0.16, -0.58, 0.0),
        AvatarBone::RightLeg
    );
}
