use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, MonitorSelection, WindowMode},
};

use mod_loader::ModLoaderPlugin;
mod menus;
mod states;

/// Fixed physics tick rate: 240 Hz.
pub const FIXED_TICK_HZ: f64 = 240.0;

/// Tracks 240 TPS tick count and sub-tick intervals (e.g., 60 Hz and 20 Hz).
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct TickClock {
    pub tick: u64,
    pub is_60hz_subtick: bool,
    pub is_20hz_subtick: bool,
}

/// Stores previous and current fixed-step transform state for smooth rendering.
#[derive(Component, Debug, Clone, Copy)]
pub struct InterpolatedTransform {
    pub prev_translation: Vec3,
    pub curr_translation: Vec3,
    pub prev_rotation: Quat,
    pub curr_rotation: Quat,
}

impl InterpolatedTransform {
    pub fn from_transform(transform: &Transform) -> Self {
        Self {
            prev_translation: transform.translation,
            curr_translation: transform.translation,
            prev_rotation: transform.rotation,
            curr_rotation: transform.rotation,
        }
    }

    pub fn step_to(&mut self, translation: Vec3, rotation: Quat) {
        self.prev_translation = self.curr_translation;
        self.curr_translation = translation;
        self.prev_rotation = self.curr_rotation;
        self.curr_rotation = rotation;
    }
}

/// Locates the assets directory by checking common relative paths from CWD or executable.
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

/// Increments tick counter and marks 60Hz/20Hz sub-ticks (240 TPS / 4 = 60, /12 = 20).
fn advance_tick_clock(mut clock: ResMut<TickClock>) {
    clock.tick = clock.tick.wrapping_add(1);
    clock.is_60hz_subtick = clock.tick % 4 == 0;
    clock.is_20hz_subtick = clock.tick % 12 == 0;
}

/// Interpolates entity transforms between fixed steps for smooth rendering.
fn interpolate_transforms(
    fixed_time: Res<Time<Fixed>>,
    mut query: Query<(&mut Transform, &InterpolatedTransform)>,
) {
    let alpha = fixed_time.overstep_fraction();
    for (mut transform, interp) in &mut query {
        transform.translation = interp.prev_translation.lerp(interp.curr_translation, alpha);
        transform.rotation = interp.prev_rotation.slerp(interp.curr_rotation, alpha);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    App::new()
        .insert_resource(Time::<Fixed>::from_hz(FIXED_TICK_HZ))
        .init_resource::<TickClock>()
        .add_plugins((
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
            ModLoaderPlugin,
        ))
        .add_plugins((
            nw_renderer::NineWorldsPlugin,
            nw_audio::NineWorldsAudioPlugin,
            menus::MenuPlugin,
        ))
        .add_systems(FixedUpdate, advance_tick_clock)
        .add_systems(Update, interpolate_transforms)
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
