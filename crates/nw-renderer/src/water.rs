use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    time::Time,
};

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct WaterShader {
    #[uniform(100)]
    time: f32,
    #[uniform(101)]
    params: Vec4, // scale, speed, foam_threshold, foam_intensity
}

impl Default for WaterShader {
    fn default() -> Self {
        Self {
            time: 0.0,
            params: Vec4::new(0.8, 0.6, 0.6, 0.8),
        }
    }
}

impl MaterialExtension for WaterShader {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }
}

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterShader>;

nw_core::stable_object! {
    #[derive(Component)]
    pub struct WaterPlane;
    namespace = "tnw",
    path = "midgard::entities",
}

#[derive(Component)]
pub struct WaterMaterialApplied;

#[derive(Resource, Default)]
pub struct WaterTime {
    pub elapsed: f32,
}

pub fn update_water_time(
    time: Res<Time>,
    mut water_time: ResMut<WaterTime>,
    mut water_materials: ResMut<Assets<WaterMaterial>>,
) {
    water_time.elapsed += time.delta_secs();
    for (_, material) in water_materials.iter_mut() {
        material.extension.time = water_time.elapsed;
    }
}

pub fn apply_water_material(
    mut commands: Commands,
    water_planes: Query<Entity, (With<WaterPlane>, Without<WaterMaterialApplied>)>,
    mut materials: ResMut<Assets<WaterMaterial>>,
    mut water_material: Local<Option<Handle<WaterMaterial>>>,
) {
    let material = water_material.get_or_insert_with(|| {
        materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::srgba(0.02, 0.08, 0.18, 0.85),
                perceptual_roughness: 0.05,
                metallic: 0.0,
                double_sided: true,
                cull_mode: None,
                alpha_mode: AlphaMode::Blend,
                ..default()
            },
            extension: WaterShader::default(),
        })
    });

    for entity in &water_planes {
        commands
            .entity(entity)
            .insert((MeshMaterial3d(material.clone()), WaterMaterialApplied))
            .remove::<MeshMaterial3d<StandardMaterial>>();
    }
}

pub fn spawn_water_plane(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    position: Vec3,
    size: Vec2,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(size.x, size.y))),
        Transform::from_translation(position),
        WaterPlane,
        nw_core::WorldEntity,
    ));
}
