use bevy::{
    app::AppExit,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
};
use bevy_egui::EguiPlugin;
use nw_core::{
    ActiveInteraction, GameSettings, Interactable, InteractableKind, PlayerStats, RuneDialogue,
    RuneKnowledge, NineWorld, WorldState,
};
use std::f32::consts::PI;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GameControlSet;

pub struct NineWorldsPlugin;

impl Plugin for NineWorldsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default())
            .init_resource::<CameraLook>()
            .init_resource::<PhysicsClock>()
            .init_resource::<AvatarAnimation>()
            .init_resource::<PlayerStats>()
            .init_resource::<ActiveInteraction>()
            .init_resource::<RuneKnowledge>()
            .init_resource::<WorldState>()
            .init_resource::<WorldNeedsReload>()
            .insert_resource(PhysicsSettings::load_or_default())
            .add_systems(
                Update,
                (
                    control_camera,
                    animate_avatar,
                    flicker_fire_light,
                    detect_interactions,
                    handle_world_travel,
                    despawn_and_reload_system,
                )
                    .in_set(GameControlSet),
            );
    }
}

#[derive(Resource)]
pub struct PlayerPhysics(nw_physics::FirstPersonPhysics);

impl PlayerPhysics {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self(nw_physics::FirstPersonPhysics::new()?))
    }

    /// Freezes the player in place (zero velocity).
    pub fn freeze(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.0.freeze()
    }
}

#[derive(Component)]
pub struct PlayerCamera;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarBone {
    Head,
    Torso,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
    Cowl,
}

#[derive(Component)]
pub struct AvatarPart {
    pub offset: Vec3,
    pub bone: AvatarBone,
}

#[derive(Resource)]
pub struct CameraLook {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for CameraLook {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.22,
            distance: 4.8,
        }
    }
}

#[derive(Resource, Default)]
pub struct AvatarAnimation {
    pub phase: f32,
    pub is_moving: bool,
    pub is_sprinting: bool,
}

#[derive(Component)]
pub struct FireLight {
    pub base_illuminance: f32,
}

/// Tags an entity as belonging to the current world scene, so it can be
/// despawned wholesale when the player travels to another realm.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldEntity;

/// Identifies which realm an entity belongs to.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldIdentifier(pub NineWorld);

/// Resource that signals the scene needs to be rebuilt for a new world.
#[derive(Resource, Default)]
pub struct WorldNeedsReload {
    pub pending: Option<NineWorld>,
}

use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Resource, Serialize, Deserialize, Clone)]
pub struct PhysicsSettings {
    pub target_hz: f32,
    pub min_hz: f32,
    pub max_hz: f32,
}

impl Default for PhysicsSettings {
    fn default() -> Self {
        Self {
            target_hz: 60.0,
            min_hz: 30.0,
            max_hz: 480.0,
        }
    }
}

pub fn get_settings_path() -> PathBuf {
    let mut path = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    path.push("physics.json");
    path
}

