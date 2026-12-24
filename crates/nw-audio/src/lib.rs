use bevy::{audio::Volume, prelude::*};
use nw_core::{GameSettings, GameState};

include!(concat!(env!("OUT_DIR"), "/stable_ids.rs"));

/// Audio plugin: soundtrack + SFX message handling.
#[derive(Default)]
pub struct NineWorldsAudioPlugin;

nw_core::stable_object! {
    #[derive(Component)]
    pub struct BackgroundMusic;
    namespace = "audio",
    path = "music::background",
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct SfxOneShot;
    namespace = "audio",
    path = "sfx::one_shot",
}

/// Message to play a one-shot sound effect.
#[derive(Message, Debug, Clone)]
pub struct PlaySfxMessage {
    pub asset_path: &'static str,
    pub volume_scale: f32,
}

impl Plugin for NineWorldsAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(StableObjectIdsPlugin)
            .init_resource::<MenuMusicState>()
            .add_message::<PlaySfxMessage>()
            .add_systems(OnEnter(GameState::TitleScreen), start_menu_music)
            .add_systems(OnExit(GameState::TitleScreen), stop_menu_music)
            .add_systems(
                Update,
                advance_menu_music.run_if(in_state(GameState::TitleScreen)),
            );
        app.add_systems(Update, (sync_music_volume, handle_sfx_messages));
    }
}

/// Menu music tracks played in random order on the title screen.
const MENU_TRACKS: &[&str] = &[
    "music/menu/calm-lllapse.mp3",
    "music/menu/dreams-spaze.mp3",
    "music/menu/futurefantasy-creo.mp3",
    "music/menu/marinesnow-creo.mp3",
];

/// Tracks the last played menu track index to avoid immediate repeats.
#[derive(Resource, Default)]
struct MenuMusicState {
    last_track: Option<usize>,
}

fn menu_volume(settings: Option<&GameSettings>) -> f32 {
    match settings {
        Some(s) if s.mute_audio => 0.0,
        Some(s) => (s.master_volume * s.music_volume).clamp(0.0, 1.0),
        None => 0.55,
    }
}

fn pick_track(last: &mut Option<usize>) -> usize {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let count = MENU_TRACKS.len();
    let mut idx = rng.gen_range(0..count);
    if count > 1 {
        while Some(idx) == *last {
            idx = rng.gen_range(0..count);
        }
    }
    *last = Some(idx);
    idx
}

/// Spawns one random menu track and records it as last played.
fn play_next_track(
    commands: &mut Commands,
    asset_server: &AssetServer,
    settings: Option<&GameSettings>,
    state: &mut MenuMusicState,
) {
    let idx = pick_track(&mut state.last_track);
    let track = asset_server.load::<AudioSource>(MENU_TRACKS[idx]);
    commands.spawn((
        AudioPlayer(track),
        PlaybackSettings {
            mode: bevy::audio::PlaybackMode::Once,
            volume: Volume::Linear(menu_volume(settings)),
            ..default()
        },
        BackgroundMusic,
    ));
}

/// Starts a random menu track when entering the title screen.
fn start_menu_music(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    settings: Option<Res<GameSettings>>,
    mut state: ResMut<MenuMusicState>,
) {
    play_next_track(&mut commands, &asset_server, settings.as_deref(), &mut state);
}

/// Removes menu music when leaving the title screen.
fn stop_menu_music(mut commands: Commands, query: Query<Entity, With<BackgroundMusic>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}

/// Advances to the next random menu track when the current one finishes.
fn advance_menu_music(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    settings: Option<Res<GameSettings>>,
    mut state: ResMut<MenuMusicState>,
    music_entities: Query<Entity, With<BackgroundMusic>>,
    sinks: Query<&AudioSink, With<BackgroundMusic>>,
) {
    // Nothing playing yet: spawn the first track.
    if music_entities.is_empty() {
        play_next_track(&mut commands, &asset_server, settings.as_deref(), &mut state);
        return;
    }
    // Wait until Bevy attaches an AudioSink.
    if sinks.is_empty() {
        return;
    }
    // All finished: despawn and start the next track.
    if sinks.iter().all(|sink| sink.empty()) {
        for entity in &music_entities {
            commands.entity(entity).despawn();
        }
        play_next_track(&mut commands, &asset_server, settings.as_deref(), &mut state);
    }
}

/// Updates music volume when settings change.
fn sync_music_volume(
    settings: Res<GameSettings>,
    mut music_sink: Query<&mut AudioSink, With<BackgroundMusic>>,
) {
    if settings.is_changed() {
        let target_vol = if settings.mute_audio {
            0.0
        } else {
            (settings.master_volume * settings.music_volume).clamp(0.0, 1.0)
        };
        for mut sink in &mut music_sink {
            sink.set_volume(Volume::Linear(target_vol));
        }
    }
}

/// Handles PlaySfxMessage events, spawning one-shot audio with settings-based volume.
fn handle_sfx_messages(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    settings: Res<GameSettings>,
    mut sfx_messages: MessageReader<PlaySfxMessage>,
) {
    let base_vol = if settings.mute_audio {
        0.0
    } else {
        (settings.master_volume * settings.sfx_volume).clamp(0.0, 1.0)
    };
    for message in sfx_messages.read() {
        let sound = asset_server.load::<AudioSource>(message.asset_path);
        commands.spawn((
            AudioPlayer(sound),
            PlaybackSettings {
                mode: bevy::audio::PlaybackMode::Despawn,
                volume: Volume::Linear((base_vol * message.volume_scale).clamp(0.0, 1.0)),
                ..default()
            },
            SfxOneShot,
        ));
    }
}
