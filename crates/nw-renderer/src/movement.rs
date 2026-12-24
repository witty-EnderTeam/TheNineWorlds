#![allow(clippy::type_complexity)]

use crate::physics_state::GodmodeFlight;
use crate::physics_state::{
    AvatarAnimation, CameraLook, FireLight, MovementModifiers, PhysicsClock, PlayerCameraMode,
    PlayerPhysics, PlayerRespawn, REST_ANIMATION_RESET_SECONDS,
};
use crate::scene::{FloorModelPart, PlayerModelPart, PlayerModelRoot};
use bevy::{
    app::AppExit,
    camera::primitives::Aabb,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
};
use nw_core::{
    ActiveInteraction, ChatState, DevMode, GameSettings, GameState, Interactable, InteractableKind,
    ModDisabled, ModEntityOverrides, PlayerCamera, PlayerStats, RuneDialogue, RuneKnowledge,
    StableObjectId, StableObjectIds, WorldState,
};
use nw_physics::PLAYER_GROUND_HEIGHT;
use std::f32::consts::{FRAC_PI_2, PI};

const DOUBLE_TAP_WINDOW_SECS: f32 = 0.28;
const FLY_SPEED: f32 = 8.5;
const CROUCH_SPEED_FACTOR: f32 = 0.55;
const CROUCH_EYE_OFFSET: f32 = 0.18;
const STAND_EYE_OFFSET: f32 = 0.45;
const MAX_PHYSICS_SUBSTEPS_PER_FRAME: u32 = 4;