impl PhysicsSettings {
    pub fn load_or_default() -> Self {
        let path = get_settings_path();
        if path.exists() {
            if let Ok(data) = fs::read_to_string(&path) {
                if let Ok(settings) = serde_json::from_str(&data) {
                    return settings;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = get_settings_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, data);
        }
    }
}

#[derive(Resource, Default)]
struct PhysicsClock {
    accumulator: f32,
}

// ============================================================================
// Scene Setup - Miðgarðr: Glade of the Runestones
// ============================================================================

pub fn setup_scene(
    mut initialized: Local<bool>,
    commands: Commands,
    meshes: ResMut<Assets<Mesh>>,
    materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
) {
    if *initialized && world_state.travel_request.is_none() {
        return;
    }
    *initialized = true;
    spawn_world_scene(commands, meshes, materials, world_state);
}

// ============================================================================
// Camera & Character Movement System
// ============================================================================

fn control_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_scroll: Res<AccumulatedMouseScroll>,
    settings: Res<GameSettings>,
    mut stats: ResMut<PlayerStats>,
    mut look: ResMut<CameraLook>,
    mut anim: ResMut<AvatarAnimation>,
    mut physics: ResMut<PlayerPhysics>,
    mut physics_clock: ResMut<PhysicsClock>,
    mut camera: Query<(&mut Transform, &mut Projection), With<PlayerCamera>>,
    mut avatar_parts: Query<(&AvatarPart, &mut Transform), Without<PlayerCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    const FIXED_STEP: f32 = 1.0 / 60.0;

    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };

    // 1. Mouse Look with Sensitivity Scaling
    let sensitivity = 0.0025 * settings.mouse_sensitivity.clamp(0.1, 5.0);
    look.yaw += mouse_motion.delta.x * sensitivity;
    look.pitch = (look.pitch - mouse_motion.delta.y * sensitivity).clamp(-1.42, 1.42);

    // 2. Camera Zoom with Scroll Wheel
    look.distance = (look.distance - mouse_scroll.delta.y * 0.55).clamp(2.4, 9.2);

    // 3. Dynamic Field of View
    if let Projection::Perspective(ref mut persp) = *projection {
        let target_fov = settings.fov_degrees.to_radians();
        if (persp.fov - target_fov).abs() > 0.002 {
            persp.fov = target_fov;
        }
    }

    // 4. Movement Calculation & Sprint / Stamina
    let forward = Vec3::new(look.yaw.sin(), 0.0, -look.yaw.cos());
    let right = Vec3::new(look.yaw.cos(), 0.0, look.yaw.sin());
    let mut movement = Vec3::ZERO;

    if keys.pressed(KeyCode::KeyW) {
        movement += forward;
    }
    if keys.pressed(KeyCode::KeyS) {
        movement -= forward;
    }
    if keys.pressed(KeyCode::KeyD) {
        movement += right;
    }
    if keys.pressed(KeyCode::KeyA) {
        movement -= right;
    }

    let is_moving = movement != Vec3::ZERO;
    let sprint_requested =
        keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let speed = stats.update(is_moving, sprint_requested, time.delta_secs());

    anim.is_moving = is_moving;
    anim.is_sprinting = stats.is_sprinting;
    if is_moving {
        let stride_speed = if stats.is_sprinting { 11.5 } else { 7.0 };
        anim.phase = (anim.phase + time.delta_secs() * stride_speed) % (2.0 * PI);
        movement = movement.normalize() * speed;
    } else {
        anim.phase = (anim.phase + time.delta_secs() * 2.2) % (2.0 * PI);
    }

    if let Err(error) = physics
        .0
        .set_horizontal_velocity(glam::Vec3::new(movement.x, movement.y, movement.z))
    {
        error!("Could not set player velocity: {error}");
        exit.write(AppExit::error());
        return;
    }

    // Jump
    if keys.just_pressed(KeyCode::Space) {
        if let Err(error) = physics.0.jump() {
            error!("Could not jump: {error}");
            exit.write(AppExit::error());
            return;
        }
    }

    // Step physics simulation
    physics_clock.accumulator += time.delta_secs().min(0.1);
    while physics_clock.accumulator >= FIXED_STEP {
        if let Err(error) = physics.0.step(FIXED_STEP) {
            error!("Could not step player physics: {error}");
            exit.write(AppExit::error());
            return;
        }
        physics_clock.accumulator -= FIXED_STEP;
    }

    // Sync transforms with player position
    match physics.0.player_position() {
        Ok(position) => {
            let player_position = Vec3::from_array(position.to_array());
            let facing = Quat::from_rotation_y(-look.yaw);

            for (part, mut part_transform) in &mut avatar_parts {
                part_transform.translation = player_position + facing * part.offset;
                part_transform.rotation = facing;
            }

            let camera_target = player_position + Vec3::new(0.0, 0.45, 0.0);
            let camera_rotation = Quat::from_euler(EulerRot::YXZ, -look.yaw, look.pitch, 0.0);
            transform.translation =
                camera_target + camera_rotation * Vec3::new(0.0, 0.0, look.distance);
            transform.look_at(camera_target, Vec3::Y);
        }
        Err(error) => {
            error!("Could not read player position: {error}");
            exit.write(AppExit::error());
        }
    }
}

