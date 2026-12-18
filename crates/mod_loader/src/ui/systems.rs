#![allow(deprecated)]
#![allow(clippy::collapsible_if)]

use super::{
    BackToModListButton, CloseModMenuButton, CloseModSettingsButton, ModMenuOverlay,
    ModSettingSlider, ModSettingsButton, ModSettingsOverlay, ModSettingsUI, ModToggleButton,
};
use crate::runtime::{ModAction, ModManager, PendingModActions};
use bevy::prelude::*;

pub fn toggle_mod_menu_system(
    mut pending: ResMut<PendingModActions>,
    mut mod_ui: ResMut<ModSettingsUI>,
    keyboard: Res<ButtonInput<KeyCode>>,
) {
    if keyboard.just_pressed(KeyCode::KeyM) {
        mod_ui.open = !mod_ui.open;
        if !mod_ui.open {
            mod_ui.selected_mod = None;
        } else {
            pending.push(ModAction::Discover);
            mod_ui.dirty = true;
        }
    }
}

pub fn mod_toggle_button_system(
    interactions: Query<(&Interaction, &ModToggleButton), Changed<Interaction>>,
    mut pending: ResMut<PendingModActions>,
    mut mod_ui: ResMut<ModSettingsUI>,
) {
    for (interaction, button) in &interactions {
        if *interaction == Interaction::Pressed && mod_ui.open {
            pending.push(ModAction::ToggleMod(button.mod_name.clone()));
            mod_ui.dirty = true;
        }
    }
}

pub fn mod_settings_button_system(
    interactions: Query<(&Interaction, &ModSettingsButton), Changed<Interaction>>,
    mut mod_ui: ResMut<ModSettingsUI>,
) {
    for (interaction, button) in &interactions {
        if *interaction == Interaction::Pressed {
            mod_ui.selected_mod = Some(button.mod_name.clone());
            mod_ui.dirty = true;
        }
    }
}

pub fn back_to_mod_list_system(
    interactions: Query<(&Interaction, &BackToModListButton), Changed<Interaction>>,
    mut mod_ui: ResMut<ModSettingsUI>,
) {
    for (interaction, _) in &interactions {
        if *interaction == Interaction::Pressed {
            mod_ui.selected_mod = None;
            mod_ui.dirty = true;
        }
    }
}

pub fn close_mod_menu_system(
    mut commands: Commands,
    interactions: Query<(&Interaction, &CloseModMenuButton), Changed<Interaction>>,
    overlays: Query<Entity, With<ModMenuOverlay>>,
    mut mod_ui: ResMut<ModSettingsUI>,
) {
    for (interaction, _) in &interactions {
        if *interaction == Interaction::Pressed {
            mod_ui.open = false;
            mod_ui.selected_mod = None;
            for entity in &overlays {
                commands.entity(entity).despawn();
            }
        }
    }
}

pub fn close_mod_settings_system(
    mut commands: Commands,
    interactions: Query<(&Interaction, &CloseModSettingsButton), Changed<Interaction>>,
    overlays: Query<Entity, With<ModSettingsOverlay>>,
    mut mod_ui: ResMut<ModSettingsUI>,
) {
    for (interaction, _) in &interactions {
        if *interaction == Interaction::Pressed {
            mod_ui.selected_mod = None;
            mod_ui.open = false;
            for entity in &overlays {
                commands.entity(entity).despawn();
            }
        }
    }
}

pub fn mod_setting_slider_system(
    interactions: Query<
        (
            &Interaction,
            &ModSettingSlider,
            &ComputedNode,
            &UiGlobalTransform,
        ),
        Changed<Interaction>,
    >,
    windows: Query<&Window>,
    mut mod_manager: ResMut<ModManager>,
    mut mod_ui: ResMut<ModSettingsUI>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };

    for (interaction, slider, computed, transform) in &interactions {
        if *interaction == Interaction::Pressed {
            let size = computed.size().x.max(1.0);
            let center_x = transform.translation.x;
            let left_x = center_x - size * 0.5;
            let t = ((cursor_pos.x - left_x) / size).clamp(0.0, 1.0) as f64;
            let raw = slider.min + t * (slider.max - slider.min);
            let stepped = ((raw / slider.step).round() * slider.step).clamp(slider.min, slider.max);

            if let Some(number) = serde_json::Number::from_f64(stepped) {
                if mod_manager
                    .set_mod_setting(
                        &slider.mod_name,
                        slider.key.clone(),
                        serde_json::Value::Number(number),
                    )
                    .is_ok()
                {
                    mod_ui.dirty = true;
                }
            }
        }
    }
}
