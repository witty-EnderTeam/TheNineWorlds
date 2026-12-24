use bevy::{
    app::AppExit,
    prelude::*,
    window::{
        CursorGrabMode, CursorOptions, MonitorSelection, PresentMode, PrimaryWindow, WindowMode,
    },
};
use bevy_egui::{
    EguiContexts, EguiGlobalSettings, EguiPrimaryContextPass, PrimaryEguiContext,
    egui::{
        self, Align2, Color32, ColorImage, CornerRadius, FontId, Id, LayerId, Margin, Order, Pos2,
        Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
    },
};
use mod_loader::ModManager;
use tracing::info;

use nw_core::{
    ActiveInteraction, ChapterProgress, ChatState, GameState, InteractableKind, Mana, PlayerStats,
    PlayerStatsSave, RuneKnowledge, SaveFile, StorySave, WorldState,
};
use nw_renderer::{CameraLook, despawn_world_scene};
#[allow(clippy::single_component_path_imports)]
use webbrowser;

/// Plugin providing all UI menus: title, settings, pause, rune panel, etc.
pub struct MenuPlugin;

// ============================================================================
// Resources & State Tracking
// ============================================================================

#[derive(Resource)]
struct MultiplayerConfig {
    player_name: String,
    server_ip: String,
    server_port: String,
}

impl Default for MultiplayerConfig {
    fn default() -> Self {
        Self {
            player_name: "Wanderer".to_owned(),
            server_ip: "127.0.0.1".to_owned(),
            server_port: "7777".to_owned(),
        }
    }
}

pub use nw_core::GameSettings;

/// Which game mode was selected on the New Game screen.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ActiveGameMode {
    #[default]
    Singleplayer,
    Multiplayer,
}

impl ActiveGameMode {
    fn into_state(self) -> GameState {
        match self {
            ActiveGameMode::Singleplayer => GameState::Singleplayer,
            ActiveGameMode::Multiplayer => GameState::InGameMultiplayer,
        }
    }

    fn label(self) -> &'static str {
        match self {
            ActiveGameMode::Singleplayer => "SINGLEPLAYER • MIDGARD",
            ActiveGameMode::Multiplayer => "MULTIPLAYER • MIDGARD",
        }
    }
}

/// Where to return after leaving Settings menu.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SettingsReturnTarget {
    #[default]
    TitleScreen,
    Paused,
}

/// Which settings tab is active.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SettingsTab {
    #[default]
    Video,
    Audio,
    Controls,
    Gameplay,
}

#[derive(Resource, Default)]
struct MenuNavigation {
    active_mode: ActiveGameMode,
    settings_return_to: SettingsReturnTarget,
    active_settings_tab: SettingsTab,
    confirm_quit_to_title: bool,
    /// True once the current play session has been initialized from disk. Pausing and resuming
    /// must not re-enter the load path or respawn the scene.
    session_active: bool,
}

#[derive(Resource, Default)]
struct ModBrowserState {
    status: Option<String>,
}

/// Tracks the animation drop-down menu state.
#[derive(Resource, Default)]
struct AnimationMenu {
    pub open: bool,
    pub selected: AvatarPose,
}

/// Player avatar pose states displayed in the animation menu.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum AvatarPose {
    #[default]
    Idle,
    Walk,
    Sprint,
    Jump,
}

impl AvatarPose {
    fn label(self) -> &'static str {
        match self {
            AvatarPose::Idle => "Idle",
            AvatarPose::Walk => "Walk",
            AvatarPose::Sprint => "Sprint",
            AvatarPose::Jump => "Jump",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            AvatarPose::Idle => "⏸",
            AvatarPose::Walk => "🚶",
            AvatarPose::Sprint => "🏃",
            AvatarPose::Jump => "⬆",
        }
    }
}

// ============================================================================
// Plugin Setup
// ============================================================================

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        // We manage the primary egui context ourselves on a persistent UI camera. Letting
        // bevy_egui auto-attach it to the first camera breaks every menu/HUD as soon as that
        // camera is despawned (for example when leaving the title screen).
        app.init_resource::<EguiGlobalSettings>();
        app.world_mut()
            .resource_mut::<EguiGlobalSettings>()
            .auto_create_primary_context = false;

        app.init_state::<GameState>()
            .init_resource::<MultiplayerConfig>()
            .insert_resource(GameSettings::load_or_default())
            .insert_resource(SaveFile::load_or_default())
            .init_resource::<MenuNavigation>()
            .init_resource::<ModBrowserState>()
            .init_resource::<AnimationMenu>()
            .init_resource::<nw_core::ModsIndex>()
            .init_resource::<LogoImage>()
            .init_resource::<WorldState>()
            .init_resource::<PlayerStats>()
            .init_resource::<Mana>()
            .init_resource::<RuneKnowledge>()
            .init_resource::<ActiveInteraction>()
            .init_resource::<ChatState>()
            .init_resource::<crate::stats::PerformanceStats>()
            .add_systems(Startup, (load_logo, setup_ui_camera))
            .add_systems(
                Update,
                (
                    chat_hotkeys,
                    toggle_pause,
                    sync_chat_cursor,
                    apply_window_settings,
                    crate::stats::record_frame_stats,
                    crate::stats::toggle_stats_hud,
                )
                    .chain(),
            )
            .add_systems(EguiPrimaryContextPass, crate::stats::stats_hud_ui)
            .add_systems(
                EguiPrimaryContextPass,
                title_screen_ui.run_if(in_state(GameState::TitleScreen)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                mods_screen_ui
                    .run_if(in_state(GameState::Mods))
                    .run_if(resource_exists::<ModManager>),
            )
            .add_systems(
                EguiPrimaryContextPass,
                pause_menu_ui.run_if(in_state(GameState::Paused)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                multiplayer_lobby_ui.run_if(in_state(GameState::MultiplayerLobby)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                settings_menu_ui.run_if(in_state(GameState::SettingsMenu)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (ingame_hud_ui, chat_ui, animation_menu_ui)
                    .run_if(in_state(GameState::Singleplayer)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (ingame_hud_ui, chat_ui, animation_menu_ui)
                    .run_if(in_state(GameState::InGameMultiplayer)),
            )
            .add_systems(
                OnEnter(GameState::Singleplayer),
                (lock_cursor, on_enter_singleplayer, load_story_on_enter),
            )
            .add_systems(
                OnEnter(GameState::InGameMultiplayer),
                (lock_cursor, on_enter_multiplayer),
            )
            .add_systems(
                OnEnter(GameState::Paused),
                (unlock_cursor, reset_pause_state, save_on_pause),
            )
            .add_systems(
                OnEnter(GameState::TitleScreen),
                (unlock_cursor, reload_save_on_title, despawn_world_scene),
            )
            .add_systems(OnEnter(GameState::MultiplayerLobby), unlock_cursor)
            .add_systems(OnEnter(GameState::SettingsMenu), unlock_cursor)
            .add_systems(OnExit(GameState::SettingsMenu), save_settings_on_exit)
            .add_systems(OnEnter(GameState::Mods), unlock_cursor)
            .add_systems(
                OnEnter(GameState::Mods),
                refresh_mod_browser.run_if(resource_exists::<ModManager>),
            );
    }
}

/// Spawns the persistent overlay camera that owns the primary egui context. It lives for the
/// whole application lifetime so menus, the pause screen, and in-game HUDs always have a
/// valid context regardless of which 3D/menu cameras currently exist.
fn setup_ui_camera(mut commands: Commands) {
    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        Camera {
            order: 100,
            clear_color: ClearColorConfig::None,
            ..default()
        },
    ));
}

/// Holds the decoded logo image (project root `assets/logo.png`) so the
/// title screen can display it.
#[derive(Resource, Default)]
pub struct LogoImage {
    pub image: Option<ColorImage>,
    pub texture: Option<TextureHandle>,
}

/// Loads and decodes the game logo once at startup.
fn load_logo(mut logo: ResMut<LogoImage>) {
    if logo.image.is_some() {
        return;
    }
    let path = find_logo_path();
    match std::fs::read(&path) {
        Ok(bytes) => match image::load_from_memory(&bytes) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let pixels: Vec<Color32> = rgba
                    .pixels()
                    .map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3]))
                    .collect();
                logo.image = Some(ColorImage::new(
                    [rgba.width() as usize, rgba.height() as usize],
                    pixels,
                ));
            }
            Err(e) => tracing::error!("Failed to decode {}: {e}", path.display()),
        },
        Err(e) => tracing::error!("Failed to read {}: {e}", path.display()),
    }
}

/// Locates `assets/logo.png` relative to the working directory, falling back
/// to the project root `logo.png`.
fn find_logo_path() -> std::path::PathBuf {
    let candidates = [
        std::path::PathBuf::from("assets/logo.png"),
        std::path::PathBuf::from("../assets/logo.png"),
        std::path::PathBuf::from("logo.png"),
        std::path::PathBuf::from("../logo.png"),
    ];
    candidates
        .iter()
        .find(|p| p.exists())
        .cloned()
        .unwrap_or_else(|| candidates[0].to_path_buf())
}

fn on_enter_singleplayer(mut nav: ResMut<MenuNavigation>) {
    nav.active_mode = ActiveGameMode::Singleplayer;
}

fn on_enter_multiplayer(mut nav: ResMut<MenuNavigation>) {
    nav.active_mode = ActiveGameMode::Multiplayer;
}

fn reset_pause_state(mut nav: ResMut<MenuNavigation>) {
    nav.confirm_quit_to_title = false;
}

// ============================================================================
// Save / Load Wiring
// ============================================================================

/// On entering singleplayer, load any existing story save and apply it to the
/// world state so the player resumes where they left off.
fn load_story_on_enter(
    mut nav: ResMut<MenuNavigation>,
    mut save: ResMut<SaveFile>,
    mut world_state: ResMut<WorldState>,
    mut player_stats: ResMut<PlayerStats>,
    mut rune_knowledge: ResMut<RuneKnowledge>,
) {
    // Resuming from the pause or settings screen re-enters Singleplayer; keep the live
    // session intact instead of reloading the save and rebuilding the world.
    if nav.session_active {
        return;
    }
    nav.session_active = true;
    if let Some(story) = SaveFile::load_story() {
        save.story = Some(story.clone());
        world_state.set_location(story.player_position.world, story.player_position.position);
        *player_stats = PlayerStats::from(story.player_stats);
        rune_knowledge.discovered_runes = story.rune_knowledge.into_iter().collect();
        info!(
            "Loaded story save — chapter {} completed: {:?}",
            story.current_chapter, story.completed_chapters
        );
    }
}