#[allow(clippy::too_many_arguments)]
pub fn control_camera(
    (time, keys, mouse_buttons, mouse_motion, mouse_scroll, settings, chat, dev_mode): (
        Res<Time>,
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        Res<AccumulatedMouseScroll>,
        Res<GameSettings>,
        Res<ChatState>,
        Option<Res<DevMode>>,
    ),
    (
        mut stats,
        mut world_state,
        mut look,
        mut anim,
        mut modifiers,
        mut physics,
        mut physics_clock,
    ): (
        ResMut<PlayerStats>,
        ResMut<WorldState>,
        ResMut<CameraLook>,
        ResMut<AvatarAnimation>,
        ResMut<MovementModifiers>,
        ResMut<PlayerPhysics>,
        ResMut<PhysicsClock>,
    ),
    mut godmode_flight: ResMut<GodmodeFlight>,
    mut camera: Query<(&mut Transform, &mut Projection), With<PlayerCamera>>,
    camera_obstacles: Query<
        (&Aabb, &GlobalTransform),
        (
            With<Mesh3d>,
            Without<PlayerCamera>,
            Without<PlayerModelRoot>,
            Without<PlayerModelPart>,
            Without<FloorModelPart>,
        ),
    >,
    game_state: Res<State<GameState>>,
    mut exit: MessageWriter<AppExit>,
) {
    // Don't update camera when in menus or paused
    if !matches!(
        game_state.get(),
        GameState::Singleplayer | GameState::InGameMultiplayer
    ) {
        return;
    }
    const FIXED_STEP: f32 = 1.0 / 60.0;
    const CAMERA_RETURN_SPEED: f32 = 9.0;

    let sensitivity = 0.0025 * settings.mouse_sensitivity.clamp(0.1, 5.0);
    let delta_secs = time.delta_secs().min(0.05);
    let movement_blocked = chat.blocks_movement()
        || dev_mode.as_deref().is_some_and(|dev_mode| dev_mode.enabled);

    if !movement_blocked && keys.just_pressed(KeyCode::F4) {
        look.mode = look.mode.next();
        look.orbit_yaw = 0.0;
        look.orbit_pitch = 0.0;
    }

    let pitch_sign = if settings.invert_y { -1.0 } else { 1.0 };

    // While chat is open the cursor is free for the UI, so mouse look/zoom is parked.
    if !movement_blocked {
        look.distance = (look.distance - mouse_scroll.delta.y * 0.55).clamp(0.8, 14.0);

        match look.mode {
            PlayerCameraMode::FirstPerson => {
                look.yaw = (look.yaw + mouse_motion.delta.x * sensitivity).rem_euclid(2.0 * PI);
                look.pitch = (look.pitch - mouse_motion.delta.y * sensitivity * pitch_sign)
                    .clamp(-FRAC_PI_2, FRAC_PI_2);
            }
            PlayerCameraMode::ThirdPerson | PlayerCameraMode::FacingPlayer => {
                if mouse_buttons.pressed(MouseButton::Right) {
                    look.orbit_yaw = (look.orbit_yaw + mouse_motion.delta.x * sensitivity + PI)
                        .rem_euclid(2.0 * PI)
                        - PI;
                    look.orbit_pitch =
                        (look.orbit_pitch + mouse_motion.delta.y * sensitivity * pitch_sign).clamp(
                            -FRAC_PI_2 - look.camera_pitch,
                            FRAC_PI_2 - look.camera_pitch,
                        );
                } else {
                    if !mouse_buttons.just_released(MouseButton::Right) {
                        look.yaw =
                            (look.yaw + mouse_motion.delta.x * sensitivity).rem_euclid(2.0 * PI);
                        look.camera_pitch = (look.camera_pitch
                            + mouse_motion.delta.y * sensitivity * pitch_sign)
                            .clamp(-FRAC_PI_2, FRAC_PI_2);
                    }
                    let return_factor = (-CAMERA_RETURN_SPEED * delta_secs).exp();
                    look.orbit_yaw *= return_factor;
                    look.orbit_pitch *= return_factor;
                    if look.orbit_yaw.abs() < 0.001 {
                        look.orbit_yaw = 0.0;
                    }
                    if look.orbit_pitch.abs() < 0.001 {
                        look.orbit_pitch = 0.0;
                    }
                }
            }
        }
    }

    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };

    if let Projection::Perspective(ref mut persp) = *projection {
        let target_fov = settings.fov_degrees.to_radians();
        if (persp.fov - target_fov).abs() > 0.002 {
            persp.fov = target_fov;
        }
    }

    let forward = Vec3::new(look.yaw.sin(), 0.0, -look.yaw.cos());
    let right = Vec3::new(look.yaw.cos(), 0.0, look.yaw.sin());
    let mut movement = Vec3::ZERO;
    let mut vertical_fly = 0.0_f32;

    modifiers.w_tap_timer = (modifiers.w_tap_timer + delta_secs).min(10.0);
    godmode_flight.fly_space_tap_timer =
        (godmode_flight.fly_space_tap_timer + delta_secs).min(10.0);

    let floor_ready = physics.0.has_floor();
    let control_enabled = !movement_blocked && floor_ready;

    if control_enabled {
        if keys.just_pressed(KeyCode::KeyW) {
            if modifiers.w_tap_timer <= DOUBLE_TAP_WINDOW_SECS {
                modifiers.double_tap_sprint = true;
            }
            modifiers.w_tap_timer = 0.0;
        }
        if !keys.pressed(KeyCode::KeyW) {
            modifiers.double_tap_sprint = false;
        }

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
    } else {
        modifiers.double_tap_sprint = false;
        modifiers.is_crouching = false;
    }

    // Disabling the flying setting immediately drops the player out of flight.
    if !settings.flying
        && godmode_flight.flying
        && let Err(error) = set_fly_mode(&mut physics, &mut godmode_flight, false)
    {
        error!("Could not exit fly mode: {error}");
        exit.write(AppExit::error());
        return;
    }
    let mut flying = settings.flying && godmode_flight.flying;

    let grounded = if flying {
        false
    } else if !floor_ready {
        true
    } else {
        match physics.0.is_grounded() {
            Ok(grounded) => grounded,
            Err(error) => {
                error!("Could not check whether player is grounded: {error}");
                exit.write(AppExit::error());
                return;
            }
        }
    };
    let mut is_airborne = !grounded;

    if control_enabled {
        let shift_held = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        modifiers.is_crouching = shift_held && grounded && !flying;

        if settings.flying {
            if keys.just_pressed(KeyCode::Space) {
                if godmode_flight.flying {
                    if godmode_flight.fly_space_tap_timer <= DOUBLE_TAP_WINDOW_SECS {
                        if let Err(error) = set_fly_mode(&mut physics, &mut godmode_flight, false) {
                            error!("Could not exit fly mode: {error}");
                            exit.write(AppExit::error());
                            return;
                        }
                        flying = false;
                    } else {
                        godmode_flight.fly_space_tap_timer = 0.0;
                    }
                } else if is_airborne {
                    if let Err(error) = set_fly_mode(&mut physics, &mut godmode_flight, true) {
                        error!("Could not enter fly mode: {error}");
                        exit.write(AppExit::error());
                        return;
                    }
                    flying = true;
                    is_airborne = false;
                } else {
                    match physics.0.jump() {
                        Ok(jumped) => is_airborne |= jumped,
                        Err(error) => {
                            error!("Could not jump: {error}");
                            exit.write(AppExit::error());
                            return;
                        }
                    }
                }
            }

            if godmode_flight.flying {
                if keys.pressed(KeyCode::Space) {
                    vertical_fly += FLY_SPEED;
                }
                if shift_held {
                    vertical_fly -= FLY_SPEED;
                }
            }
        } else if keys.just_pressed(KeyCode::Space) {
            match physics.0.jump() {
                Ok(jumped) => is_airborne |= jumped,
                Err(error) => {
                    error!("Could not jump: {error}");
                    exit.write(AppExit::error());
                    return;
                }
            }
        }
    }

    let ctrl_sprint = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let sprint_requested = !movement_blocked
        && !modifiers.is_crouching
        && (ctrl_sprint || modifiers.double_tap_sprint);
    let mut speed = movement_speed(
        &mut stats,
        movement != Vec3::ZERO,
        sprint_requested,
        is_airborne && !flying,
        delta_secs,
        settings.flying,
    );
    if modifiers.is_crouching {
        speed *= CROUCH_SPEED_FACTOR;
        stats.is_sprinting = false;
    }
    if flying {
        speed = FLY_SPEED;
        if sprint_requested {
            speed *= 2.0;
            stats.is_sprinting = true;
        } else {
            stats.is_sprinting = false;
        }
    }

    let is_moving = movement != Vec3::ZERO || (flying && vertical_fly.abs() > 0.001);
    anim.is_moving = movement != Vec3::ZERO;
    anim.is_moving_backwards = movement != Vec3::ZERO && movement.dot(forward) < -0.001;
    anim.is_sprinting = stats.is_sprinting;
    anim.is_airborne = is_airborne || flying;
    anim.idle_duration_secs = if is_moving || is_airborne || flying {
        0.0
    } else {
        (anim.idle_duration_secs + delta_secs).min(REST_ANIMATION_RESET_SECONDS)
    };
    if movement != Vec3::ZERO {
        let stride_speed = if is_airborne || flying {
            3.5
        } else if stats.is_sprinting {
            11.5
        } else if modifiers.is_crouching {
            4.5
        } else {
            7.0
        };
        anim.phase = (anim.phase + delta_secs * stride_speed) % (2.0 * PI);
    } else {
        anim.phase = (anim.phase + delta_secs * 2.2) % (2.0 * PI);
    }

    let velocity_to_apply = if movement != Vec3::ZERO {
        movement.normalize() * speed
    } else {
        Vec3::ZERO
    };

    if flying {
        if let Err(error) = physics.0.set_velocity(Vec3::new(
            velocity_to_apply.x,
            vertical_fly,
            velocity_to_apply.z,
        )) {
            error!("Could not set fly velocity: {error}");
            exit.write(AppExit::error());
            return;
        }
    } else if let Err(error) = physics.0.set_horizontal_velocity(Vec3::new(
        velocity_to_apply.x,
        velocity_to_apply.y,
        velocity_to_apply.z,
    )) {
        error!("Could not set player velocity: {error}");
        exit.write(AppExit::error());
        return;
    }

    let frame_start_position = match physics.0.player_position() {
        Ok(position) => Vec3::from_array(position.to_array()),
        Err(error) => {
            error!("Could not read player position before physics step: {error}");
            exit.write(AppExit::error());
            return;
        }
    };
    physics_clock.sync_authoritative_position(frame_start_position);

    physics_clock.accumulator = (physics_clock.accumulator + delta_secs).min(FIXED_STEP * 3.0);
    let mut substeps = 0;
    while physics_clock.accumulator >= FIXED_STEP && substeps < MAX_PHYSICS_SUBSTEPS_PER_FRAME {
        if let Err(error) = physics.0.step(FIXED_STEP) {
            error!("Could not step player physics: {error}");
            exit.write(AppExit::error());
            return;
        }
        physics_clock.accumulator -= FIXED_STEP;
        substeps += 1;
        match physics.0.player_position() {
            Ok(position) => {
                physics_clock.record_step_position(Vec3::from_array(position.to_array()))
            }
            Err(error) => {
                error!("Could not read player position after physics step: {error}");
                exit.write(AppExit::error());
                return;
            }
        }
    }
    if substeps == MAX_PHYSICS_SUBSTEPS_PER_FRAME {
        physics_clock.accumulator = physics_clock.accumulator.min(FIXED_STEP);
    }

    let eye_offset = if modifiers.is_crouching {
        CROUCH_EYE_OFFSET
    } else {
        STAND_EYE_OFFSET
    };

    match physics.0.player_position() {
        Ok(position) => {
            let player_position = Vec3::from_array(position.to_array());
            if !player_position.is_finite() {
                return;
            }
            physics_clock.sync_authoritative_position(player_position);
            let render_position = physics_clock
                .update_render_position(FIXED_STEP)
                .unwrap_or(player_position);
            world_state.player_position.position = player_position.to_array();
            world_state.remember_position(player_position);
            match look.mode {
                PlayerCameraMode::FirstPerson => {
                    transform.translation = render_position + Vec3::new(0.0, eye_offset, 0.0);
                    transform.rotation =
                        Quat::from_euler(EulerRot::YXZ, -look.yaw, look.pitch, 0.0);
                }
                PlayerCameraMode::ThirdPerson | PlayerCameraMode::FacingPlayer => {
                    let base_yaw = if look.mode == PlayerCameraMode::ThirdPerson {
                        -look.yaw
                    } else {
                        PI - look.yaw
                    };
                    let camera_yaw = base_yaw - look.orbit_yaw;
                    let camera_pitch =
                        (-look.camera_pitch - look.orbit_pitch).clamp(-FRAC_PI_2, FRAC_PI_2);
                    let camera_rotation =
                        Quat::from_euler(EulerRot::YXZ, camera_yaw, camera_pitch, 0.0);
                    const CAMERA_COLLISION_PADDING: f32 = 0.12;
                    let camera_target = render_position + Vec3::new(0.0, eye_offset, 0.0);
                    let desired_position =
                        camera_target + camera_rotation * Vec3::new(0.0, 0.0, look.distance);
                    let camera_delta = desired_position - camera_target;
                    let desired_distance = camera_delta.length();
                    let mut allowed_distance = desired_distance;

                    for (aabb, global_transform) in &camera_obstacles {
                        let world_to_local = global_transform.affine().inverse();
                        let local_start = world_to_local.transform_point3(camera_target);
                        let local_end = world_to_local.transform_point3(desired_position);
                        let local_padding = Vec3::splat(CAMERA_COLLISION_PADDING);
                        let aabb_min = aabb.min();
                        let aabb_max = aabb.max();
                        let Some(hit_fraction) = segment_aabb_intersection(
                            local_start,
                            local_end,
                            Vec3::new(aabb_min.x, aabb_min.y, aabb_min.z) - local_padding,
                            Vec3::new(aabb_max.x, aabb_max.y, aabb_max.z) + local_padding,
                        ) else {
                            continue;
                        };

                        let hit_distance = desired_distance * hit_fraction;
                        allowed_distance = allowed_distance
                            .min((hit_distance - CAMERA_COLLISION_PADDING).max(0.0));
                    }

                    // Terrain is an exact trimesh, not an AABB; use the physics raycast so the
                    // camera can sit close to slopes and crests without collapsing to the player.
                    match physics.0.raycast_fraction(camera_target, desired_position) {
                        Ok(Some(hit_fraction)) => {
                            let hit_distance = desired_distance * hit_fraction.clamp(0.0, 1.0);
                            allowed_distance = allowed_distance
                                .min((hit_distance - CAMERA_COLLISION_PADDING).max(0.0));
                        }
                        Ok(None) => {}
                        Err(error) => {
                            error!("Could not check camera collision against terrain: {error}");
                            exit.write(AppExit::error());
                            return;
                        }
                    }

                    transform.translation =
                        camera_target + camera_delta.normalize_or_zero() * allowed_distance;
                    transform.rotation = camera_rotation;
                }
            }
        }
        Err(error) => {
            error!("Could not read player position: {error}");
            exit.write(AppExit::error());
        }
    }
}

