use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use nw_core::{HouseRoot, HouseWoodMaterialApplied, WorldEntity};

include!(concat!(env!("OUT_DIR"), "/stable_ids.rs"));

type HouseWoodMaterial = ExtendedMaterial<StandardMaterial, HouseWoodShader>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
struct HouseWoodShader {
    #[uniform(100)]
    _unused: f32,
}

impl MaterialExtension for HouseWoodShader {
    fn fragment_shader() -> ShaderRef {
        "shaders/house_wood.wesl".into()
    }
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct SunLight;
    namespace = "tnw",
    path = "midgard::entities",
    name = "sun",
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct HouseLight;
    namespace = "tnw",
    path = "midgard::entities",
    name = "house_light",
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct TreeTrunk;
    namespace = "tnw",
    path = "midgard::entities",
    name = "tree_trunk",
}

nw_core::stable_object! {
    #[derive(Component)]
    pub struct TreeCanopy;
    namespace = "tnw",
    path = "midgard::entities",
    name = "tree_canopy",
}

pub struct MidgardrPlugin;

impl Plugin for MidgardrPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(StableObjectIdsPlugin)
            .add_plugins(MaterialPlugin::<HouseWoodMaterial>::default())
            .add_systems(Update, apply_house_wood_material);
    }
}

fn apply_house_wood_material(
    mut commands: Commands,
    house_roots: Query<&Children, With<HouseRoot>>,
    children: Query<&Children>,
    meshes: Query<Entity, (With<Mesh3d>, Without<HouseWoodMaterialApplied>)>,
    mut materials: ResMut<Assets<HouseWoodMaterial>>,
    mut wood_material: Local<Option<Handle<HouseWoodMaterial>>>,
) {
    let mut stack: Vec<Entity> = Vec::new();
    for root_children in &house_roots {
        stack.extend(root_children.to_vec());
    }

    while let Some(entity) = stack.pop() {
        if let Ok(descendants) = children.get(entity) {
            stack.extend(descendants.to_vec());
        }

        if meshes.get(entity).is_err() {
            continue;
        }

        let material = wood_material
            .get_or_insert_with(|| {
                materials.add(ExtendedMaterial {
                    base: StandardMaterial {
                        base_color: Color::WHITE,
                        perceptual_roughness: 0.82,
                        double_sided: true,
                        cull_mode: None,
                        ..default()
                    },
                    extension: HouseWoodShader::default(),
                })
            })
            .clone();

        commands
            .entity(entity)
            .insert((MeshMaterial3d(material), HouseWoodMaterialApplied))
            .remove::<MeshMaterial3d<StandardMaterial>>();
    }
}

/// XZ positions for Midgardr's trees.
pub const TREE_POSITIONS: &[(f32, f32)] = &[
    (-18.0, -14.0),
    (-22.0, -5.0),
    (-19.0, 8.0),
    (-24.0, 18.0),
    (-14.0, 22.0),
    (-6.0, 24.0),
    (8.0, 22.0),
    (18.0, 21.0),
    (23.0, 14.0),
    (25.0, -3.0),
    (22.0, -16.0),
    (15.0, -23.0),
    (3.0, -25.0),
    (-9.0, -22.0),
    (-28.0, -22.0),
    (-32.0, 2.0),
    (29.0, 26.0),
    (31.0, -19.0),
    (12.0, -30.0),
];

pub fn spawn_scene(
    commands: &mut Commands,
    _meshes: &mut Assets<Mesh>,
    _materials: &mut Assets<StandardMaterial>,
    asset_server: &AssetServer,
) {
    // A fixed, nearly overhead sun with a slight tilt. The game has no day/night cycle.
    commands.spawn((
        DirectionalLight {
            illuminance: 16_000.0,
            shadow_maps_enabled: true,
            color: Color::srgb(1.0, 0.92, 0.80),
            ..default()
        },
        Transform::from_xyz(7.0, 40.0, 9.0).looking_at(Vec3::ZERO, Vec3::Y),
        SunLight,
        WorldEntity,
    ));

    commands.spawn((
        WorldAssetRoot(
            asset_server.load(GltfAssetLabel::Scene(0).from_asset("models/WoodHouse.glb")),
        ),
        HouseRoot,
        Transform::from_xyz(10.0, 0.0, 8.0)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI))
            .with_scale(Vec3::splat(2.3)),
        WorldEntity,
    ));
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.82, 0.62),
            intensity: 3_500.0,
            range: 42.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(10.0, 5.0, 8.0),
        HouseLight,
        WorldEntity,
    ));
}

/// Spawns Midgardr's trees, placing each one on the terrain height returned for its XZ position.
pub fn spawn_trees(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    mut ground_height_at: impl FnMut(f32, f32) -> Option<f32>,
) {
    let pine_bark_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.16, 0.10),
        perceptual_roughness: 0.9,
        ..default()
    });
    let pine_needle_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.28, 0.14),
        perceptual_roughness: 0.85,
        ..default()
    });

    for (index, &(x, z)) in TREE_POSITIONS.iter().enumerate() {
        let ground_y = ground_height_at(x, z).unwrap_or(0.0);
        let trunk_height = 4.2 + (index % 3) as f32 * 0.5;
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(0.26, trunk_height))),
            MeshMaterial3d(pine_bark_material.clone()),
            Transform::from_xyz(x, ground_y + trunk_height * 0.5, z),
            TreeTrunk,
            WorldEntity,
        ));

        for (height_offset, radius, height) in [(1.2, 1.9, 2.4), (2.4, 1.5, 2.0), (3.4, 1.0, 1.6)] {
            commands.spawn((
                Mesh3d(meshes.add(Cone::new(radius, height))),
                MeshMaterial3d(pine_needle_material.clone()),
                Transform::from_xyz(x, ground_y + trunk_height * 0.65 + height_offset, z),
                TreeCanopy,
                WorldEntity,
            ));
        }
    }
}