// ============================================================================
// Procedural Character Animation
// ============================================================================

fn animate_avatar(
    anim: Res<AvatarAnimation>,
    look: Res<CameraLook>,
    physics: Res<PlayerPhysics>,
    mut avatar_parts: Query<(&AvatarPart, &mut Transform), Without<PlayerCamera>>,
) {
    let Ok(position) = physics.0.player_position() else {
        return;
    };
    let player_position = Vec3::from_array(position.to_array());
    let facing = Quat::from_rotation_y(-look.yaw);

    let leg_swing = if anim.is_moving {
        let max_angle = if anim.is_sprinting { 0.65 } else { 0.45 };
        anim.phase.sin() * max_angle
    } else {
        0.0
    };

    let arm_swing = if anim.is_moving {
        let max_angle = if anim.is_sprinting { 0.60 } else { 0.38 };
        -anim.phase.sin() * max_angle
    } else {
        0.0
    };

    let torso_bob = if anim.is_moving {
        (anim.phase * 2.0).sin().abs() * (if anim.is_sprinting { 0.045 } else { 0.025 })
    } else {
        anim.phase.sin() * 0.008
    };

    for (part, mut part_transform) in &mut avatar_parts {
        let mut local_offset = part.offset;
        let mut local_rot = Quat::IDENTITY;

        match part.bone {
            AvatarBone::Torso | AvatarBone::Head | AvatarBone::Cowl => {
                local_offset.y += torso_bob;
            }
            AvatarBone::LeftLeg => {
                local_rot = Quat::from_rotation_x(leg_swing);
                local_offset.z += leg_swing * 0.15;
            }
            AvatarBone::RightLeg => {
                local_rot = Quat::from_rotation_x(-leg_swing);
                local_offset.z -= leg_swing * 0.15;
            }
            AvatarBone::LeftArm => {
                local_rot = Quat::from_rotation_x(arm_swing);
                local_offset.z += arm_swing * 0.12;
            }
            AvatarBone::RightArm => {
                local_rot = Quat::from_rotation_x(-arm_swing);
                local_offset.z -= arm_swing * 0.12;
            }
        }

        part_transform.translation = player_position + facing * local_offset;
        part_transform.rotation = facing * local_rot;
    }
}

// ============================================================================
// Atmospheric Fire Flicker
// ============================================================================

fn flicker_fire_light(time: Res<Time>, mut lights: Query<(&FireLight, &mut PointLight)>) {
    let t = time.elapsed_secs();
    for (fire, mut point_light) in &mut lights {
        let flicker = (t * 11.0).sin() * 0.08 + (t * 23.0).sin() * 0.04 + (t * 37.0).cos() * 0.03;
        point_light.intensity = fire.base_illuminance * (1.0 + flicker);
    }
}

// ============================================================================
// World Interaction Detection & Communing
// ============================================================================

