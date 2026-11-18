use bevy::{
    app::AppExit,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use bevy_egui::{
    EguiContexts, EguiPrimaryContextPass,
    egui::{
        self, Align2, Color32, CornerRadius, FontId, Id, LayerId, Margin, Order, Pos2, Rect,
        RichText, Sense, Stroke, StrokeKind, Vec2,
    },
};

use crate::states::GameState;
use nw_core::{ActiveInteraction, PlayerStats, RuneKnowledge};
use nw_renderer::CameraLook;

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
            ActiveGameMode::Multiplayer => "MULTIPLAYER • REALM",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SettingsReturnTarget {
    #[default]
    TitleScreen,
    Paused,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SettingsTab {
    #[default]
    Audio,
    Controls,
    Display,
}

#[derive(Resource, Default)]
struct MenuNavigation {
    active_mode: ActiveGameMode,
    settings_return_to: SettingsReturnTarget,
    active_settings_tab: SettingsTab,
    confirm_quit_to_title: bool,
}

// ============================================================================
// Plugin Setup
// ============================================================================

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .init_resource::<MultiplayerConfig>()
            .init_resource::<GameSettings>()
            .init_resource::<MenuNavigation>()
            .add_systems(Startup, setup_menu_camera)
            .add_systems(Update, toggle_pause)
            .add_systems(
                EguiPrimaryContextPass,
                title_screen_ui.run_if(in_state(GameState::TitleScreen)),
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
                ingame_hud_ui.run_if(in_state(GameState::Singleplayer)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                ingame_hud_ui.run_if(in_state(GameState::InGameMultiplayer)),
            )
            .add_systems(
                OnEnter(GameState::Singleplayer),
                (lock_cursor, on_enter_singleplayer),
            )
            .add_systems(
                OnEnter(GameState::InGameMultiplayer),
                (lock_cursor, on_enter_multiplayer),
            )
            .add_systems(
                OnEnter(GameState::Paused),
                (unlock_cursor, reset_pause_state),
            )
            .add_systems(OnEnter(GameState::TitleScreen), unlock_cursor)
            .add_systems(OnEnter(GameState::MultiplayerLobby), unlock_cursor)
            .add_systems(OnEnter(GameState::SettingsMenu), unlock_cursor);
    }
}

fn setup_menu_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
    ));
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
// Theme Palette
// ============================================================================

mod theme {
    use super::Color32;

    pub const BG_DEEP: Color32 = Color32::from_rgb(9, 13, 20);
    pub const PANEL_BG: Color32 = Color32::from_rgba_premultiplied(15, 21, 31, 238);
    pub const CARD_BG: Color32 = Color32::from_rgba_premultiplied(19, 27, 40, 210);
    pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(6, 9, 14, 195);

