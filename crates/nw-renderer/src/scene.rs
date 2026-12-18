#![allow(clippy::too_many_arguments)]

use crate::physics_state::{PlayerPhysics, REST_ANIMATION_RESET_SECONDS, WorldNeedsReload};
use crate::{boat, water};
use bevy::{
    mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use bevy_gltf::{Gltf, GltfMesh};
use nw_core::{
    Interactable, InteractableKind, NineWorld, PlayerCamera, StableObjectId,
    WORLD_PILLAR_OBJECT_ID, WorldState,
};
use nw_midgardr::WorldEntity;
use oxijolt::prelude::math::Vec3 as PhysicsVec3;
use std::time::Duration;

const PLAYER_MODEL_PATH: &str = "models/characters/viking-rigged.glb";
// Relative to `assets/` -> `assets/models/floor.glb`
const FLOOR_MODEL_PATH: &str = "models/floor.glb";

#[derive(Resource, Clone)]
pub struct PlayerAnimationRig {
    graph: Handle<AnimationGraph>,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
}

#[derive(Component)]
pub struct PlayerModelRoot;

#[derive(Component)]
pub struct PlayerModelPart;

#[derive(Component, Clone)]
struct PlayerAnimationSetup {
    graph: Handle<AnimationGraph>,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
}

#[derive(Component)]
pub struct FloorModelAsset {
    gltf: Handle<Gltf>,
    applied_exact_shape: bool,
}

#[derive(Component)]
pub(crate) struct PlayerAnimationController {
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
    current: LocomotionAnimation,
    paused: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LocomotionAnimation {
    Idle,
    Walk,
    Run,
}

#[derive(Resource, Default)]
pub(crate) struct SpawnedWorld {
    world: Option<NineWorld>,
    location_revision: u64,
}

pub fn setup_player_animations(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let mut graph = AnimationGraph::new();
    let root = graph.root;
    let walk = graph.add_clip(
        asset_server.load(GltfAssetLabel::Animation(0).from_asset(PLAYER_MODEL_PATH)),
        1.0,
        root,
    );
    let run = graph.add_clip(
        asset_server.load(GltfAssetLabel::Animation(1).from_asset(PLAYER_MODEL_PATH)),
        1.0,
        root,
    );

    commands.insert_resource(PlayerAnimationRig {
        graph: graphs.add(graph),
        walk,
        run,
    });
}

pub(crate) fn setup_scene(
    mut spawned_world: Local<SpawnedWorld>,
    mut commands: Commands,
    world_entities: Query<Entity, With<WorldEntity>>,
    mut physics: ResMut<PlayerPhysics>,
    meshes: ResMut<Assets<Mesh>>,
    materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
    player_animation_rig: Res<PlayerAnimationRig>,
    boat_routes: Res<boat::BoatRoutes>,
) {
    let player_position = world_state.player_position;
    let location_revision = world_state.location_revision;
    if spawned_world.world == Some(player_position.world)
        && spawned_world.location_revision == world_state.location_revision
    {
        return;
    }

    if let Err(error) = physics.0.teleport(player_position.as_vec3()) {
        error!(
            "Could not move player to {} spawn position: {error}",
            player_position.world.name()
        );
        return;
    }

    for entity in &world_entities {
        commands.entity(entity).despawn();
    }

    spawn_world_scene(
        commands,
        meshes,
        materials,
        world_state,
        asset_server,
        player_animation_rig,
        boat_routes,
        physics,
    );
    spawned_world.world = Some(player_position.world);
    spawned_world.location_revision = location_revision;
}

/// Handles world travel requests from the teleport menu.
pub fn handle_world_travel(mut world_state: ResMut<WorldState>, physics: Res<PlayerPhysics>) {
    let Some(target_world) = world_state.travel_request.take() else {
        return;
    };

    if target_world == world_state.player_position.world {
        return;
    }

    match physics.0.player_position() {
        Ok(position) => world_state.remember_position(position),
        Err(error) => {
            error!("Could not read player position before world travel: {error}");
            return;
        }
    }
    world_state.switch_world(target_world);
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
    player_animation_rig: Res<PlayerAnimationRig>,
    boat_routes: Res<boat::BoatRoutes>,
    physics: ResMut<PlayerPhysics>,
) {
    let Some(_target_world) = world_needs_reload.pending.take() else {
        return;
    };

    for entity in &world_entities {
        commands.entity(entity).despawn();
    }

    spawn_world_scene(
        commands,
        meshes,
        materials,
        world_state,
        asset_server,
        player_animation_rig,
        boat_routes,
        physics,
    );

    info!("Despawned old world entities and spawned new world scene");
}

/// Spawns the scene for the current world with world-specific atmospheric settings.
pub fn spawn_world_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
    player_animation_rig: Res<PlayerAnimationRig>,
    boat_routes: Res<boat::BoatRoutes>,
    mut physics: ResMut<PlayerPhysics>,
) {
    let world = world_state.player_position.world;
    let palette = realm_palette(world);
    commands.insert_resource(bevy::light::GlobalAmbientLight {
        color: palette.ambient,
        brightness: palette.ambient_brightness,
        ..default()
    });
    commands.insert_resource(ClearColor(palette.sky));

    if let Err(error) = physics.0.clear_floor() {
        error!("Could not clear previous floor collider before spawning scene: {error}");
    }
    spawn_floor(&mut commands, &asset_server, &palette);

    // Then spawn world-specific environment elements
    if world == NineWorld::Midgard {
        nw_midgardr::spawn_scene(&mut commands, &mut meshes, &mut materials, &asset_server);
    } else {
        spawn_realm_environment_elements(
            &mut commands,
            &mut meshes,
            &mut materials,
            &asset_server,
            &palette,
        );
    }

    spawn_spawnpoint_marker(&mut commands, &mut meshes, &mut materials, world, &palette);
    spawn_traveler_pillar(&mut commands, &mut meshes, &mut materials, world, &palette);
    spawn_sculpted_figure(&mut commands, &mut meshes, &mut materials, world, &palette);

    // Spawn water planes for boat-accessible worlds
    if matches!(
        world,
        NineWorld::Midgard | NineWorld::Niflheim | NineWorld::Jotunheim | NineWorld::Helheim
    ) {
        water::spawn_water_plane(
            &mut commands,
            &mut meshes,
            Vec3::new(0.0, 0.0, 0.0),
            Vec2::new(200.0, 200.0),
        );
    }

    // Spawn boats and docks for boat-accessible worlds
    if matches!(
        world,
        NineWorld::Midgard | NineWorld::Niflheim | NineWorld::Jotunheim | NineWorld::Helheim
    ) {
        boat::spawn_boats(
            &mut commands,
            &mut meshes,
            &mut materials,
            &world_state,
            &boat_routes,
        );
        boat::spawn_boat_docks(
            &mut commands,
            &mut meshes,
            &mut materials,
            &world_state,
            &boat_routes,
        );
    }

    spawn_player_scene(
        &mut commands,
        &asset_server,
        &player_animation_rig,
        &world_state,
        &palette,
    );
}

#[derive(Clone, Copy)]
struct RealmPalette {
    sky: Color,
    ambient: Color,
    ambient_brightness: f32,
    fog: Color,
    stone: Color,
    figure: Color,
    accent: Color,
}

fn realm_palette(world: NineWorld) -> RealmPalette {
    match world {
        NineWorld::Midgard => RealmPalette {
            sky: Color::srgb(0.12, 0.16, 0.24),
            ambient: Color::srgb(0.32, 0.42, 0.55),
            ambient_brightness: 260.0,
            fog: Color::srgb(0.18, 0.25, 0.32),
            stone: Color::srgb(0.34, 0.32, 0.30),
            figure: Color::srgb(0.24, 0.22, 0.19),
            accent: Color::srgb(0.72, 0.52, 0.20),
        },
        NineWorld::Asgard => RealmPalette {
            sky: Color::srgb(0.65, 0.58, 0.48),
            ambient: Color::srgb(0.95, 0.88, 0.72),
            ambient_brightness: 420.0,
            fog: Color::srgb(0.48, 0.42, 0.33),
            stone: Color::srgb(0.64, 0.54, 0.36),
            figure: Color::srgb(0.30, 0.25, 0.20),
            accent: Color::srgb(0.90, 0.68, 0.24),
        },
        NineWorld::Vanaheim => RealmPalette {
            sky: Color::srgb(0.20, 0.36, 0.34),
            ambient: Color::srgb(0.54, 0.74, 0.60),
            ambient_brightness: 330.0,
            fog: Color::srgb(0.22, 0.39, 0.34),
            stone: Color::srgb(0.28, 0.39, 0.30),
            figure: Color::srgb(0.31, 0.20, 0.18),
            accent: Color::srgb(0.78, 0.48, 0.22),
        },
        NineWorld::Alfheim => RealmPalette {
            sky: Color::srgb(0.42, 0.51, 0.68),
            ambient: Color::srgb(0.80, 0.86, 0.98),
            ambient_brightness: 500.0,
            fog: Color::srgb(0.48, 0.56, 0.72),
            stone: Color::srgb(0.54, 0.60, 0.62),
            figure: Color::srgb(0.31, 0.29, 0.22),
            accent: Color::srgb(0.91, 0.78, 0.38),
        },
        NineWorld::Jotunheim => RealmPalette {
            sky: Color::srgb(0.24, 0.31, 0.40),
            ambient: Color::srgb(0.58, 0.66, 0.78),
            ambient_brightness: 250.0,
            fog: Color::srgb(0.30, 0.37, 0.46),
            stone: Color::srgb(0.37, 0.39, 0.41),
            figure: Color::srgb(0.24, 0.26, 0.30),
            accent: Color::srgb(0.60, 0.70, 0.82),
        },
        NineWorld::Nidavellir => RealmPalette {
            sky: Color::srgb(0.12, 0.10, 0.09),
            ambient: Color::srgb(0.58, 0.34, 0.18),
            ambient_brightness: 190.0,
            fog: Color::srgb(0.23, 0.16, 0.12),
            stone: Color::srgb(0.28, 0.26, 0.24),
            figure: Color::srgb(0.24, 0.24, 0.23),
            accent: Color::srgb(0.92, 0.42, 0.12),
        },
        NineWorld::Muspellheim => RealmPalette {
            sky: Color::srgb(0.29, 0.08, 0.04),
            ambient: Color::srgb(0.88, 0.27, 0.08),
            ambient_brightness: 270.0,
            fog: Color::srgb(0.36, 0.13, 0.08),
            stone: Color::srgb(0.27, 0.15, 0.11),
            figure: Color::srgb(0.25, 0.15, 0.12),
            accent: Color::srgb(1.0, 0.42, 0.05),
        },
        NineWorld::Niflheim => RealmPalette {
            sky: Color::srgb(0.16, 0.22, 0.31),
            ambient: Color::srgb(0.57, 0.72, 0.86),
            ambient_brightness: 220.0,
            fog: Color::srgb(0.35, 0.44, 0.53),
            stone: Color::srgb(0.48, 0.56, 0.61),
            figure: Color::srgb(0.28, 0.31, 0.35),
            accent: Color::srgb(0.58, 0.76, 0.88),
        },
        NineWorld::Helheim => RealmPalette {
            sky: Color::srgb(0.11, 0.13, 0.17),
            ambient: Color::srgb(0.38, 0.42, 0.48),
            ambient_brightness: 150.0,
            fog: Color::srgb(0.24, 0.28, 0.32),
            stone: Color::srgb(0.31, 0.33, 0.35),
            figure: Color::srgb(0.20, 0.21, 0.23),
            accent: Color::srgb(0.50, 0.61, 0.66),
        },
    }
}

fn spawn_floor(commands: &mut Commands, asset_server: &Res<AssetServer>, _palette: &RealmPalette) {
    let floor_gltf: Handle<Gltf> = asset_server.load(FLOOR_MODEL_PATH);
    commands.spawn((
        WorldAssetRoot(asset_server.load(GltfAssetLabel::Scene(0).from_asset(FLOOR_MODEL_PATH))),
        Transform::from_xyz(0.0, 0.0, 0.0),
        FloorModelAsset {
            gltf: floor_gltf,
            applied_exact_shape: false,
        },
        WorldEntity,
        Visibility::Visible,
    ));
}

fn extract_mesh_trimesh(mesh: &Mesh) -> Option<(Vec<PhysicsVec3>, Vec<[u32; 3]>)> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }

    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };

    if positions.is_empty() {
        return None;
    }

    let vertices: Vec<PhysicsVec3> = positions
        .iter()
        .map(|pos| PhysicsVec3::new(pos[0], pos[1], pos[2]))
        .collect();

    let mut triangles = Vec::new();
    match mesh.indices() {
        Some(Indices::U16(u16_indices)) => {
            for chunk in u16_indices.as_chunks::<3>().0 {
                let (i0, i1, i2) = (chunk[0] as usize, chunk[1] as usize, chunk[2] as usize);
                if i0 < vertices.len() && i1 < vertices.len() && i2 < vertices.len() {
                    triangles.push([i0 as u32, i1 as u32, i2 as u32]);
                }
            }
        }
        Some(Indices::U32(u32_indices)) => {
            for chunk in u32_indices.as_chunks::<3>().0 {
                let (i0, i1, i2) = (chunk[0] as usize, chunk[1] as usize, chunk[2] as usize);
                if i0 < vertices.len() && i1 < vertices.len() && i2 < vertices.len() {
                    triangles.push([i0 as u32, i1 as u32, i2 as u32]);
                }
            }
        }
        None => {
            let indices: Vec<u32> = (0..vertices.len() as u32).collect();
            for chunk in indices.as_chunks::<3>().0 {
                triangles.push([chunk[0], chunk[1], chunk[2]]);
            }
        }
    }

    if triangles.is_empty() {
        None
    } else {
        Some((vertices, triangles))
    }
}

