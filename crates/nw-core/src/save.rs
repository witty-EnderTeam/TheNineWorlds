use crate::player::PlayerStats;
use crate::world::NineWorld;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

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

/// Returns path to settings.json next to the executable.
pub fn get_settings_path() -> PathBuf {
    let mut path = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    path.push("settings.json");
    path
}

impl GameSettings {
    /// Loads settings from disk or returns defaults.
    pub fn load_or_default() -> Self {
        let path = get_settings_path();
        if path.exists()
            && let Ok(data) = fs::read_to_string(&path)
            && let Ok(settings) = serde_json::from_str(&data)
        {
            return settings;
        }
        Self::default()
    }

    /// Saves settings to disk.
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

/// Physics timing settings (target/min/max Hz).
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

/// Complete save file containing settings, story progress, and multiplayer config.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct SaveFile {
    pub version: u32,
    pub timestamp: u64,
    pub settings: GameSettings,
    pub story: Option<StorySave>,
    pub multiplayer: MultiplayerDefaults,
}

impl Default for SaveFile {
    fn default() -> Self {
        Self {
            version: 1,
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            settings: GameSettings::default(),
            story: None,
            multiplayer: MultiplayerDefaults::default(),
        }
    }
}

impl SaveFile {
    pub fn load_or_default() -> Self {
        let path = get_save_path();
        if path.exists()
            && let Ok(data) = fs::read_to_string(&path)
            && let Ok(save) = serde_json::from_str(&data)
        {
            return save;
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = get_save_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut updated = self.clone();
        updated.timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        if let Ok(data) = serde_json::to_string_pretty(&updated) {
            let _ = fs::write(path, data);
        }
    }

    pub fn load_story() -> Option<StorySave> {
        let path = get_story_path();
        if path.exists()
            && let Ok(data) = fs::read_to_string(&path)
            && let Ok(story) = serde_json::from_str::<StorySave>(&data)
        {
            return Some(story);
        }
        None
    }

    pub fn save_story(&mut self, story: StorySave) {
        self.story = Some(story.clone());
        self.save();
        let path = get_story_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_string_pretty(&story) {
            let _ = fs::write(path, data);
        }
    }

    pub fn clear_story(&mut self) {
        self.story = None;
        let path = get_story_path();
        let _ = fs::remove_file(path);
    }
}

/// Story mode save file (chapter-based progression).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorySave {
    pub current_chapter: u32,
    pub completed_chapters: Vec<u32>,
    pub current_world: NineWorld,
    pub player_position: [f32; 3],
    pub player_stats: PlayerStatsSave,
    pub rune_knowledge: Vec<String>,
    pub chapter_progress: ChapterProgress,
    pub playtime_seconds: f32,
    pub last_checkpoint: Option<Checkpoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerStatsSave {
    pub health: f32,
    pub max_health: f32,
    pub stamina: f32,
    pub max_stamina: f32,
    pub blessing: Option<String>,
}

impl From<PlayerStats> for PlayerStatsSave {
    fn from(stats: PlayerStats) -> Self {
        Self {
            health: stats.health,
            max_health: stats.max_health,
            stamina: stats.stamina,
            max_stamina: stats.max_stamina,
            blessing: stats.blessing,
        }
    }
}

impl From<PlayerStatsSave> for PlayerStats {
    fn from(save: PlayerStatsSave) -> Self {
        Self {
            health: save.health,
            max_health: save.max_health,
            stamina: save.stamina,
            max_stamina: save.max_stamina,
            is_sprinting: false,
            is_exhausted: false,
            blessing: save.blessing,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChapterProgress {
    pub objectives_completed: Vec<String>,
    pub secrets_found: Vec<String>,
    pub collectibles: Vec<String>,
    pub boss_defeated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub chapter: u32,
    pub world: NineWorld,
    pub position: [f32; 3],
    pub timestamp: u64,
}

/// Multiplayer default settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiplayerDefaults {
    pub player_name: String,
    pub default_server_ip: String,
    pub default_server_port: u16,
    pub auto_connect: bool,
    pub preferred_region: String,
    pub voice_chat_enabled: bool,
}

impl Default for MultiplayerDefaults {
    fn default() -> Self {
        Self {
            player_name: "Wanderer".to_owned(),
            default_server_ip: "127.0.0.1".to_owned(),
            default_server_port: 7777,
            auto_connect: false,
            preferred_region: "auto".to_owned(),
            voice_chat_enabled: true,
        }
    }
}

fn get_save_path() -> PathBuf {
    let mut path = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    path.push("save.json");
    path
}

fn get_story_path() -> PathBuf {
    let mut path = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    path.push("story_save.json");
    path
}

// Game settings, physics settings, save/load for game + story + multiplayer defaults.