    pub const GOLD: Color32 = Color32::from_rgb(214, 168, 86);
    pub const GOLD_BRIGHT: Color32 = Color32::from_rgb(242, 204, 126);
    pub const FROST: Color32 = Color32::from_rgb(122, 164, 212);
    pub const CRIMSON: Color32 = Color32::from_rgb(204, 88, 88);

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 232, 218);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(142, 156, 178);
    pub const TEXT_DIM: Color32 = Color32::from_rgb(94, 107, 128);

    pub const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(140, 160, 190, 42);
    pub const BORDER_GOLD: Color32 = Color32::from_rgba_premultiplied(214, 168, 86, 110);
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
    let side_pad = if compact { 28.0 } else { 64.0 };
    let menu_width = (viewport.width() - side_pad * 2.0).clamp(260.0, 390.0);

    egui::Area::new(Id::new("title_screen_layout"))
        .fixed_pos(viewport.min)
        .order(Order::Middle)
        .show(context, |ui| {
            ui.set_min_size(viewport.size());
            ui.set_max_size(viewport.size());

            egui::Frame::new()
                .inner_margin(Margin::symmetric(side_pad as i8, 36))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());

                    ui.horizontal(|ui| {
                        // Left Column: Brand + Primary Navigation
                        ui.vertical(|ui| {
                            ui.set_width(menu_width);
                            let vertical_offset =
                                ((viewport.height() - 520.0) * 0.42).clamp(16.0, 180.0);
                            ui.add_space(vertical_offset);

                            ui.label(
                                RichText::new("MADE BY THE ENDER TEAM")
                                    .font(FontId::proportional(13.0))
                                    .color(theme::GOLD)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("THE NINE WORLDS")
                                    .font(FontId::proportional(if compact { 32.0 } else { 42.0 }))
                                    .color(theme::TEXT_PRIMARY)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Explore The Nine Realms of Norse mythology.")
                                    .font(FontId::proportional(16.0))
                                    .color(theme::TEXT_MUTED),
                            );

                            ui.add_space(18.0);
                            draw_rune_divider(ui, menu_width, theme::GOLD);
                            ui.add_space(22.0);

                            if rpg_menu_button(
                                ui,
                                "title_singleplayer",
                                "Singleplayer",
                                Some("Enter The Game"),
                                Some("Enter"),
                                theme::GOLD,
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
                                theme::FROST,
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
                                Some("Audio, Controls & Display"),
                                None,
                                theme::FROST,
                                false,
                                true,
                                menu_width,
                            )
                            .clicked()
                            {
                                nav.settings_return_to = SettingsReturnTarget::TitleScreen;
                                next_state.set(GameState::SettingsMenu);
                            }

                            ui.add_space(18.0);

                            if rpg_menu_button(
                                ui,
                                "title_quit",
                                "Quit to Desktop",
                                None,
                                None,
                                theme::CRIMSON,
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
                                        RichText::new("CHRONICLE OF THE REALMS")
                                            .font(FontId::proportional(12.0))
                                            .color(theme::GOLD)
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(
                                            "Winter deepens across Midgard as the branches of \
                                             Yggdrasil shudder. Forge your path through ancient \
                                             ruins, forgotten shrines, and the frost-bound wilds.",
                                        )
                                        .font(FontId::proportional(13.5))
                                        .color(theme::TEXT_MUTED),
                                    );

                                    ui.add_space(14.0);
                                    draw_rune_divider(ui, 304.0, theme::BORDER_GOLD);
                                    ui.add_space(12.0);

                                    ui.label(
                                        RichText::new("CONTROLS")
                                            .font(FontId::proportional(12.0))
                                            .color(theme::FROST)
                                            .strong(),
                                    );
                                    ui.add_space(6.0);
                                    control_row(ui, "Move", "W A S D");
                                    control_row(ui, "Look", "Mouse");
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

fn pause_menu_ui(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    mut nav: ResMut<MenuNavigation>,
) -> Result {
    let context = contexts.ctx_mut()?;
    apply_norse_style(context);
    paint_pause_backdrop(context);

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
                                .color(theme::GOLD),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("GAME PAUSED")
                                .font(FontId::proportional(28.0))
                                .color(theme::TEXT_PRIMARY)
                                .strong(),
                        );

                        ui.add_space(12.0);
                        draw_rune_divider(ui, menu_width, theme::GOLD);
                        ui.add_space(18.0);

                        if rpg_menu_button(
                            ui,
                            "pause_resume",
                            "Resume",
                            Some("Return to the world"),
                            Some("Esc"),
                            theme::GOLD,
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
                            theme::FROST,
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
                                theme::CRIMSON,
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
                                .stroke(Stroke::new(1.0, theme::CRIMSON))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width(menu_width - 24.0);
                                    ui.label(
                                        RichText::new("Return to the Title Screen?")
                                            .font(FontId::proportional(14.0))
                                            .color(theme::TEXT_PRIMARY)
                                            .strong(),
                                    );
                                    ui.label(
                                        RichText::new("Any unsaved progress will be lost.")
                                            .font(FontId::proportional(12.0))
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        let half = (menu_width - 34.0) * 0.5;
                                        if compact_action_button(
                                            ui,
                                            "confirm_exit_title",
                                            "Confirm",
                                            theme::CRIMSON,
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
                                    .color(theme::GOLD)
                                    .strong(),
                            );
                            ui.add_space(10.0);
                            control_row(ui, "Move", "W A S D");
                            control_row(ui, "Camera", "Mouse");
                            control_row(ui, "Sprint", "Shift");
                            control_row(ui, "Jump", "Space");
                            control_row(ui, "Resume", "Esc");

                            ui.add_space(14.0);
                            draw_rune_divider(ui, 230.0, theme::BORDER_SUBTLE);
                            ui.add_space(10.0);

                            ui.label(
                                RichText::new("SESSION TIP")
                                    .font(FontId::proportional(11.5))
                                    .color(theme::FROST)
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
    apply_norse_style(context);

    if nav.settings_return_to == SettingsReturnTarget::TitleScreen {
        paint_title_backdrop(context, 0.0);
    } else {
        paint_pause_backdrop(context);
    }

    let viewport = context.viewport_rect();
    let panel_width = (viewport.width() - 64.0).clamp(320.0, 560.0);

    egui::Area::new(Id::new("settings_modal"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Middle)
        .show(context, |ui| {
            norse_modal_frame().show(ui, |ui| {
                ui.set_width(panel_width);

                ui.label(
                    RichText::new("CONFIGURATION")
                        .font(FontId::monospace(11.5))
                        .color(theme::GOLD),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new("SETTINGS")
                        .font(FontId::proportional(28.0))
                        .color(theme::TEXT_PRIMARY)
                        .strong(),
                );

                ui.add_space(12.0);
                draw_rune_divider(ui, panel_width, theme::GOLD);
                ui.add_space(14.0);

                // Category Tabs
                ui.horizontal(|ui| {
                    let tab_width = (panel_width - 16.0) / 3.0;
                    for (tab, label) in [
                        (SettingsTab::Audio, "Audio"),
                        (SettingsTab::Controls, "Controls"),
                        (SettingsTab::Display, "Display"),
                    ] {
                        let selected = nav.active_settings_tab == tab;
                        if tab_button(ui, label, selected, tab_width).clicked() {
                            nav.active_settings_tab = tab;
                        }
                    }
                });

                ui.add_space(18.0);

                norse_card_frame().show(ui, |ui| {
                    ui.set_width(panel_width - 32.0);
                    ui.set_min_height(180.0);

                    match nav.active_settings_tab {
                        SettingsTab::Audio => {
                            percentage_slider(ui, "Master Volume", &mut settings.master_volume);
                            ui.add_space(10.0);
                            percentage_slider(ui, "Music Volume", &mut settings.music_volume);
                            ui.add_space(10.0);
                            percentage_slider(ui, "Effects Volume", &mut settings.sfx_volume);
                        }
                        SettingsTab::Controls => {
                            setting_slider(
                                ui,
                                "Mouse Sensitivity",
                                &mut settings.mouse_sensitivity,
                                0.2..=3.0,
                                |v| format!("{v:.2}x"),
                            );
                            ui.add_space(12.0);
                            setting_slider(
                                ui,
                                "Field of View",
                                &mut settings.fov_degrees,
                                60.0..=110.0,
                                |v| format!("{v:.0}°"),
                            );
                        }
                        SettingsTab::Display => {
                            ui.checkbox(
                                &mut settings.vsync,
                                RichText::new("Vertical Sync (VSync)")
                                    .font(FontId::proportional(14.0))
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Synchronizes frame rate with your monitor refresh.")
                                    .font(FontId::proportional(12.0))
                                    .color(theme::TEXT_MUTED),
                            );

                            ui.add_space(14.0);

                            ui.checkbox(
                                &mut settings.show_controls_hint,
                                RichText::new("Show HUD Control Hints")
                                    .font(FontId::proportional(14.0))
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Displays subtle key prompts while exploring.")
                                    .font(FontId::proportional(12.0))
                                    .color(theme::TEXT_MUTED),
                            );
                        }
                    }
                });

                ui.add_space(18.0);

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
                        if compact_action_button(ui, "settings_back", "Back", theme::GOLD, 140.0)
                            .clicked()
                        {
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
                        .color(theme::FROST),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new("MULTIPLAYER LOBBY")
                        .font(FontId::proportional(28.0))
                        .color(theme::TEXT_PRIMARY)
                        .strong(),
                );

                ui.add_space(12.0);
                draw_rune_divider(ui, panel_width, theme::FROST);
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
                            "Target Realm: {}:{}  •  Relay: Preview Offline",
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
                    "Connect to Realm",
                    Some(&format!("Join {}:{}", config.server_ip, config.server_port)),
                    Some("Coming Soon"),
                    theme::FROST,
                    false,
                    false,
                    panel_width,
                );

                ui.add_space(10.0);

                rpg_menu_button(
                    ui,
                    "mp_host",
                    "Host Dedicated Server",
                    Some("Open a realm for allies"),
                    Some("Coming Soon"),
                    theme::GOLD,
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

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    current_state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut nav: ResMut<MenuNavigation>,
) {
    if keys.just_pressed(KeyCode::Escape) {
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
            GameState::TitleScreen => {}
        }
    }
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

// ============================================================================
// Custom Backdrops & Norse UI Primitives
// ============================================================================

fn apply_norse_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals.dark_mode = true;
        style.visuals.override_text_color = Some(theme::TEXT_PRIMARY);
        style.visuals.extreme_bg_color = Color32::from_rgb(12, 17, 26);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(24, 33, 47);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(33, 45, 64);
        style.visuals.widgets.active.bg_fill = theme::GOLD;
        style.visuals.selection.bg_fill = Color32::from_rgba_premultiplied(214, 168, 86, 80);
        style.visuals.selection.stroke = Stroke::new(1.0, theme::GOLD);
    });
}
fn norse_modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::PANEL_BG)
        .stroke(Stroke::new(1.2, theme::BORDER_GOLD))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(28))
}

fn norse_card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::CARD_BG)
        .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(16))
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
        Color32::from_rgba_premultiplied(18, 24, 34, 160)
    } else if primary {
        lerp_color(
            Color32::from_rgb(30, 36, 46),
            Color32::from_rgb(46, 52, 62),
            hover_t,
        )
    } else {
        lerp_color(
            Color32::from_rgb(19, 26, 37),
            Color32::from_rgb(29, 39, 54),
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
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, border_color),
        StrokeKind::Inside,
    );

    // Left accent bar
    let bar_alpha = if !enabled {
        50
    } else if primary {
        220
    } else {
        (80.0 + hover_t * 175.0) as u8
    };
    let bar_width = 3.0 + hover_t * 2.0;
    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0, rect.top() + 6.0),
        Pos2::new(rect.left() + 1.0 + bar_width, rect.bottom() - 6.0),
    );
    painter.rect_filled(
        bar_rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), bar_alpha),
    );

    let text_x = rect.left() + 18.0 + hover_t * 4.0;
    let title_color = if !enabled {
        theme::TEXT_DIM
    } else if primary || hover_t > 0.3 {
        theme::TEXT_PRIMARY
    } else {
        Color32::from_rgb(214, 212, 206)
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
            theme::GOLD_BRIGHT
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
        Color32::from_rgb(23, 30, 42),
        Color32::from_rgb(36, 46, 62),
        hover_t,
    );
    let border = lerp_color(theme::BORDER_SUBTLE, accent, 0.35 + hover_t * 0.65);

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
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
        Color32::from_rgba_premultiplied(214, 168, 86, 36)
    } else if response.hovered() {
        Color32::from_rgb(28, 37, 50)
    } else {
        Color32::from_rgb(18, 24, 34)
    };

    let border = if selected {
        theme::GOLD
    } else {
        theme::BORDER_SUBTLE
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        if selected {
            theme::GOLD_BRIGHT
        } else {
            theme::TEXT_MUTED
        },
    );

    response
}

