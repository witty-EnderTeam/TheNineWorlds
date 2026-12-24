#![allow(clippy::collapsible_if)]

use crate::save::{GameSettings, PhysicsSettings};
use crate::world::{
    ActiveInteraction, Interactable, InteractableKind, RuneDialogue, WorldState, flicker_fire_light,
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

crate::stable_object! {
    /// Marker component kept for queries excluding the active camera entity.
    #[derive(Component)]
    pub struct PlayerCamera;
    namespace = "tnw",
    path = "midgard::entities",
    name = "player_camera",
}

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

/// Plugin for managing player physics, avatar animation, and interactions.
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraLook>()
            .init_resource::<PhysicsClock>()
            .init_resource::<AvatarAnimation>()
            .init_resource::<PlayerStats>()
            .init_resource::<Mana>()
            .init_resource::<ActiveInteraction>()
            .init_resource::<RuneKnowledge>()
            .init_resource::<WorldState>()
            .insert_resource(PhysicsSettings::load_or_default())
            .add_systems(
                Update,
                (
                    control_camera,
                    animate_avatar,
                    flicker_fire_light,
                    detect_interactions,
                )
                    .in_set(GameControlSet),
            );
    }
}

/// Wrapper for the Avian-backed physics instance.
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

/// Player mana pool. `max` is mutable so future abilities or gear can raise it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mana {
    pub current: u32,
    pub max: u32,
}

impl Default for Mana {
    fn default() -> Self {
        Self {
            current: 100,
            max: 100,
        }
    }
}

impl Mana {
    /// Mana fraction in the range 0..=1 for UI bars.
    pub fn ratio(&self) -> f32 {
        if self.max == 0 {
            0.0
        } else {
            (self.current as f32 / self.max as f32).clamp(0.0, 1.0)
        }
    }
}

/// Updates look angles/zoom state and steps player movement/physics without spawning or moving a camera.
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
    mut avatar_parts: Query<(&AvatarPart, &mut Transform), Without<PlayerCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    const FIXED_STEP: f32 = 1.0 / 60.0;

    let sensitivity = 0.0025 * settings.mouse_sensitivity.clamp(0.1, 5.0);
    let pitch_sign = if settings.invert_y { -1.0 } else { 1.0 };
    look.yaw += mouse_motion.delta.x * sensitivity;
    look.pitch =
        (look.pitch - mouse_motion.delta.y * sensitivity * pitch_sign).clamp(-FRAC_PI_2, FRAC_PI_2);
    look.distance = (look.distance - mouse_scroll.delta.y * 0.55).clamp(2.4, 9.2);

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
    if settings.flying {
        stats.stamina = stats.max_stamina;
        stats.is_exhausted = false;
    }
    let speed = stats.update(is_moving, sprint_requested, time.delta_secs());
    if settings.flying {
        stats.stamina = stats.max_stamina;
        stats.is_exhausted = false;
    }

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
                InteractableKind::MythicFigure => {
                    let first_visit = !knowledge.has_discovered("MythicFigure");
                    if first_visit {
                        knowledge.discover("MythicFigure");
                    }
                    active_interaction.active_dialogue = Some(RuneDialogue {
                        rune_symbol: "⛨",
                        title: "Ancient Statue",
                        poem_stanza: "A weathered effigy stands eternal vigil,\nits features worn by ages of wind and rain.\nIt remembers what mortals have forgotten,\nand waits for one who seeks the old ways.",
                        description: "An ancient statue of a forgotten hero. Commune to hear its silent wisdom.",
                        kind: InteractableKind::MythicFigure,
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

// Player: movement, physics, animation, interactions, runes.

#[cfg(test)]
mod tests {
    use super::Mana;

    #[test]
    fn mana_defaults_to_full_pool_of_one_hundred() {
        let mana = Mana::default();

        assert_eq!(mana.current, 100);
        assert_eq!(mana.max, 100);
        assert_eq!(mana.ratio(), 1.0);
    }

    #[test]
    fn mana_ratio_respects_mutable_max() {
        let mana = Mana {
            current: 25,
            max: 50,
        };

        assert_eq!(mana.ratio(), 0.5);
        assert_eq!(
            Mana {
                current: 10,
                max: 0
            }
            .ratio(),
            0.0
        );
    }
}
