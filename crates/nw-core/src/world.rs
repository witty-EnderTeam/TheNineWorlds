use crate::player::{
    AvatarBone, AvatarPart, FireLight, PlayerCamera, PlayerPhysics,
};
use bevy::prelude::*;
use bevy::pbr::{DistanceFog, FogFalloff};
use nw_midgardr::WorldEntity;
use serde::{Deserialize, Serialize};

/// Resource that signals the scene needs to be rebuilt for a new world.
#[derive(Resource, Default)]
pub struct WorldNeedsReload {
    pub pending: Option<NineWorld>,
}

/// The Nine Worlds available for travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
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

    /// Whether this world can be chosen as a travel destination right now.
    pub fn is_selectable(self) -> bool {
        matches!(
            self,
            NineWorld::Midgard | NineWorld::Asgard | NineWorld::Alfheim
        )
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
    pub current_world: NineWorld,
    pub travel_request: Option<NineWorld>,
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
}

/// Resets world state to default (Midgard).
pub fn despawn_and_reload_system(_commands: Commands, mut world_state: ResMut<WorldState>) {
    world_state.current_world = NineWorld::default();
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

    if target_world == world_state.current_world {
        return;
    }

    let Ok(current_pos) = physics.0.player_position() else {
        return;
    };

    let spawn_pos = Vec3::from_array(current_pos.to_array());
    let target_pos = Vec3::new(spawn_pos.x, spawn_pos.y, spawn_pos.z);

    if let Err(error) = physics.0.teleport(target_pos) {
        warn!("Failed to teleport player during world travel: {error}");
    }

    world_state.current_world = target_world;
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

/// Spawns the world scene (lighting, fog, terrain, structures) based on current world.
pub fn spawn_world_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world_state: Res<WorldState>,
    asset_server: Res<AssetServer>,
) {
    match world_state.current_world {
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

/// Spawns the Midgard-specific player scene (camera, fog, avatar parts).
fn spawn_midgard_player_scene(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 3.6, 12.8).looking_at(Vec3::new(0.0, 1.2, 8.0), Vec3::Y),
        DistanceFog {
            color: Color::srgba(0.18, 0.25, 0.32, 1.0),
            directional_light_color: Color::srgba(0.98, 0.88, 0.68, 0.5),
            directional_light_exponent: 12.0,
            falloff: FogFalloff::Linear {
                start: 18.0,
                end: 90.0,
            },
        },
        PlayerCamera,
        WorldEntity,
    ));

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

// World state, travel, interactions, rune panel, scene spawning.