fn extract_gltf_trimesh(
    gltf: &Gltf,
    gltf_meshes: &Assets<GltfMesh>,
    meshes: &Assets<Mesh>,
) -> Option<(Vec<PhysicsVec3>, Vec<[u32; 3]>)> {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();

    for gltf_mesh_handle in &gltf.meshes {
        let gltf_mesh = gltf_meshes.get(gltf_mesh_handle)?;
        for primitive in &gltf_mesh.primitives {
            let mesh = meshes.get(&primitive.mesh)?;
            let Some((mesh_verts, mesh_tris)) = extract_mesh_trimesh(mesh) else {
                continue;
            };
            let base_idx = vertices.len() as u32;
            vertices.extend(mesh_verts);
            for tri in mesh_tris {
                triangles.push([base_idx + tri[0], base_idx + tri[1], base_idx + tri[2]]);
            }
        }
    }

    if vertices.is_empty() || triangles.is_empty() {
        None
    } else {
        Some((vertices, triangles))
    }
}

/// Builds the exact static trimesh floor body once `assets/models/floor.glb` and its meshes finish loading.
pub fn update_floor_physics_from_gltf(
    mut physics: ResMut<PlayerPhysics>,
    gltf_assets: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    meshes: Res<Assets<Mesh>>,
    mut floor_query: Query<&mut FloorModelAsset>,
) {
    for mut floor in &mut floor_query {
        if floor.applied_exact_shape {
            continue;
        }
        let Some(gltf) = gltf_assets.get(&floor.gltf) else {
            continue;
        };
        let Some((vertices, triangles)) = extract_gltf_trimesh(gltf, &gltf_meshes, &meshes) else {
            continue;
        };

        match physics
            .0
            .set_floor_trimesh(&vertices, &triangles, Vec3::ZERO)
        {
            Ok(_floor_body_id) => {
                floor.applied_exact_shape = true;
                info!(
                    "Loaded exact floor physics from models/floor.glb ({} vertices, {} triangles)",
                    vertices.len(),
                    triangles.len()
                );
            }
            Err(error) => {
                error!("Failed to create floor physics trimesh from models/floor.glb: {error}");
                floor.applied_exact_shape = true;
            }
        }
    }
}