/// On pause, persist the current world state and player stats to disk so the
/// save survives a crash or an accidental quit.
fn save_on_pause(
    mut save: ResMut<SaveFile>,
    world_state: Res<WorldState>,
    player_stats: Res<PlayerStats>,
    rune_knowledge: Res<RuneKnowledge>,
) {
    let story = StorySave {
        current_chapter: world_state.player_position.world as u32,
        completed_chapters: vec![],
        player_position: world_state.player_position,
        player_stats: PlayerStatsSave::from(player_stats.clone()),
        rune_knowledge: rune_knowledge.discovered_runes.iter().cloned().collect(),
        chapter_progress: ChapterProgress::default(),
        playtime_seconds: 0.0,
        last_checkpoint: None,
    };
    save.save_story(story);
}

/// When returning to the title screen, reload the full SaveFile so any
/// settings changes made in the settings menu are reflected.
fn reload_save_on_title(mut save: ResMut<SaveFile>, mut nav: ResMut<MenuNavigation>) {
    *save = SaveFile::load_or_default();
    nav.session_active = false;
    nav.confirm_quit_to_title = false;
}

// ============================================================================
// Theme Palette
// ============================================================================

mod theme {
    use super::Color32;

    // Pragmata-inspired lunar-technical palette: near-black grounds, cold
    // cobalt selection bars, pale cyan-white type and a single warning red.
    pub const BG_DEEP: Color32 = Color32::from_rgb(4, 6, 10);
    pub const PANEL_BG: Color32 = Color32::from_rgba_premultiplied(8, 12, 19, 238);
    pub const CARD_BG: Color32 = Color32::from_rgba_premultiplied(10, 15, 23, 222);
    pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(2, 4, 8, 214);

    pub const ACCENT: Color32 = Color32::from_rgb(26, 92, 255);
    pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(122, 176, 255);
    pub const CYAN: Color32 = Color32::from_rgb(154, 210, 255);
    pub const DANGER: Color32 = Color32::from_rgb(255, 66, 76);

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 240, 250);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(150, 166, 188);
    pub const TEXT_DIM: Color32 = Color32::from_rgb(84, 98, 118);

    pub const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(150, 190, 255, 34);
    pub const BORDER_ACCENT: Color32 = Color32::from_rgba_premultiplied(70, 130, 255, 130);
}

// ============================================================================
// Title Screen
// ============================================================================

fn title_screen_ui(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    mut nav: ResMut<MenuNavigation>,
    mut exit: MessageWriter<AppExit>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut logo: ResMut<LogoImage>,
    settings: Res<GameSettings>,
) -> Result {
    let context = contexts.ctx_mut()?;
    apply_norse_style(context);
    paint_title_backdrop(context, time.elapsed_secs());

    // Keep subtle background embers/runes animating smoothly.
    context.request_repaint();

    // Quick-start shortcut with Enter when no widget holds focus.
    if keys.just_pressed(KeyCode::Enter) && context.memory(|m| m.focused().is_none()) {
        next_state.set(GameState::Singleplayer);
    }

    let viewport = context.viewport_rect();
    let compact = viewport.width() < 860.0;
    let short = viewport.height() < 800.0;
    let side_pad = if compact { 28.0 } else { 64.0 };
    let menu_width = (viewport.width() - side_pad * 2.0).clamp(260.0, 390.0);

    egui::Area::new(Id::new("title_screen_layout"))
        .fixed_pos(viewport.min)
        .order(Order::Middle)
        .show(context, |ui| {
            ui.set_min_size(viewport.size());
            ui.set_max_size(viewport.size());

            egui::Frame::new()
                .inner_margin(Margin::symmetric(
                    side_pad as i8,
                    if short { 18 } else { 36 },
                ))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());

                    ui.horizontal(|ui| {
                        // Left Column: Brand + Primary Navigation
                        ui.vertical(|ui| {
                            ui.set_width(menu_width);
                            let vertical_offset = if short {
                                8.0
                            } else {
                                ((viewport.height() - 520.0) * 0.42).clamp(16.0, 180.0)
                            };
                            ui.add_space(vertical_offset);

                            // Game logo above the title text
                            if let Some(img) = logo.image.as_ref() {
                                // Create texture on first use
                                if logo.texture.is_none() {
                                    let tex = context.load_texture(
                                        "game_logo",
                                        img.clone(),
                                        TextureOptions::default(),
                                    );
                                    logo.texture = Some(tex);
                                }
                                if let Some(tex) = logo.texture.as_ref() {
                                    let max_w = menu_width * 0.92;
                                    let max_h = if short {
                                        96.0
                                    } else {
                                        (viewport.height() * 0.30).clamp(60.0, 220.0)
                                    };
                                    let scale = (max_w / tex.size()[0] as f32)
                                        .min(max_h / tex.size()[1] as f32)
                                        .min(1.0);
                                    let size = Vec2::new(
                                        tex.size()[0] as f32 * scale,
                                        tex.size()[1] as f32 * scale,
                                    );
                                    ui.add(egui::Image::new(egui::load::SizedTexture::new(
                                        tex.id(),
                                        size,
                                    )));
                                    ui.add_space(10.0);
                                }
                            }

                            ui.label(
                                RichText::new("MADE BY THE ENDER TEAM")
                                    .font(FontId::proportional(13.0))
                                    .color(theme::ACCENT)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("THE NINE WORLDS")
                                    .font(FontId::proportional(if compact || short {
                                        32.0
                                    } else {
                                        42.0
                                    }))
                                    .color(theme::TEXT_PRIMARY)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Explore Miðgarðr — glade of runestones and ancient henges.")
                                    .font(FontId::proportional(if short { 14.0 } else { 16.0 }))
                                    .color(theme::TEXT_MUTED),
                            );

                            ui.add_space(if short { 10.0 } else { 18.0 });
                            draw_rune_divider(ui, menu_width, theme::ACCENT);
                            ui.add_space(if short { 10.0 } else { 22.0 });

                            if rpg_menu_button(
                                ui,
                                "title_singleplayer",
                                "Singleplayer",
                                Some("Enter The Game"),
                                Some("Enter"),
                                theme::ACCENT,
                                true,
                                true,
                                menu_width,
                            )
                            .clicked()
                            {
                                next_state.set(GameState::Singleplayer);
                            }

                            ui.add_space(10.0);

                            if rpg_menu_button(
                                ui,
                                "title_multiplayer",
                                "Multiplayer",
                                Some("Join a Server"),
                                None,
                                theme::CYAN,
                                false,
                                true,
                                menu_width,
                            )
                            .clicked()
                            {
                                next_state.set(GameState::MultiplayerLobby);
                            }

                            ui.add_space(10.0);

                            if rpg_menu_button(
                                ui,
                                "title_settings",
                                "Settings",
                                Some("Video, Audio, Controls & Gameplay"),
                                None,
                                theme::CYAN,
                                false,
                                true,
                                menu_width,
                            )
                            .clicked()
                            {
                                nav.settings_return_to = SettingsReturnTarget::TitleScreen;
                                next_state.set(GameState::SettingsMenu);
                            }

                            ui.add_space(10.0);

                            if rpg_menu_button(
                                ui,
                                "title_mods",
                                "Mods",
                                Some("Install & manage mods"),
                                None,
                                theme::CYAN,
                                false,
                                true,
                                menu_width,
                            )
                            .clicked()
                            {
                                next_state.set(GameState::Mods);
                            }

                            ui.add_space(if short { 8.0 } else { 18.0 });

                            if rpg_menu_button(
                                ui,
                                "title_quit",
                                "Quit to Desktop",
                                None,
                                None,
                                theme::DANGER,
                                false,
                                true,
                                menu_width,
                            )
                            .clicked()
                            {
                                exit.write(AppExit::Success);
                            }
                        });

                        // Right Column: Atmospheric Lore & Controls Card on wider screens
                        if !compact {
                            ui.add_space(ui.available_width() - 340.0);
                            ui.vertical(|ui| {
                                ui.set_width(340.0);
                                let card_offset =
                                    ((viewport.height() - 320.0) * 0.56).clamp(32.0, 260.0);
                                ui.add_space(card_offset);

                                norse_card_frame().show(ui, |ui| {
                                    ui.set_width(304.0);
                                    ui.label(
                                        RichText::new("CONTEXT")
                                            .font(FontId::proportional(12.0))
                                            .color(theme::ACCENT)
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(
                                            "Miðgarðr is the world of men — a glade of runestones, ancient henges, \
                                             and pine-shadowed paths beneath the World Tree. Explore the terrain, \
                                             commune with its landmarks, and uncover what the old verses remember.",
                                        )
                                        .font(FontId::proportional(13.5))
                                        .color(theme::TEXT_MUTED),
                                    );

                                    ui.add_space(14.0);
                                    draw_rune_divider(ui, 304.0, theme::BORDER_ACCENT);
                                    ui.add_space(12.0);

                                    ui.label(
                                        RichText::new("CONTROLS")
                                            .font(FontId::proportional(12.0))
                                            .color(theme::CYAN)
                                            .strong(),
                                    );
                                    ui.add_space(6.0);
                                    control_row(ui, "Move", "W A S D");
                                    control_row(ui, "Look", "Mouse");
                                    control_row(ui, "Sprint", "Ctrl / double-W");
                                    control_row(ui, "Crouch", "Shift");
                                    control_row(ui, "Jump / Fly", "Space");
                                    control_row(ui, "Camera Mode", "F4");
                                    control_row(ui, "Performance HUD", "F5");
                                    if settings.chat_enabled {
                                        control_row(ui, "Chat", "T");
                                    }
                                    control_row(ui, "Pause / Menu", "Esc");
                                });
                            });
                        }
                    });
                });
        });

    // Bottom Footer Bar
    egui::Area::new(Id::new("title_footer"))
        .anchor(Align2::LEFT_BOTTOM, [side_pad, -18.0])
        .order(Order::Middle)
        .show(context, |ui| {
            ui.set_width((viewport.width() - side_pad * 2.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("v0.1.0 • Copyright 2026 The Ender Team")
                        .font(FontId::monospace(11.5))
                        .color(theme::TEXT_DIM),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Press [Enter] to start Singleplayer")
                            .font(FontId::proportional(12.0))
                            .color(theme::TEXT_DIM),
                    );
                });
            });
        });

    Ok(())
}

