use crate::physics_state::{
    AvatarAnimation, CameraLook, FireLight, PhysicsClock, PlayerPhysics,
};
use bevy::{
    app::AppExit,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
};
use nw_core::{
    ActiveInteraction, AvatarBone, AvatarPart, GameSettings, Interactable, InteractableKind,
    PlayerCamera, PlayerStats, RuneDialogue, RuneKnowledge,
};
use std::f32::consts::PI;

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
        .set_horizontal_velocity(glam::Vec3::new(movement.x, movement.y, movement.z))
    {
        error!("Could not set player velocity: {error}");
        exit.write(AppExit::error());
        return;
    }

    // Jump
    #[allow(clippy::collapsible_if)]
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

pub fn flicker_fire_light(time: Res<Time>, mut lights: Query<(&FireLight, &mut PointLight)>) {
    let t = time.elapsed_secs();
    for (fire, mut point_light) in &mut lights {
        let flicker = (t * 11.0).sin() * 0.08 + (t * 23.0).sin() * 0.04 + (t * 37.0).cos() * 0.03;
        point_light.intensity = fire.base_illuminance * (1.0 + flicker);
    }
}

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
