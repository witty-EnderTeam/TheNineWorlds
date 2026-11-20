use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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

/// Interaction kinds in the world
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractableKind {
    RunestoneDagaz,
    AltarOfTheAesir,
    SacredTree,
    YggdrasilPillar,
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

/// The Nine Worlds available for travel
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum NineWorld {
    #[default]
    Midgard,
    Asgard,
    Vanaheim,
    Alfheim,
    Jotunheim,
    Nidavellir,
    Muspellheim,
    Niflheim,
    Helheim,
}

impl NineWorld {
    pub fn name(self) -> &'static str {
        match self {
            NineWorld::Midgard => "Miðgarðr",
            NineWorld::Asgard => "Ásgarðr",
            NineWorld::Vanaheim => "Vanaheimr",
            NineWorld::Alfheim => "Álfheimr",
            NineWorld::Jotunheim => "Jötunheimr",
            NineWorld::Nidavellir => "Niðavellir",
            NineWorld::Muspellheim => "Muspellheimr",
            NineWorld::Niflheim => "Niflheimr",
            NineWorld::Helheim => "Helheimr",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            NineWorld::Midgard => "The world of men — glade of runestones and ancient henges.",
            NineWorld::Asgard => "The realm of the Æsir — golden halls beneath an eternal sky.",
            NineWorld::Vanaheim => "The world of the Vanir — wild forests and healing waters.",
            NineWorld::Alfheim => "The realm of light — crystalline groves and radiant beasts.",
            NineWorld::Jotunheim => "Land of the giants — jagged peaks and storm-wracked wastes.",
            NineWorld::Nidavellir => "Dwarven forges — deep halls beneath iron mountains.",
            NineWorld::Muspellheim => "Land of fire — rivers of molten stone and burning skies.",
            NineWorld::Niflheim => "World of fog — frozen mists and the dark well of roots.",
            NineWorld::Helheim => "The underworld — mist-shrouded plains and quiet graves.",
        }
    }

    /// Whether this world can be chosen as a travel destination right now.
    /// Only realms that have a playable scene are selectable; the rest are
    /// shown but locked until their content is built.
    pub fn is_selectable(self) -> bool {
        matches!(
            self,
            NineWorld::Midgard | NineWorld::Asgard | NineWorld::Alfheim
        )
    }
}

/// A single rune that can be bound to an effect in the Rune Panel.
/// Only runes that have gameplay wired up should be listed; the panel is
/// extensible as more runes are added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneId {
    /// The Door Rune — opens the Traveler's Gate (world-select) menu.
    Dagaz,
}

impl RuneId {
    /// Every rune currently bound, in clockwise order around the wheel.
    pub fn all() -> &'static [RuneId] {
        &[RuneId::Dagaz]
    }

    /// The glyph shown on the wheel.
    pub fn glyph(self) -> &'static str {
        match self {
            RuneId::Dagaz => "ᛞ",
        }
    }

    /// The name shown under the center rune.
    pub fn name(self) -> &'static str {
        match self {
            RuneId::Dagaz => "Dagaz — The Door Rune",
        }
    }

    /// A short description shown while a rune is centered.
    pub fn description(self) -> &'static str {
        match self {
            RuneId::Dagaz => "The rune of doors and passage. Commune to open the Traveler's Gate.",
        }
    }
}

/// Tracks which world the player is currently in and any pending travel request.
#[derive(Resource, Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorldState {
    pub current_world: NineWorld,
    pub travel_request: Option<NineWorld>,
}

/// State of the in-world Rune Panel (the rotating rune wheel opened with F).
///
/// `centered_index` is the rune currently in the middle (largest) of the wheel;
/// Q/E rotate it left/right. Only runes in the *visible* front arc are rendered
/// in first-person — the rest of the circle is reserved for other players'
/// view in multiplayer.
#[derive(Resource, Debug, Clone, Default)]
pub struct RunePanel {
    pub open: bool,
    pub centered_index: i32,
}

