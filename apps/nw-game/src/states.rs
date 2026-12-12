use bevy::prelude::*;

/// Game state machine: menus, singleplayer, multiplayer, paused.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GameState {
    #[default]
    TitleScreen,
    SettingsMenu,
    Singleplayer,
    MultiplayerLobby,
    InGameMultiplayer,
    Paused,
}
