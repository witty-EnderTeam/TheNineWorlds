#![allow(clippy::items_after_test_module)]

use bevy::prelude::*;
use nw_core::NineWorld;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

/// Time before rest animation resets.
pub(crate) const REST_ANIMATION_RESET_SECONDS: f32 = 2.0;

/// Player respawn state (timer, position, hold tracking).
#[derive(Resource)]
pub struct PlayerRespawn {
    pub player_respawn_time: f32,
    pub player_respawn_position: Vec3,
    pub hold_duration_secs: f32,
    pub triggered_while_held: bool,
}

impl Default for PlayerRespawn {
    fn default() -> Self {
        Self {
            player_respawn_time: 3.0,
            player_respawn_position: Vec3::new(0.0, 0.0, 0.0),
            hold_duration_secs: 0.0,
            triggered_while_held: false,
        }
    }
}

/// Wrapper for Jolt physics instance.
#[derive(Resource)]
pub struct PlayerPhysics(pub nw_physics::FirstPersonPhysics);

impl PlayerPhysics {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self(nw_physics::FirstPersonPhysics::new()?))
    }

    /// Freezes the player in place (zero velocity).
    pub fn freeze(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.0.freeze()
    }
}

/// Camera mode: first-person, third-person, or facing player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerCameraMode {
    FirstPerson,
    ThirdPerson,
    FacingPlayer,
}

impl PlayerCameraMode {
    /// Cycles to the next camera mode (F5 key).
    pub fn next(self) -> Self {
        match self {
            Self::ThirdPerson => Self::FirstPerson,
            Self::FirstPerson => Self::FacingPlayer,
            Self::FacingPlayer => Self::ThirdPerson,
        }
    }
}

/// Camera look state: yaw, pitch, distance, mode, orbit offsets.
#[derive(Resource)]
pub struct CameraLook {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub mode: PlayerCameraMode,
    pub camera_pitch: f32,
    pub orbit_yaw: f32,
    pub orbit_pitch: f32,
}

impl Default for CameraLook {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            distance: 4.8,
            mode: PlayerCameraMode::ThirdPerson,
            camera_pitch: 0.22,
            orbit_yaw: 0.0,
            orbit_pitch: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PlayerCameraMode;

    #[test]
    fn camera_modes_cycle_in_f5_order() {
        assert_eq!(
            PlayerCameraMode::ThirdPerson.next(),
            PlayerCameraMode::FirstPerson
        );
        assert_eq!(
            PlayerCameraMode::FirstPerson.next(),
            PlayerCameraMode::FacingPlayer
        );
        assert_eq!(
            PlayerCameraMode::FacingPlayer.next(),
            PlayerCameraMode::ThirdPerson
        );
    }
}

/// Avatar animation state: phase, movement flags, idle timer.
#[derive(Resource, Default)]
pub struct AvatarAnimation {
    pub phase: f32,
    pub is_moving: bool,
    pub is_moving_backwards: bool,
    pub is_sprinting: bool,
    pub is_airborne: bool,
    pub idle_duration_secs: f32,
}

/// Fire light component for atmospheric flickering.
#[derive(Component)]
pub struct FireLight {
    pub base_illuminance: f32,
}

/// Resource that signals the scene needs to be rebuilt for a new world.
#[derive(Resource, Default)]
pub struct WorldNeedsReload {
    pub pending: Option<NineWorld>,
}

/// Physics timing settings (target/min/max Hz), saved to physics.json.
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

/// Returns path to physics.json next to the executable.
pub fn get_settings_path() -> PathBuf {
    let mut path = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    path.push("physics.json");
    path
}

impl PhysicsSettings {
    pub fn load_or_default() -> Self {
        let path = get_settings_path();
        #[allow(clippy::collapsible_if)]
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

/// Fixed-step physics accumulator.
#[derive(Resource, Default)]
pub struct PhysicsClock {
    pub accumulator: f32,
}

/// Tracks double-tap-W sprint and crouch input state.
#[derive(Resource, Debug)]
pub struct MovementModifiers {
    /// Sprint latched by a quick double-tap of W (clears when W is released).
    pub double_tap_sprint: bool,
    /// Time since the previous W press, used to detect double-tap.
    pub w_tap_timer: f32,
    pub is_crouching: bool,
}

impl Default for MovementModifiers {
    fn default() -> Self {
        Self {
            double_tap_sprint: false,
            w_tap_timer: f32::MAX,
            is_crouching: false,
        }
    }
}

/// Dev-only godmode flight. Entire type is excluded from release builds.
#[cfg(debug_assertions)]
#[derive(Resource, Debug)]
pub struct GodmodeFlight {
    pub flying: bool,
    /// Seconds since the last Space press while flying (double-tap exits).
    pub fly_space_tap_timer: f32,
}

#[cfg(debug_assertions)]
impl Default for GodmodeFlight {
    fn default() -> Self {
        Self {
            flying: false,
            fly_space_tap_timer: f32::MAX,
        }
    }
}

/// Global godmode switch — present only in debug builds.
#[cfg(debug_assertions)]
pub static GODMODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

#[cfg(debug_assertions)]
pub fn godmode_enabled() -> bool {
    use std::sync::atomic::Ordering;
    GODMODE.load(Ordering::Relaxed)
}

// Player respawn, camera modes, avatar animation, fire light, physics settings.
