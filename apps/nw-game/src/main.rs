use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, MonitorSelection, WindowMode},
};

mod menus;
mod states;

fn find_assets_dir() -> String {
    let mut candidates = Vec::new();

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("assets"));
        candidates.push(cwd.join("../assets"));
        candidates.push(cwd.join("../../assets"));
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..6 {
            let Some(parent) = dir else { break };
            candidates.push(parent.join("assets"));
            dir = parent.parent();
        }
    }

    for candidate in candidates {
        if candidate.join("models/library.glb").is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }

    "assets".to_string()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    App::new()
        .insert_resource(nw_renderer::PlayerPhysics::new()?)
        .add_plugins(
            DefaultPlugins
                .set(bevy::asset::AssetPlugin {
                    file_path: find_assets_dir(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "The Nine Worlds".into(),
                        mode: WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                        resolution: (1280, 720).into(),
                        ..default()
                    }),
                    primary_cursor_options: Some(CursorOptions {
                        visible: true,
                        grab_mode: CursorGrabMode::None,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((
            nw_renderer::NineWorldsPlugin,
            nw_audio::NineWorldsAudioPlugin,
            menus::MenuPlugin,
        ))
        .add_systems(
            OnEnter(states::GameState::Singleplayer),
            nw_renderer::setup_scene,
        )
        .configure_sets(
            Update,
            nw_renderer::GameControlSet.run_if(in_state(states::GameState::Singleplayer)),
        )
        .run();
    Ok(())
}
