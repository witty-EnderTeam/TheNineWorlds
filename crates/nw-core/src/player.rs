use crate::save::{GameSettings, PhysicsSettings};
use crate::world::{
    ActiveInteraction, Interactable, InteractableKind, RuneDialogue, WorldNeedsReload, WorldState,
    despawn_and_reload_system, flicker_fire_light, handle_world_travel,
};
use bevy::{
    app::AppExit,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
};
use nw_physics::FirstPersonPhysics;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_2, PI};

/// Player camera component for first-person view.
#[derive(Component)]
pub struct PlayerCamera;

/// Avatar part type enum (unused, kept for reference).
#[derive(Component, Debug, Clone, Copy)]
pub enum AvatarPartType {
    Head,
    Torso,
    Arms,
    Legs,
    Cowl,
}

/// Avatar part attached to a bone with a local offset.
#[derive(Component, Debug, Clone, Copy)]
pub struct AvatarPart {
    pub offset: Vec3,
    pub bone: AvatarBone,
}

/// Bones of the player avatar hierarchy.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarBone {
    Head,
    Torso,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
    Cowl,
}

/// System set for player gameplay systems.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GameControlSet;

/// Plugin for spawning and managing the player character.
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_player)
            .init_resource::<CameraLook>()
            .init_resource::<PhysicsClock>()
            .init_resource::<AvatarAnimation>()
            .init_resource::<PlayerStats>()
            .init_resource::<ActiveInteraction>()
            .init_resource::<RuneKnowledge>()
            .init_resource::<WorldState>()
            .init_resource::<WorldNeedsReload>()
            .insert_resource(
                PlayerPhysics::new()
                    .unwrap_or_else(|error| panic!("Failed to initialize player physics: {error}")),
            )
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

/// Wrapper for Jolt physics instance.
#[derive(Resource)]
pub struct PlayerPhysics(pub FirstPersonPhysics);

impl PlayerPhysics {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self(FirstPersonPhysics::new()?))
    }

    /// Freezes the player in place (zero velocity).
    pub fn freeze(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.0.freeze()
    }
}

/// Camera look state: yaw, pitch, distance from player.
#[derive(Resource, Default)]
pub struct CameraLook {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

/// Avatar animation state: walk/run phase and movement flags.
#[derive(Resource, Default)]
pub struct AvatarAnimation {
    pub phase: f32,
    pub is_moving: bool,
    pub is_sprinting: bool,
}

/// Fixed-step physics accumulator.
#[derive(Resource, Default)]
pub struct PhysicsClock {
    accumulator: f32,
}

/// Fire light component for atmospheric flickering.
#[derive(Component)]
pub struct FireLight {
    pub base_illuminance: f32,
}

/// Player health and stamina tracker.
#[derive(Resource, Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlayerStats {
    pub health: f32,
    pub max_health: f32,
    pub stamina: f32,
    pub max_stamina: f32,
    pub is_sprinting: bool,
    pub is_exhausted: bool,
    pub blessing: Option<String>,
}

impl Default for PlayerStats {
    fn default() -> Self {
        Self {
            health: 100.0,
            max_health: 100.0,
            stamina: 100.0,
            max_stamina: 100.0,
            is_sprinting: false,
            is_exhausted: false,
            blessing: None,
        }
    }
}

impl PlayerStats {
    /// Updates stamina based on movement/sprint, returns current move speed.
    pub fn update(&mut self, is_moving: bool, sprint_requested: bool, delta_secs: f32) -> f32 {
        const SPRINT_COST_PER_SEC: f32 = 28.0;
        const STAMINA_RECOVERY_PER_SEC: f32 = 20.0;
        const EXHAUSTION_RECOVERY_THRESHOLD: f32 = 25.0;

        if self.stamina <= 0.0 {
            self.is_exhausted = true;
        } else if self.stamina >= EXHAUSTION_RECOVERY_THRESHOLD {
            self.is_exhausted = false;
        }

        if sprint_requested && is_moving && !self.is_exhausted {
            self.is_sprinting = true;
            self.stamina = (self.stamina - SPRINT_COST_PER_SEC * delta_secs).max(0.0);
            8.2
        } else {
            self.is_sprinting = false;
            self.stamina =
                (self.stamina + STAMINA_RECOVERY_PER_SEC * delta_secs).min(self.max_stamina);
            4.6
        }
    }
}