fn set_fly_mode(
    physics: &mut PlayerPhysics,
    flight: &mut GodmodeFlight,
    flying: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    physics
        .0
        .set_gravity_factor(if flying { 0.0 } else { 1.0 })?;
    if flying {
        // Kill residual fall/jump velocity when entering fly mode.
        physics.0.set_velocity(Vec3::ZERO)?;
    }
    flight.flying = flying;
    flight.fly_space_tap_timer = f32::MAX;
    Ok(())
}

/// The avatar GLB's origin is at its feet, while physics tracks the capsule center.
pub(crate) fn player_model_translation(capsule_center: Vec3) -> Vec3 {
    capsule_center - Vec3::Y * PLAYER_GROUND_HEIGHT
}

pub fn animate_avatar(
    look: Res<CameraLook>,
    physics_clock: Res<PhysicsClock>,
    world_state: Res<WorldState>,
    overrides: Option<Res<ModEntityOverrides>>,
    mut model: Query<(
        &mut Transform,
        &mut Visibility,
        Option<&StableObjectId>,
        Option<&StableObjectIds>,
        Option<&ModDisabled>,
    ), With<PlayerModelRoot>>,
) {
    let capsule_position = physics_clock
        .render_position
        .unwrap_or_else(|| world_state.player_position.as_vec3());
    let player_position = player_model_translation(capsule_position);
    let yaw = match look.mode {
        PlayerCameraMode::FirstPerson => -look.yaw,
        PlayerCameraMode::ThirdPerson => PI - look.yaw,
        PlayerCameraMode::FacingPlayer => PI - look.yaw,
    };
    let facing = Quat::from_rotation_y(yaw);
    let overrides = overrides.as_deref();
    for (mut transform, mut visibility, object_id, object_ids, disabled) in &mut model {
        transform.translation = player_position;
        transform.rotation = facing;
        transform.scale = Vec3::ONE;
        // A visible rule from a mod keeps its own control of visibility.
        if disabled.is_none() {
            *visibility = if look.mode == PlayerCameraMode::FirstPerson {
                Visibility::Hidden
            } else {
                Visibility::Visible
            };
        }
        if let Some(overrides) = overrides {
            let singular = object_id.map(|id| id.as_str());
            let plural = object_ids.into_iter().flat_map(|ids| ids.iter().map(|id| id.as_str()));
            for id in singular.into_iter().chain(plural) {
                if let Some(translation) = overrides.effective_translation(id) {
                    transform.translation = Vec3::from_array(translation);
                }
                if let Some(rotation) = overrides.effective_rotation(id) {
                    transform.rotation =
                        Quat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]);
                }
                if let Some(scale) = overrides.effective_scale(id) {
                    transform.scale = Vec3::from_array(scale);
                }
            }
        }
    }
}

