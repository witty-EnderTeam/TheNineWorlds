#![allow(clippy::collapsible_if)]

use crate::player::{AvatarBone, AvatarPart, FireLight};
use bevy::prelude::*;
use nw_midgardr::WorldEntity;
use serde::{Deserialize, Serialize};

/// Flickers the fire light component on entities tagged with FireLight.
pub fn flicker_fire_light(mut query: Query<(&mut FireLight, &Transform)>) {
    use std::time::Instant;
    let now = Instant::now();
    if now.elapsed().as_millis() % 200 < 100 {
        if let Some((mut light, _transform)) = query.iter_mut().next() {
            light.base_illuminance += rand::random::<f32>() * 0.5 - 0.25;
        }
    }
}

/// The active playable world.
///
/// The other eight worlds are intentionally absent until their scenes are
/// rebuilt; see `TODO.md`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub enum NineWorld {
    #[default]
    Midgard,
}

impl NineWorld {
    pub const ALL: [Self; 1] = [Self::Midgard];

    /// Spawn position is the center of the player's capsule.
    pub const fn spawn_position(self) -> [f32; 3] {
        match self {
            Self::Midgard => [0.0, 0.9, 8.0],
        }
    }

    pub const fn is_selectable(self) -> bool {
        true
    }

    /// The named figure used as a temporary sculpted landmark in this realm.
    pub const fn figure_lore(self) -> MythicFigureLore {
        match self {
            Self::Midgard => MythicFigureLore {
                name: "The Skald",
                prompt: "Press E to hear the skald's account.",
                symbol: "ᚱ",
                stanza: "A carved witness keeps no single version of a deed.",
                description: "The skald's figure stands for memory carried between households. Verses can preserve a name, praise a patron, or leave out an inconvenient truth.",
                follow_up: "Ask how the tale changed from winter hall to stone cairn.",
                reflection: "Every retelling trims some thorns and sharpens others—listen to who stood to gain from the meter.",
            },
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            NineWorld::Midgard => "Miðgarðr",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            NineWorld::Midgard => "The world of men — glade of runestones and ancient henges.",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MythicFigureLore {
    pub name: &'static str,
    pub prompt: &'static str,
    pub symbol: &'static str,
    pub stanza: &'static str,
    pub description: &'static str,
    pub follow_up: &'static str,
    pub reflection: &'static str,
}

impl MythicFigureLore {
    /// Returns a quote/stanza line for a given interaction step so players can cycle thoughts.
    pub const fn quote_for_step(self, step: usize) -> &'static str {
        match step % 3 {
            0 => self.stanza,
            1 => self.follow_up,
            _ => self.reflection,
        }
    }

    /// Builds a `RuneDialogue` for a specific interaction step.
    pub const fn dialogue_for_step(self, kind: InteractableKind, step: usize) -> RuneDialogue {
        RuneDialogue {
            rune_symbol: self.symbol,
            title: self.name,
            poem_stanza: self.quote_for_step(step),
            description: self.description,
            kind,
        }
    }
}

/// A player's location: a world name and a 3D position in that world.
///
/// The world serializes as its enum string and the position as `[x, y, z]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlayerPosition {
    pub world: NineWorld,
    pub position: [f32; 3],
}

impl Default for PlayerPosition {
    fn default() -> Self {
        Self {
            world: NineWorld::default(),
            position: NineWorld::default().spawn_position(),
        }
    }
}

impl PlayerPosition {
    pub fn as_vec3(self) -> Vec3 {
        Vec3::from_array(self.position)
    }
}

/// A single rune that can be bound to an effect in the Rune Panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneId {
    /// The Door Rune — opens the Traveler's Gate (world-select) menu.
    Dagaz,
}

impl RuneId {
    /// Every rune currently bound, in clockwise order around the wheel.
    pub fn all() -> &'static [RuneId] {
        &[RuneId::Dagaz]
    }

    /// The glyph shown on the wheel.
    pub fn glyph(self) -> &'static str {
        match self {
            RuneId::Dagaz => "ᛞ",
        }
    }

    /// The name shown under the center rune.
    pub fn name(self) -> &'static str {
        match self {
            RuneId::Dagaz => "Dagaz — The Door Rune",
        }
    }

    /// A short description shown while a rune is centered.
    pub fn description(self) -> &'static str {
        match self {
            RuneId::Dagaz => "The rune of doors and passage. Commune to open the Traveler's Gate.",
        }
    }
}