// ============================================================================
// Pause Menu
// ============================================================================

fn refresh_mod_browser(mut manager: ResMut<ModManager>, mut browser: ResMut<ModBrowserState>) {
    browser.status = match manager.discover_mods() {
        Ok(()) => Some(format!(
            "Found {} installed mod(s).",
            manager.available_mods.len()
        )),
        Err(error) => Some(format!("Could not scan mods directory: {error:#}")),
    };
}

fn mods_screen_ui(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    mut manager: ResMut<ModManager>,
    mut browser: ResMut<ModBrowserState>,
    time: Res<Time>,
) -> Result {
    let context = contexts.ctx_mut()?;
    apply_norse_style(context);
    paint_title_backdrop(context, time.elapsed_secs());
    context.request_repaint();

    let mut toggle_mod = None;
    let viewport = context.viewport_rect();
    egui::Area::new(Id::new("mods_screen"))
        .fixed_pos(viewport.min)
        .order(Order::Middle)
        .show(context, |ui| {
            ui.set_min_size(viewport.size());
            ui.set_max_size(viewport.size());
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                if ui.button("Back to main menu").clicked() {
                    next_state.set(GameState::TitleScreen);
                }
                ui.add_space(12.0);
                ui.heading(RichText::new("MODS").color(theme::ACCENT_BRIGHT).strong());
            });
            ui.label(
                RichText::new(format!(
                    "Install location: {}",
                    manager.mods_directory.display()
                ))
                .color(theme::TEXT_MUTED),
            );
            ui.label(
                RichText::new("DLLs need a same-name .toml manifest beside them.")
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Refresh").clicked() {
                    browser.status = match manager.discover_mods() {
                        Ok(()) => Some(format!(
                            "Found {} installed mod(s).",
                            manager.available_mods.len()
                        )),
                        Err(error) => Some(format!("Could not scan mods directory: {error:#}")),
                    };
                }
                if ui.button("Install & load DLL...").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_title("Select a The Nine Worlds mod DLL")
                        .add_filter("Mod DLL", &["dll"])
                        .pick_file()
                {
                    browser.status = match manager.install_mod_library(&path) {
                        Ok(name) => match manager.enable_mod(&name) {
                            Ok(()) => Some(format!("Installed and enabled '{name}'.")),
                            Err(error) => Some(format!(
                                "Installed '{name}', but could not load it: {error:#}"
                            )),
                        },
                        Err(error) => Some(format!("Could not install DLL: {error:#}")),
                    };
                }
            });
            if let Some(status) = &browser.status {
                ui.label(RichText::new(status).color(theme::TEXT_MUTED));
            }
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .max_height(ui.available_height())
                .show(ui, |ui| {
                    if manager.available_mods.is_empty() {
                        ui.label(RichText::new("No mods installed yet.").color(theme::TEXT_MUTED));
                    }

                    for mod_info in &manager.available_mods {
                        let enabled = manager.loaded_mods.contains_key(&mod_info.name);
                        egui::Frame::new()
                            .fill(theme::CARD_BG)
                            .stroke(egui::Stroke::new(1.0, theme::BORDER_SUBTLE))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&mod_info.name)
                                                .color(theme::TEXT_PRIMARY)
                                                .strong(),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "v{} by {}",
                                                mod_info.version, mod_info.author
                                            ))
                                            .color(theme::TEXT_MUTED),
                                        );
                                        ui.label(
                                            RichText::new(&mod_info.description)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .button(if enabled { "Disable" } else { "Enable" })
                                                .clicked()
                                            {
                                                toggle_mod = Some(mod_info.name.clone());
                                            }
                                            ui.label(if enabled { "Enabled" } else { "Disabled" });
                                        },
                                    );
                                });
                            });
                        ui.add_space(6.0);
                    }
                });
        });

    if let Some(name) = toggle_mod {
        browser.status = match manager.toggle_mod(&name) {
            Ok(()) => Some(format!(
                "{} '{name}'.",
                if manager.loaded_mods.contains_key(&name) {
                    "Enabled"
                } else {
                    "Disabled"
                }
            )),
            Err(error) => Some(format!("Could not change '{name}': {error:#}")),
        };
    }

    Ok(())
}

fn pause_menu_ui(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    mut nav: ResMut<MenuNavigation>,
    settings: Res<GameSettings>,
) -> Result {
    let context = contexts.ctx_mut()?;
    apply_norse_style(context);
    paint_pause_backdrop(context);
    context.request_repaint();

    let viewport = context.viewport_rect();
    let show_side_panel = viewport.width() > 780.0;
    let menu_width = 340.0;

    egui::Area::new(Id::new("pause_menu_modal"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Middle)
        .show(context, |ui| {
            norse_modal_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Main Pause Column
                    ui.vertical(|ui| {
                        ui.set_width(menu_width);

                        ui.label(
                            RichText::new(nav.active_mode.label())
                                .font(FontId::monospace(11.5))
                                .color(theme::ACCENT),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("GAME PAUSED")
                                .font(FontId::proportional(28.0))
                                .color(theme::TEXT_PRIMARY)
                                .strong(),
                        );

                        ui.add_space(12.0);
                        draw_rune_divider(ui, menu_width, theme::ACCENT);
                        ui.add_space(18.0);

                        if rpg_menu_button(
                            ui,
                            "pause_resume",
                            "Resume",
                            Some("Return to the world"),
                            Some("Esc"),
                            theme::ACCENT,
                            true,
                            true,
                            menu_width,
                        )
                        .clicked()
                        {
                            next_state.set(nav.active_mode.into_state());
                        }

                        ui.add_space(10.0);

                        if rpg_menu_button(
                            ui,
                            "pause_settings",
                            "Settings",
                            Some("Audio, Controls & Display"),
                            None,
                            theme::CYAN,
                            false,
                            true,
                            menu_width,
                        )
                        .clicked()
                        {
                            nav.settings_return_to = SettingsReturnTarget::Paused;
                            next_state.set(GameState::SettingsMenu);
                        }

                        ui.add_space(10.0);

                        if !nav.confirm_quit_to_title {
                            if rpg_menu_button(
                                ui,
                                "pause_title",
                                "Return to Title",
                                Some("Leave current session"),
                                None,
                                theme::DANGER,
                                false,
                                true,
                                menu_width,
                            )
                            .clicked()
                            {
                                nav.confirm_quit_to_title = true;
                            }
                        } else {
                            // Inline confirmation box prevents accidental exits
                            egui::Frame::new()
                                .fill(Color32::from_rgba_premultiplied(45, 22, 24, 210))
                                .stroke(Stroke::new(1.0, theme::DANGER))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width(menu_width - 24.0);
                                    ui.label(
                                        RichText::new("Return to the Title Screen?")
                                            .font(FontId::proportional(14.0))
                                            .color(theme::TEXT_PRIMARY)
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        let half = (menu_width - 34.0) * 0.5;
                                        if compact_action_button(
                                            ui,
                                            "confirm_exit_title",
                                            "Confirm",
                                            theme::DANGER,
                                            half,
                                        )
                                        .clicked()
                                        {
                                            nav.confirm_quit_to_title = false;
                                            next_state.set(GameState::TitleScreen);
                                        }
                                        if compact_action_button(
                                            ui,
                                            "cancel_exit_title",
                                            "Cancel",
                                            theme::TEXT_MUTED,
                                            half,
                                        )
                                        .clicked()
                                        {
                                            nav.confirm_quit_to_title = false;
                                        }
                                    });
                                });
                        }
                    });

                    // Secondary Controls & Realm Card
                    if show_side_panel {
                        ui.add_space(24.0);

                        // Vertical divider line
                        let (div_rect, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 245.0), Sense::hover());
                        ui.painter().line_segment(
                            [div_rect.center_top(), div_rect.center_bottom()],
                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                        );

                        ui.add_space(24.0);

                        ui.vertical(|ui| {
                            ui.set_width(230.0);
                            ui.add_space(4.0);

                            ui.label(
                                RichText::new("KEYBINDINGS")
                                    .font(FontId::proportional(12.0))
                                    .color(theme::ACCENT)
                                    .strong(),
                            );
                            ui.add_space(10.0);
                            control_row(ui, "Move", "W A S D");
                            control_row(ui, "Camera", "Mouse");
                            control_row(ui, "Sprint", "Ctrl / double-W");
                            control_row(ui, "Crouch", "Shift");
                            control_row(ui, "Jump / Fly", "Space");
                            control_row(ui, "Camera Mode", "F4");
                            control_row(ui, "Performance HUD", "F5");
                            if settings.chat_enabled {
                                control_row(ui, "Chat", "T");
                            }
                            control_row(ui, "Resume", "Esc");

                            ui.add_space(14.0);
                            draw_rune_divider(ui, 230.0, theme::BORDER_SUBTLE);
                            ui.add_space(10.0);

                            // Session Tips carousel
                            ui.label(
                                RichText::new("SESSION TIP")
                                    .font(FontId::proportional(11.5))
                                    .color(theme::CYAN)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "You can adjust mouse sensitivity and field of view \
                                     anytime under Settings.",
                                )
                                .font(FontId::proportional(12.5))
                                .color(theme::TEXT_MUTED),
                            );

                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("TIP")
                                    .font(FontId::proportional(11.5))
                                    .color(theme::ACCENT)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Press F to open the Rune Panel and rotate through \
                                     bound runes with Q/E.",
                                )
                                .font(FontId::proportional(12.5))
                                .color(theme::TEXT_MUTED),
                            );

                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("TIP")
                                    .font(FontId::proportional(11.5))
                                    .color(theme::ACCENT)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Commune with runestones and altars to discover \
                                     ancient knowledge and restore your spirit.",
                                )
                                .font(FontId::proportional(12.5))
                                .color(theme::TEXT_MUTED),
                            );

                            ui.add_space(14.0);
                            draw_rune_divider(ui, 230.0, theme::BORDER_SUBTLE);
                            ui.add_space(10.0);

                            // Mjod SDK button in pause menu
                            let btn = egui::Button::new(
                                RichText::new("⚙ MJOD SDK")
                                    .font(FontId::proportional(11.0))
                                    .color(theme::TEXT_MUTED),
                            )
                            .fill(Color32::from_rgba_premultiplied(18, 24, 34, 180))
                            .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(2))
                            .min_size(Vec2::new(230.0, 28.0));

                            if ui.add(btn).clicked() {
                                let _ = webbrowser::open("file://mods/index.html");
                            }
                        });
                    }
                });
            });
        });

    Ok(())
}