fn draw_rune_divider(ui: &mut egui::Ui, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 10.0), Sense::hover());
    let painter = ui.painter();
    let mid_y = rect.center().y;
    let cx = rect.center().x;
    let diamond_r = 4.0;

    let line_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 120);
    painter.line_segment(
        [
            Pos2::new(rect.left(), mid_y),
            Pos2::new(cx - diamond_r - 6.0, mid_y),
        ],
        Stroke::new(1.0, line_color),
    );
    painter.line_segment(
        [
            Pos2::new(cx + diamond_r + 6.0, mid_y),
            Pos2::new(rect.right(), mid_y),
        ],
        Stroke::new(1.0, line_color),
    );

    // Center diamond emblem
    let top = Pos2::new(cx, mid_y - diamond_r);
    let right = Pos2::new(cx + diamond_r, mid_y);
    let bottom = Pos2::new(cx, mid_y + diamond_r);
    let left = Pos2::new(cx - diamond_r, mid_y);
    let stroke = Stroke::new(1.2, color);
    painter.line_segment([top, right], stroke);
    painter.line_segment([right, bottom], stroke);
    painter.line_segment([bottom, left], stroke);
    painter.line_segment([left, top], stroke);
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
                .fill(Color32::from_rgb(26, 35, 48))
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(4))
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
                    .color(theme::GOLD_BRIGHT),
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
    mut interaction: ResMut<ActiveInteraction>,
    mut _knowledge: ResMut<RuneKnowledge>,
    look: Res<CameraLook>,
) -> Result {
    let context = contexts.ctx_mut()?;
    let viewport = context.viewport_rect();

    // 1. Dynamic Nordic Compass Bar at top center
    egui::Area::new(Id::new("ingame_compass_bar"))
        .fixed_pos(Pos2::new(viewport.center().x - 180.0, 16.0))
        .order(Order::Foreground)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL_BG)
                .stroke(Stroke::new(1.0, theme::BORDER_GOLD))
                .corner_radius(CornerRadius::same(6))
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

                        // Center pointer marker (gold triangle)
                        let marker_top = Pos2::new(center_x, rect.top());
                        let marker_left = Pos2::new(center_x - 4.5, rect.top() + 6.0);
                        let marker_right = Pos2::new(center_x + 4.5, rect.top() + 6.0);
                        painter.line_segment(
                            [marker_top, marker_left],
                            Stroke::new(1.4, theme::GOLD_BRIGHT),
                        );
                        painter.line_segment(
                            [marker_left, marker_right],
                            Stroke::new(1.4, theme::GOLD_BRIGHT),
                        );
                        painter.line_segment(
                            [marker_right, marker_top],
                            Stroke::new(1.4, theme::GOLD_BRIGHT),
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
                                                theme::GOLD_BRIGHT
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
                                .color(theme::GOLD),
                        );
                    });
                });
        });

    // 2. Player Health & Stamina in bottom left
    egui::Area::new(Id::new("ingame_vitals_hud"))
        .fixed_pos(Pos2::new(24.0, viewport.height() - 92.0))
        .order(Order::Foreground)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL_BG)
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.set_width(200.0);

                    // Health row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("HP")
                                .font(FontId::monospace(11.0))
                                .color(theme::CRIMSON),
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
                                .color(theme::GOLD),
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
                            theme::GOLD_BRIGHT
                        } else {
                            theme::GOLD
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

                    // Blessing badge if active
                    if let Some(ref blessing) = stats.blessing {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("⚡ {}", blessing))
                                .font(FontId::proportional(11.0))
                                .color(theme::GOLD_BRIGHT),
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
                    .stroke(Stroke::new(1.2, theme::GOLD))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.set_width(308.0);
                        ui.horizontal(|ui| {
                            egui::Frame::new()
                                .fill(theme::GOLD)
                                .corner_radius(CornerRadius::same(4))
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
                                        .color(theme::GOLD_BRIGHT)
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

    // 4. Runestone & Altar Commune Lore Modal (Center-Screen)
    if let Some(dialogue) = interaction.active_dialogue.clone() {
        // Scrim background
        let painter = context.layer_painter(LayerId::new(Order::Middle, Id::new("dialogue_scrim")));
        painter.rect_filled(viewport, 0.0, theme::SCRIM);

        egui::Area::new(Id::new("ingame_rune_modal"))
            .fixed_pos(Pos2::new(
                viewport.center().x - 260.0,
                (viewport.center().y - 180.0).max(30.0),
            ))
            .order(Order::Foreground)
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.4, theme::GOLD))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(24, 20))
                    .show(ui, |ui| {
                        ui.set_width(472.0);
                        ui.vertical_centered(|ui| {
                            // Large glowing Rune icon
                            ui.label(
                                RichText::new(dialogue.rune_symbol)
                                    .font(FontId::proportional(34.0))
                                    .color(theme::GOLD_BRIGHT),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(dialogue.title)
                                    .font(FontId::proportional(17.0))
                                    .color(theme::GOLD)
                                    .strong(),
                            );
                            ui.add_space(8.0);
                            draw_rune_divider(ui, 380.0, theme::GOLD);
                            ui.add_space(10.0);

                            // Stanza box
                            egui::Frame::new()
                                .fill(Color32::from_rgb(14, 20, 29))
                                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(14, 10))
                                .show(ui, |ui| {
                                    ui.set_width(440.0);
                                    ui.label(
                                        RichText::new(dialogue.poem_stanza)
                                            .font(FontId::proportional(12.5))
                                            .color(theme::FROST)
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
                                theme::GOLD,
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
            .fixed_pos(Pos2::new(
                viewport.width() - 400.0,
                viewport.height() - 42.0,
            ))
            .order(Order::Foreground)
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_premultiplied(12, 16, 24, 210))
                    .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let keys = [
                                ("WASD", "Move"),
                                ("Shift", "Sprint"),
                                ("Space", "Jump"),
                                ("Scroll", "Zoom"),
                                ("E", "Interact"),
                                ("Esc", "Menu"),
                            ];
                            for (key, act) in keys {
                                ui.label(
                                    RichText::new(key)
                                        .font(FontId::monospace(10.5))
                                        .color(theme::GOLD),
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