fn spawn_realm_environment_elements(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    _asset_server: &Res<AssetServer>,
    palette: &RealmPalette,
) {
    let stone_material = materials.add(StandardMaterial {
        base_color: palette.stone,
        perceptual_roughness: 0.88,
        ..default()
    });
    let glow_material = materials.add(StandardMaterial {
        base_color: palette.accent,
        emissive: palette.accent.into(),
        perceptual_roughness: 0.45,
        ..default()
    });

    for (index, x) in [-18.0_f32, -10.0, 10.0, 18.0].into_iter().enumerate() {
        let height = 3.5 + (index % 2) as f32 * 2.0;
        spawn_mesh(
            commands,
            meshes,
            &stone_material,
            Cylinder::new(1.1, height),
            Transform::from_xyz(x, height / 2.0, -9.0),
        );
    }
    spawn_mesh(
        commands,
        meshes,
        &glow_material,
        Sphere::new(0.7),
        Transform::from_xyz(0.0, 0.7, -12.0),
    );
}

fn spawn_spawnpoint_marker(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    world: NineWorld,
    palette: &RealmPalette,
) {
    let spawn = Vec3::from_array(world.spawn_position());
    let stone_material = materials.add(StandardMaterial {
        base_color: palette.stone,
        perceptual_roughness: 0.8,
        ..default()
    });
    let marker_material = materials.add(StandardMaterial {
        base_color: palette.accent,
        emissive: palette.accent.into(),
        metallic: 0.25,
        ..default()
    });
    let marker_position = spawn + Vec3::new(3.0, -0.65, 0.0);
    spawn_mesh(
        commands,
        meshes,
        &stone_material,
        Cylinder::new(1.0, 0.35),
        Transform::from_translation(marker_position),
    );
    spawn_mesh(
        commands,
        meshes,
        &marker_material,
        Cylinder::new(0.24, 0.14),
        Transform::from_translation(marker_position + Vec3::Y * 0.25),
    );
}