// ============================================================================
// Settings Menu
// ============================================================================

fn settings_menu_ui(
    mut contexts: EguiContexts,
    mut settings: ResMut<GameSettings>,
    mut nav: ResMut<MenuNavigation>,
    mut next_state: ResMut<NextState<GameState>>,
) -> Result {
    let context = contexts.ctx_mut()?;
    context.request_repaint();
    apply_norse_style(context);

    if nav.settings_return_to == SettingsReturnTarget::TitleScreen {
        paint_title_backdrop(context, 0.0);
    } else {
        paint_pause_backdrop(context);
    }

    let viewport = context.viewport_rect();
    let panel_width = (viewport.width() - 48.0).clamp(360.0, 640.0);
    let content_height = (viewport.height() - 330.0).clamp(180.0, 460.0);

    egui::Area::new(Id::new("settings_modal"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Middle)
        .show(context, |ui| {
            norse_modal_frame().show(ui, |ui| {
                ui.set_width(panel_width);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("CONFIGURATION")
                                .font(FontId::monospace(11.5))
                                .color(theme::ACCENT),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("SETTINGS")
                                .font(FontId::proportional(28.0))
                                .color(theme::TEXT_PRIMARY)
                                .strong(),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("LIVE PREVIEW")
                                    .font(FontId::monospace(10.0))
                                    .color(theme::CYAN),
                            );
                            ui.label(
                                RichText::new("Changes apply instantly and save on exit.")
                                    .font(FontId::proportional(11.0))
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    });
                });

                ui.add_space(12.0);
                draw_rune_divider(ui, panel_width, theme::ACCENT);
                ui.add_space(14.0);

                // Category Tabs
                ui.horizontal(|ui| {
                    let tab_width = (panel_width - 24.0) / 4.0;
                    for (tab, label) in [
                        (SettingsTab::Video, "Video"),
                        (SettingsTab::Audio, "Audio"),
                        (SettingsTab::Controls, "Controls"),
                        (SettingsTab::Gameplay, "Gameplay"),
                    ] {
                        let selected = nav.active_settings_tab == tab;
                        if tab_button(ui, label, selected, tab_width).clicked() {
                            nav.active_settings_tab = tab;
                        }
                    }
                });

                ui.add_space(16.0);

                egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .max_height(content_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        norse_card_frame().show(ui, |ui| {
                            ui.set_width(panel_width - 32.0);
                            ui.set_min_height(content_height - 32.0);

                            match nav.active_settings_tab {
                                SettingsTab::Video => {
                                    setting_section_header(ui, "DISPLAY");
                                    setting_toggle(
                                        ui,
                                        "Fullscreen",
                                        "Use borderless fullscreen on the current monitor.",
                                        &mut settings.fullscreen,
                                    );
                                    setting_toggle(
                                        ui,
                                        "Vertical Sync (VSync)",
                                        "Synchronize frame rate with your monitor refresh rate.",
                                        &mut settings.vsync,
                                    );
                                    setting_toggle(
                                        ui,
                                        "Dynamic Shadows",
                                        "Cast shadow maps from the sun and local lights.",
                                        &mut settings.shadows,
                                    );
                                    ui.add_space(4.0);
                                    setting_slider(
                                        ui,
                                        "Field of View",
                                        &mut settings.fov_degrees,
                                        60.0..=110.0,
                                        |v| format!("{v:.0}°"),
                                    );
                                    ui.add_space(10.0);
                                    setting_slider(
                                        ui,
                                        "View Distance",
                                        &mut settings.view_distance,
                                        40.0..=200.0,
                                        |v| format!("{v:.0} m"),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Distance before terrain fades into the realm's fog.",
                                        )
                                        .font(FontId::proportional(12.0))
                                        .color(theme::TEXT_MUTED),
                                    );
                                }
                                SettingsTab::Audio => {
                                    setting_section_header(ui, "MIX");
                                    percentage_slider(
                                        ui,
                                        "Master Volume",
                                        &mut settings.master_volume,
                                    );
                                    ui.add_space(10.0);
                                    percentage_slider(
                                        ui,
                                        "Music Volume",
                                        &mut settings.music_volume,
                                    );
                                    ui.add_space(10.0);
                                    percentage_slider(
                                        ui,
                                        "Effects Volume",
                                        &mut settings.sfx_volume,
                                    );
                                    ui.add_space(6.0);
                                    setting_toggle(
                                        ui,
                                        "Mute All Audio",
                                        "Silence music and sound effects without changing volumes.",
                                        &mut settings.mute_audio,
                                    );
                                }
                                SettingsTab::Controls => {
                                    setting_section_header(ui, "MOUSE & CAMERA");
                                    setting_slider(
                                        ui,
                                        "Mouse Sensitivity",
                                        &mut settings.mouse_sensitivity,
                                        0.2..=3.0,
                                        |v| format!("{v:.2}x"),
                                    );
                                    ui.add_space(10.0);
                                    setting_toggle(
                                        ui,
                                        "Invert Y-Axis",
                                        "Flip vertical mouse look.",
                                        &mut settings.invert_y,
                                    );
                                    ui.add_space(4.0);
                                    draw_rune_divider(ui, panel_width - 32.0, theme::BORDER_ACCENT);
                                    ui.add_space(10.0);
                                    setting_section_header(ui, "KEYBINDINGS");
                                    control_row(ui, "Move", "W A S D");
                                    control_row(ui, "Look", "Mouse");
                                    control_row(ui, "Sprint", "Ctrl / double-W");
                                    control_row(ui, "Crouch", "Shift");
                                    control_row(ui, "Jump / Fly", "Space");
                                    control_row(ui, "Camera Mode", "F4");
                                    control_row(ui, "Performance HUD", "F5");
                                    control_row(ui, "Interact", "E");
                                    if settings.chat_enabled {
                                        control_row(ui, "Chat", "T");
                                    }
                                    control_row(ui, "Pause / Back", "Esc");
                                }
                                SettingsTab::Gameplay => {
                                    setting_section_header(ui, "MOVEMENT");
                                    setting_toggle(
                                        ui,
                                        "Enable Flying",
                                        "Take off with a mid-air Space press. Holding Space ascends and Shift descends; double-tap Space to land. Grants infinite stamina.",
                                        &mut settings.flying,
                                    );
                                    ui.add_space(4.0);
                                    draw_rune_divider(ui, panel_width - 32.0, theme::BORDER_ACCENT);
                                    ui.add_space(10.0);
                                    setting_section_header(ui, "INTERFACE");
                                    setting_toggle(
                                        ui,
                                        "Enable Chat",
                                        "Press T to open the chat panel and free the mouse. Click outside the panel to return to gameplay.",
                                        &mut settings.chat_enabled,
                                    );
                                    setting_toggle(
                                        ui,
                                        "Show Controls Hints",
                                        "Display a compact keybinding strip in the corner of the HUD.",
                                        &mut settings.show_controls_hint,
                                    );
                                    setting_toggle(
                                        ui,
                                        "Show Performance Stats (F5)",
                                        "Overlay FPS, 1% / 0.1% lows, average frame time, and a frame-time graph.",
                                        &mut settings.show_stats_hud,
                                    );
                                }
                            }
                        });
                    });

                ui.add_space(16.0);

                ui.horizontal(|ui| {
                    if compact_action_button(
                        ui,
                        "settings_reset",
                        "Reset Defaults",
                        theme::TEXT_MUTED,
                        140.0,
                    )
                    .clicked()
                    {
                        *settings = GameSettings::default();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if compact_action_button(
                            ui,
                            "settings_back",
                            "Apply & Back",
                            theme::ACCENT,
                            150.0,
                        )
                        .clicked()
                        {
                            settings.save();
                            match nav.settings_return_to {
                                SettingsReturnTarget::TitleScreen => {
                                    next_state.set(GameState::TitleScreen);
                                }
                                SettingsReturnTarget::Paused => {
                                    next_state.set(GameState::Paused);
                                }
                            }
                        }
                    });
                });
            });
        });

    Ok(())
}

fn setting_section_header(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(FontId::monospace(11.0))
            .color(theme::CYAN),
    );
    ui.add_space(8.0);
}

fn setting_toggle(ui: &mut egui::Ui, label: &str, description: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 64.0).max(120.0));
            ui.label(
                RichText::new(label)
                    .font(FontId::proportional(14.0))
                    .color(theme::TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(description)
                    .font(FontId::proportional(11.5))
                    .color(theme::TEXT_MUTED),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(46.0, 22.0), Sense::click());
            if response.clicked() {
                *value = !*value;
                changed = true;
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let t = ui
                .ctx()
                .animate_bool_responsive(Id::new(("setting_toggle", label)), *value);
            let track = lerp_color(Color32::from_rgb(20, 28, 44), theme::ACCENT, t);
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(11), track);
            painter.rect_stroke(
                rect,
                CornerRadius::same(11),
                Stroke::new(
                    1.0,
                    if *value {
                        theme::ACCENT_BRIGHT
                    } else {
                        theme::BORDER_SUBTLE
                    },
                ),
                StrokeKind::Inside,
            );
            let knob_x = rect.left() + 11.0 + (rect.width() - 22.0) * t;
            painter.circle_filled(Pos2::new(knob_x, rect.center().y), 7.5, theme::TEXT_PRIMARY);
        });
    });
    ui.add_space(10.0);
    changed
}

// ============================================================================
// Multiplayer Lobby
// ============================================================================