fn segment_aabb_intersection(start: Vec3, end: Vec3, minimum: Vec3, maximum: Vec3) -> Option<f32> {
    let direction = end - start;
    let mut near = 0.0_f32;
    let mut far = 1.0_f32;

    for axis in 0..3 {
        if direction[axis].abs() < f32::EPSILON {
            if start[axis] < minimum[axis] || start[axis] > maximum[axis] {
                return None;
            }
            continue;
        }

        let first = (minimum[axis] - start[axis]) / direction[axis];
        let second = (maximum[axis] - start[axis]) / direction[axis];
        near = near.max(first.min(second));
        far = far.min(first.max(second));
        if near > far {
            return None;
        }
    }

    (far >= 0.0 && near <= 1.0).then_some(near.max(0.0))
}

fn movement_speed(
    stats: &mut PlayerStats,
    is_moving: bool,
    sprint_requested: bool,
    is_airborne: bool,
    delta_secs: f32,
    infinite_stamina: bool,
) -> f32 {
    if infinite_stamina {
        stats.stamina = stats.max_stamina;
        stats.is_exhausted = false;
    }
    let speed = stats.update(is_moving, sprint_requested && !is_airborne, delta_secs);
    if infinite_stamina {
        stats.stamina = stats.max_stamina;
        stats.is_exhausted = false;
    }
    speed
}