fn spawn_traveler_pillar(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    world: NineWorld,
    palette: &RealmPalette,
) {
    let pillar_material = materials.add(StandardMaterial {
        base_color: palette.stone,
        perceptual_roughness: 0.78,
        ..default()
    });
    let rune_material = materials.add(StandardMaterial {
        base_color: palette.accent,
        emissive: palette.accent.into(),
        ..default()
    });
    let position = Vec3::from_array(world.spawn_position()) + Vec3::new(2.2, 0.0, 0.0);

    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.42, 2.8))),
        MeshMaterial3d(pillar_material.clone()),
        Transform::from_translation(position + Vec3::Y * 1.4),
        StableObjectId::new(WORLD_PILLAR_OBJECT_ID),
        Interactable {
            kind: InteractableKind::YggdrasilPillar,
            title: "World-Tree Pillar",
            prompt: "Press E to open the nine-world gate.",
            range: 3.8,
        },
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(0.22))),
        MeshMaterial3d(rune_material),
        Transform::from_translation(position + Vec3::Y * 2.9),
        WorldEntity,
        StableObjectId::new(WORLD_PILLAR_OBJECT_ID),
    ));
}

fn spawn_sculpted_figure(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    world: NineWorld,
    palette: &RealmPalette,
) {
    let lore = world.figure_lore();
    let position = Vec3::new(0.0, 0.0, 0.0);
    let robe_material = materials.add(StandardMaterial {
        base_color: palette.figure,
        perceptual_roughness: 0.72,
        ..default()
    });
    let skin_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.63, 0.48, 0.37),
        perceptual_roughness: 0.82,
        ..default()
    });
    let accent_material = materials.add(StandardMaterial {
        base_color: palette.accent,
        metallic: 0.18,
        perceptual_roughness: 0.5,
        ..default()
    });
    let dark_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.08, 0.07),
        perceptual_roughness: 0.8,
        ..default()
    });

    spawn_mesh(
        commands,
        meshes,
        &accent_material,
        Cylinder::new(0.8, 0.38),
        Transform::from_translation(position + Vec3::Y * 0.19),
    );
    spawn_mesh(
        commands,
        meshes,
        &robe_material,
        Cylinder::new(0.52, 1.15),
        Transform::from_translation(position + Vec3::Y * 1.08),
    );
    spawn_mesh(
        commands,
        meshes,
        &accent_material,
        Cylinder::new(0.54, 0.12),
        Transform::from_translation(position + Vec3::Y * 1.22),
    );
    spawn_mesh(
        commands,
        meshes,
        &robe_material,
        Cylinder::new(0.13, 0.75),
        Transform::from_translation(position + Vec3::new(-0.2, 0.36, 0.0)),
    );
    spawn_mesh(
        commands,
        meshes,
        &robe_material,
        Cylinder::new(0.13, 0.75),
        Transform::from_translation(position + Vec3::new(0.2, 0.36, 0.0)),
    );

    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.09, 0.82))),
        MeshMaterial3d(robe_material.clone()),
        Transform::from_translation(position + Vec3::new(-0.55, 1.38, 0.0))
            .with_rotation(Quat::from_rotation_z(-0.62)),
        WorldEntity,
    ));
    spawn_mesh(
        commands,
        meshes,
        &robe_material,
        Cylinder::new(0.09, 0.82),
        Transform::from_translation(position + Vec3::new(0.55, 1.38, 0.0))
            .with_rotation(Quat::from_rotation_z(0.62)),
    );

    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.39, 1.1))),
        MeshMaterial3d(robe_material.clone()),
        Transform::from_translation(position + Vec3::Y * 1.5),
        Interactable {
            kind: InteractableKind::MythicFigure,
            title: lore.name,
            prompt: lore.prompt,
            range: 4.5,
        },
        WorldEntity,
    ));
    spawn_mesh(
        commands,
        meshes,
        &skin_material,
        Sphere::new(0.32),
        Transform::from_translation(position + Vec3::Y * 2.35),
    );
    spawn_mesh(
        commands,
        meshes,
        &robe_material,
        Sphere::new(0.36),
        Transform::from_translation(position + Vec3::new(0.0, 2.57, -0.04)),
    );
    spawn_mesh(
        commands,
        meshes,
        &dark_material,
        Sphere::new(0.09),
        Transform::from_translation(position + Vec3::new(0.16, 2.36, 0.28)),
    );

    match world {
        NineWorld::Asgard | NineWorld::Niflheim => {
            spawn_mesh(
                commands,
                meshes,
                &accent_material,
                Cylinder::new(0.055, 2.1),
                Transform::from_translation(position + Vec3::new(-0.72, 1.05, 0.0)),
            );
        }
        NineWorld::Nidavellir => {
            spawn_mesh(
                commands,
                meshes,
                &accent_material,
                Cuboid::new(0.62, 0.24, 0.3),
                Transform::from_translation(position + Vec3::new(0.78, 1.75, 0.0)),
            );
        }
        NineWorld::Muspellheim => {
            spawn_mesh(
                commands,
                meshes,
                &accent_material,
                Cone::new(0.32, 0.72),
                Transform::from_translation(position + Vec3::new(0.0, 2.92, 0.0)),
            );
        }
        _ => {}
    }
}

