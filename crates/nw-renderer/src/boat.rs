use bevy::{prelude::*, time::Time};

use nw_core::{Interactable, InteractableKind, NineWorld, PlayerCamera, WorldState};
use nw_midgardr::WorldEntity;
use std::f32::consts::PI;

#[derive(Component)]
pub struct Boat {
    pub current_world: NineWorld,
    pub destination: NineWorld,
    pub dock_position: Vec3,
    pub destination_dock: Vec3,
}

#[derive(Component)]
pub struct BoatSeat {
    pub offset: Vec3,
}

#[derive(Resource, Default)]
pub struct BoatRoutes {
    routes: std::collections::HashMap<NineWorld, Vec<BoatRoute>>,
}

#[derive(Debug, Clone, Copy)]
pub struct BoatRoute {
    pub from: NineWorld,
    pub to: NineWorld,
    pub from_dock: Vec3,
    pub to_dock: Vec3,
}

impl BoatRoutes {
    pub fn new() -> Self {
        let mut routes: std::collections::HashMap<NineWorld, Vec<BoatRoute>> =
            std::collections::HashMap::new();

        // Midgard dock positions
        let midgard_niflheim = BoatRoute {
            from: NineWorld::Midgard,
            to: NineWorld::Niflheim,
            from_dock: Vec3::new(0.0, 0.9, 25.0),
            to_dock: Vec3::new(0.0, 0.9, -25.0),
        };
        let midgard_jotunheim = BoatRoute {
            from: NineWorld::Midgard,
            to: NineWorld::Jotunheim,
            from_dock: Vec3::new(25.0, 0.9, 0.0),
            to_dock: Vec3::new(-25.0, 0.9, 0.0),
        };
        let midgard_helheim = BoatRoute {
            from: NineWorld::Midgard,
            to: NineWorld::Helheim,
            from_dock: Vec3::new(0.0, 0.9, -25.0),
            to_dock: Vec3::new(0.0, 0.9, 25.0),
        };

        // Niflheim dock
        let niflheim_midgard = BoatRoute {
            from: NineWorld::Niflheim,
            to: NineWorld::Midgard,
            from_dock: Vec3::new(0.0, 0.9, -25.0),
            to_dock: Vec3::new(0.0, 0.9, 25.0),
        };
        let niflheim_helheim = BoatRoute {
            from: NineWorld::Niflheim,
            to: NineWorld::Helheim,
            from_dock: Vec3::new(25.0, 0.9, 0.0),
            to_dock: Vec3::new(-25.0, 0.9, 0.0),
        };

        // Jotunheim dock
        let jotunheim_midgard = BoatRoute {
            from: NineWorld::Jotunheim,
            to: NineWorld::Midgard,
            from_dock: Vec3::new(-25.0, 0.9, 0.0),
            to_dock: Vec3::new(25.0, 0.9, 0.0),
        };

        // Helheim dock
        let helheim_midgard = BoatRoute {
            from: NineWorld::Helheim,
            to: NineWorld::Midgard,
            from_dock: Vec3::new(0.0, 0.9, 25.0),
            to_dock: Vec3::new(0.0, 0.9, -25.0),
        };
        let helheim_niflheim = BoatRoute {
            from: NineWorld::Helheim,
            to: NineWorld::Niflheim,
            from_dock: Vec3::new(-25.0, 0.9, 0.0),
            to_dock: Vec3::new(25.0, 0.9, 0.0),
        };

        routes.entry(NineWorld::Midgard).or_default().extend([
            midgard_niflheim,
            midgard_jotunheim,
            midgard_helheim,
        ]);
        routes
            .entry(NineWorld::Niflheim)
            .or_default()
            .extend([niflheim_midgard, niflheim_helheim]);
        routes
            .entry(NineWorld::Jotunheim)
            .or_default()
            .extend([jotunheim_midgard]);
        routes
            .entry(NineWorld::Helheim)
            .or_default()
            .extend([helheim_midgard, helheim_niflheim]);

        Self { routes }
    }

