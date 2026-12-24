#![allow(clippy::too_many_arguments)]

use crate::physics_state::{PlayerPhysics, REST_ANIMATION_RESET_SECONDS};
use crate::water;
use avian3d::math::RVec3;
use bevy::{
    math::Affine3A,
    mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use bevy_gltf::{Gltf, GltfLoaderSettings, GltfMesh, GltfNode};
use nw_core::{
    GameDrivenTransform, GameSettings, GameState, NineWorld, PlayerCamera, WorldState,
};
use nw_core::WorldEntity;
use std::collections::HashSet;
use std::time::Duration;

const PLAYER_MODEL_PATH: &str = "models/characters/viking-rigged.glb";
// Relative to `assets/` -> `assets/models/floor.glb`
const FLOOR_MODEL_PATH: &str = "models/floor.glb";
/// The imported floor is only a few metres across; scale it up to match the world's scale.
const FLOOR_SCALE: f32 = 100.0;
/// Keep the scaled terrain anchored near the existing y = 0 world baseline and just below spawn heights.
const FLOOR_Y_OFFSET: f32 = -16.5;

#[derive(Resource, Clone)]
pub struct PlayerAnimationRig {
    graph: Handle<AnimationGraph>,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct PlayerModelRoot;
    namespace = "tnw",
    path = "midgard::entities",
    name = "player",
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct FloorModel;
    namespace = "tnw",
    path = "midgard::entities",
    name = "floor",
}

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

/// Marks mesh descendants of the loaded floor GLB so camera obstacle checks can ignore terrain.
#[derive(Component)]
pub struct FloorModelPart;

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
pub struct SpawnedWorld {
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
    mut spawned_world: ResMut<SpawnedWorld>,
    mut commands: Commands,
    world_entities: Query<Entity, With<WorldEntity>>,
    mut physics: ResMut<PlayerPhysics>,
    meshes: ResMut<Assets<Mesh>>,
    materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
    player_animation_rig: Res<PlayerAnimationRig>,
    game_state: Res<State<GameState>>,
) {
    // Never build or rebuild the gameplay scene while sitting in menus or paused.
    if !matches!(
        game_state.get(),
        GameState::Singleplayer | GameState::InGameMultiplayer
    ) {
        return;
    }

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
        physics,
    );
    spawned_world.world = Some(player_position.world);
    spawned_world.location_revision = location_revision;
}

/// Despawns the active gameplay scene and clears its floor collider when returning to the title
/// screen so the next session builds a clean world once.
pub fn despawn_world_scene(
    mut commands: Commands,
    world_entities: Query<Entity, With<WorldEntity>>,
    mut spawned_world: ResMut<SpawnedWorld>,
    mut physics: ResMut<PlayerPhysics>,
) {
    for entity in &world_entities {
        commands.entity(entity).despawn();
    }
    if let Err(error) = physics.0.clear_floor() {
        warn!("Could not clear floor collider while leaving gameplay: {error}");
    }
    spawned_world.world = None;
    spawned_world.location_revision = 0;
}

/// Spawns the scene for the current world with world-specific atmospheric settings.
pub fn spawn_world_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
    player_animation_rig: Res<PlayerAnimationRig>,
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

    nw_midgardr::spawn_scene(&mut commands, &mut meshes, &mut materials, &asset_server);

    water::spawn_water_plane(
        &mut commands,
        &mut meshes,
        Vec3::new(0.0, 0.0, 0.0),
        Vec2::new(200.0, 200.0),
    );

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
    accent: Color,
}

fn realm_palette(_world: NineWorld) -> RealmPalette {
    RealmPalette {
        sky: Color::srgb(0.12, 0.16, 0.24),
        ambient: Color::srgb(0.32, 0.42, 0.55),
        ambient_brightness: 260.0,
        fog: Color::srgb(0.18, 0.25, 0.32),
        accent: Color::srgb(0.72, 0.52, 0.20),
    }
}