fn detect_interactions(
    keys: Res<ButtonInput<KeyCode>>,
    physics: Res<PlayerPhysics>,
    interactables: Query<(Entity, &Interactable, &Transform)>,
    mut active_interaction: ResMut<ActiveInteraction>,
    mut stats: ResMut<PlayerStats>,
    mut knowledge: ResMut<RuneKnowledge>,
) {
    let Ok(player_pos) = physics.0.player_position() else {
        return;
    };
    let player_vec = Vec3::from_array(player_pos.to_array());

    // Find closest interactable within range
    let mut closest = None;
    let mut min_dist = f32::MAX;

    for (entity, interactable, transform) in &interactables {
        let dist = player_vec.distance(transform.translation);
        if dist <= interactable.range && dist < min_dist {
            min_dist = dist;
            closest = Some((entity, interactable.kind, interactable.title, interactable.prompt));
        }
    }

    active_interaction.nearby = closest;

    // Trigger on [E] key
    if keys.just_pressed(KeyCode::KeyE) {
        if active_interaction.active_dialogue.is_some() {
            // Dismiss active dialogue
            active_interaction.active_dialogue = None;
        } else if let Some((_, kind, _, _)) = active_interaction.nearby {
            match kind {
                InteractableKind::RunestoneDagaz => {
                    knowledge.discover("Dagaz");
                    active_interaction.active_dialogue = Some(RuneDialogue {
                        rune_symbol: "ᛞ",
                        title: "Rune of Awakening — Dagaz (ᛞ)",
                        poem_stanza: "Veistu hvé rísta skal? Veistu hvé ráða skal?\nVeistu hvé fáa skal? Veistu hvé freista skal?\n\n\"I trow I hung on that windy Tree, nine whole days in all,\nwounded with a spear, and pledged to Othin,\nmyself unto myself...\"",
                        description: "Dagaz is the rune of dawn, breakthrough, and radical transformation. Carved by the ancient skalds of Miðgarðr, it pierces the eternal mist of Niflheim and reveals the path of the Wanderer across the Nine Realms.",
                        kind: InteractableKind::RunestoneDagaz,
                    });
                }
                InteractableKind::AltarOfTheAesir => {
                    stats.health = stats.max_health;
                    stats.stamina = stats.max_stamina;
                    stats.blessing = Some("Blessing of Thor: Swift Wind".to_string());
                    active_interaction.active_dialogue = Some(RuneDialogue {
                        rune_symbol: "⚡",
                        title: "Sanctuary of the Aesir — Sacred Flame",
                        poem_stanza: "Eldur er beztr með ýta sonum ok sólar sýn,\nheilyndi sitt, ef maðr hafa náir,\nán við löst at lifa.\n\n\"Fire is best among the sons of men, and the sight of the sun,\ngood health, if a man may have it, and to live without a shame.\"",
                        description: "The sacred brazier burns with the eternal embers of Múspellheimr. Your spirit is reinvigorated: Health and Stamina have been fully restored, and Thor's blessing grants you swiftness across the realm.",
                        kind: InteractableKind::AltarOfTheAesir,
                    });
                }
                InteractableKind::YggdrasilPillar => {
                    active_interaction.active_dialogue = Some(RuneDialogue {
                        rune_symbol: "ᛉ",
                        title: "Yggdrasil World Pillar",
                        poem_stanza: "I know an ash tree, Yggdrasil hight,\nlofty tree, smitten by a sore wound.\nFrom its roots rise the rivers, to its crown climb the winds,\nand in its branches dwell the nine worlds' birds.",
                        description: "The World Pillar of Yggdrasil binds the Nine Realms. Commune here to open the Traveler's Gate and journey across the roots and branches of the World Tree.",
                        kind: InteractableKind::YggdrasilPillar,
                    });
                }
                _ => {}
            }
        }
    }

    // Dismiss dialogue with Escape or Space as well
    if keys.just_pressed(KeyCode::Escape) && active_interaction.active_dialogue.is_some() {
        active_interaction.active_dialogue = None;
    }
}

// ============================================================================
// World Travel & Scene Reloading
// ============================================================================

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

    // Get current player position for spawn point calculation
    let Ok(current_pos) = physics.0.player_position() else {
        return;
    };

    // For now, keep player at same position when traveling
    // Each world will have its own spawn points in a future iteration
    let spawn_pos = Vec3::from_array(current_pos.to_array());

    // Teleport player to spawn position (same for now, will be world-specific later)
    if let Err(e) = physics.0.teleport(spawn_pos) {
        error!("Failed to teleport player for world travel: {}", e);
        return;
    }

    // Update world state and trigger reload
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
) {
    let Some(_target_world) = world_needs_reload.pending.take() else {
        return;
    };

    // Despawn all world entities
    for entity in &world_entities {
        commands.entity(entity).despawn();
    }

    // Spawn the new world scene
    spawn_world_scene(commands, meshes, materials, world_state);

    info!("Despawned old world entities and spawned new world scene");
}