    pub fn get_routes_from(&self, world: NineWorld) -> &[BoatRoute] {
        self.routes.get(&world).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn find_route(&self, from: NineWorld, to: NineWorld) -> Option<BoatRoute> {
        self.routes.get(&from)?.iter().find(|r| r.to == to).copied()
    }
}

#[derive(Component)]
pub struct BoatDock {
    pub world: NineWorld,
    pub destination: NineWorld,
    pub dock_position: Vec3,
}

#[derive(Resource, Default)]
pub struct CutsceneState {
    pub active: bool,
    pub timer: f32,
    pub phase: CutscenePhase,
    pub target_world: Option<NineWorld>,
    pub target_position: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CutscenePhase {
    #[default]
    FadeOut,
    Travel,
    FadeIn,
    Complete,
}

pub fn spawn_boats(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    world_state: &Res<WorldState>,
    boat_routes: &Res<BoatRoutes>,
) {
    let current_world = world_state.player_position.world;
    let routes = boat_routes.get_routes_from(current_world);

    let boat_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.35, 0.25, 0.15),
        perceptual_roughness: 0.7,
        ..default()
    });

    let sail_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.82, 0.78),
        perceptual_roughness: 0.9,
        double_sided: true,
        ..default()
    });

    for route in routes {
        spawn_boat_at_dock(
            commands,
            meshes,
            &boat_material,
            &sail_material,
            route.from,
            route.to,
            route.from_dock,
            route.to_dock,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_boat_at_dock(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    boat_material: &Handle<StandardMaterial>,
    sail_material: &Handle<StandardMaterial>,
    from: NineWorld,
    to: NineWorld,
    dock_pos: Vec3,
    destination_dock: Vec3,
) {
    // Simple boat hull - long rectangular shape
    commands
        .spawn((
            Mesh3d(meshes.add(Cuboid::new(2.0, 0.6, 5.0))),
            MeshMaterial3d(boat_material.clone()),
            Transform::from_translation(dock_pos + Vec3::new(0.0, 0.3, 0.0)).with_rotation(
                Quat::from_rotation_y(match from {
                    NineWorld::Midgard => {
                        if to == NineWorld::Niflheim {
                            PI
                        } else if to == NineWorld::Jotunheim {
                            -PI / 2.0
                        } else {
                            0.0
                        }
                    }
                    NineWorld::Niflheim => {
                        if to == NineWorld::Midgard {
                            0.0
                        } else {
                            PI / 2.0
                        }
                    }
                    NineWorld::Jotunheim => PI / 2.0,
                    NineWorld::Helheim => {
                        if to == NineWorld::Midgard {
                            PI
                        } else {
                            -PI / 2.0
                        }
                    }
                    _ => 0.0,
                }),
            ),
            Boat {
                current_world: from,
                destination: to,
                dock_position: dock_pos,
                destination_dock,
            },
            nw_midgardr::WorldEntity,
        ))
        .with_children(|parent| {
            // Mast
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.08, 4.0))),
                MeshMaterial3d(boat_material.clone()),
                Transform::from_xyz(0.0, 2.5, 0.0),
                WorldEntity,
            ));
            // Sail
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(2.5, 3.0, 0.1))),
                MeshMaterial3d(sail_material.clone()),
                Transform::from_xyz(0.0, 3.5, -0.5),
                WorldEntity,
            ));
            // Seat marker
            parent.spawn((
                BoatSeat {
                    offset: Vec3::new(0.0, 1.0, 0.0),
                },
                Transform::from_xyz(0.0, 1.0, 0.0),
                WorldEntity,
            ));
        });
}

pub fn boat_interaction_system(
    keys: Res<ButtonInput<KeyCode>>,
    mut cutscene: ResMut<CutsceneState>,
    boats: Query<(&Boat, &GlobalTransform)>,
    mut player_physics: ResMut<crate::physics_state::PlayerPhysics>,
) {
    if cutscene.active {
        return;
    }

    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }

    let player_pos = match player_physics.0.player_position() {
        Ok(pos) => Vec3::from_array(pos.to_array()),
        Err(_) => return,
    };

    for (boat, transform) in &boats {
        let boat_pos = transform.translation();
        let distance = player_pos.distance(boat_pos);

        if distance < 3.0 {
            // Start boat cutscene
            cutscene.active = true;
            cutscene.timer = 0.0;
            cutscene.phase = CutscenePhase::FadeOut;
            cutscene.target_world = Some(boat.destination);
            cutscene.target_position = boat.destination_dock;

            // Freeze player physics during cutscene
            let _ = player_physics.0.freeze();

            info!(
                "Boarding boat from {} to {}",
                boat.current_world.name(),
                boat.destination.name()
            );
            break;
        }
    }
}