fn multiplayer_lobby_ui(
    mut contexts: EguiContexts,
    mut config: ResMut<MultiplayerConfig>,
    mut next_state: ResMut<NextState<GameState>>,
) -> Result {
    let context = contexts.ctx_mut()?;
    apply_norse_style(context);
    paint_title_backdrop(context, 0.0);
    context.request_repaint();

    let viewport = context.viewport_rect();
    let panel_width = (viewport.width() - 64.0).clamp(320.0, 520.0);

    egui::Area::new(Id::new("multiplayer_lobby_modal"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Middle)
        .show(context, |ui| {
            norse_modal_frame().show(ui, |ui| {
                ui.set_width(panel_width);

                ui.label(
                    RichText::new("BIFROST REALM NETWORK")
                        .font(FontId::monospace(11.5))
                        .color(theme::CYAN),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new("MULTIPLAYER LOBBY")
                        .font(FontId::proportional(28.0))
                        .color(theme::TEXT_PRIMARY)
                        .strong(),
                );

                ui.add_space(12.0);
                draw_rune_divider(ui, panel_width, theme::CYAN);
                ui.add_space(16.0);

                norse_card_frame().show(ui, |ui| {
                    ui.set_width(panel_width - 32.0);

                    ui.label(
                        RichText::new("Traveler Name")
                            .font(FontId::proportional(13.0))
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(4.0);
                    ui.add_sized(
                        [panel_width - 32.0, 30.0],
                        egui::TextEdit::singleline(&mut config.player_name)
                            .hint_text("Enter your Viking name"),
                    );

                    ui.add_space(12.0);

                    ui.horizontal(|ui| {
                        let ip_width = (panel_width - 42.0) * 0.72;
                        let port_width = (panel_width - 42.0) * 0.28;

                        ui.vertical(|ui| {
                            ui.set_width(ip_width);
                            ui.label(
                                RichText::new("Server IP Address")
                                    .font(FontId::proportional(13.0))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(4.0);
                            ui.add_sized(
                                [ip_width, 30.0],
                                egui::TextEdit::singleline(&mut config.server_ip)
                                    .hint_text("127.0.0.1"),
                            );
                        });

                        ui.vertical(|ui| {
                            ui.set_width(port_width);
                            ui.label(
                                RichText::new("Port")
                                    .font(FontId::proportional(13.0))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(4.0);
                            ui.add_sized(
                                [port_width, 30.0],
                                egui::TextEdit::singleline(&mut config.server_port)
                                    .hint_text("7777"),
                            );
                        });
                    });

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(format!(
                            "Target Server: {}:{}  •  Relay: Preview Offline",
                            config.server_ip, config.server_port
                        ))
                        .font(FontId::monospace(11.5))
                        .color(theme::TEXT_DIM),
                    );
                });

                ui.add_space(16.0);

                rpg_menu_button(
                    ui,
                    "mp_connect",
                    "Connect to Server",
                    Some(&format!("Join {}:{}", config.server_ip, config.server_port)),
                    Some("Coming Soon"),
                    theme::CYAN,
                    false,
                    false,
                    panel_width,
                );

                ui.add_space(10.0);

                rpg_menu_button(
                    ui,
                    "mp_host",
                    "Host Dedicated Server",
                    Some("Open a server for allies"),
                    Some("Coming Soon"),
                    theme::ACCENT,
                    false,
                    false,
                    panel_width,
                );

                ui.add_space(18.0);

                if rpg_menu_button(
                    ui,
                    "mp_back",
                    "Back to Title",
                    None,
                    Some("Esc"),
                    theme::TEXT_MUTED,
                    false,
                    true,
                    panel_width,
                )
                .clicked()
                {
                    next_state.set(GameState::TitleScreen);
                }
            });
        });

    Ok(())
}

// ============================================================================
// Input & Cursor Management
// ============================================================================

fn chat_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    current_state: Res<State<GameState>>,
    settings: Res<GameSettings>,
    mut chat: ResMut<ChatState>,
) {
    if !matches!(
        current_state.get(),
        GameState::Singleplayer | GameState::InGameMultiplayer
    ) {
        if chat.open {
            chat.close_chat();
        }
        return;
    }

    if !settings.chat_enabled {
        if chat.open {
            chat.close_chat();
        }
        return;
    }

    if chat.open {
        return;
    }

    if keys.just_pressed(KeyCode::KeyT) {
        chat.open_chat();
    }
}

/// Frees the mouse while chat is open and re-captures it when chat returns to
/// normal gameplay. Movement and camera look are gated by [`ChatState::open`].
fn sync_chat_cursor(
    current_state: Res<State<GameState>>,
    settings: Res<GameSettings>,
    mut chat: ResMut<ChatState>,
    mut cursor_options: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if !matches!(
        current_state.get(),
        GameState::Singleplayer | GameState::InGameMultiplayer
    ) {
        if chat.open {
            chat.close_chat();
        }
        return;
    }

    if !settings.chat_enabled && chat.open {
        chat.close_chat();
    }

    let cursor_free = chat.open;
    for mut cursor in &mut cursor_options {
        let visible = cursor_free;
        let grab_mode = if cursor_free {
            CursorGrabMode::None
        } else {
            CursorGrabMode::Locked
        };
        if cursor.visible != visible || cursor.grab_mode != grab_mode {
            cursor.visible = visible;
            cursor.grab_mode = grab_mode;
        }
    }
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    current_state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut nav: ResMut<MenuNavigation>,
    mut chat: ResMut<ChatState>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        if chat.open {
            chat.close_chat();
            return;
        }

        match current_state.get() {
            GameState::Singleplayer => {
                nav.active_mode = ActiveGameMode::Singleplayer;
                next_state.set(GameState::Paused);
            }
            GameState::InGameMultiplayer => {
                nav.active_mode = ActiveGameMode::Multiplayer;
                next_state.set(GameState::Paused);
            }
            GameState::Paused => {
                if nav.confirm_quit_to_title {
                    nav.confirm_quit_to_title = false;
                } else {
                    next_state.set(nav.active_mode.into_state());
                }
            }
            GameState::MultiplayerLobby => next_state.set(GameState::TitleScreen),
            GameState::SettingsMenu => match nav.settings_return_to {
                SettingsReturnTarget::TitleScreen => next_state.set(GameState::TitleScreen),
                SettingsReturnTarget::Paused => next_state.set(GameState::Paused),
            },
            GameState::Mods => next_state.set(GameState::TitleScreen),
            GameState::TitleScreen => {}
        }
    }
}

/// Applies VSync and window-mode settings to the primary window whenever they change.
fn apply_window_settings(
    settings: Res<GameSettings>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if !settings.is_changed() {
        return;
    }
    let present_mode = if settings.vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    let window_mode = if settings.fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    };
    for mut window in &mut windows {
        if window.present_mode != present_mode {
            window.present_mode = present_mode;
        }
        if window.mode != window_mode {
            window.mode = window_mode;
        }
    }
}

/// Persists settings whenever the settings screen is exited, including via Escape.
fn save_settings_on_exit(settings: Res<GameSettings>) {
    settings.save();
}

fn lock_cursor(mut cursor_options: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    for mut cursor in &mut cursor_options {
        cursor.visible = false;
        cursor.grab_mode = CursorGrabMode::Locked;
    }
}

fn unlock_cursor(mut cursor_options: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    for mut cursor in &mut cursor_options {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
}

/// Non-intrusive bottom-right chat panel. Keeps the game undimmed; movement and
/// mouse look are gated via [`ChatState`] while open. Messages stay in the
/// scrollable history, and the whole panel fades out after a quiet period.
fn chat_ui(
    mut contexts: EguiContexts,
    time: Res<Time>,
    settings: Res<GameSettings>,
    mut chat: ResMut<ChatState>,
) -> Result {
    chat.tick(time.delta_secs());

    if !settings.chat_enabled {
        if chat.open {
            chat.close_chat();
        }
        return Ok(());
    }

    if !chat.panel_visible() {
        return Ok(());
    }

    let context = contexts.ctx_mut()?;
    let viewport = context.viewport_rect();
    let input_id = Id::new("ingame_chat_input");
    let panel_fade = chat.panel_fade();
    // The panel is more opaque while the chat box has keyboard focus (open
    // input) and sits as a lighter translucent history box when idle.
    let focused = chat.open
        && (chat.request_focus || context.memory(|memory| memory.focused() == Some(input_id)));

    let fill_alpha = ((if focused { 238.0 } else { 148.0 }) * panel_fade) as u8;
    let stroke_alpha = ((if focused { 210.0 } else { 120.0 }) * panel_fade) as u8;
    let text_alpha = (255.0 * panel_fade) as u8;
    let muted_text_alpha = (210.0 * panel_fade) as u8;

    let has_messages = !chat.messages.is_empty();
    let mut submitted = false;
    let mut cancelled = false;
    let mut panel_rect = Rect::NOTHING;
    let panel_width = (viewport.width() * 0.32).clamp(300.0, 460.0);
    // Sit above the bottom-right controls bar when it is visible; otherwise anchor
    // directly to the bottom-right corner.
    let bottom_offset = if settings.show_controls_hint {
        44.0
    } else {
        12.0
    };

    egui::Area::new(Id::new("ingame_chat_panel"))
        .anchor(Align2::RIGHT_BOTTOM, [-12.0, -bottom_offset])
        .order(Order::Foreground)
        .interactable(chat.open)
        .show(context, |ui| {
            let frame_response = egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(8, 12, 19, fill_alpha))
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(96, 138, 206, stroke_alpha),
                ))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(panel_width);

                    if has_messages {
                        let history_height = (viewport.height() * 0.28).clamp(96.0, 210.0);
                        egui::ScrollArea::vertical()
                            .id_salt("ingame_chat_history")
                            .stick_to_bottom(true)
                            .max_height(history_height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(panel_width);
                                ui.spacing_mut().item_spacing.y = 5.0;
                                for message in chat.messages.iter() {
                                    ui.label(
                                        RichText::new(&message.text)
                                            .font(FontId::proportional(13.0))
                                            .color(Color32::from_rgba_unmultiplied(
                                                238, 232, 218, text_alpha,
                                            )),
                                    );
                                }
                            });
                    }

                    if chat.open && has_messages {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);
                    }

                    if chat.open {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Chat")
                                    .font(FontId::proportional(12.0))
                                    .color(Color32::from_rgba_unmultiplied(
                                        120, 176, 255, text_alpha,
                                    )),
                            );
                            let draft_before = chat.draft.clone();
                            let edit = egui::TextEdit::singleline(&mut chat.draft)
                                .id(input_id)
                                .desired_width((panel_width - 48.0).max(120.0))
                                .hint_text(RichText::new("Say something...").color(
                                    Color32::from_rgba_unmultiplied(
                                        150,
                                        166,
                                        188,
                                        muted_text_alpha,
                                    ),
                                ))
                                .frame(egui::Frame::NONE);
                            let response = ui.add(edit);
                            if draft_before != chat.draft || chat.suppress_open_key || chat.request_focus
                            {
                                info!(
                                    "CHATDBG ui before={:?} after={:?} suppress={} frames={} req={} focused={}",
                                    draft_before,
                                    chat.draft,
                                    chat.suppress_open_key,
                                    0,
                                    chat.request_focus,
                                    response.has_focus()
                                );
                            }
                            if chat.request_focus {
                                response.request_focus();
                                chat.request_focus = false;
                            }
                            if chat.suppress_open_key {
                                info!("CHATDBG clearing");
                                chat.clear_opening_input();
                            }
                            if response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                submitted = true;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancelled = true;
                            }
                        });
                    }
                });
            panel_rect = frame_response.response.rect;
        });

    if chat.open {
        // Clicking anywhere outside the chat panel returns to normal gameplay.
        let clicked_outside = context.input(|i| {
            i.pointer.primary_clicked()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|pos| !panel_rect.contains(pos))
        });
        if clicked_outside {
            cancelled = true;
        }
    }

    if submitted {
        chat.send_draft();
    } else if cancelled {
        chat.close_chat();
    }

    Ok(())
}