fn spawn_mesh(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<StandardMaterial>,
    mesh: impl Into<Mesh>,
    transform: Transform,
) {
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material.clone()),
        transform,
        WorldEntity,
    ));
}

/// Spawns the player camera and avatar in the active realm.
fn spawn_player_scene(
    commands: &mut Commands,
    asset_server: &AssetServer,
    animation_rig: &PlayerAnimationRig,
    world_state: &WorldState,
    palette: &RealmPalette,
) {
    let player_position = world_state.player_position.as_vec3();
    commands.spawn((
        Camera3d::default(),
        Transform::from_translation(player_position + Vec3::new(0.0, 2.7, 4.8))
            .looking_at(player_position + Vec3::new(0.0, 0.45, 0.0), Vec3::Y),
        DistanceFog {
            color: palette.fog,
            directional_light_color: palette.accent,
            directional_light_exponent: 12.0,
            falloff: FogFalloff::Linear {
                start: 18.0,
                end: 90.0,
            },
        },
        PlayerCamera,
        WorldEntity,
    ));

    commands
        .spawn((
            WorldAssetRoot(
                asset_server.load(GltfAssetLabel::Scene(0).from_asset(PLAYER_MODEL_PATH)),
            ),
            Transform::from_translation(player_position),
            PlayerModelRoot,
            PlayerAnimationSetup {
                graph: animation_rig.graph.clone(),
                walk: animation_rig.walk,
                run: animation_rig.run,
            },
            WorldEntity,
            Visibility::Visible,
        ))
        .observe(start_player_animation);
}