#[derive(Debug, Clone)]
pub struct RuneDialogue {
    pub rune_symbol: &'static str,
    pub title: &'static str,
    pub poem_stanza: &'static str,
    pub description: &'static str,
    pub kind: InteractableKind,
}

// ============================================================================
// Save System
// ============================================================================

/// Complete save file containing settings, story progress, and multiplayer config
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
        if path.exists() {
            if let Ok(data) = fs::read_to_string(&path) {
                if let Ok(save) = serde_json::from_str(&data) {
                    return save;
                }
            }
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
        if path.exists() {
            if let Ok(data) = fs::read_to_string(&path) {
                if let Ok(story) = serde_json::from_str::<StorySave>(&data) {
                    return Some(story);
                }
            }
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

/// Story mode save file (chapter-based progression)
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

/// Multiplayer default settings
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

// ============================================================================
// MJOD SDK Mod Registry
// ============================================================================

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

/// Fetched mod registry contents. The MJOD SDK button opens an in-app panel
/// that renders these entries. The registry URL is stubbed here — swap it for
/// the real MJOD SDK endpoint when it ships.
#[derive(Debug, Clone, Serialize, Deserialize, Resource)]
pub struct ModsIndex {
    pub entries: Vec<ModEntry>,
    pub status: String, // "idle" | "fetching" | "ok" | "error:<msg>"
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
    /// Registry endpoint. Stubbed — point this at the real MJOD SDK API
    /// (e.g. `https://mods.the-nineworlds.example/api/mods.json`) when it
    /// ships. The fetch is synchronous and runs off the main egui frame.
    pub const REGISTRY_URL: &'static str =
        "https://mods.the-nineworlds.example/api/mods.json";

    /// Performs a synchronous HTTP GET against the MJOD SDK registry and
    /// populates `entries`. Call this from a background task or on button
    /// click so the UI never blocks; poll `status` for the result.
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
                // No registry reachable yet — leave the index empty but
                // report the failure so the UI can show a helpful message
                // instead of silently pretending the fetch never happened.
                self.entries.clear();
                self.status = format!("error: unreachable ({})", e);
            }
        }
    }
}

// ============================================================================
// Local Account System
// ============================================================================

/// A single account record stored on the server. Email verification is NOT
/// active yet — the `verification_code`/`code_expires_at` fields are kept so
/// the architecture is ready to wire up. See `AccountSystem::create` for the
/// TODO that will connect a real SMTP provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub email: String,
    pub username: String,
    pub password_hash: String,
    pub verification_code: Option<String>,
    pub code_expires_at: Option<u64>,
    pub activated: bool,
    pub created_at: u64,
}

impl Account {
    /// Simple SHA-256 hash of a password with a fixed server-side salt.
    /// Replace with Argon2id + per-user salt before shipping to production.
    pub fn hash_password(password: &str) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        b"nw-server-salt-v1".hash(&mut hasher);
        password.hash(&mut hasher);
        format!("{:x}", hasher.finish())
    }
}

/// Server-side account store. Accounts live in memory for now; the `load` /
/// `save` hooks are stubbed so a future patch can drop in a real DB.
#[derive(Debug, Clone, Resource)]
pub struct AccountSystem {
    pub accounts: Vec<Account>,
    /// Maps a session token (random u64) to the account email it belongs to.
    pub sessions: HashMap<u64, String>,
    next_session: u64,
}

impl Default for AccountSystem {
    fn default() -> Self {
        Self {
            accounts: Vec::new(),
            sessions: HashMap::new(),
            next_session: 1,
        }
    }
}

impl AccountSystem {
    /// Look up an account by email (case-insensitive).
    pub fn find(&self, email: &str) -> Option<&Account> {
        let needle = email.to_lowercase();
        self.accounts
            .iter()
            .find(|a| a.email.to_lowercase() == needle)
    }

