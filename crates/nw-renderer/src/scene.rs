use crate::physics_state::{PlayerPhysics, REST_ANIMATION_RESET_SECONDS, WorldNeedsReload};
use bevy::{
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use nw_core::{NineWorld, PlayerCamera, WorldState};
use nw_midgardr::WorldEntity;
use std::time::Duration;

const PLAYER_MODEL_PATH: &str = "models/characters/viking-rigged.glb";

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

pub fn setup_scene(
    mut initialized: Local<bool>,
    commands: Commands,
    meshes: ResMut<Assets<Mesh>>,
    materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
    player_animation_rig: Res<PlayerAnimationRig>,
) {
    if *initialized && world_state.travel_request.is_none() {
        return;
    }
    *initialized = true;
    spawn_world_scene(
        commands,
        meshes,
        materials,
        world_state,
        asset_server,
        player_animation_rig,
    );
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

    let spawn_pos = Vec3::new(current_pos.x, current_pos.y, current_pos.z);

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
    player_animation_rig: Res<PlayerAnimationRig>,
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
    spawn_midgard_player_scene(&mut commands, &asset_server, &player_animation_rig);
}

/// Spawns the player camera and avatar used in the Midgardr scene.
fn spawn_midgard_player_scene(
    commands: &mut Commands,
    asset_server: &AssetServer,
    animation_rig: &PlayerAnimationRig,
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

    commands
        .spawn((
            WorldAssetRoot(
                asset_server.load(GltfAssetLabel::Scene(0).from_asset(PLAYER_MODEL_PATH)),
            ),
            Transform::from_xyz(0.0, 0.0, 8.0),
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
