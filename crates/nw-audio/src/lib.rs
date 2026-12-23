use bevy::{audio::Volume, prelude::*};
use nw_core::GameSettings;

/// Audio plugin: soundtrack + SFX message handling.
#[derive(Default)]
pub struct NineWorldsAudioPlugin;

/// Marker component for the looping background music entity.
#[derive(Component)]
pub struct BackgroundMusic;

/// Message to play a one-shot sound effect.
#[derive(Message, Debug, Clone)]
pub struct PlaySfxMessage {
    pub asset_path: &'static str,
    pub volume_scale: f32,
}

impl Plugin for NineWorldsAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaySfxMessage>()
            .add_systems(Startup, setup_soundtrack)
            .add_systems(Update, (sync_music_volume, handle_sfx_messages));
    }
}

/// Spawns the looping soundtrack if the asset exists.
fn setup_soundtrack(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    settings: Option<Res<GameSettings>>,
) {
    if !soundtrack_exists() {
        warn!("Soundtrack asset audio/music/song1.ogg not found; skipping playback");
        return;
    }

    let initial_volume = if let Some(settings) = settings {
        if settings.mute_audio {
            0.0
        } else {
            settings.master_volume * settings.music_volume
        }
    } else {
        0.55
    };

    let track = asset_server.load::<AudioSource>("audio/music/song1.ogg");
    commands.spawn((
        AudioPlayer(track),
        PlaybackSettings {
            mode: bevy::audio::PlaybackMode::Loop,
            volume: Volume::Linear(initial_volume.clamp(0.0, 1.0)),
            ..default()
        },
        BackgroundMusic,
    ));
}

/// Checks common paths for the soundtrack asset file.
fn soundtrack_exists() -> bool {
    let mut candidates = Vec::new();

    let mut cwd = std::env::current_dir().ok();
    for _ in 0..3 {
        let Some(dir) = cwd else {
            break;
        };
        candidates.push(dir.join("assets/audio/music/song1.ogg"));
        cwd = dir.parent().map(std::path::Path::to_path_buf);
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..6 {
            let Some(parent) = dir else {
                break;
            };
            candidates.push(parent.join("assets/audio/music/song1.ogg"));
            dir = parent.parent();
        }
    }

    candidates.iter().any(|candidate| candidate.is_file())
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
        ));
    }
}