pub fn flicker_fire_light(time: Res<Time>, mut lights: Query<(&FireLight, &mut PointLight)>) {
    let t = time.elapsed_secs();
    for (fire, mut point_light) in &mut lights {
        let flicker = (t * 11.0).sin() * 0.08 + (t * 23.0).sin() * 0.04 + (t * 37.0).cos() * 0.03;
        point_light.intensity = fire.base_illuminance * (1.0 + flicker);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn detect_interactions(
    keys: Res<ButtonInput<KeyCode>>,
    chat: Res<ChatState>,
    physics: Res<PlayerPhysics>,
    interactables: Query<(Entity, &Interactable, &Transform), Without<ModDisabled>>,
    mut active_interaction: ResMut<ActiveInteraction>,
    mut stats: ResMut<PlayerStats>,
    mut knowledge: ResMut<RuneKnowledge>,
    world_state: Res<WorldState>,
) {
    if chat.blocks_movement() {
        return;
    }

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
        if active_interaction.active_dialogue.is_some()
            && active_interaction
                .active_dialogue
                .as_ref()
                .is_some_and(|d| d.kind != InteractableKind::MythicFigure)
        {
            active_interaction.close_dialogue();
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
                    let lore = world_state.player_position.world.figure_lore();
                    active_interaction.interact_with_figure(lore);
                }
                _ => {}
            }
        }
    }

    if keys.just_pressed(KeyCode::Escape) && active_interaction.active_dialogue.is_some() {
        active_interaction.close_dialogue();
    }
}