/// Tracks where the player is in the active world.
#[derive(Resource, Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorldState {
    pub player_position: PlayerPosition,
    #[serde(skip)]
    pub location_revision: u64,
}

impl WorldState {
    pub fn remember_position(&mut self, position: Vec3) {
        if !valid_player_position(position) {
            return;
        }
        self.player_position.position = position.to_array();
    }

    pub fn set_location(&mut self, world: NineWorld, position: [f32; 3]) {
        let position = Vec3::from_array(position);
        let position = if valid_player_position(position) {
            position.to_array()
        } else {
            world.spawn_position()
        };
        self.player_position = PlayerPosition { world, position };
        self.location_revision = self.location_revision.wrapping_add(1);
    }
}

fn valid_player_position(position: Vec3) -> bool {
    // The scaled terrain spans roughly +-293 m in x/z and -37..84 m in y, so capsule centers
    // can legitimately sit below y = 0 and far outside the original +-48 m bounds.
    position.is_finite()
        && position.y >= -100.0
        && position.y <= 1_000.0
        && position.x.abs() <= 300.0
        && position.z.abs() <= 300.0
}

/// State of the in-world Rune Panel (the rotating rune wheel opened with F).
#[derive(Resource, Debug, Clone, Default)]
pub struct RunePanel {
    pub open: bool,
    pub centered_index: i32,
}

/// Interaction kinds in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractableKind {
    RunestoneDagaz,
    AltarOfTheAesir,
    SacredTree,
    MythicFigure,
}

#[derive(Component, Debug, Clone)]
pub struct Interactable {
    pub kind: InteractableKind,
    pub title: &'static str,
    pub prompt: &'static str,
    pub range: f32,
}

#[derive(Debug, Clone)]
pub struct RuneDialogue {
    pub rune_symbol: &'static str,
    pub title: &'static str,
    pub poem_stanza: &'static str,
    pub description: &'static str,
    pub kind: InteractableKind,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveInteraction {
    pub nearby: Option<(Entity, InteractableKind, &'static str, &'static str)>,
    pub active_dialogue: Option<RuneDialogue>,
    pub dialogue_step: usize,
}

impl ActiveInteraction {
    /// Opens or advances dialogue for a mythic figure, cycling through its quote lines.
    pub fn interact_with_figure(&mut self, lore: MythicFigureLore) {
        let same_figure = self
            .active_dialogue
            .as_ref()
            .is_some_and(|dialogue| dialogue.title == lore.name);

        if same_figure {
            self.dialogue_step = self.dialogue_step.wrapping_add(1);
        } else {
            self.dialogue_step = 0;
        }

        self.active_dialogue =
            Some(lore.dialogue_for_step(InteractableKind::MythicFigure, self.dialogue_step));
    }

    pub fn close_dialogue(&mut self) {
        self.active_dialogue = None;
        self.dialogue_step = 0;
    }
}

/// Spawns the world scene (lighting, fog, terrain, structures) for Midgard.
pub fn spawn_world_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    _world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
) {
    commands.insert_resource(bevy::light::GlobalAmbientLight {
        color: Color::srgb(0.32, 0.42, 0.55),
        brightness: 260.0,
        ..default()
    });
    commands.insert_resource(ClearColor(Color::srgb(0.12, 0.16, 0.24)));

    nw_midgardr::spawn_scene(&mut commands, &mut meshes, &mut materials, &asset_server);
    nw_midgardr::spawn_trees(&mut commands, &mut meshes, &mut materials, |_, _| Some(0.0));
    spawn_midgard_player_scene(&mut commands, &mut meshes, &mut materials);
}

