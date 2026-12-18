#![allow(clippy::collapsible_if)]

use crate::player::{AvatarBone, AvatarPart, FireLight, PlayerPhysics};
use bevy::prelude::*;
use nw_midgardr::WorldEntity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Applies a queued world change after the physics teleport succeeds.
pub fn despawn_and_reload_system(
    mut world_state: ResMut<WorldState>,
    mut world_needs_reload: ResMut<WorldNeedsReload>,
) {
    if let Some(world) = world_needs_reload.pending.take() {
        world_state.switch_world(world);
    }
}

/// Handles world travel requests: teleports player and triggers scene reload.
pub fn handle_world_travel(
    mut world_state: ResMut<WorldState>,
    mut world_needs_reload: ResMut<WorldNeedsReload>,
    mut physics: ResMut<PlayerPhysics>,
) {
    let Some(target_world) = world_state.travel_request.take() else {
        return;
    };

    if target_world == world_state.player_position.world {
        return;
    }

    let current_pos = match physics.0.player_position() {
        Ok(position) => position,
        Err(error) => {
            error!("Could not read player position before world travel: {error}");
            return;
        }
    };

    let target_pos = Vec3::from_array(world_state.position_for_world(target_world));

    if let Err(error) = physics.0.teleport(target_pos) {
        error!("Failed to teleport player during world travel: {error}");
        return;
    }

    world_state.remember_position(current_pos);
    world_needs_reload.pending = Some(target_world);
}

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

/// Resource that signals the scene needs to be rebuilt for a new world.
#[derive(Resource, Default)]
pub struct WorldNeedsReload {
    pub pending: Option<NineWorld>,
}

/// The Nine Worlds available for travel.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub enum NineWorld {
    #[default]
    Midgard,
    Asgard,
    Vanaheim,
    Alfheim,
    Jotunheim,
    Nidavellir,
    Muspellheim,
    Niflheim,
    Helheim,
}

impl NineWorld {
    pub const ALL: [Self; 9] = [
        Self::Midgard,
        Self::Asgard,
        Self::Vanaheim,
        Self::Alfheim,
        Self::Jotunheim,
        Self::Nidavellir,
        Self::Muspellheim,
        Self::Niflheim,
        Self::Helheim,
    ];