pub fn handle_respawn(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut respawn: ResMut<PlayerRespawn>,
    mut physics: ResMut<PlayerPhysics>,
    mut exit: MessageWriter<AppExit>,
) {
    if !keys.pressed(KeyCode::KeyR) {
        respawn.hold_duration_secs = 0.0;
        respawn.triggered_while_held = false;
        return;
    }

    if respawn.triggered_while_held {
        return;
    }

    respawn.hold_duration_secs += time.delta_secs();
    if respawn.hold_duration_secs < respawn.player_respawn_time {
        return;
    }

    // Respawn position is the player's feet; teleport expects the capsule center.
    let target = respawn.player_respawn_position + Vec3::Y * PLAYER_GROUND_HEIGHT;
    if let Err(error) = physics.0.teleport(target) {
        error!("Could not respawn player: {error}");
        exit.write(AppExit::error());
        return;
    }

    respawn.triggered_while_held = true;
}

#[cfg(test)]
mod tests {
    use super::{
        animate_avatar, movement_speed, player_model_translation, segment_aabb_intersection,
    };
    use crate::physics_state::{CameraLook, PhysicsClock};
    use crate::scene::PlayerModelRoot;
    use bevy::prelude::*;
    use nw_core::{
        ModDisabled, ModEntityOverrides, PlayerStats, StableObject, StableObjectId, WorldState,
    };
    use nw_physics::PLAYER_GROUND_HEIGHT;