/// Spawns the Midgard-specific avatar parts (camera is handled elsewhere).
fn spawn_midgard_player_scene(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
) {
    let tunic_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.28, 0.38),
        perceptual_roughness: 0.8,
        ..default()
    });
    let skin_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.70, 0.56),
        perceptual_roughness: 0.6,
        ..default()
    });
    let cowl_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.20, 0.25),
        perceptual_roughness: 0.9,
        ..default()
    });
    let trousers_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.16, 0.20),
        perceptual_roughness: 0.85,
        ..default()
    });
    let amulet_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.66, 0.28),
        metallic: 0.8,
        perceptual_roughness: 0.3,
        ..default()
    });

    macro_rules! spawn_part {
        ($mesh:expr, $mat:expr, $offset:expr, $bone:expr) => {
            commands.spawn((
                Mesh3d(meshes.add($mesh)),
                MeshMaterial3d($mat),
                Transform::default(),
                AvatarPart {
                    offset: $offset,
                    bone: $bone,
                },
                WorldEntity,
            ));
        };
    }

    spawn_part!(
        Cylinder::new(0.32, 0.75),
        tunic_mat.clone(),
        Vec3::new(0.0, 0.05, 0.0),
        AvatarBone::Torso
    );
    spawn_part!(
        Sphere::new(0.22),
        skin_mat,
        Vec3::new(0.0, 0.70, 0.0),
        AvatarBone::Head
    );
    spawn_part!(
        Sphere::new(0.25),
        cowl_mat,
        Vec3::new(0.0, 0.74, -0.04),
        AvatarBone::Cowl
    );
    spawn_part!(
        Cylinder::new(0.12, 0.05),
        amulet_mat,
        Vec3::new(0.0, 0.35, 0.32),
        AvatarBone::Torso
    );
    spawn_part!(
        Cylinder::new(0.10, 0.65),
        tunic_mat.clone(),
        Vec3::new(-0.42, 0.08, 0.0),
        AvatarBone::LeftArm
    );
    spawn_part!(
        Cylinder::new(0.10, 0.65),
        tunic_mat,
        Vec3::new(0.42, 0.08, 0.0),
        AvatarBone::RightArm
    );
    spawn_part!(
        Cylinder::new(0.13, 0.68),
        trousers_mat.clone(),
        Vec3::new(-0.16, -0.58, 0.0),
        AvatarBone::LeftLeg
    );
    spawn_part!(
        Cylinder::new(0.13, 0.68),
        trousers_mat,
        Vec3::new(0.16, -0.58, 0.0),
        AvatarBone::RightLeg
    );
}

#[cfg(test)]
mod tests {
    use super::{InteractableKind, NineWorld, PlayerPosition, WorldState};
    use bevy::prelude::Vec3;

    #[test]
    fn player_position_serializes_as_world_and_xyz() {
        let position = PlayerPosition {
            world: NineWorld::Midgard,
            position: [1.0, 0.9, -2.0],
        };
        let value = serde_json::to_value(position).expect("serialize player position");

        assert_eq!(value["world"], "Midgard");
        let coordinates = value["position"].as_array().expect("position array");
        assert_eq!(coordinates[0], 1.0);
        assert!((coordinates[1].as_f64().expect("y coordinate") - 0.9).abs() < 1e-6);
        assert_eq!(coordinates[2], -2.0);
    }

    #[test]
    fn midgard_spawn_position_is_valid() {
        for world in NineWorld::ALL {
            let position = world.spawn_position();
            assert!(position[1] >= 0.9);
            assert!(position.iter().all(|coordinate| coordinate.is_finite()));
        }
    }

    #[test]
    fn remembering_a_position_updates_the_player_position() {
        let mut state = WorldState::default();
        state.remember_position(Vec3::new(2.0, 1.1, 4.0));

        assert_eq!(state.player_position.world, NineWorld::Midgard);
        assert_eq!(state.player_position.position, [2.0, 1.1, 4.0]);
    }

    #[test]
    fn figure_lore_cycles_quotes_across_steps() {
        let lore = NineWorld::Midgard.figure_lore();
        let d0 = lore.dialogue_for_step(InteractableKind::MythicFigure, 0);
        let d1 = lore.dialogue_for_step(InteractableKind::MythicFigure, 1);
        let d2 = lore.dialogue_for_step(InteractableKind::MythicFigure, 2);
        let d3 = lore.dialogue_for_step(InteractableKind::MythicFigure, 3);

        assert_eq!(d0.poem_stanza, lore.stanza);
        assert_eq!(d1.poem_stanza, lore.follow_up);
        assert_eq!(d2.poem_stanza, lore.reflection);
        assert_eq!(d3.poem_stanza, lore.stanza);
    }
}