pub fn cutscene_system(
    time: Res<Time>,
    mut cutscene: ResMut<CutsceneState>,
    mut world_state: ResMut<WorldState>,
    mut player_physics: ResMut<crate::physics_state::PlayerPhysics>,
    _camera_query: Query<&mut Transform, With<PlayerCamera>>,
) {
    if !cutscene.active {
        return;
    }

    cutscene.timer += time.delta_secs();

    match cutscene.phase {
        CutscenePhase::FadeOut => {
            if cutscene.timer >= 1.5 {
                cutscene.phase = CutscenePhase::Travel;
                cutscene.timer = 0.0;

                // Perform the world travel
                if let Some(target_world) = cutscene.target_world {
                    // Remember current position before travel
                    if let Ok(pos) = player_physics.0.player_position() {
                        world_state.remember_position(pos);
                    }
                    world_state.switch_world(target_world);
                    world_state.player_position.position = cutscene.target_position.into();
                }
            }
        }
        CutscenePhase::Travel => {
            // Brief pause during travel
            if cutscene.timer >= 1.0 {
                cutscene.phase = CutscenePhase::FadeIn;
                cutscene.timer = 0.0;

                // Teleport physics to new position
                let _ = player_physics.0.teleport(cutscene.target_position);
            }
        }
        CutscenePhase::FadeIn => {
            if cutscene.timer >= 1.5 {
                cutscene.phase = CutscenePhase::Complete;
                cutscene.timer = 0.0;
            }
        }
        CutscenePhase::Complete => {
            cutscene.active = false;
            cutscene.target_world = None;
            cutscene.target_position = Vec3::ZERO;
        }
    }
}

pub fn spawn_boat_docks(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    world_state: &Res<WorldState>,
    boat_routes: &Res<BoatRoutes>,
) {
    let current_world = world_state.player_position.world;
    let routes = boat_routes.get_routes_from(current_world);

    let dock_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.2, 0.12),
        perceptual_roughness: 0.8,
        ..default()
    });

    let post_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.1, 0.05),
        perceptual_roughness: 0.9,
        ..default()
    });

    for route in routes {
        let dock_pos = route.from_dock;

        // Main dock platform
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(6.0, 0.3, 4.0))),
            MeshMaterial3d(dock_material.clone()),
            Transform::from_translation(dock_pos + Vec3::new(0.0, 0.15, -2.0)),
            nw_midgardr::WorldEntity,
        ));

        // Dock posts
        for x_offset in [-2.5, 2.5] {
            for z_offset in [-1.5, -3.5] {
                commands.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.2, 1.0))),
                    MeshMaterial3d(post_material.clone()),
                    Transform::from_translation(dock_pos + Vec3::new(x_offset, 0.5, z_offset)),
                    WorldEntity,
                ));
            }
        }

        // Add interactable marker for the boat
        let prompt_text = format!("Press E to sail to {}", route.to.name());
        commands.spawn((
            Interactable {
                kind: InteractableKind::Boat {
                    destination: route.to,
                },
                title: route.to.name(),
                prompt: Box::leak(prompt_text.into_boxed_str()),
                range: 3.0,
            },
            Transform::from_translation(dock_pos + Vec3::new(0.0, 1.0, 1.0)),
            WorldEntity,
        ));
    }
}

pub fn despawn_boats(
    mut commands: Commands,
    boats: Query<Entity, With<Boat>>,
    docks: Query<Entity, With<BoatDock>>,
    interactables: Query<Entity, (With<Interactable>, Without<WorldEntity>)>,
) {
    for entity in boats.iter().chain(docks.iter()).chain(interactables.iter()) {
        commands.entity(entity).despawn();
    }
}