fn start_player_animation(
    world_ready: On<WorldInstanceReady>,
    mut commands: Commands,
    roots: Query<&PlayerAnimationSetup>,
    children: Query<&Children>,
    animation_players: Query<Entity, With<AnimationPlayer>>,
) {
    let Ok(rig) = roots.get(world_ready.entity) else {
        return;
    };

    let mut player_entity = None;
    for entity in children.iter_descendants(world_ready.entity) {
        commands.entity(entity).insert(PlayerModelPart);
        if player_entity.is_none() && animation_players.contains(entity) {
            player_entity = Some(entity);
        }
    }

    let Some(player_entity) = player_entity else {
        error!("Player GLB loaded without an AnimationPlayer");
        return;
    };

    commands.entity(player_entity).insert((
        AnimationGraphHandle(rig.graph.clone()),
        AnimationTransitions::new(),
        PlayerAnimationController {
            walk: rig.walk,
            run: rig.run,
            current: LocomotionAnimation::Idle,
            paused: false,
        },
    ));
}

pub(crate) fn update_player_animation(
    locomotion: Res<crate::physics_state::AvatarAnimation>,
    mut players: Query<(
        &mut AnimationPlayer,
        &mut AnimationTransitions,
        &mut PlayerAnimationController,
    )>,
) {
    let desired = if !locomotion.is_moving {
        LocomotionAnimation::Idle
    } else if locomotion.is_sprinting && !locomotion.is_airborne {
        LocomotionAnimation::Run
    } else {
        LocomotionAnimation::Walk
    };

    for (mut player, mut transitions, mut controller) in &mut players {
        if desired == LocomotionAnimation::Idle {
            if controller.current != LocomotionAnimation::Idle {
                if locomotion.idle_duration_secs >= REST_ANIMATION_RESET_SECONDS {
                    player.stop_all();
                    controller.current = LocomotionAnimation::Idle;
                    controller.paused = false;
                } else if !controller.paused {
                    player.pause_all();
                    controller.paused = true;
                }
            }
            continue;
        }

        if controller.paused {
            if controller.current == desired {
                player.resume_all();
            } else {
                player.stop_all();
            }
            controller.paused = false;
        }

        if controller.current != desired {
            controller.current = desired;
            match desired {
                LocomotionAnimation::Idle => {}
                LocomotionAnimation::Walk => {
                    transitions
                        .play(&mut player, controller.walk, Duration::from_millis(150))
                        .repeat();
                }
                LocomotionAnimation::Run => {
                    transitions
                        .play(&mut player, controller.run, Duration::from_millis(150))
                        .repeat();
                }
            }
        }

        let playback_speed = if locomotion.is_airborne { 0.5 } else { 1.0 }
            * if locomotion.is_moving_backwards {
                -1.0
            } else {
                1.0
            };
        match desired {
            LocomotionAnimation::Walk => {
                if let Some(animation) = player.animation_mut(controller.walk) {
                    animation.set_speed(playback_speed);
                }
            }
            LocomotionAnimation::Run => {
                if let Some(animation) = player.animation_mut(controller.run) {
                    animation.set_speed(playback_speed);
                }
            }
            LocomotionAnimation::Idle => {}
        }
    }
}