fn floor_root_transform() -> Transform {
    Transform::from_xyz(0.0, FLOOR_Y_OFFSET, 0.0).with_scale(Vec3::splat(FLOOR_SCALE))
}

/// The floor GLB was exported from a scene that contains a camera; it is not part of this game
/// and would otherwise spawn an extra active `Camera3d` alongside the player camera.
fn floor_gltf_settings(settings: &mut GltfLoaderSettings) {
    settings.load_cameras = false;
}

fn spawn_floor(commands: &mut Commands, asset_server: &Res<AssetServer>, _palette: &RealmPalette) {
    let floor_gltf: Handle<Gltf> = asset_server
        .load_builder()
        .with_settings(floor_gltf_settings)
        .load(FLOOR_MODEL_PATH);
    let floor_scene: Handle<WorldAsset> = asset_server
        .load_builder()
        .with_settings(floor_gltf_settings)
        .load(GltfAssetLabel::Scene(0).from_asset(FLOOR_MODEL_PATH));
    commands
        .spawn((
            WorldAssetRoot(floor_scene),
            floor_root_transform(),
            FloorModelAsset {
                gltf: floor_gltf,
                applied_exact_shape: false,
            },
            FloorModel,
            WorldEntity,
            Visibility::Visible,
        ))
        .observe(mark_floor_model_parts);
}

fn mark_floor_model_parts(
    world_ready: On<WorldInstanceReady>,
    mut commands: Commands,
    floors: Query<(), With<FloorModelAsset>>,
    children: Query<&Children>,
) {
    if floors.get(world_ready.entity).is_err() {
        return;
    }
    for entity in children.iter_descendants(world_ready.entity) {
        commands.entity(entity).insert(FloorModelPart);
    }
}

