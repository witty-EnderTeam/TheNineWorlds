use bevy::prelude::*;

/// Global developer-mode switch, toggled with F5.
///
/// Gameplay input checks this resource so the cursor can be used for developer
/// panels without moving the camera.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DevMode {
    pub enabled: bool,
}

impl DevMode {
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
    }
}
