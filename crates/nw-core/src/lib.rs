use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;

/// Global game settings shared across UI, audio, camera, and renderers.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct GameSettings {
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub mouse_sensitivity: f32,
    pub fov_degrees: f32,
    pub vsync: bool,
    pub show_controls_hint: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            master_volume: 0.85,
            music_volume: 0.70,
            sfx_volume: 0.90,
            mouse_sensitivity: 1.0,
            fov_degrees: 75.0,
            vsync: true,
            show_controls_hint: true,
        }
    }
}

pub fn get_settings_path() -> PathBuf {
    let mut path = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    path.push("settings.json");
    path
}

impl GameSettings {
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

/// Player health and stamina tracker
#[derive(Resource, Debug, Clone)]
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
    pub fn update(&mut self, is_moving: bool, sprint_requested: bool, delta_secs: f32) -> f32 {
        const SPRINT_COST_PER_SEC: f32 = 28.0;
        const STAMINA_RECOVERY_PER_SEC: f32 = 20.0;
        const EXHAUSTION_RECOVERY_THRESHOLD: f32 = 25.0;

        // Exhaustion lock
        if self.stamina <= 0.0 {
            self.is_exhausted = true;
        } else if self.stamina >= EXHAUSTION_RECOVERY_THRESHOLD {
            self.is_exhausted = false;
        }

        if sprint_requested && is_moving && !self.is_exhausted {
            self.is_sprinting = true;
            self.stamina = (self.stamina - SPRINT_COST_PER_SEC * delta_secs).max(0.0);
            8.2 // Sprint speed
        } else {
            self.is_sprinting = false;
            self.stamina = (self.stamina + STAMINA_RECOVERY_PER_SEC * delta_secs).min(self.max_stamina);
            4.6 // Normal jog speed
        }
    }
}

/// Known runes and ancient lore discovered in the Nine Worlds
#[derive(Resource, Debug, Clone, Default)]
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

/// Interaction kinds in the world
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractableKind {
    RunestoneDagaz,
    AltarOfTheAesir,
    SacredTree,
}

#[derive(Component, Debug, Clone)]
pub struct Interactable {
    pub kind: InteractableKind,
    pub title: &'static str,
    pub prompt: &'static str,
    pub range: f32,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveInteraction {
    pub nearby: Option<(Entity, InteractableKind, &'static str, &'static str)>,
    pub active_dialogue: Option<RuneDialogue>,
}

#[derive(Debug, Clone)]
pub struct RuneDialogue {
    pub rune_symbol: &'static str,
    pub title: &'static str,
    pub poem_stanza: &'static str,
    pub description: &'static str,
    pub kind: InteractableKind,
}
