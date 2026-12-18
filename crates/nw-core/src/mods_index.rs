use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// A single mod entry returned by the MJOD SDK registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModEntry {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub downloads: u64,
    pub tags: Vec<String>,
}

/// Fetched mod registry contents (resource).
#[derive(Debug, Clone, Serialize, Deserialize, Resource)]
pub struct ModsIndex {
    pub entries: Vec<ModEntry>,
    pub status: String,
}

impl Default for ModsIndex {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            status: "idle".to_string(),
        }
    }
}

impl ModsIndex {
    pub const REGISTRY_URL: &'static str = "https://mods.the-nineworlds.example/api/mods.json";

    /// Fetches the mod registry from the remote URL.
    pub fn fetch(&mut self) {
        self.status = "fetching".to_string();
        let request = ureq::get(Self::REGISTRY_URL);
        match request.call() {
            Ok(response) => {
                let body = match response.into_string() {
                    Ok(s) => s,
                    Err(_) => {
                        self.status = "error: read body failed".to_string();
                        return;
                    }
                };
                match serde_json::from_str::<Vec<ModEntry>>(&body) {
                    Ok(entries) => {
                        self.entries = entries;
                        self.status = format!("ok: {} mods", self.entries.len());
                    }
                    Err(e) => {
                        self.status = format!("error: bad payload ({})", e);
                    }
                }
            }
            Err(e) => {
                self.entries.clear();
                self.status = format!("error: unreachable ({})", e);
            }
        }
    }
}

// Mod registry index: fetches and stores mod listings from remote API.