// ============================================================================
// Custom Backdrops & Norse UI Primitives
// ============================================================================

fn apply_norse_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals.dark_mode = true;
        style.visuals.override_text_color = Some(theme::TEXT_PRIMARY);
        style.visuals.extreme_bg_color = Color32::from_rgb(5, 8, 13);
        style.visuals.faint_bg_color = Color32::from_rgb(10, 15, 23);
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme::BORDER_SUBTLE);
        style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme::TEXT_MUTED);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(14, 21, 33);
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, theme::BORDER_SUBTLE);
        style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme::TEXT_MUTED);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(22, 38, 68);
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, theme::BORDER_ACCENT);
        style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, theme::TEXT_PRIMARY);
        style.visuals.widgets.active.bg_fill = theme::ACCENT;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, theme::ACCENT_BRIGHT);
        style.visuals.widgets.open.bg_fill = Color32::from_rgb(18, 30, 54);
        style.visuals.selection.bg_fill = Color32::from_rgba_premultiplied(26, 92, 255, 120);
        style.visuals.selection.stroke = Stroke::new(1.0, theme::ACCENT_BRIGHT);
        style.visuals.window_fill = theme::PANEL_BG;
        style.visuals.window_stroke = Stroke::new(1.0, theme::BORDER_ACCENT);
        style.visuals.window_corner_radius = CornerRadius::same(2);
        style.visuals.menu_corner_radius = CornerRadius::same(2);
        // Pragmata's controls read as thin sharp-edged technical gauges.
        style.visuals.slider_trailing_fill = true;
    });
}

/// Sharp-edged translucent panel used for the main modal windows.
fn pragma_modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::PANEL_BG)
        .stroke(Stroke::new(1.0, theme::BORDER_ACCENT))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::same(28))
}

/// Flat row/card frame with a barely-there cold hairline border.
fn pragma_row_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::CARD_BG)
        .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::same(16))
}

fn norse_modal_frame() -> egui::Frame {
    pragma_modal_frame()
}

fn norse_card_frame() -> egui::Frame {
    pragma_row_frame()
}

fn paint_title_backdrop(ctx: &egui::Context, time_secs: f32) {
    let rect = ctx.viewport_rect();
    let painter = ctx.layer_painter(LayerId::background());

    // Base Nordic night fill
    painter.rect_filled(rect, CornerRadius::ZERO, theme::BG_DEEP);

    // Subtle atmospheric aurora / hearth glow on the right-center horizon
    let glow_center = Pos2::new(
        rect.left() + rect.width() * 0.68,
        rect.top() + rect.height() * 0.44,
    );
    let max_radius = rect.width().max(rect.height()) * 0.55;
    for (scale, color) in [
        (1.00, Color32::from_rgba_premultiplied(18, 34, 56, 70)),
        (0.70, Color32::from_rgba_premultiplied(28, 52, 78, 60)),
        (0.42, Color32::from_rgba_premultiplied(95, 70, 32, 32)),
        (0.20, Color32::from_rgba_premultiplied(180, 128, 54, 24)),
    ] {
        painter.circle_filled(glow_center, max_radius * scale, color);
    }

    // Rotating Vegvisir / Yggdrasil geometric compass ring in the background
    let ring_center = Pos2::new(rect.left() + rect.width() * 0.72, rect.center().y);
    let base_r = rect.height().min(rect.width()) * 0.34;
    let angle_offset = time_secs * 0.035;

    painter.circle_stroke(
        ring_center,
        base_r,
        Stroke::new(1.0, Color32::from_rgba_premultiplied(214, 168, 86, 28)),
    );
    painter.circle_stroke(
        ring_center,
        base_r * 0.78,
        Stroke::new(1.0, Color32::from_rgba_premultiplied(122, 164, 212, 24)),
    );
    painter.circle_stroke(
        ring_center,
        base_r * 0.45,
        Stroke::new(1.0, Color32::from_rgba_premultiplied(214, 168, 86, 20)),
    );

    // Nine realm nodes + radial spokes around the compass ring
    for i in 0..9 {
        let angle = angle_offset + (i as f32) * std::f32::consts::TAU / 9.0;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let inner = ring_center + dir * (base_r * 0.45);
        let outer = ring_center + dir * base_r;

        painter.line_segment(
            [inner, outer],
            Stroke::new(1.0, Color32::from_rgba_premultiplied(214, 168, 86, 18)),
        );
        painter.circle_filled(
            outer,
            3.0,
            Color32::from_rgba_premultiplied(214, 168, 86, 55),
        );
    }

    // Drifting golden embers
    for i in 0..28 {
        let fi = i as f32;
        let speed = 0.018 + (i % 5) as f32 * 0.006;
        let progress = (time_secs * speed + fi * 0.137) % 1.0;
        let x_norm = ((fi * 0.618_034) % 1.0) + (time_secs * 0.4 + fi).sin() * 0.015;
        let x = rect.left() + x_norm.rem_euclid(1.0) * rect.width();
        let y = rect.bottom() - progress * rect.height();
        let alpha = ((1.0 - (progress - 0.5).abs() * 2.0).clamp(0.0, 1.0) * 90.0) as u8;
        let radius = 1.2 + (i % 3) as f32 * 0.7;

        painter.circle_filled(
            Pos2::new(x, y),
            radius,
            Color32::from_rgba_unmultiplied(235, 185, 100, alpha),
        );
    }

    // Left-side subtle dark readability band
    let left_band = Rect::from_min_max(
        rect.left_top(),
        Pos2::new((rect.left() + 520.0).min(rect.right()), rect.bottom()),
    );
    painter.rect_filled(
        left_band,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(7, 10, 16, 115),
    );
}

fn paint_pause_backdrop(ctx: &egui::Context) {
    let rect = ctx.viewport_rect();
    let painter = ctx.layer_painter(LayerId::background());

    // Dark translucent scrim so the game world stays dimly visible behind the pause screen
    painter.rect_filled(rect, CornerRadius::ZERO, theme::SCRIM);

    // Subtle top & bottom framing hairlines
    let inset = 24.0;
    if rect.width() > inset * 2.0 && rect.height() > inset * 2.0 {
        let frame_rect = rect.shrink(inset);
        painter.rect_stroke(
            frame_rect,
            CornerRadius::same(4),
            Stroke::new(1.0, Color32::from_rgba_premultiplied(214, 168, 86, 36)),
            StrokeKind::Inside,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn rpg_menu_button(
    ui: &mut egui::Ui,
    id_source: &str,
    label: &str,
    subtitle: Option<&str>,
    badge: Option<&str>,
    accent: Color32,
    primary: bool,
    enabled: bool,
    width: f32,
) -> egui::Response {
    let height = if subtitle.is_some() { 54.0 } else { 44.0 };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hover_t = ui.ctx().animate_bool_responsive(
        Id::new(id_source).with("hover"),
        enabled && response.hovered(),
    );

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let bg = if !enabled {
        Color32::from_rgba_premultiplied(8, 12, 19, 160)
    } else if primary {
        lerp_color(
            Color32::from_rgb(15, 30, 58),
            Color32::from_rgb(24, 50, 98),
            hover_t,
        )
    } else {
        lerp_color(
            Color32::from_rgb(9, 14, 22),
            Color32::from_rgb(17, 30, 54),
            hover_t,
        )
    };

    let border_idle = if primary && enabled {
        Color32::from_rgba_premultiplied(accent.r(), accent.g(), accent.b(), 120)
    } else {
        theme::BORDER_SUBTLE
    };
    let border_hover = accent;
    let border_color = if enabled {
        lerp_color(border_idle, border_hover, hover_t)
    } else {
        Color32::from_rgba_premultiplied(100, 110, 130, 35)
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, border_color),
        StrokeKind::Inside,
    );

    // Left accent bar
    let bar_alpha = if !enabled {
        50
    } else if primary {
        255
    } else {
        (70.0 + hover_t * 185.0) as u8
    };
    let bar_width = 3.0 + hover_t * 2.0;
    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left(), rect.top()),
        Pos2::new(rect.left() + bar_width, rect.bottom()),
    );
    painter.rect_filled(
        bar_rect,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), bar_alpha),
    );

    let text_x = rect.left() + 18.0 + hover_t * 4.0;
    let title_color = if !enabled {
        theme::TEXT_DIM
    } else if primary || hover_t > 0.3 {
        theme::TEXT_PRIMARY
    } else {
        Color32::from_rgb(206, 218, 234)
    };

    if let Some(sub) = subtitle {
        painter.text(
            Pos2::new(text_x, rect.center().y - 9.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(16.0),
            title_color,
        );
        painter.text(
            Pos2::new(text_x, rect.center().y + 10.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::proportional(12.0),
            if enabled {
                theme::TEXT_MUTED
            } else {
                theme::TEXT_DIM
            },
        );
    } else {
        painter.text(
            Pos2::new(text_x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(15.5),
            title_color,
        );
    }

    if let Some(badge_text) = badge {
        let badge_color = if !enabled {
            theme::TEXT_DIM
        } else if primary {
            theme::ACCENT_BRIGHT
        } else {
            theme::TEXT_MUTED
        };
        painter.text(
            Pos2::new(rect.right() - 14.0, rect.center().y),
            Align2::RIGHT_CENTER,
            badge_text,
            FontId::monospace(11.5),
            badge_color,
        );
    }

    response
}

fn compact_action_button(
    ui: &mut egui::Ui,
    id_source: &str,
    label: &str,
    accent: Color32,
    width: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    let hover_t = ui
        .ctx()
        .animate_bool_responsive(Id::new(id_source).with("hover"), response.hovered());

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let bg = lerp_color(
        Color32::from_rgb(11, 17, 27),
        Color32::from_rgb(24, 42, 74),
        hover_t,
    );
    let border = lerp_color(theme::BORDER_SUBTLE, accent, 0.35 + hover_t * 0.65);

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        theme::TEXT_PRIMARY,
    );

    response
}

fn tab_button(ui: &mut egui::Ui, label: &str, selected: bool, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let bg = if selected {
        Color32::from_rgba_premultiplied(26, 92, 255, 90)
    } else if response.hovered() {
        Color32::from_rgb(20, 34, 60)
    } else {
        Color32::from_rgb(9, 14, 22)
    };

    let border = if selected {
        theme::ACCENT
    } else {
        theme::BORDER_SUBTLE
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        if selected {
            theme::ACCENT_BRIGHT
        } else {
            theme::TEXT_MUTED
        },
    );

    response
}

fn draw_rune_divider(ui: &mut egui::Ui, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
    let painter = ui.painter();
    let mid_y = rect.center().y;
    let cx = rect.center().x;

    let line_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 95);
    painter.line_segment(
        [
            Pos2::new(rect.left(), mid_y),
            Pos2::new(rect.right(), mid_y),
        ],
        Stroke::new(1.0, line_color),
    );
    // Small technical tick in the middle, echoing Pragmata's gauge markers.
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(cx, mid_y), Vec2::new(18.0, 2.0)),
        CornerRadius::ZERO,
        color,
    );
    painter.line_segment(
        [
            Pos2::new(cx - 26.0, mid_y - 3.0),
            Pos2::new(cx - 26.0, mid_y + 3.0),
        ],
        Stroke::new(1.0, color),
    );
    painter.line_segment(
        [
            Pos2::new(cx + 26.0, mid_y - 3.0),
            Pos2::new(cx + 26.0, mid_y + 3.0),
        ],
        Stroke::new(1.0, color),
    );
}