    /// Spawn position is the center of the player's capsule.
    pub const fn spawn_position(self) -> [f32; 3] {
        match self {
            Self::Midgard => [0.0, 0.9, 8.0],
            Self::Asgard => [0.0, 0.9, 6.0],
            Self::Vanaheim => [3.0, 0.9, 8.0],
            Self::Alfheim => [-3.0, 0.9, 8.0],
            Self::Jotunheim => [6.0, 0.9, 8.0],
            Self::Nidavellir => [-6.0, 0.9, 8.0],
            Self::Muspellheim => [0.0, 0.9, 11.0],
            Self::Niflheim => [4.0, 0.9, 11.0],
            Self::Helheim => [-4.0, 0.9, 11.0],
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
            Self::Asgard => MythicFigureLore {
                name: "Óðinn",
                prompt: "Press E to consider the Allfather's bargain.",
                symbol: "ᚨ",
                stanza: "Wisdom is sought, but never without a price.",
                description: "Óðinn is associated with sacrifice in pursuit of wisdom. The poems remember a god who seeks knowledge while knowing that foresight cannot simply cancel fate.",
                follow_up: "Ask what foresight leaves unsettled even after the price is paid.",
                reflection: "Seeing the road ahead does not unmake the crossroads—knowing the cost only makes the step deliberate.",
            },
            Self::Vanaheim => MythicFigureLore {
                name: "Freyja",
                prompt: "Press E to consider the Vanir seeress.",
                symbol: "ᚠ",
                stanza: "Desire, wealth, grief, and seiðr meet in Freyja's stories.",
                description: "Freyja is associated with the Vanir and with seiðr. The surviving accounts give her agency across love, magic, and the battle-dead rather than one narrow role.",
                follow_up: "Ask how grief and sovereignty share the same hall.",
                reflection: "A necklace traded or tears shed—what endures is the claim she keeps over her own choices.",
            },
            Self::Alfheim => MythicFigureLore {
                name: "Freyr",
                prompt: "Press E to consider the lord of the harvest.",
                symbol: "ᛃ",
                stanza: "A gift freely given may still carry a future cost.",
                description: "Freyr is associated with fertility and prosperity. In Skírnismál he gives up his sword so Skírnir can seek Gerðr, a choice with consequences at Ragnarök.",
                follow_up: "Ask what happens when the blade is traded away for peace.",
                reflection: "Peace bought with an unguarded hand asks trust of the seasons when the edge is needed most.",
            },
            Self::Jotunheim => MythicFigureLore {
                name: "Skaði",
                prompt: "Press E to consider the mountain huntress.",
                symbol: "ᛇ",
                stanza: "The sea and the mountains do not ask the same of their people.",
                description: "Skaði comes to the gods seeking compensation for her father. Her marriage to Njörðr preserves the difference between their homes instead of erasing it.",
                follow_up: "Ask why two true homes do not need to become one.",
                reflection: "Snow-peaks and tide-line each have their own measure; meeting halfway honors both without flattening either.",
            },
            Self::Nidavellir => MythicFigureLore {
                name: "The Dwarven Smith",
                prompt: "Press E to consider the price of a crafted wonder.",
                symbol: "ᛞ",
                stanza: "A marvel remembers the hands, bargains, and injuries behind it.",
                description: "Dwarven smiths make treasures for gods and heroes in the poems. This unnamed figure represents a craft tradition; it is not a claim that one source describes a single ruler of all dwarves.",
                follow_up: "Ask what stays inside the iron after the bellows cool.",
                reflection: "Good work keeps its temper under heat—every seam and bevel is a receipt from the forge.",
            },
            Self::Muspellheim => MythicFigureLore {
                name: "Surtr",
                prompt: "Press E to face the fire at the world's edge.",
                symbol: "ᛋ",
                stanza: "At the end, fire is more than a weapon.",
                description: "Surtr comes from the south with fire at Ragnarök. The poems place him in the world's destruction and renewal, not in a routine war between good and evil.",
                follow_up: "Ask what remains when old ash clears at the threshold.",
                reflection: "Flame clears what has run its course, leaving bare ground where a newer cycle can take root.",
            },
            Self::Niflheim => MythicFigureLore {
                name: "The Norn",
                prompt: "Press E to consider what is owed and what may come.",
                symbol: "ᚾ",
                stanza: "What has become cannot be unwoven from what follows.",
                description: "The Norns are associated with the shaping of fate at the well beneath Yggdrasil. This figure is an artistic emblem, not a claim that one named Norn rules Niflheim.",
                follow_up: "Ask how present deeds answer what came before.",
                reflection: "Each thread is laid over what is already spun; how you answer today shapes the next turn of the loom.",
            },
            Self::Helheim => MythicFigureLore {
                name: "Hel",
                prompt: "Press E to consider the keeper of the dead.",
                symbol: "ᚺ",
                stanza: "The road of the dead is not one road for every story.",
                description: "Hel is Loki's daughter and the ruler associated with her realm. The old sources give varied accounts of the dead; they do not make her domain a simple fiery punishment.",
                follow_up: "Ask what quietness holds once clamor is left behind.",
                reflection: "Not every ending is a battle-hall or a pyre—some thresholds simply ask you to set the burden down.",
            },
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            NineWorld::Midgard => "Miðgarðr",
            NineWorld::Asgard => "Ásgarðr",
            NineWorld::Vanaheim => "Vanaheimr",
            NineWorld::Alfheim => "Álfheimr",
            NineWorld::Jotunheim => "Jötunheimr",
            NineWorld::Nidavellir => "Niðavellir",
            NineWorld::Muspellheim => "Muspellheimr",
            NineWorld::Niflheim => "Niflheimr",
            NineWorld::Helheim => "Helheimr",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            NineWorld::Midgard => "The world of men — glade of runestones and ancient henges.",
            NineWorld::Asgard => "The realm of the Æsir — golden halls beneath an eternal sky.",
            NineWorld::Vanaheim => "The world of the Vanir — wild forests and healing waters.",
            NineWorld::Alfheim => "The realm of light — crystalline groves and radiant beasts.",
            NineWorld::Jotunheim => "Land of the giants — jagged peaks and storm-wracked wastes.",
            NineWorld::Nidavellir => "Dwarven forges — deep halls beneath iron mountains.",
            NineWorld::Muspellheim => "Land of fire — rivers of molten stone and burning skies.",
            NineWorld::Niflheim => "World of fog — frozen mists and the dark well of roots.",
            NineWorld::Helheim => "The underworld — mist-shrouded plains and quiet graves.",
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

/// Tracks which world the player is currently in and any pending travel request.
#[derive(Resource, Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorldState {
    pub player_position: PlayerPosition,
    pub travel_request: Option<NineWorld>,
    #[serde(default)]
    pub remembered_positions: BTreeMap<NineWorld, [f32; 3]>,
    #[serde(skip)]
    pub location_revision: u64,
}

impl WorldState {
    pub fn position_for_world(&self, world: NineWorld) -> [f32; 3] {
        self.remembered_positions
            .get(&world)
            .copied()
            .unwrap_or_else(|| world.spawn_position())
    }

    pub fn remember_position(&mut self, position: Vec3) {
        if !valid_player_position(position) {
            return;
        }
        let serialized = position.to_array();
        self.player_position.position = serialized;
        self.remembered_positions
            .insert(self.player_position.world, serialized);
    }

    pub fn set_location(&mut self, world: NineWorld, position: [f32; 3]) {
        let position = Vec3::from_array(position);
        let position = if valid_player_position(position) {
            position.to_array()
        } else {
            world.spawn_position()
        };
        self.player_position = PlayerPosition { world, position };
        self.remembered_positions.insert(world, position);
        self.location_revision = self.location_revision.wrapping_add(1);
    }

    pub fn switch_world(&mut self, world: NineWorld) {
        if world == self.player_position.world {
            return;
        }
        self.remembered_positions
            .insert(self.player_position.world, self.player_position.position);
        let position = self
            .remembered_positions
            .get(&world)
            .copied()
            .unwrap_or_else(|| world.spawn_position());
        self.player_position = PlayerPosition { world, position };
        self.remembered_positions.insert(world, position);
        self.location_revision = self.location_revision.wrapping_add(1);
    }
}

fn valid_player_position(position: Vec3) -> bool {
    position.is_finite()
        && position.y >= 0.9
        && position.y <= 1_000.0
        && position.x.abs() <= 48.0
        && position.z.abs() <= 48.0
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
    YggdrasilPillar,
    MythicFigure,
    Boat { destination: NineWorld },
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

/// Spawns the world scene (lighting, fog, terrain, structures) based on current world.
pub fn spawn_world_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
) {
    match world_state.player_position.world {
        NineWorld::Midgard => {
            commands.insert_resource(bevy::light::GlobalAmbientLight {
                color: Color::srgb(0.32, 0.42, 0.55),
                brightness: 260.0,
                ..default()
            });
            commands.insert_resource(ClearColor(Color::srgb(0.12, 0.16, 0.24)));
        }
        NineWorld::Asgard => {
            commands.insert_resource(bevy::light::GlobalAmbientLight {
                color: Color::srgb(0.95, 0.88, 0.72),
                brightness: 420.0,
                ..default()
            });
            commands.insert_resource(ClearColor(Color::srgb(0.65, 0.58, 0.48)));
        }
        _ => {}
    }

    nw_midgardr::spawn_scene(&mut commands, &mut meshes, &mut materials, &asset_server);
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
            world: NineWorld::Asgard,
            position: [1.0, 0.9, -2.0],
        };
        let value = serde_json::to_value(position).expect("serialize player position");

        assert_eq!(value["world"], "Asgard");
        let coordinates = value["position"].as_array().expect("position array");
        assert_eq!(coordinates[0], 1.0);
        assert!((coordinates[1].as_f64().expect("y coordinate") - 0.9).abs() < 1e-6);
        assert_eq!(coordinates[2], -2.0);
    }

    #[test]
    fn all_worlds_have_distinct_valid_spawn_positions() {
        let mut positions = std::collections::HashSet::new();
        for world in NineWorld::ALL {
            let position = world.spawn_position();
            assert!(position[1] >= 0.9);
            assert!(position.iter().all(|coordinate| coordinate.is_finite()));
            positions.insert(position.map(f32::to_bits));
        }

        assert_eq!(positions.len(), NineWorld::ALL.len());
    }

    #[test]
    fn switching_worlds_uses_spawnpoints_and_remembers_visits() {
        let mut state = WorldState::default();
        state.remember_position(Vec3::new(2.0, 1.1, 4.0));

        state.switch_world(NineWorld::Asgard);
        assert_eq!(state.player_position.world, NineWorld::Asgard);
        assert_eq!(
            state.player_position.position,
            NineWorld::Asgard.spawn_position()
        );

        state.remember_position(Vec3::new(5.0, 1.2, 6.0));
        state.switch_world(NineWorld::Midgard);
        assert_eq!(state.player_position.position, [2.0, 1.1, 4.0]);

        state.switch_world(NineWorld::Asgard);
        assert_eq!(state.player_position.position, [5.0, 1.2, 6.0]);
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