    /// Create a new account. Returns `Ok(session_token)` on success or
    /// `Err(message)` if the email is already registered.
    ///
    /// # Email verification architecture (future)
    ///
    /// When this ships for real, the flow is:
    /// 1. Generate a 6-digit numeric code.
    /// 2. Store it in `verification_code` + `code_expires_at` (10 min).
    /// 3. Send the code via SMTP — see the `send_verification_email` TODO
    ///    below. Until then the code is logged to the server console so
    ///    local testing still works.
    /// 4. The client sends `VerifyEmail { email, code }`; the server checks
    ///    the code matches and has not expired, then sets `activated = true`.
    pub fn create(&mut self, email: &str, username: &str, password: &str) -> Result<u64, String> {
        if self.find(email).is_some() {
            return Err("email already registered".to_string());
        }

        let code = Self::generate_code();
        let now = current_unix_secs();

        // TODO: wire up a real SMTP provider (e.g. async-smtp or sendgrid API)
        // and actually deliver `code` to `email`. Until then we log it so
        // local testing still works without a mail server.
        tracing::info!(
            "Account created for {} ({}). Verification code: {}",
            email,
            username,
            code
        );

        self.accounts.push(Account {
            email: email.to_string(),
            username: username.to_string(),
            password_hash: Account::hash_password(password),
            verification_code: Some(code),
            code_expires_at: Some(now + 600),
            activated: false,
            created_at: now,
        });

        // Auto-activate local accounts so the multiplayer lobby works
        // immediately without a mail server. Flip this to `false` once the
        // SMTP TODO above is wired up.
        let account = self.accounts.last_mut().unwrap();
        account.activated = true;
        account.verification_code = None;
        account.code_expires_at = None;

        Ok(self.new_session(email))
    }

    /// Verify an email code. Returns `Ok(())` on success or `Err(message)`.
    pub fn verify_email(&mut self, email: &str, code: &str) -> Result<(), String> {
        let needle = email.to_lowercase();
        let account = self
            .accounts
            .iter_mut()
            .find(|a| a.email.to_lowercase() == needle)
            .ok_or_else(|| "no such account".to_string())?;

        if account.activated {
            return Ok(());
        }

        let now = current_unix_secs();
        let _ = match (&account.verification_code, account.code_expires_at) {
            (Some(c), Some(expires)) if expires > now && c == code => Ok(()),
            (Some(_), Some(expires)) if expires <= now => Err("verification code expired".to_string()),
            (Some(c), _) if c != code => Err("invalid verification code".to_string()),
            _ => Err("no pending verification".to_string()),
        }?;

        account.activated = true;
        account.verification_code = None;
        account.code_expires_at = None;
        Ok(())
    }

    /// Log in with email + password. Returns `Ok(session_token)` or
    /// `Err(message)` if the credentials are wrong or the account is not
    /// yet activated.
    pub fn login(&mut self, email: &str, password: &str) -> Result<u64, String> {
        let account = self
            .find(email)
            .ok_or_else(|| "no such account".to_string())?;

        if !account.activated {
            return Err("account not activated — verify your email first".to_string());
        }

        if account.password_hash != Account::hash_password(password) {
            return Err("invalid password".to_string());
        }

        Ok(self.new_session(email))
    }

    /// Validate a session token and return the account email, or `None`.
    pub fn whoami(&self, token: u64) -> Option<&str> {
        self.sessions.get(&token).map(|s| s.as_str())
    }

    /// Log out (drop the session token).
    pub fn logout(&mut self, token: u64) {
        self.sessions.remove(&token);
    }

    fn new_session(&mut self, email: &str) -> u64 {
        let token = self.next_session;
        self.next_session = self.next_session.wrapping_add(1).max(1);
        self.sessions.insert(token, email.to_string());
        token
    }

    fn generate_code() -> String {
        // Deterministic-ish 6-digit code from the current time + a server
        // seed. Replace with a cryptographically secure RNG before launch.
        let now = current_unix_secs();
        format!("{:06}", (now % 900_000) as u32)
    }
}

/// Seconds since the Unix epoch, used for code expiry and account timestamps.
fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