/// Spawns the scene for the current world with world-specific atmospheric settings.
pub fn spawn_world_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
) {
    let current_world = world_state.current_world;

    // Apply world-specific atmospheric settings
    match current_world {
        NineWorld::Midgard => {
            // Nordic twilight
            commands.insert_resource(bevy::light::GlobalAmbientLight {
                color: Color::srgb(0.32, 0.42, 0.55),
                brightness: 260.0,
                ..default()
            });
            commands.insert_resource(ClearColor(Color::srgb(0.12, 0.16, 0.24)));
        }
        NineWorld::Asgard => {
            // Golden eternal day
            commands.insert_resource(bevy::light::GlobalAmbientLight {
                color: Color::srgb(0.95, 0.88, 0.72),
                brightness: 420.0,
                ..default()
            });
            commands.insert_resource(ClearColor(Color::srgb(0.65, 0.58, 0.48)));
        }
        _ => {}
    }

    // Spawn world geometry (prototyped for Miðgardr)
    spawn_midgard_scene(&mut commands, &mut meshes, &mut materials);
}

/// Spawns the Miðgarðr scene.
fn spawn_midgard_scene(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
) {
    // Camera with Distance Fog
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

    // Directional Light (Sun)
    commands.spawn((
        DirectionalLight {
            illuminance: 16_000.0,
            shadow_maps_enabled: true,
            color: Color::srgb(1.0, 0.92, 0.80),
            ..default()
        },
        Transform::from_xyz(22.0, 26.0, 18.0).looking_at(Vec3::ZERO, Vec3::Y),
        WorldEntity,
    ));

    // Ground plane
    let grass_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.34, 0.18),
        perceptual_roughness: 0.95,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(130.0, 130.0))),
        MeshMaterial3d(grass_material),
        Transform::from_xyz(0.0, -0.01, 0.0),
        WorldEntity,
    ));

    // Stone pathways
    let path_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.34, 0.32, 0.30),
        perceptual_roughness: 0.9,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(3.2, 0.04, 36.0))),
        MeshMaterial3d(path_material.clone()),
        Transform::from_xyz(0.0, 0.01, 4.0),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(28.0, 0.04, 3.2))),
        MeshMaterial3d(path_material),
        Transform::from_xyz(0.0, 0.01, 0.0),
        WorldEntity,
    ));

    // Standing stones (henge)
    let granite_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.34, 0.33),
        perceptual_roughness: 0.85,
        ..default()
    });
    let stone_count = 8;
    for i in 0..stone_count {
        let angle = (i as f32) * (2.0 * PI / stone_count as f32);
        let radius = 10.5;
        let x = angle.cos() * radius;
        let z = angle.sin() * radius;
        let height = 3.6 + (i % 3) as f32 * 0.45;
        let width = 1.1 + (i % 2) as f32 * 0.25;
        let lean_x = ((i * 7) % 5) as f32 * 0.02 - 0.04;
        let lean_z = ((i * 11) % 5) as f32 * 0.02 - 0.04;

        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(width, height, 0.8))),
            MeshMaterial3d(granite_material.clone()),
            Transform::from_xyz(x, height * 0.5, z).with_rotation(
                Quat::from_rotation_y(-angle)
                    * Quat::from_euler(EulerRot::XYZ, lean_x, 0.0, lean_z),
            ),
            WorldEntity,
        ));
    }

    // Runestone of Dagaz
    let runestone_body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.20, 0.23),
        perceptual_roughness: 0.8,
        ..default()
    });
    let rune_emissive_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.85, 0.95),
        emissive: LinearRgba::rgb(0.2, 1.8, 2.2),
        perceptual_roughness: 0.2,
        ..default()
    });

    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.3, 3.4, 0.65))),
        MeshMaterial3d(runestone_body_mat),
        Transform::from_xyz(0.0, 1.7, 0.0),
        Interactable {
            kind: InteractableKind::RunestoneDagaz,
            title: "Runestone of Dagaz (ᛞ)",
            prompt: "[E] Commune with the Runestone of Dagaz",
            range: 3.6,
        },
        WorldEntity,
    ));
    for y_offset in [0.9, 1.7, 2.5] {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(1.34, 0.08, 0.69))),
            MeshMaterial3d(rune_emissive_mat.clone()),
            Transform::from_xyz(0.0, y_offset, 0.0),
            WorldEntity,
        ));
    }
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(0.22))),
        MeshMaterial3d(rune_emissive_mat.clone()),
        Transform::from_xyz(0.0, 3.55, 0.0),
        WorldEntity,
    ));

    // Altar of the Aesir
    let altar_stone_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.28, 0.30),
        perceptual_roughness: 0.85,
        ..default()
    });
    let iron_brazier_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.15, 0.16),
        metallic: 0.6,
        perceptual_roughness: 0.5,
        ..default()
    });
    let fire_embers_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.55, 0.15),
        emissive: LinearRgba::rgb(3.5, 1.4, 0.2),
        ..default()
    });

    let altar_pos = Vec3::new(6.0, 0.0, -4.5);
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(2.8, 0.45, 1.8))),
        MeshMaterial3d(altar_stone_mat.clone()),
        Transform::from_translation(altar_pos + Vec3::new(0.0, 0.225, 0.0)),
        Interactable {
            kind: InteractableKind::AltarOfTheAesir,
            title: "Altar of the Aesir",
            prompt: "[E] Meditate at the Sacred Flame",
            range: 3.4,
        },
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(2.2, 0.4, 1.4))),
        MeshMaterial3d(altar_stone_mat),
        Transform::from_translation(altar_pos + Vec3::new(0.0, 0.65, 0.0)),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.45, 0.3))),
        MeshMaterial3d(iron_brazier_mat),
        Transform::from_translation(altar_pos + Vec3::new(0.0, 0.95, 0.0)),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cone::new(0.35, 0.55))),
        MeshMaterial3d(fire_embers_mat),
        Transform::from_translation(altar_pos + Vec3::new(0.0, 1.25, 0.0)),
        WorldEntity,
    ));
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.65, 0.25),
            intensity: 9_500.0,
            range: 13.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_translation(altar_pos + Vec3::new(0.0, 1.6, 0.0)),
        FireLight {
            base_illuminance: 9_500.0,
        },
        WorldEntity,
    ));

    // Stone archway
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.9, 4.4, 0.9))),
        MeshMaterial3d(granite_material.clone()),
        Transform::from_xyz(-12.0, 2.2, -1.8),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.9, 4.4, 0.9))),
        MeshMaterial3d(granite_material.clone()),
        Transform::from_xyz(-12.0, 2.2, 1.8),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.1, 0.8, 4.8))),
        MeshMaterial3d(granite_material.clone()),
        Transform::from_xyz(-12.0, 4.6, 0.0),
        WorldEntity,
    ));

    // Pine trees
    let pine_bark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.16, 0.10),
        perceptual_roughness: 0.9,
        ..default()
    });
    let pine_needle_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.28, 0.14),
        perceptual_roughness: 0.85,
        ..default()
    });

    let tree_coords = [
        (-18.0, -14.0),
        (-22.0, -5.0),
        (-19.0, 8.0),
        (-24.0, 18.0),
        (-14.0, 22.0),
        (-6.0, 24.0),
        (8.0, 22.0),
        (18.0, 21.0),
        (23.0, 14.0),
        (25.0, -3.0),
        (22.0, -16.0),
        (15.0, -23.0),
        (3.0, -25.0),
        (-9.0, -22.0),
        (-28.0, -22.0),
        (-32.0, 2.0),
        (29.0, 26.0),
        (31.0, -19.0),
        (12.0, -30.0),
    ];

    for (idx, &(tx, tz)) in tree_coords.iter().enumerate() {
        let trunk_h = 4.2 + (idx % 3) as f32 * 0.5;
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(0.26, trunk_h))),
            MeshMaterial3d(pine_bark_mat.clone()),
            Transform::from_xyz(tx, trunk_h * 0.5, tz),
            WorldEntity,
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cone::new(1.9, 2.4))),
            MeshMaterial3d(pine_needle_mat.clone()),
            Transform::from_xyz(tx, trunk_h * 0.65 + 1.2, tz),
            WorldEntity,
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cone::new(1.5, 2.0))),
            MeshMaterial3d(pine_needle_mat.clone()),
            Transform::from_xyz(tx, trunk_h * 0.65 + 2.4, tz),
            WorldEntity,
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cone::new(1.0, 1.6))),
            MeshMaterial3d(pine_needle_mat.clone()),
            Transform::from_xyz(tx, trunk_h * 0.65 + 3.4, tz),
            WorldEntity,
        ));
    }

    // Boulders
    let boulder_coords = [
        (-4.8, 5.2, 1.1),
        (7.4, 6.2, 0.9),
        (-8.2, -6.5, 1.4),
        (3.8, -9.2, 1.2),
        (12.5, 2.5, 1.6),
        (-14.2, 11.0, 1.3),
        (-5.5, -13.5, 1.5),
        (11.0, -11.0, 1.2),
    ];
    for &(bx, bz, scale) in &boulder_coords {
        commands.spawn((
            Mesh3d(meshes.add(Sphere::new(scale))),
            MeshMaterial3d(granite_material.clone()),
            Transform::from_xyz(bx, scale * 0.65, bz).with_scale(Vec3::new(1.0, 0.7, 1.2)),
            WorldEntity,
        ));
    }

    // Player Character - The Norse Wanderer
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

    // Helper: spawn a body part tagged for world despawning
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

    // Torso
    spawn_part!(Cylinder::new(0.32, 0.75), tunic_mat.clone(), Vec3::new(0.0, 0.05, 0.0), AvatarBone::Torso);
    // Head
    spawn_part!(Sphere::new(0.22), skin_mat, Vec3::new(0.0, 0.70, 0.0), AvatarBone::Head);
    // Wanderer's Cowl / Hood
    spawn_part!(Sphere::new(0.25), cowl_mat, Vec3::new(0.0, 0.74, -0.04), AvatarBone::Cowl);
    // Bronze Amulet
    spawn_part!(Cylinder::new(0.12, 0.05), amulet_mat, Vec3::new(0.0, 0.35, 0.32), AvatarBone::Torso);

    // Left & Right Arms
    spawn_part!(Cylinder::new(0.10, 0.65), tunic_mat.clone(), Vec3::new(-0.42, 0.08, 0.0), AvatarBone::LeftArm);
    spawn_part!(Cylinder::new(0.10, 0.65), tunic_mat, Vec3::new(0.42, 0.08, 0.0), AvatarBone::RightArm);

    // Left & Right Legs
    spawn_part!(Cylinder::new(0.13, 0.68), trousers_mat.clone(), Vec3::new(-0.16, -0.58, 0.0), AvatarBone::LeftLeg);
    spawn_part!(Cylinder::new(0.13, 0.68), trousers_mat, Vec3::new(0.16, -0.58, 0.0), AvatarBone::RightLeg);

    // Yggdrasil World Pillar
    let pillar_bark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.36, 0.28, 0.18),
        perceptual_roughness: 0.92,
        ..default()
    });
    let pillar_glow_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.35, 0.15),
        emissive: LinearRgba::rgb(0.6, 0.45, 0.15),
        perceptual_roughness: 0.6,
        ..default()
    });

    let pillar_pos = Vec3::new(-20.0, 0.0, 6.0);
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(1.2, 6.0))),
        MeshMaterial3d(pillar_bark_mat.clone()),
        Transform::from_xyz(pillar_pos.x, 3.0, pillar_pos.z),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(1.35, 0.4))),
        MeshMaterial3d(pillar_glow_mat.clone()),
        Transform::from_xyz(pillar_pos.x, 3.0, pillar_pos.z),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(4.0, 0.15, 1.2))),
        MeshMaterial3d(pillar_bark_mat),
        Transform::from_xyz(pillar_pos.x, 6.3, pillar_pos.z),
        WorldEntity,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(1.6, 0.05))),
        MeshMaterial3d(pillar_glow_mat),
        Transform::from_xyz(pillar_pos.x, 3.0, pillar_pos.z),
        Interactable {
            kind: InteractableKind::YggdrasilPillar,
            title: "Yggdrasil World Pillar",
            prompt: "[E] Commune with the World Pillar",
            range: 3.0,
        },
        WorldEntity,
    ));
}
