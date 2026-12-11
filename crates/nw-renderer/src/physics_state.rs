use bevy::prelude::*;
use nw_core::NineWorld;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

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

/// Resource that signals the scene needs to be rebuilt for a new world.
#[derive(Resource, Default)]
pub struct WorldNeedsReload {
    pub pending: Option<NineWorld>,
}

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

#[derive(Resource, Default)]
pub struct PhysicsClock {
    pub accumulator: f32,
}
