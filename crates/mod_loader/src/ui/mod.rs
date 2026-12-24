pub mod systems;

use crate::manifest::SettingType;
use crate::runtime::ModManager;
use bevy::prelude::*;
use bevy::text::FontSize;
use systems::*;

#[derive(Resource, Default)]
pub struct ModSettingsUI {
    pub open: bool,
    pub dirty: bool,
    pub selected_mod: Option<String>,
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct ModMenuOverlay;
    namespace = "tnw",
    path = "ui::layers",
    name = "mod_menu",
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct ModSettingsOverlay;
    namespace = "tnw",
    path = "ui::layers",
    name = "mod_settings",
}

#[derive(Component)]
pub struct ModToggleButton {
    pub mod_name: String,
}

#[derive(Component)]
pub struct ModSettingsButton {
    pub mod_name: String,
}

#[derive(Component)]
pub struct BackToModListButton;

#[derive(Component)]
pub struct CloseModMenuButton;

#[derive(Component)]
pub struct CloseModSettingsButton;

#[derive(Component)]
pub struct ModSettingSlider {
    pub mod_name: String,
    pub key: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

pub struct ModUiPlugin;

impl Plugin for ModUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ModSettingsUI>().add_systems(
            Update,
            (
                toggle_mod_menu_system,
                sync_mod_ui_system,
                mod_toggle_button_system,
                mod_settings_button_system,
                back_to_mod_list_system,
                close_mod_menu_system,
                close_mod_settings_system,
                mod_setting_slider_system,
            ),
        );
    }
}

fn sync_mod_ui_system(
    mut commands: Commands,
    mut ui: ResMut<ModSettingsUI>,
    mod_manager: Res<ModManager>,
    menu_overlays: Query<Entity, With<ModMenuOverlay>>,
    settings_overlays: Query<Entity, With<ModSettingsOverlay>>,
) {
    if !ui.is_changed() && !mod_manager.is_changed() && !ui.dirty {
        return;
    }

    for entity in &menu_overlays {
        commands.entity(entity).despawn();
    }
    for entity in &settings_overlays {
        commands.entity(entity).despawn();
    }

    ui.dirty = false;

    if !ui.open {
        return;
    }

    if let Some(selected_name) = &ui.selected_mod {
        spawn_settings_overlay(&mut commands, &mod_manager, selected_name);
    } else {
        spawn_mod_list_overlay(&mut commands, &mod_manager);
    }
}

fn spawn_mod_list_overlay(commands: &mut Commands, mod_manager: &ModManager) {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.8)),
            ModMenuOverlay,
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Node {
                        width: Val::Px(800.0),
                        max_height: Val::Px(600.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(20.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.15, 0.15, 0.2)),
                    BorderColor::all(Color::srgb(0.3, 0.3, 0.4)),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        Text::new("Mod Manager"),
                        TextFont {
                            font_size: FontSize::Px(32.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));

                    for mod_info in &mod_manager.available_mods {
                        let is_enabled = mod_manager.loaded_mods.contains_key(&mod_info.name)
                            || mod_info.enabled;

                        panel
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::all(Val::Px(10.0)),
                                    margin: UiRect::vertical(Val::Px(5.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..default()
                                },
                                BackgroundColor(if is_enabled {
                                    Color::srgb(0.2, 0.3, 0.2)
                                } else {
                                    Color::srgb(0.25, 0.25, 0.3)
                                }),
                                BorderColor::all(Color::srgb(0.4, 0.4, 0.5)),
                            ))
                            .with_children(|row| {
                                row.spawn((Node {
                                    flex_direction: FlexDirection::Column,
                                    flex_grow: 1.0,
                                    ..default()
                                },))
                                    .with_children(|meta| {
                                        meta.spawn((
                                            Text::new(mod_info.name.clone()),
                                            TextFont {
                                                font_size: FontSize::Px(18.0),
                                                ..default()
                                            },
                                            TextColor(Color::WHITE),
                                        ));
                                        meta.spawn((
                                            Text::new(format!(
                                                "v{} by {}",
                                                mod_info.version, mod_info.author
                                            )),
                                            TextFont {
                                                font_size: FontSize::Px(12.0),
                                                ..default()
                                            },
                                            TextColor(Color::srgb(0.7, 0.7, 0.8)),
                                        ));
                                        meta.spawn((
                                            Text::new(mod_info.description.clone()),
                                            TextFont {
                                                font_size: FontSize::Px(12.0),
                                                ..default()
                                            },
                                            TextColor(Color::srgb(0.6, 0.6, 0.7)),
                                        ));
                                    });

                                let toggle_label = if is_enabled { "Disable" } else { "Enable" };
                                row.spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(15.0), Val::Px(8.0)),
                                        margin: UiRect::left(Val::Px(10.0)),
                                        ..default()
                                    },
                                    BackgroundColor(if is_enabled {
                                        Color::srgb(0.6, 0.3, 0.3)
                                    } else {
                                        Color::srgb(0.3, 0.5, 0.3)
                                    }),
                                    ModToggleButton {
                                        mod_name: mod_info.name.clone(),
                                    },
                                ))
                                .with_children(|btn| {
                                    btn.spawn((
                                        Text::new(toggle_label),
                                        TextFont {
                                            font_size: FontSize::Px(14.0),
                                            ..default()
                                        },
                                        TextColor(Color::WHITE),
                                    ));
                                });

                                row.spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(15.0), Val::Px(8.0)),
                                        margin: UiRect::left(Val::Px(10.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(0.3, 0.3, 0.5)),
                                    ModSettingsButton {
                                        mod_name: mod_info.name.clone(),
                                    },
                                ))
                                .with_children(|btn| {
                                    btn.spawn((
                                        Text::new("Settings"),
                                        TextFont {
                                            font_size: FontSize::Px(14.0),
                                            ..default()
                                        },
                                        TextColor(Color::WHITE),
                                    ));
                                });
                            });
                    }

                    panel
                        .spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                                margin: UiRect::top(Val::Px(20.0)),
                                align_self: AlignSelf::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.5, 0.3, 0.3)),
                            CloseModMenuButton,
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new("Close"),
                                TextFont {
                                    font_size: FontSize::Px(16.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                });
        });
}

