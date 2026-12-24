#![allow(clippy::collapsible_if)]

use crate::player::PlayerStats;
use crate::world::{NineWorld, PlayerPosition};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Global game settings shared across UI, audio, camera, and renderers.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSettings {
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub mute_audio: bool,
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    pub fov_degrees: f32,
    pub view_distance: f32,
    pub vsync: bool,
    pub fullscreen: bool,
    pub shadows: bool,
    pub show_controls_hint: bool,
    pub show_stats_hud: bool,
    /// Enables flight and grants infinite stamina while enabled.
    pub flying: bool,
    /// Enables the in-game chat panel and its `T` hotkey.
    pub chat_enabled: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            master_volume: 0.85,
            music_volume: 0.70,
            sfx_volume: 0.90,
            mute_audio: false,
            mouse_sensitivity: 1.0,
            invert_y: false,
            fov_degrees: 75.0,
            view_distance: 90.0,
            vsync: true,
            fullscreen: true,
            shadows: true,
            show_controls_hint: true,
            show_stats_hud: false,
            flying: false,
            chat_enabled: true,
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
#[derive(Debug, Clone, Serialize)]
pub struct StorySave {
    pub current_chapter: u32,
    pub completed_chapters: Vec<u32>,
    pub player_position: PlayerPosition,
    pub player_stats: PlayerStatsSave,
    pub rune_knowledge: Vec<String>,
    pub chapter_progress: ChapterProgress,
    pub playtime_seconds: f32,
    pub last_checkpoint: Option<Checkpoint>,
}

impl<'de> Deserialize<'de> for StorySave {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum SavedPosition {
            Combined(PlayerPosition),
            Coordinates([f32; 3]),
        }

        impl Default for SavedPosition {
            fn default() -> Self {
                Self::Coordinates([0.0; 3])
            }
        }

        #[derive(Deserialize)]
        struct SavedStory {
            current_chapter: u32,
            completed_chapters: Vec<u32>,
            #[serde(default)]
            current_world: NineWorld,
            #[serde(default)]
            player_position: SavedPosition,
            player_stats: PlayerStatsSave,
            rune_knowledge: Vec<String>,
            chapter_progress: ChapterProgress,
            playtime_seconds: f32,
            last_checkpoint: Option<Checkpoint>,
        }

        let saved = SavedStory::deserialize(deserializer)?;
        let player_position = match saved.player_position {
            SavedPosition::Combined(position) => position,
            SavedPosition::Coordinates(position) => PlayerPosition {
                world: saved.current_world,
                position,
            },
        };

        Ok(Self {
            current_chapter: saved.current_chapter,
            completed_chapters: saved.completed_chapters,
            player_position,
            player_stats: saved.player_stats,
            rune_knowledge: saved.rune_knowledge,
            chapter_progress: saved.chapter_progress,
            playtime_seconds: saved.playtime_seconds,
            last_checkpoint: saved.last_checkpoint,
        })
    }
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

#[cfg(test)]
mod tests {
    use super::{GameSettings, StorySave};
    use crate::world::{NineWorld, PlayerPosition};

    #[test]
    fn legacy_settings_without_flying_field_disable_flying() {
        let mut value = serde_json::to_value(GameSettings::default()).expect("settings json");
        value
            .as_object_mut()
            .expect("settings object")
            .remove("flying");
        let settings: GameSettings =
            serde_json::from_value(value).expect("deserialize legacy settings");

        assert!(!settings.flying);
        assert!(settings.fullscreen);
        assert!(settings.shadows);
        assert_eq!(settings.view_distance, 90.0);
    }

    #[test]
    fn legacy_settings_without_chat_enabled_default_enable_chat() {
        let mut value = serde_json::to_value(GameSettings::default()).expect("settings json");
        value
            .as_object_mut()
            .expect("settings object")
            .remove("chat_enabled");
        let settings: GameSettings =
            serde_json::from_value(value).expect("deserialize legacy settings");

        assert!(settings.chat_enabled);
    }

    #[test]
    fn chat_enabled_roundtrips_through_json() {
        let settings = GameSettings {
            chat_enabled: false,
            ..Default::default()
        };
        let serialized = serde_json::to_string(&settings).expect("serialize settings");
        let restored: GameSettings =
            serde_json::from_str(&serialized).expect("deserialize settings");

        assert!(!restored.chat_enabled);
    }

    fn story_json(player_position: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "current_chapter": 2,
            "completed_chapters": [1],
            "player_position": player_position,
            "player_stats": {
                "health": 80.0,
                "max_health": 100.0,
                "stamina": 60.0,
                "max_stamina": 100.0,
                "blessing": null
            },
            "rune_knowledge": [],
            "chapter_progress": {
                "objectives_completed": [],
                "secrets_found": [],
                "collectibles": [],
                "boss_defeated": false
            },
            "playtime_seconds": 10.0,
            "last_checkpoint": null
        })
    }

    #[test]
    fn story_save_reads_legacy_world_and_coordinate_fields() {
        let mut saved = story_json(serde_json::json!([2.0, 0.9, 4.0]));
        saved["current_world"] = serde_json::json!("Midgard");

        let story: StorySave =
            serde_json::from_value(saved).expect("deserialize legacy story save");

        assert_eq!(
            story.player_position,
            PlayerPosition {
                world: NineWorld::Midgard,
                position: [2.0, 0.9, 4.0],
            }
        );
    }

    #[test]
    fn story_save_writes_combined_world_position() {
        let mut saved = story_json(serde_json::json!({
            "world": "Midgard",
            "position": [-3.0, 0.9, 11.0]
        }));
        saved
            .as_object_mut()
            .expect("story object")
            .remove("current_world");

        let story: StorySave =
            serde_json::from_value(saved).expect("deserialize combined story save");
        let serialized = serde_json::to_value(story).expect("serialize story save");

        assert_eq!(serialized["player_position"]["world"], "Midgard");
        let coordinates = serialized["player_position"]["position"]
            .as_array()
            .expect("position array");
        assert_eq!(coordinates[0], -3.0);
        assert!((coordinates[1].as_f64().expect("y coordinate") - 0.9).abs() < 1e-6);
        assert_eq!(coordinates[2], 11.0);
        assert!(serialized.get("current_world").is_none());
    }
}