    #[test]
    fn avatar_model_is_placed_at_feet_below_the_capsule_center() {
        let capsule_center = Vec3::new(3.0, -0.142, 8.0);
        let model_origin = player_model_translation(capsule_center);

        assert_eq!(
            model_origin,
            Vec3::new(3.0, -0.142 - PLAYER_GROUND_HEIGHT, 8.0)
        );
    }

    #[test]
    fn camera_segment_stops_at_near_side_of_obstacle() {
        let hit = segment_aabb_intersection(
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(-1.0, -1.0, 4.0),
            Vec3::new(1.0, 1.0, 6.0),
        );

        assert_eq!(hit, Some(0.4));
    }

    #[test]
    fn camera_segment_misses_obstacle_outside_parallel_axis() {
        let hit = segment_aabb_intersection(
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 10.0),
            Vec3::new(-1.0, -1.0, 4.0),
            Vec3::new(1.0, 1.0, 6.0),
        );

        assert_eq!(hit, None);
    }

    #[test]
    fn airborne_player_cannot_sprint() {
        let mut stats = PlayerStats::default();

        let speed = movement_speed(&mut stats, true, true, true, 0.1, false);

        assert_eq!(speed, 4.6);
        assert!(!stats.is_sprinting);
    }

    #[test]
    fn grounded_player_can_still_sprint() {
        let mut stats = PlayerStats::default();

        let speed = movement_speed(&mut stats, true, true, false, 0.1, false);

        assert_eq!(speed, 8.2);
        assert!(stats.is_sprinting);
    }

    fn avatar_app() -> App {
        let mut app = App::new();
        app.init_resource::<CameraLook>()
            .init_resource::<PhysicsClock>()
            .init_resource::<WorldState>()
            .init_resource::<ModEntityOverrides>()
            .add_systems(Update, animate_avatar);
        app
    }

    #[test]
    fn player_transform_overrides_apply_over_the_pose_and_undo() {
        let mut app = avatar_app();
        let player = app
            .world_mut()
            .spawn((
                PlayerModelRoot,
                StableObjectId::new(PlayerModelRoot::ID),
                Transform::default(),
                Visibility::Visible,
            ))
            .id();
        {
            let mut overrides = app.world_mut().resource_mut::<ModEntityOverrides>();
            assert!(overrides.set_scale("test-mod", PlayerModelRoot::ID, [2.0, 2.0, 2.0]));
            assert!(overrides.set_rotation_deg("test-mod", PlayerModelRoot::ID, 90.0, 0.0, 0.0));
        }
        app.update();
        let transform = app.world().get::<Transform>(player).unwrap();
        assert_eq!(transform.scale, Vec3::splat(2.0));
        assert!(
            (transform.rotation.to_euler(EulerRot::YXZ).0 - std::f32::consts::FRAC_PI_2).abs()
                < 1e-6
        );

        app.world_mut()
            .resource_mut::<ModEntityOverrides>()
            .remove_owner("test-mod");
        app.update();
        let transform = app.world().get::<Transform>(player).unwrap();
        assert_eq!(transform.scale, Vec3::ONE);
    }

    #[test]
    fn disabled_player_keeps_mod_visibility() {
        let mut app = avatar_app();
        let player = app
            .world_mut()
            .spawn((
                PlayerModelRoot,
                StableObjectId::new(PlayerModelRoot::ID),
                Transform::default(),
                Visibility::Hidden,
                ModDisabled,
            ))
            .id();

        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(player).unwrap(),
            Visibility::Hidden
        );
    }

    #[test]
    fn flying_setting_keeps_stamina_full() {
        let mut stats = PlayerStats {
            stamina: 1.0,
            ..Default::default()
        };

        let speed = movement_speed(&mut stats, true, true, false, 1.0, true);

        assert_eq!(speed, 8.2);
        assert_eq!(stats.stamina, stats.max_stamina);
        assert!(!stats.is_exhausted);
    }
}