fn spawn_settings_overlay(commands: &mut Commands, mod_manager: &ModManager, mod_name: &str) {
    let Some(mod_info) = mod_manager
        .available_mods
        .iter()
        .find(|m| m.name == mod_name)
    else {
        return;
    };

    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.9)),
            ModSettingsOverlay,
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Node {
                        width: Val::Px(600.0),
                        max_height: Val::Px(500.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(20.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.15, 0.15, 0.2)),
                    BorderColor::all(Color::srgb(0.3, 0.3, 0.4)),
                ))
                .with_children(|panel| {
                    panel
                        .spawn((Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            margin: UiRect::bottom(Val::Px(20.0)),
                            ..default()
                        },))
                        .with_children(|header| {
                            header
                                .spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(0.3, 0.3, 0.4)),
                                    BackToModListButton,
                                ))
                                .with_children(|btn| {
                                    btn.spawn((
                                        Text::new("<- Back"),
                                        TextFont {
                                            font_size: FontSize::Px(14.0),
                                            ..default()
                                        },
                                        TextColor(Color::WHITE),
                                    ));
                                });

                            header.spawn((
                                Text::new(format!("{} Settings", mod_info.name)),
                                TextFont {
                                    font_size: FontSize::Px(24.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });

                    panel.spawn((
                        Text::new(mod_info.description.clone()),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.7, 0.7, 0.8)),
                    ));

                    if let Some(changelog) = &mod_info.changelog {
                        panel
                            .spawn((Node {
                                flex_direction: FlexDirection::Column,
                                margin: UiRect::vertical(Val::Px(10.0)),
                                ..default()
                            },))
                            .with_children(|block| {
                                block.spawn((
                                    Text::new("Changelog:"),
                                    TextFont {
                                        font_size: FontSize::Px(16.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.8, 0.8, 0.9)),
                                ));
                                block.spawn((
                                    Text::new(changelog.clone()),
                                    TextFont {
                                        font_size: FontSize::Px(12.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.6, 0.6, 0.7)),
                                ));
                            });
                    }

                    let loaded_settings =
                        mod_manager.loaded_mods.get(mod_name).map(|m| &m.settings);

                    for setting in &mod_info.settings {
                        let current_value = loaded_settings
                            .and_then(|s| s.get(&setting.key))
                            .cloned()
                            .unwrap_or_else(|| setting.default.clone());

                        panel
                            .spawn((Node {
                                flex_direction: FlexDirection::Column,
                                margin: UiRect::vertical(Val::Px(10.0)),
                                ..default()
                            },))
                            .with_children(|row| {
                                row.spawn((Node {
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    margin: UiRect::bottom(Val::Px(5.0)),
                                    ..default()
                                },))
                                    .with_children(|top| {
                                        top.spawn((
                                            Text::new(setting.name.clone()),
                                            TextFont {
                                                font_size: FontSize::Px(14.0),
                                                ..default()
                                            },
                                            TextColor(Color::WHITE),
                                        ));
                                        top.spawn((
                                            Text::new(current_value.to_string()),
                                            TextFont {
                                                font_size: FontSize::Px(14.0),
                                                ..default()
                                            },
                                            TextColor(Color::srgb(0.8, 0.8, 0.9)),
                                        ));
                                    });

                                row.spawn((
                                    Text::new(setting.description.clone()),
                                    TextFont {
                                        font_size: FontSize::Px(11.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.5, 0.5, 0.6)),
                                ));

                                if matches!(setting.setting_type, SettingType::Float) {
                                    let min = setting.min.unwrap_or(0.0);
                                    let max = setting.max.unwrap_or(10.0);
                                    let step = setting.step.unwrap_or(0.1);
                                    let value = current_value.as_f64().unwrap_or(min);
                                    let denom = (max - min).max(f64::EPSILON);
                                    let percent = ((value - min) / denom).clamp(0.0, 1.0) * 100.0;

                                    row.spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Px(20.0),
                                            border: UiRect::all(Val::Px(1.0)),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(0.2, 0.2, 0.3)),
                                        BorderColor::all(Color::srgb(0.4, 0.4, 0.5)),
                                        ModSettingSlider {
                                            mod_name: mod_name.to_string(),
                                            key: setting.key.clone(),
                                            min,
                                            max,
                                            step,
                                        },
                                    ))
                                    .with_children(|track| {
                                        track.spawn((
                                            Node {
                                                width: Val::Percent(percent as f32),
                                                height: Val::Percent(100.0),
                                                ..default()
                                            },
                                            BackgroundColor(Color::srgb(0.3, 0.6, 0.9)),
                                        ));
                                    });
                                }
                            });
                    }

                    panel
                        .spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                                margin: UiRect::top(Val::Px(20.0)),
                                align_self: AlignSelf::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.5, 0.3, 0.3)),
                            CloseModSettingsButton,
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new("Done"),
                                TextFont {
                                    font_size: FontSize::Px(16.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                });
        });
}