fn extract_mesh_trimesh(mesh: &Mesh) -> Option<(Vec<RVec3>, Vec<[u32; 3]>)> {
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

    let vertices: Vec<RVec3> = positions
        .iter()
        .map(|pos| RVec3::new(pos[0], pos[1], pos[2]))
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

/// Extracts the floor trimesh in world space, applying the glTF node hierarchy transforms and
/// the floor entity's own transform so the collider matches the rendered geometry exactly.
fn extract_gltf_trimesh(
    gltf: &Gltf,
    gltf_nodes: &Assets<GltfNode>,
    gltf_meshes: &Assets<GltfMesh>,
    meshes: &Assets<Mesh>,
    root_transform: &Transform,
) -> Option<(Vec<RVec3>, Vec<[u32; 3]>)> {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();

    let child_handles: HashSet<Handle<GltfNode>> = gltf
        .nodes
        .iter()
        .filter_map(|handle| gltf_nodes.get(handle))
        .flat_map(|node| node.children.iter().cloned())
        .collect();

    let mut stack: Vec<(Handle<GltfNode>, Affine3A)> = gltf
        .nodes
        .iter()
        .filter(|handle| !child_handles.contains(*handle))
        .map(|handle| (handle.clone(), root_transform.compute_affine()))
        .collect();
    let mut visited = HashSet::new();

    while let Some((handle, parent_affine)) = stack.pop() {
        if !visited.insert(handle.clone()) {
            continue;
        }
        let node = gltf_nodes.get(&handle)?;
        let world_affine = parent_affine * node.transform.compute_affine();

        if let Some(gltf_mesh_handle) = &node.mesh {
            let gltf_mesh = gltf_meshes.get(gltf_mesh_handle)?;
            for primitive in &gltf_mesh.primitives {
                let mesh = meshes.get(&primitive.mesh)?;
                let Some((mesh_verts, mesh_tris)) = extract_mesh_trimesh(mesh) else {
                    continue;
                };
                let base_idx = vertices.len() as u32;
                vertices.extend(mesh_verts.into_iter().map(|vertex| {
                    let point =
                        world_affine.transform_point3(Vec3::new(vertex.x, vertex.y, vertex.z));
                    RVec3::new(point.x, point.y, point.z)
                }));
                for tri in mesh_tris {
                    triangles.push([base_idx + tri[0], base_idx + tri[1], base_idx + tri[2]]);
                }
            }
        }

        for child in &node.children {
            stack.push((child.clone(), world_affine));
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
    mut commands: Commands,
    mut physics: ResMut<PlayerPhysics>,
    gltf_assets: Res<Assets<Gltf>>,
    gltf_nodes: Res<Assets<GltfNode>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut floor_query: Query<(&mut FloorModelAsset, &Transform)>,
) {
    for (mut floor, transform) in &mut floor_query {
        if floor.applied_exact_shape {
            continue;
        }
        let Some(gltf) = gltf_assets.get(&floor.gltf) else {
            continue;
        };
        let Some((vertices, triangles)) =
            extract_gltf_trimesh(gltf, &gltf_nodes, &gltf_meshes, &meshes, transform)
        else {
            continue;
        };

        match physics
            .0
            .set_floor_trimesh(&vertices, &triangles, Vec3::ZERO)
        {
            Ok(_floor_body_id) => {
                // If a saved spawn lies inside the newly loaded terrain, lift the player onto
                // the surface instead of letting character penetration recovery do it sideways.
                if let Ok(player) = physics.0.player_position() {
                    match physics.0.ground_height_at(player.x, player.z) {
                        Ok(Some(ground_y)) => {
                            let min_center_y = ground_y + nw_physics::PLAYER_GROUND_HEIGHT + 0.05;
                            if player.y < min_center_y {
                                let _ =
                                    physics
                                        .0
                                        .teleport(Vec3::new(player.x, min_center_y, player.z));
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            warn!("Could not sample floor height under player: {error}");
                        }
                    }
                }
                // Trees are spawned only once the exact floor trimesh exists so their Y positions
                // are sampled from the terrain geometry.
                nw_midgardr::spawn_trees(&mut commands, &mut meshes, &mut materials, |x, z| {
                    match physics.0.ground_height_at(x, z) {
                        Ok(height) => height,
                        Err(error) => {
                            warn!(
                                "Could not sample floor height for tree at ({x:.1}, {z:.1}): {error}"
                            );
                            None
                        }
                    }
                });
                floor.applied_exact_shape = true;
                let (min_y, max_y) = vertices.iter().fold(
                    (f32::INFINITY, f32::NEG_INFINITY),
                    |(min_y, max_y), vertex| (min_y.min(vertex.y), max_y.max(vertex.y)),
                );
                info!(
                    "Loaded exact floor physics from models/floor.glb ({} vertices, {} triangles, y range {min_y:.2}..{max_y:.2})",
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

/// Applies live video settings (view distance/fog, dynamic shadows) to the active scene.
pub fn apply_render_settings(
    settings: Option<Res<GameSettings>>,
    mut cameras: Query<&mut DistanceFog, With<PlayerCamera>>,
    mut directional_lights: Query<&mut DirectionalLight>,
    mut point_lights: Query<&mut PointLight>,
) {
    let Some(settings) = settings else {
        return;
    };
    let view_distance = settings.view_distance.clamp(20.0, 500.0);
    for mut fog in &mut cameras {
        if let FogFalloff::Linear { start, end } = &mut fog.falloff
            && (*end - view_distance).abs() > 0.001
        {
            *start = (view_distance * 0.2).max(1.0);
            *end = view_distance;
        }
    }
    for mut light in &mut directional_lights {
        if light.shadow_maps_enabled != settings.shadows {
            light.shadow_maps_enabled = settings.shadows;
        }
    }
    for mut light in &mut point_lights {
        if light.shadow_maps_enabled != settings.shadows {
            light.shadow_maps_enabled = settings.shadows;
        }
    }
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
            Transform::from_translation(crate::movement::player_model_translation(player_position)),
            GameDrivenTransform,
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