fn control_row(ui: &mut egui::Ui, action: &str, binding: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(action)
                .font(FontId::proportional(13.0))
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(7, 11, 18))
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(binding)
                            .font(FontId::monospace(11.5))
                            .color(theme::TEXT_PRIMARY),
                    );
                });
        });
    });
    ui.add_space(4.0);
}

fn percentage_slider(ui: &mut egui::Ui, label: &str, value: &mut f32) {
    setting_slider(ui, label, value, 0.0..=1.0, |v| {
        format!("{:.0}%", v * 100.0)
    });
}

fn setting_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    format_val: impl Fn(f32) -> String,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(FontId::proportional(13.5))
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format_val(*value))
                    .font(FontId::monospace(12.5))
                    .color(theme::ACCENT_BRIGHT),
            );
        });
    });
    ui.add(egui::Slider::new(value, range).show_value(false));
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp_u8 =
        |x: u8, y: u8| -> u8 { ((x as f32) + ((y as f32) - (x as f32)) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        lerp_u8(a.r(), b.r()),
        lerp_u8(a.g(), b.g()),
        lerp_u8(a.b(), b.b()),
        lerp_u8(a.a(), b.a()),
    )
}

// ============================================================================
// In-Game Norse HUD, Compass, & Interaction Dialogue
// ============================================================================

fn ingame_hud_ui(
    mut contexts: EguiContexts,
    settings: Res<GameSettings>,
    stats: Res<PlayerStats>,
    mana: Res<Mana>,
    mut interaction: ResMut<ActiveInteraction>,
    knowledge: Res<RuneKnowledge>,
    look: Res<CameraLook>,
) -> Result {
    let context = contexts.ctx_mut()?;
    context.request_repaint();
    let viewport = context.viewport_rect();

    // Mythic Figure (Statue) Modal — opens when interacting with statues
    if interaction
        .active_dialogue
        .as_ref()
        .is_some_and(|d| d.kind == InteractableKind::MythicFigure)
    {
        let dialogue = interaction.active_dialogue.clone().unwrap();
        mythic_figure_modal_ui(context, viewport, &mut interaction, &dialogue, &knowledge);
        return Ok(());
    }

    // 1. Dynamic Nordic Compass Bar at top center
    egui::Area::new(Id::new("ingame_compass_bar"))
        .fixed_pos(Pos2::new(viewport.center().x - 180.0, 16.0))
        .order(Order::Foreground)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL_BG)
                .stroke(Stroke::new(1.0, theme::BORDER_ACCENT))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.set_width(332.0);
                    ui.vertical_centered(|ui| {
                        // Sliding compass ticks
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(320.0, 22.0), Sense::hover());
                        let painter = ui.painter();

                        let center_x = rect.center().x;
                        let mid_y = rect.center().y;
                        let yaw_deg = (-look.yaw.to_degrees()).rem_euclid(360.0);

                        // Center pointer marker (pale cyan caret)
                        let marker_top = Pos2::new(center_x, rect.top());
                        let marker_left = Pos2::new(center_x - 4.5, rect.top() + 6.0);
                        let marker_right = Pos2::new(center_x + 4.5, rect.top() + 6.0);
                        painter.line_segment(
                            [marker_top, marker_left],
                            Stroke::new(1.4, theme::ACCENT_BRIGHT),
                        );
                        painter.line_segment(
                            [marker_left, marker_right],
                            Stroke::new(1.4, theme::ACCENT_BRIGHT),
                        );
                        painter.line_segment(
                            [marker_right, marker_top],
                            Stroke::new(1.4, theme::ACCENT_BRIGHT),
                        );

                        // Visible range +/- 60 degrees (120 degree field of view)
                        let pixels_per_deg = 320.0 / 120.0;
                        let cardinals = [
                            (0, "N"),
                            (45, "NE"),
                            (90, "E"),
                            (135, "SE"),
                            (180, "S"),
                            (225, "SW"),
                            (270, "W"),
                            (315, "NW"),
                        ];

                        for deg in (0..360).step_by(15) {
                            let mut diff = (deg as f32) - yaw_deg;
                            while diff > 180.0 {
                                diff -= 360.0;
                            }
                            while diff < -180.0 {
                                diff += 360.0;
                            }

                            if diff.abs() <= 60.0 {
                                let x = center_x + diff * pixels_per_deg;
                                if x >= rect.left() && x <= rect.right() {
                                    if let Some(&(_, label)) =
                                        cardinals.iter().find(|(c, _)| *c == deg)
                                    {
                                        let is_cardinal = deg % 90 == 0;
                                        painter.text(
                                            Pos2::new(x, mid_y + 3.0),
                                            Align2::CENTER_CENTER,
                                            label,
                                            FontId::proportional(if is_cardinal {
                                                11.5
                                            } else {
                                                10.0
                                            }),
                                            if is_cardinal {
                                                theme::ACCENT_BRIGHT
                                            } else {
                                                theme::TEXT_MUTED
                                            },
                                        );
                                    } else {
                                        painter.line_segment(
                                            [Pos2::new(x, mid_y), Pos2::new(x, mid_y + 4.0)],
                                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                                        );
                                    }
                                }
                            }
                        }

                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("MIÐGARÐR • GLADE OF THE RUNESTONES")
                                .font(FontId::proportional(11.0))
                                .color(theme::ACCENT),
                        );
                    });
                });
        });

    // 2. Player Health, Stamina & Mana in bottom left
    egui::Area::new(Id::new("ingame_vitals_hud"))
        .fixed_pos(Pos2::new(24.0, viewport.height() - 124.0))
        .order(Order::Foreground)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL_BG)
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.set_width(200.0);

                    // Health row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("HP")
                                .font(FontId::monospace(11.0))
                                .color(theme::DANGER),
                        );
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(135.0, 10.0), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(
                            rect,
                            CornerRadius::same(3),
                            Color32::from_rgb(32, 18, 18),
                        );
                        let health_ratio = (stats.health / stats.max_health).clamp(0.0, 1.0);
                        let fill_rect = Rect::from_min_size(
                            rect.min,
                            Vec2::new(rect.width() * health_ratio, rect.height()),
                        );
                        painter.rect_filled(
                            fill_rect,
                            CornerRadius::same(3),
                            Color32::from_rgb(196, 52, 52),
                        );
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                            StrokeKind::Inside,
                        );

                        ui.label(
                            RichText::new(format!("{:.0}", stats.health))
                                .font(FontId::monospace(10.5))
                                .color(theme::TEXT_PRIMARY),
                        );
                    });

                    ui.add_space(4.0);

                    // Stamina row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("SP")
                                .font(FontId::monospace(11.0))
                                .color(theme::ACCENT),
                        );
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(135.0, 10.0), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(
                            rect,
                            CornerRadius::same(3),
                            Color32::from_rgb(34, 28, 16),
                        );
                        let stamina_ratio = (stats.stamina / stats.max_stamina).clamp(0.0, 1.0);
                        let fill_rect = Rect::from_min_size(
                            rect.min,
                            Vec2::new(rect.width() * stamina_ratio, rect.height()),
                        );
                        let bar_color = if stats.is_exhausted {
                            Color32::from_rgb(180, 110, 40)
                        } else if stats.is_sprinting {
                            theme::ACCENT_BRIGHT
                        } else {
                            theme::ACCENT
                        };
                        painter.rect_filled(fill_rect, CornerRadius::same(3), bar_color);
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                            StrokeKind::Inside,
                        );

                        ui.label(
                            RichText::new(format!("{:.0}", stats.stamina))
                                .font(FontId::monospace(10.5))
                                .color(theme::TEXT_PRIMARY),
                        );
                    });

                    ui.add_space(4.0);

                    // Mana row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("MP")
                                .font(FontId::monospace(11.0))
                                .color(theme::CYAN),
                        );
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(135.0, 10.0), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(
                            rect,
                            CornerRadius::same(3),
                            Color32::from_rgb(18, 24, 42),
                        );
                        let mana_ratio = mana.ratio();
                        let fill_rect = Rect::from_min_size(
                            rect.min,
                            Vec2::new(rect.width() * mana_ratio, rect.height()),
                        );
                        painter.rect_filled(
                            fill_rect,
                            CornerRadius::same(3),
                            Color32::from_rgb(72, 112, 214),
                        );
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                            StrokeKind::Inside,
                        );

                        ui.label(
                            RichText::new(format!("{}/{}", mana.current, mana.max))
                                .font(FontId::monospace(10.5))
                                .color(theme::TEXT_PRIMARY),
                        );
                    });

                    // Blessing badge if active
                    if let Some(ref blessing) = stats.blessing {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("⚡ {}", blessing))
                                .font(FontId::proportional(11.0))
                                .color(theme::ACCENT_BRIGHT),
                        );
                    }
                });
        });

    // 3. Interaction Prompt Box (Center-Bottom)
    if interaction.active_dialogue.is_none()
        && let Some((_, _, title, prompt)) = interaction.nearby
    {
        egui::Area::new(Id::new("ingame_interact_prompt"))
            .fixed_pos(Pos2::new(
                viewport.center().x - 170.0,
                viewport.height() - 110.0,
            ))
            .order(Order::Foreground)
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(theme::PANEL_BG)
                    .stroke(Stroke::new(1.2, theme::ACCENT))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.set_width(308.0);
                        ui.horizontal(|ui| {
                            egui::Frame::new()
                                .fill(theme::ACCENT)
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("E")
                                            .font(FontId::monospace(12.0))
                                            .color(Color32::from_rgb(12, 16, 22))
                                            .strong(),
                                    );
                                });
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(title)
                                        .font(FontId::proportional(12.5))
                                        .color(theme::ACCENT_BRIGHT)
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(prompt)
                                        .font(FontId::proportional(11.5))
                                        .color(theme::TEXT_PRIMARY),
                                );
                            });
                        });
                    });
            });
    }

    // 4. Runestone & Altar Commune Lore Modal (Bottom-Half Screen)
    if let Some(dialogue) = interaction.active_dialogue.clone() {
        // Scrim background
        let painter = context.layer_painter(LayerId::new(Order::Middle, Id::new("dialogue_scrim")));
        painter.rect_filled(viewport, 0.0, theme::SCRIM);

        // Position at bottom half of screen
        let modal_width = 472.0;
        let modal_height = 380.0;
        let x = viewport.center().x - modal_width / 2.0;
        let y = viewport.height() - modal_height - 40.0;

        egui::Area::new(Id::new("ingame_rune_modal"))
            .fixed_pos(Pos2::new(x, y))
            .order(Order::Foreground)
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.4, theme::ACCENT))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(24, 20))
                    .show(ui, |ui| {
                        ui.set_width(modal_width);
                        ui.vertical_centered(|ui| {
                            // Large glowing Rune icon
                            ui.label(
                                RichText::new(dialogue.rune_symbol)
                                    .font(FontId::proportional(34.0))
                                    .color(theme::ACCENT_BRIGHT),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(dialogue.title)
                                    .font(FontId::proportional(17.0))
                                    .color(theme::ACCENT)
                                    .strong(),
                            );
                            ui.add_space(8.0);
                            draw_rune_divider(ui, 380.0, theme::ACCENT);
                            ui.add_space(10.0);

                            // Stanza box
                            egui::Frame::new()
                                .fill(Color32::from_rgb(14, 20, 29))
                                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(14, 10))
                                .show(ui, |ui| {
                                    ui.set_width(440.0);
                                    ui.label(
                                        RichText::new(dialogue.poem_stanza)
                                            .font(FontId::proportional(12.5))
                                            .color(theme::CYAN)
                                            .italics(),
                                    );
                                });

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(dialogue.description)
                                    .font(FontId::proportional(13.0))
                                    .color(theme::TEXT_PRIMARY),
                            );

                            ui.add_space(18.0);
                            if compact_action_button(
                                ui,
                                "absorb_wisdom_btn",
                                "ᛞ  ABSORB WISDOM & CONTINUE",
                                theme::ACCENT,
                                260.0,
                            )
                            .clicked()
                            {
                                interaction.active_dialogue = None;
                            }
                        });
                    });
            });
    }

    // 5. Controls Guide Pill in bottom-right corner
    if settings.show_controls_hint {
        egui::Area::new(Id::new("ingame_controls_guide"))
            .anchor(Align2::RIGHT_BOTTOM, [-12.0, -10.0])
            .order(Order::Foreground)
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_premultiplied(12, 16, 24, 210))
                    .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut keys = vec![
                                ("WASD", "Move"),
                                ("Ctrl", "Sprint"),
                                ("Shift", "Crouch"),
                                ("Space", "Jump/Fly"),
                                ("F4", "Camera"),
                                ("F5", "Stats"),
                            ];
                            if settings.chat_enabled {
                                keys.push(("T", "Chat"));
                            }
                            keys.push(("E", "Interact"));
                            keys.push(("Esc", "Menu"));
                            for (key, act) in keys {
                                ui.label(
                                    RichText::new(key)
                                        .font(FontId::monospace(10.5))
                                        .color(theme::ACCENT),
                                );
                                ui.label(
                                    RichText::new(act)
                                        .font(FontId::proportional(10.5))
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.add_space(4.0);
                            }
                        });
                    });
            });
    }

    Ok(())
}