/// Known runes and ancient lore discovered in the Nine Worlds.
#[derive(Resource, Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuneKnowledge {
    pub discovered_runes: HashSet<String>,
}

impl RuneKnowledge {
    pub fn discover(&mut self, rune_name: &str) -> bool {
        self.discovered_runes.insert(rune_name.to_string())
    }

    pub fn has_discovered(&self, rune_name: &str) -> bool {
        self.discovered_runes.contains(rune_name)
    }
}

/// Spawns the player camera for the game.
pub fn spawn_player(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 3.6, 12.8).looking_at(Vec3::new(0.0, 1.2, 8.0), Vec3::Y),
        PlayerCamera,
    ));
}

/// Controls camera (mouse look, zoom, FOV) and player movement/physics.
#[allow(clippy::too_many_arguments)]
pub fn control_camera(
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

    let sensitivity = 0.0025 * settings.mouse_sensitivity.clamp(0.1, 5.0);
    look.yaw += mouse_motion.delta.x * sensitivity;
    look.pitch = (look.pitch - mouse_motion.delta.y * sensitivity).clamp(-FRAC_PI_2, FRAC_PI_2);
    look.distance = (look.distance - mouse_scroll.delta.y * 0.55).clamp(2.4, 9.2);

    if let Projection::Perspective(ref mut persp) = *projection {
        let target_fov = settings.fov_degrees.to_radians();
        if (persp.fov - target_fov).abs() > 0.002 {
            persp.fov = target_fov;
        }
    }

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
    let sprint_requested = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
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
        .set_horizontal_velocity(Vec3::new(movement.x, movement.y, movement.z))
    {
        error!("Could not set player velocity: {error}");
        exit.write(AppExit::error());
        return;
    }

    if keys.just_pressed(KeyCode::Space) {
        if let Err(error) = physics.0.jump() {
            error!("Could not jump: {error}");
            exit.write(AppExit::error());
            return;
        }
    }

    physics_clock.accumulator += time.delta_secs().min(0.1);
    while physics_clock.accumulator >= FIXED_STEP {
        if let Err(error) = physics.0.step(FIXED_STEP) {
            error!("Could not step player physics: {error}");
            exit.write(AppExit::error());
            return;
        }
        physics_clock.accumulator -= FIXED_STEP;
    }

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
            transform.rotation = camera_rotation;
        }
        Err(error) => {
            error!("Could not read player position: {error}");
            exit.write(AppExit::error());
        }
    }
}

/// Animates avatar parts (legs, arms, torso bob) based on movement state.
pub fn animate_avatar(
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

/// Detects nearby interactables, handles E key for dialogue/interaction.
pub fn detect_interactions(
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

    let mut closest = None;
    let mut min_dist = f32::MAX;

    for (entity, interactable, transform) in &interactables {
        let dist = player_vec.distance(transform.translation);
        if dist <= interactable.range && dist < min_dist {
            min_dist = dist;
            closest = Some((
                entity,
                interactable.kind,
                interactable.title,
                interactable.prompt,
            ));
        }
    }

    active_interaction.nearby = closest;

    if keys.just_pressed(KeyCode::KeyE) {
        if active_interaction.active_dialogue.is_some() {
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

    if keys.just_pressed(KeyCode::Escape) && active_interaction.active_dialogue.is_some() {
        active_interaction.active_dialogue = None;
    }
}

// Player: camera, movement, physics, animation, interactions, runes.