// ============================================================================
// Mythic Figure Modal — Ancient Statues
// ============================================================================

fn mythic_figure_modal_ui(
    context: &egui::Context,
    viewport: Rect,
    interaction: &mut ActiveInteraction,
    dialogue: &nw_core::RuneDialogue,
    knowledge: &RuneKnowledge,
) {
    // Check if this is the first time visiting this statue
    let first_visit = !knowledge.has_discovered("MythicFigure");

    // Scrim background
    let painter = context.layer_painter(LayerId::new(Order::Middle, Id::new("mythic_scrim")));
    painter.rect_filled(viewport, 0.0, theme::SCRIM);

    // Position at bottom half of screen
    let modal_width = 472.0;
    let modal_height = 380.0;
    let x = viewport.center().x - modal_width / 2.0;
    let y = viewport.height() - modal_height - 40.0;

    egui::Area::new(Id::new("ingame_mythic_modal"))
        .fixed_pos(Pos2::new(x, y))
        .order(Order::Foreground)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(theme::CARD_BG)
                .stroke(Stroke::new(1.4, theme::CYAN))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(24, 20))
                .show(ui, |ui| {
                    ui.set_width(modal_width);
                    ui.vertical_centered(|ui| {
                        // Large glowing rune/symbol
                        ui.label(
                            RichText::new(dialogue.rune_symbol)
                                .font(FontId::proportional(34.0))
                                .color(theme::CYAN),
                        );
                        ui.add_space(2.0);
                        // Different title for first visit vs repeat visits
                        let title_text = if first_visit {
                            "You found an Ancient Statue"
                        } else {
                            "..."
                        };
                        ui.label(
                            RichText::new(title_text)
                                .font(FontId::proportional(17.0))
                                .color(theme::CYAN)
                                .strong(),
                        );
                        ui.add_space(8.0);
                        draw_rune_divider(ui, 380.0, theme::CYAN);
                        ui.add_space(10.0);

                        // Stanza box
                        egui::Frame::new()
                            .fill(Color32::from_rgb(14, 20, 29))
                            .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_width(440.0);
                                ui.label(
                                    RichText::new(dialogue.poem_stanza)
                                        .font(FontId::proportional(12.5))
                                        .color(theme::CYAN)
                                        .italics(),
                                );
                            });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(dialogue.description)
                                .font(FontId::proportional(13.0))
                                .color(theme::TEXT_PRIMARY),
                        );

                        ui.add_space(18.0);
                        if compact_action_button(
                            ui,
                            "depart_statue_btn",
                            "⛨  DEPART FROM THE STATUE",
                            theme::CYAN,
                            260.0,
                        )
                        .clicked()
                        {
                            interaction.active_dialogue = None;
                        }
                    });
                });
        });
}

// ============================================================================
// Animation Drop-In Menu
// ============================================================================

fn animation_menu_ui(
    mut contexts: EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    mut anim_menu: ResMut<AnimationMenu>,
) -> Result {
    let context = contexts.ctx_mut()?;
    let viewport = context.viewport_rect();

    // Toggle with Tab key (when not in text input)
    if keys.just_pressed(KeyCode::Tab) && context.memory(|m| m.focused().is_none()) {
        anim_menu.open = !anim_menu.open;
    }

    if !anim_menu.open {
        return Ok(());
    }

    // Small drop-in panel in top-right
    egui::Area::new(Id::new("animation_menu"))
        .fixed_pos(Pos2::new(viewport.width() - 220.0, 60.0))
        .order(Order::Foreground)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL_BG)
                .stroke(Stroke::new(1.0, theme::CYAN))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(200.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ANIMATION")
                                .font(FontId::proportional(11.0))
                                .color(theme::ACCENT)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new("×")
                                        .frame(false)
                                        .fill(Color32::TRANSPARENT)
                                        .min_size(Vec2::new(20.0, 20.0)),
                                )
                                .clicked()
                            {
                                anim_menu.open = false;
                            }
                        });
                    });

                    ui.add_space(6.0);
                    draw_rune_divider(ui, 176.0, theme::BORDER_SUBTLE);
                    ui.add_space(8.0);

                    // Pose selection buttons
                    for pose in [
                        AvatarPose::Idle,
                        AvatarPose::Walk,
                        AvatarPose::Sprint,
                        AvatarPose::Jump,
                    ] {
                        let selected = anim_menu.selected == pose;
                        let btn = egui::Button::new(
                            RichText::new(format!("{}  {}", pose.icon(), pose.label()))
                                .font(FontId::proportional(12.0))
                                .color(if selected {
                                    theme::CYAN
                                } else {
                                    theme::TEXT_PRIMARY
                                }),
                        )
                        .min_size(Vec2::new(176.0, 28.0))
                        .fill(if selected {
                            Color32::from_rgba_premultiplied(122, 164, 212, 40)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if selected {
                            Stroke::new(1.0, theme::CYAN)
                        } else {
                            Stroke::new(0.5, theme::BORDER_SUBTLE)
                        });

                        if ui.add(btn).clicked() {
                            anim_menu.selected = pose;
                        }
                        ui.add_space(4.0);
                    }

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Press Tab to toggle")
                            .font(FontId::proportional(9.5))
                            .color(theme::TEXT_DIM),
                    );
                });
        });

    Ok(())
}
