use avian3d::math::RVec3;
use avian3d::prelude::*;
use bevy::app::Main;
use bevy::ecs::system::SystemState;
use bevy::mesh::MeshPlugin;
use bevy::prelude::{
    App, AssetPlugin, Dir3, Entity, GlobalTransform, MinimalPlugins, Quat, Transform,
    TransformPlugin, Update, Vec3, World,
};
use bevy::time::TimeUpdateStrategy;
use std::error::Error;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const PLAYER_RADIUS: f32 = 0.35;
const PLAYER_CYLINDER_HALF_HEIGHT: f32 = 0.55;
pub const PLAYER_GROUND_HEIGHT: f32 = PLAYER_RADIUS + PLAYER_CYLINDER_HALF_HEIGHT;

/// Small downward velocity used while standing so the character controller stays attached to
/// the terrain surface, including when walking down slopes.
const GROUNDED_STICK_VELOCITY: f32 = -1.0;
const MAX_FALL_SPEED: f32 = 60.0;
const JUMP_VELOCITY: f32 = 5.0;
const MAX_GROUND_CAST_HEIGHT: f32 = 200.0;

/// How far below the player's feet to probe for a walkable surface when testing groundedness.
const GROUND_PROBE_DISTANCE: f32 = 0.15;
/// Cosine of the maximum walkable slope angle (55 degrees).
const MAX_SLOPE_COS: f32 = 0.573_576_3;

/// How far the character is lifted when a steep ledge blocks horizontal movement. Combined
/// with the capsule's rounded bottom, the character reliably climbs steps up to about 0.65
/// units (well past the 0.5-unit ledges it is tuned for) while taller obstacles still block it.
const WALK_STAIRS_STEP_UP: f32 = 0.55;
/// Minimum forward distance covered after lifting, so ledges are cleared even when sliding
/// along them at an angle or moving slowly.
const WALK_STAIRS_MIN_STEP_FORWARD: f32 = 0.1;
/// Minimum forward reach used during step-up so the capsule center ends up over the landing
/// surface instead of resting on its lip.
const WALK_STAIRS_STEP_FORWARD_TEST: f32 = 0.35;

/// Time used for engine housekeeping ticks (collider tree updates after floor changes).
const SYNC_STEP_SECONDS: f32 = 1.0 / 60.0;

/// Creates a trimesh shape from a list of vertices and triangle indices.
/// The vertices are in local space relative to the body position.
/// The triangles are [u32; 3] indices into the vertices vector, in CCW order.
pub fn create_trimesh_shape(
    vertices: &[RVec3],
    triangles: &[[u32; 3]],
) -> Result<Collider, Box<dyn Error>> {
    if vertices.is_empty() || triangles.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Trimesh requires at least one vertex and one triangle",
        )
        .into());
    }
    Ok(Collider::trimesh(vertices.to_vec(), triangles.to_vec()))
}

/// Global gravity setting modifiable by mods (stored as bits for atomic access).
static GLOBAL_GRAVITY: AtomicU32 = AtomicU32::new(9.81f32.to_bits());

/// Returns the current global gravity value.
pub fn global_gravity() -> f32 {
    f32::from_bits(GLOBAL_GRAVITY.load(Ordering::Relaxed))
}

/// Sets the global gravity value (used by mods).
pub fn set_global_gravity(gravity: f32) {
    GLOBAL_GRAVITY.store(gravity.to_bits(), Ordering::Relaxed);
}

/// Avian-backed first-person character movement, gravity, jumping, and floor collision.
///
/// An embedded Bevy `World` hosts Avian's plugins and resources so spatial queries and
/// collider acceleration structures stay up to date. The character itself is moved by
/// shape-casting its capsule against the exact floor trimesh (using `MoveAndSlide` plus explicit
/// stair stepping), rather than simulating it as a dynamic rigid body.
pub struct FirstPersonPhysics {
    world: World,
    character_entity: Entity,
    player_collider: Collider,
    floor: Option<Entity>,
    horizontal_velocity: Vec3,
    vertical_velocity: f32,
    gravity_factor: f32,
}

impl FirstPersonPhysics {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let gravity = global_gravity();

        let mut app = App::new();
        // Avian's default feature set includes mesh-based collider helpers, whose cache
        // plugin expects Bevy's asset and mesh event messages to be initialized.
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            PhysicsPlugins::new(Update),
        ));
        app.insert_resource(Gravity(Vec3::new(0.0, -gravity, 0.0)));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            SYNC_STEP_SECONDS,
        )));
        app.finish();

        // Extract the configured world from the temporary app. A `World` is `Send + Sync`,
        // while `App` contains a non-`Send` runner closure and cannot be stored in a Bevy
        // `Resource` such as `PlayerPhysics`.
        let mut world = std::mem::replace(app.world_mut(), World::new());
        drop(app);

        // Avian's capsule constructor takes the radius first, followed by the full length of the
        // cylindrical section (2 * half-height).
        let player_collider = Collider::capsule(PLAYER_RADIUS, PLAYER_CYLINDER_HALF_HEIGHT * 2.0);

        let character_entity = world
            .spawn((
                Transform::from_xyz(0.0, PLAYER_GROUND_HEIGHT, 0.0),
                GlobalTransform::default(),
                LinearVelocity::ZERO,
            ))
            .id();

        Ok(Self {
            world,
            character_entity,
            player_collider,
            floor: None,
            horizontal_velocity: Vec3::ZERO,
            vertical_velocity: 0.0,
            gravity_factor: 1.0,
        })
    }

    fn current_gravity(&self) -> f32 {
        global_gravity() * self.gravity_factor
    }

    /// Advances the embedded Bevy world once so Avian processes spawns/despawns and refreshes
    /// collider broad-phase proxies before spatial queries run.
    fn synchronize_world(&mut self) {
        self.world
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                SYNC_STEP_SECONDS,
            )));
        self.world.run_schedule(Main);
        self.world.clear_trackers();
    }

    fn apply_stored_velocity(&mut self) -> Result<(), Box<dyn Error>> {
        let velocity = Vec3::new(
            self.horizontal_velocity.x,
            self.vertical_velocity,
            self.horizontal_velocity.z,
        );
        let mut entity = self
            .world
            .get_entity_mut(self.character_entity)
            .map_err(|_| std::io::Error::other("Character entity not found"))?;
        if let Some(mut linear_velocity) = entity.get_mut::<LinearVelocity>() {
            linear_velocity.0 = velocity;
        } else {
            entity.insert(LinearVelocity(velocity));
        }
        Ok(())
    }

    fn get_character_translation(&self) -> Result<Vec3, Box<dyn Error>> {
        let transform = self
            .world
            .get::<Transform>(self.character_entity)
            .ok_or("Character entity not found")?;
        Ok(transform.translation)
    }

    fn set_character_translation(&mut self, position: Vec3) -> Result<(), Box<dyn Error>> {
        let mut entity = self
            .world
            .get_entity_mut(self.character_entity)
            .map_err(|_| std::io::Error::other("Character entity not found"))?;
        let mut transform = entity
            .get_mut::<Transform>()
            .ok_or("Character entity not found")?;
        transform.translation = position;
        Ok(())
    }

    /// Casts the player capsule in `direction`, returning the travel distance and hit normal.
    fn cast_shape_dir(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        ignore_origin_penetration: bool,
    ) -> Result<Option<(f32, Vec3)>, Box<dyn Error>> {
        let length = direction.length();
        if length <= f32::EPSILON || max_distance < 0.0 {
            return Ok(None);
        }
        let dir = Dir3::new(direction / length)
            .map_err(|_| std::io::Error::other("Invalid shape cast direction"))?;
        let config = ShapeCastConfig {
            max_distance,
            ignore_origin_penetration,
            ..ShapeCastConfig::default()
        };
        let filter = SpatialQueryFilter::default();

        let mut state = SystemState::<SpatialQuery>::new(&mut self.world);
        let spatial_query = state
            .get(&self.world)
            .map_err(|err| std::io::Error::other(format!("Spatial query unavailable: {err:?}")))?;
        Ok(spatial_query
            .cast_shape(
                &self.player_collider,
                origin,
                Quat::IDENTITY,
                dir,
                &config,
                &filter,
            )
            .map(|hit| (hit.distance, hit.normal1)))
    }

    fn cast_ray_distance(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Result<Option<f32>, Box<dyn Error>> {
        let length = direction.length();
        if length <= f32::EPSILON || max_distance <= 0.0 {
            return Ok(None);
        }
        let dir = Dir3::new(direction / length)
            .map_err(|_| std::io::Error::other("Invalid ray direction"))?;
        let filter = SpatialQueryFilter::default();

        let mut state = SystemState::<SpatialQuery>::new(&mut self.world);
        let spatial_query = state
            .get(&self.world)
            .map_err(|err| std::io::Error::other(format!("Spatial query unavailable: {err:?}")))?;
        Ok(spatial_query
            .cast_ray(origin, dir, max_distance, true, &filter)
            .map(|hit| hit.distance))
    }

    fn is_grounded_at(&mut self, position: Vec3) -> Result<bool, Box<dyn Error>> {
        let hit = self.cast_shape_dir(position, Vec3::NEG_Y, GROUND_PROBE_DISTANCE, false)?;
        Ok(hit.is_some_and(|(_, normal)| normal.normalize_or_zero().y >= MAX_SLOPE_COS))
    }

    /// Attempts to climb a blocking ledge by lifting the capsule, moving it into the ledge, and
    /// sweeping back down onto a walkable landing.
    fn try_step_up(
        &mut self,
        position: Vec3,
        horizontal_velocity: Vec3,
        delta_time: f32,
        wall_normal: Vec3,
    ) -> Result<Option<Vec3>, Box<dyn Error>> {
        if delta_time <= 0.0 {
            return Ok(None);
        }
        let wall_horizontal = Vec3::new(wall_normal.x, 0.0, wall_normal.z);
        let into_wall = (-wall_horizontal).normalize_or_zero();
        if into_wall.length_squared() < 1e-6 {
            return Ok(None);
        }

        let step_up = WALK_STAIRS_STEP_UP;
        // Refuse to lift if something is overhead.
        if let Some((distance, _)) = self.cast_shape_dir(position, Vec3::Y, step_up, true)? {
            if distance < step_up - 1e-4 {
                return Ok(None);
            }
        }

        let lifted = position + Vec3::Y * step_up;
        let horizontal_displacement =
            Vec3::new(horizontal_velocity.x, 0.0, horizontal_velocity.z) * delta_time;
        let min_forward =
            (PLAYER_RADIUS + WALK_STAIRS_MIN_STEP_FORWARD).max(WALK_STAIRS_STEP_FORWARD_TEST);
        let forward = horizontal_displacement + into_wall * min_forward;
        if forward.length_squared() < 1e-8 {
            return Ok(None);
        }

        let duration = Duration::from_secs_f32(delta_time);
        let filter = SpatialQueryFilter::default();
        let config = MoveAndSlideConfig::default();
        let moved_position = {
            let mut state = SystemState::<MoveAndSlide>::new(&mut self.world);
            let move_and_slide = state.get(&self.world).map_err(|err| {
                std::io::Error::other(format!("MoveAndSlide unavailable: {err:?}"))
            })?;
            move_and_slide
                .move_and_slide(
                    &self.player_collider,
                    lifted,
                    Quat::IDENTITY,
                    forward / delta_time,
                    duration,
                    &config,
                    &filter,
                    |_| MoveAndSlideHitResponse::Accept,
                )
                .position
        };

        let down_distance = step_up + 0.1;
        let Some((distance, normal)) =
            self.cast_shape_dir(moved_position, Vec3::NEG_Y, down_distance, false)?
        else {
            return Ok(None);
        };
        if normal.normalize_or_zero().y < MAX_SLOPE_COS {
            return Ok(None);
        }
        let landing = moved_position + Vec3::NEG_Y * distance;
        let rise = landing.y - position.y;
        if rise <= 0.02 || rise > step_up + 0.05 {
            return Ok(None);
        }
        Ok(Some(landing))
    }

    /// Whether an exact floor collider is currently installed.
    pub fn has_floor(&self) -> bool {
        self.floor.is_some()
    }

    /// Removes and destroys any existing static floor body from the physics world.
    pub fn clear_floor(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(floor_entity) = self.floor.take() {
            if let Ok(entity) = self.world.get_entity_mut(floor_entity) {
                entity.despawn();
            }
            self.synchronize_world();
        }
        Ok(())
    }

    /// Replaces any existing floor body with a static trimesh built from exact mesh geometry.
    pub fn set_floor_trimesh(
        &mut self,
        vertices: &[RVec3],
        triangles: &[[u32; 3]],
        position: Vec3,
    ) -> Result<Entity, Box<dyn Error>> {
        if !position.is_finite() {
            return Err(std::io::Error::other("Floor position must be finite").into());
        }

        let floor_shape = create_trimesh_shape(vertices, triangles)?;
        self.clear_floor()?;

        let floor_entity = self
            .world
            .spawn((
                floor_shape,
                RigidBody::Static,
                Position::new(position),
                Rotation::IDENTITY,
                Transform::from_translation(position),
            ))
            .id();

        self.floor = Some(floor_entity);
        self.synchronize_world();
        Ok(floor_entity)
    }

    pub fn is_climbing(&self) -> Result<bool, Box<dyn Error>> {
        Ok(false)
    }

    /// Sets horizontal movement speed while preserving the tracked vertical velocity.
    pub fn set_horizontal_velocity(&mut self, velocity: Vec3) -> Result<(), Box<dyn Error>> {
        if !velocity.is_finite() {
            return Err(std::io::Error::other("Player velocity must be finite").into());
        }

        self.horizontal_velocity = Vec3::new(velocity.x, 0.0, velocity.z);
        self.apply_stored_velocity()
    }

    /// Sets full linear velocity (used for fly mode vertical + horizontal control).
    pub fn set_velocity(&mut self, velocity: Vec3) -> Result<(), Box<dyn Error>> {
        if !velocity.is_finite() {
            return Err(std::io::Error::other("Player velocity must be finite").into());
        }

        self.horizontal_velocity = Vec3::new(velocity.x, 0.0, velocity.z);
        self.vertical_velocity = velocity.y;
        self.apply_stored_velocity()
    }

    /// Scales how strongly world gravity affects the player character (0 = no gravity).
    pub fn set_gravity_factor(&mut self, factor: f32) -> Result<(), Box<dyn Error>> {
        if !factor.is_finite() {
            return Err(std::io::Error::other("Gravity factor must be finite").into());
        }

        self.gravity_factor = factor;
        Ok(())
    }

    pub fn is_grounded(&mut self) -> Result<bool, Box<dyn Error>> {
        if self.vertical_velocity > 0.1 {
            return Ok(false);
        }
        let position = self.get_character_translation()?;
        self.is_grounded_at(position)
    }

    /// Jumps only while the player is touching the floor.
    pub fn jump(&mut self) -> Result<bool, Box<dyn Error>> {
        if !self.is_grounded()? {
            return Ok(false);
        }

        self.vertical_velocity = JUMP_VELOCITY;
        self.apply_stored_velocity()?;
        Ok(true)
    }

    pub fn step(&mut self, delta_time: f32) -> Result<(), Box<dyn Error>> {
        if !delta_time.is_finite() || delta_time <= 0.0 {
            return Ok(());
        }
        // Do not move or apply gravity until the exact floor collider is installed, so the
        // player waits at spawn instead of falling through the world while the mesh loads.
        if self.floor.is_none() {
            return Ok(());
        }

        let grounded = self.is_grounded()?;
        let gravity = self.current_gravity();
        let step_vertical_velocity = if self.gravity_factor <= 0.0 {
            self.vertical_velocity
        } else if grounded && self.vertical_velocity <= 0.0 {
            self.vertical_velocity = 0.0;
            GROUNDED_STICK_VELOCITY
        } else {
            self.vertical_velocity -= gravity * delta_time;
            self.vertical_velocity = self.vertical_velocity.max(-MAX_FALL_SPEED);
            self.vertical_velocity
        };
        self.apply_stored_velocity()?;

        let position = self.get_character_translation()?;
        let horizontal_velocity = self.horizontal_velocity;
        let velocity = Vec3::new(
            horizontal_velocity.x,
            step_vertical_velocity,
            horizontal_velocity.z,
        );
        let intended_horizontal = Vec3::new(horizontal_velocity.x, 0.0, horizontal_velocity.z);
        let duration = Duration::from_secs_f32(delta_time);
        let filter = SpatialQueryFilter::default();
        let config = MoveAndSlideConfig::default();

        let mut steep_normal: Option<Vec3> = None;
        let output = {
            let mut state = SystemState::<MoveAndSlide>::new(&mut self.world);
            let move_and_slide = state.get(&self.world).map_err(|err| {
                std::io::Error::other(format!("MoveAndSlide unavailable: {err:?}"))
            })?;
            move_and_slide.move_and_slide(
                &self.player_collider,
                position,
                Quat::IDENTITY,
                velocity,
                duration,
                &config,
                &filter,
                |hit| {
                    let normal = **hit.normal;
                    let normal_horizontal = Vec3::new(normal.x, 0.0, normal.z);
                    if normal.y < MAX_SLOPE_COS
                        && normal_horizontal.length_squared() > 1e-4
                        && intended_horizontal.dot(normal_horizontal) < -1e-4
                    {
                        steep_normal.get_or_insert(normal);
                    }
                    MoveAndSlideHitResponse::Accept
                },
            )
        };

        let mut final_position = output.position;
        if grounded {
            if let Some(wall_normal) = steep_normal {
                if let Some(landing) =
                    self.try_step_up(position, horizontal_velocity, delta_time, wall_normal)?
                {
                    final_position = landing;
                }
            }
        }

        self.set_character_translation(final_position)?;
        self.apply_stored_velocity()?;
        Ok(())
    }

    /// Position of the capsule center in world space.
    pub fn player_position(&self) -> Result<Vec3, Box<dyn Error>> {
        self.get_character_translation()
    }

    /// Casts a ray from `origin` to `target` against the world, returning the hit fraction along
    /// the segment if anything is between the two points.
    pub fn raycast_fraction(
        &mut self,
        origin: Vec3,
        target: Vec3,
    ) -> Result<Option<f32>, Box<dyn Error>> {
        let delta = target - origin;
        if !origin.is_finite() || !target.is_finite() || delta.length_squared() < 1e-8 {
            return Ok(None);
        }

        let max_distance = delta.length();
        let Some(distance) = self.cast_ray_distance(origin, delta, max_distance)? else {
            return Ok(None);
        };
        Ok(Some(distance / max_distance))
    }

    /// Samples the highest floor surface directly above or below `(x, z)`.
    pub fn ground_height_at(&mut self, x: f32, z: f32) -> Result<Option<f32>, Box<dyn Error>> {
        if !x.is_finite() || !z.is_finite() {
            return Ok(None);
        }

        let origin = Vec3::new(x, MAX_GROUND_CAST_HEIGHT, z);
        let max_distance = MAX_GROUND_CAST_HEIGHT * 2.0;
        let hit = self.cast_ray_distance(origin, Vec3::NEG_Y, max_distance)?;
        Ok(hit.map(|distance| MAX_GROUND_CAST_HEIGHT - distance))
    }

    /// Zeroes all velocity, freezing the player in place (used while a menu is open).
    pub fn freeze(&mut self) -> Result<(), Box<dyn Error>> {
        self.horizontal_velocity = Vec3::ZERO;
        self.vertical_velocity = 0.0;
        self.apply_stored_velocity()
    }

    /// Teleports the player to a new position with zero velocity.
    pub fn teleport(&mut self, position: Vec3) -> Result<(), Box<dyn Error>> {
        if !position.is_finite() {
            return Err(std::io::Error::other("Player teleport position must be finite").into());
        }

        self.set_character_translation(position)?;
        self.horizontal_velocity = Vec3::ZERO;
        self.vertical_velocity = 0.0;
        self.apply_stored_velocity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3 as GlamVec3;

    const FLOOR_SIZE: f32 = 130.0;
    const FLOOR_HALF_SIZE: f32 = FLOOR_SIZE / 2.0;
    const FLOOR_THICKNESS: f32 = 0.1;
    const FLOOR_Y: f32 = -0.01;

    fn create_test_floor(physics: &mut FirstPersonPhysics) {
        create_test_floor_at(physics, FLOOR_Y);
    }

    fn create_test_floor_at(physics: &mut FirstPersonPhysics, floor_y: f32) {
        let half_thickness = FLOOR_THICKNESS / 2.0;
        let floor_vertices = vec![
            RVec3::new(-FLOOR_HALF_SIZE, -half_thickness, -FLOOR_HALF_SIZE),
            RVec3::new(FLOOR_HALF_SIZE, -half_thickness, -FLOOR_HALF_SIZE),
            RVec3::new(FLOOR_HALF_SIZE, -half_thickness, FLOOR_HALF_SIZE),
            RVec3::new(-FLOOR_HALF_SIZE, -half_thickness, FLOOR_HALF_SIZE),
            RVec3::new(-FLOOR_HALF_SIZE, half_thickness, -FLOOR_HALF_SIZE),
            RVec3::new(FLOOR_HALF_SIZE, half_thickness, -FLOOR_HALF_SIZE),
            RVec3::new(FLOOR_HALF_SIZE, half_thickness, FLOOR_HALF_SIZE),
            RVec3::new(-FLOOR_HALF_SIZE, half_thickness, FLOOR_HALF_SIZE),
        ];
        let floor_triangles = vec![
            [0u32, 3, 2],
            [0u32, 2, 1],
            [4u32, 5, 6],
            [4u32, 6, 7],
            [0u32, 4, 7],
            [0u32, 7, 3],
            [1u32, 2, 6],
            [1u32, 6, 5],
            [0u32, 1, 5],
            [0u32, 5, 4],
            [3u32, 7, 6],
            [3u32, 6, 2],
        ];
        physics
            .set_floor_trimesh(
                &floor_vertices,
                &floor_triangles,
                GlamVec3::new(0.0, floor_y, 0.0),
            )
            .expect("create static floor trimesh");
    }

    #[test]
    fn gravity_falls_and_the_floor_stops_the_player() {
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_floor(&mut physics);
        physics
            .teleport(GlamVec3::new(0.0, PLAYER_GROUND_HEIGHT + 0.2, 0.0))
            .expect("move player above floor");
        let start_y = physics.player_position().expect("read player position").y;

        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("step Avian world");
        }

        let landed_position = physics.player_position().expect("read landed position");
        assert!(landed_position.y < start_y - 0.1);
        assert!((landed_position.y - PLAYER_GROUND_HEIGHT).abs() < 0.15);

        physics
            .set_horizontal_velocity(GlamVec3::new(2.0, 50.0, 0.0))
            .expect("set horizontal velocity");
        let vertical_velocity = physics
            .world
            .get::<LinearVelocity>(physics.character_entity)
            .map(|v| v.0.y)
            .unwrap_or(0.0);
        assert!(vertical_velocity.abs() < 0.2);
    }

    #[test]
    fn jump_is_grounded_and_gravity_brings_the_player_back_down() {
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_floor(&mut physics);
        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("land on floor");
        }

        assert!(physics.is_grounded().expect("check grounded state"));
        assert!(physics.jump().expect("jump from floor"));
        assert!(!physics.is_grounded().expect("check airborne state"));
        let jump_start = physics.player_position().expect("read jump position").y;
        physics.step(1.0 / 60.0).expect("step jump");
        assert!(
            physics.player_position().expect("read rising position").y > jump_start,
            "jump should move the player upward"
        );
        assert!(!physics.jump().expect("reject midair jump"));

        for _ in 0..120 {
            physics.step(1.0 / 60.0).expect("land after jump");
        }
        let landed_position = physics.player_position().expect("read landed position");
        assert!((landed_position.y - PLAYER_GROUND_HEIGHT).abs() < 0.15);
        assert!(physics.is_grounded().expect("check landed state"));
        assert!(physics.jump().expect("jump after landing"));
    }

    #[test]
    fn grounded_uses_actual_floor_contact_at_arbitrary_heights() {
        const HIGH_FLOOR_Y: f32 = 10.0;
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_floor_at(&mut physics, HIGH_FLOOR_Y);
        let floor_top = HIGH_FLOOR_Y + FLOOR_THICKNESS / 2.0;
        physics
            .teleport(GlamVec3::new(
                0.0,
                floor_top + PLAYER_GROUND_HEIGHT + 0.3,
                0.0,
            ))
            .expect("move player above elevated floor");

        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("step Avian world");
        }

        let landed_y = physics.player_position().expect("read landed position").y;
        assert!(landed_y > HIGH_FLOOR_Y + 0.5);
        assert!(physics.is_grounded().expect("check grounded on high floor"));
        assert!(physics.jump().expect("jump from high floor"));
    }

    #[test]
    fn replacing_floor_body_removes_the_previous_one() {
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_floor_at(&mut physics, -0.01);
        create_test_floor_at(&mut physics, 2.0);
        physics
            .teleport(GlamVec3::new(0.0, 3.2, 0.0))
            .expect("move player above replacement floor");

        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("step Avian world");
        }

        let landed_y = physics.player_position().expect("read landed position").y;
        assert!(
            landed_y > 2.0,
            "player should land on the replacement floor"
        );
        assert!(
            physics
                .is_grounded()
                .expect("check grounded on replacement floor")
        );
    }

    #[test]
    fn raycast_reports_floor_hit_and_misses_clear_air() {
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_floor(&mut physics);

        let hit = physics
            .raycast_fraction(GlamVec3::new(0.0, 5.0, 0.0), GlamVec3::new(0.0, -5.0, 0.0))
            .expect("cast ray into floor");
        let fraction = hit.expect("vertical ray should hit the floor");
        assert!(
            (fraction - 0.496).abs() < 0.05,
            "unexpected floor hit fraction {fraction}"
        );

        let miss = physics
            .raycast_fraction(GlamVec3::new(0.0, 5.0, 0.0), GlamVec3::new(10.0, 5.0, 0.0))
            .expect("cast ray through clear air");
        assert!(miss.is_none());
    }

    #[test]
    fn player_waits_without_moving_until_a_floor_is_installed() {
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        physics
            .teleport(GlamVec3::new(2.0, 3.0, 4.0))
            .expect("place player without floor");
        for _ in 0..60 {
            physics
                .set_horizontal_velocity(GlamVec3::new(4.0, 0.0, 0.0))
                .expect("set velocity");
            physics.step(1.0 / 60.0).expect("step without floor");
        }
        let position = physics.player_position().expect("read player position");
        assert!(
            position.distance(GlamVec3::new(2.0, 3.0, 4.0)) < 1e-4,
            "player moved before floor loaded: {position:?}"
        );
    }

    #[test]
    fn walking_on_a_sloped_trimesh_stays_grounded_and_follows_the_surface() {
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        let slope = 0.25_f32;
        let base_y = -0.5_f32;
        let x0 = -20.0_f32;
        let x1 = 20.0_f32;
        let z0 = -4.0_f32;
        let z1 = 4.0_f32;
        let height = |x: f32| base_y + (x - x0) * slope;
        let vertices = vec![
            RVec3::new(x0, height(x0), z0),
            RVec3::new(x1, height(x1), z0),
            RVec3::new(x1, height(x1), z1),
            RVec3::new(x0, height(x0), z1),
        ];
        // Winding chosen so the front face looks up (+Y).
        let triangles = vec![[0u32, 3, 2], [0u32, 2, 1]];
        physics
            .set_floor_trimesh(&vertices, &triangles, GlamVec3::ZERO)
            .expect("create sloped trimesh");

        physics
            .teleport(GlamVec3::new(
                -12.0,
                height(-12.0) + PLAYER_GROUND_HEIGHT + 0.1,
                0.0,
            ))
            .expect("place player above slope");
        for _ in 0..60 {
            physics
                .set_horizontal_velocity(GlamVec3::new(4.6, 0.0, 0.0))
                .unwrap();
            physics.step(1.0 / 60.0).unwrap();
        }

        let position = physics.player_position().unwrap();
        assert!(
            position.x > -8.0,
            "player should walk uphill, got {position:?}"
        );
        let expected_y = height(position.x) + PLAYER_GROUND_HEIGHT;
        assert!(
            (position.y - expected_y).abs() < 0.08,
            "player should follow the slope surface: y={}, expected={expected_y}, pos={position:?}",
            position.y
        );
        assert!(
            physics.is_grounded().unwrap(),
            "player should remain grounded while walking on the slope"
        );
    }

    /// Builds a terrain-like trimesh with a flat floor at y = 0 for x <= 0, a vertical wall at
    /// x = 0, and a raised flat top at y = `height` for x >= 0.
    fn create_test_step(physics: &mut FirstPersonPhysics, height: f32) {
        let s = 50.0_f32;
        let vertices = vec![
            // Lower floor: x in [-s, 0], z in [-s, s], y = 0.
            RVec3::new(-s, 0.0, -s),
            RVec3::new(0.0, 0.0, -s),
            RVec3::new(0.0, 0.0, s),
            RVec3::new(-s, 0.0, s),
            // Vertical step face at x = 0, y in [0, height], facing -X.
            RVec3::new(0.0, 0.0, -s),
            RVec3::new(0.0, 0.0, s),
            RVec3::new(0.0, height, s),
            RVec3::new(0.0, height, -s),
            // Raised top: x in [0, s], z in [-s, s], y = height, facing +Y.
            RVec3::new(0.0, height, -s),
            RVec3::new(0.0, height, s),
            RVec3::new(s, height, s),
            RVec3::new(s, height, -s),
        ];
        let triangles = vec![
            [0u32, 3, 2],
            [0u32, 2, 1],
            [4u32, 5, 6],
            [4u32, 6, 7],
            [8u32, 9, 10],
            [8u32, 10, 11],
        ];
        physics
            .set_floor_trimesh(&vertices, &triangles, GlamVec3::ZERO)
            .expect("create step trimesh");
    }

    fn walk_for(physics: &mut FirstPersonPhysics, velocity: GlamVec3, frames: u32) {
        for _ in 0..frames {
            physics
                .set_horizontal_velocity(velocity)
                .expect("set horizontal velocity");
            physics.step(1.0 / 60.0).expect("step Avian world");
        }
    }

    #[test]
    fn player_climbs_onto_a_half_unit_step() {
        let step_height = 0.5_f32;
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(GlamVec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        walk_for(&mut physics, GlamVec3::new(4.6, 0.0, 0.0), 30);

        let position = physics.player_position().expect("read player position");
        assert!(
            position.x > 0.0,
            "player should move onto the step, got {position:?}"
        );
        assert!(
            (position.y - (step_height + PLAYER_GROUND_HEIGHT)).abs() < 0.05,
            "player should stand on top of the step, got {position:?}"
        );
        assert!(physics.is_grounded().expect("check grounded after climb"));
    }

    #[test]
    fn player_climbs_a_step_when_approaching_at_an_angle() {
        let step_height = 0.5_f32;
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(GlamVec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        // Sprint diagonally into the step, a common way to catch a ledge while strafing.
        let speed = 8.2_f32;
        let component = speed * std::f32::consts::FRAC_1_SQRT_2;
        walk_for(&mut physics, GlamVec3::new(component, 0.0, component), 45);

        let position = physics.player_position().expect("read player position");
        assert!(
            position.x > 0.0,
            "player should climb the step diagonally, got {position:?}"
        );
        assert!(
            (position.y - (step_height + PLAYER_GROUND_HEIGHT)).abs() < 0.05,
            "player should stand on top of the step, got {position:?}"
        );
        assert!(physics.is_grounded().expect("check grounded after climb"));
    }

    #[test]
    fn slow_player_sliding_along_a_step_still_climbs_it() {
        let step_height = 0.5_f32;
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(GlamVec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        // Crouch-speed approach mostly parallel to the step face.
        let speed = 2.53_f32;
        let angle = 60.0_f32.to_radians();
        walk_for(
            &mut physics,
            GlamVec3::new(speed * angle.cos(), 0.0, speed * angle.sin()),
            90,
        );

        let position = physics.player_position().expect("read player position");
        assert!(
            position.x > 0.0,
            "player should still climb the step from a shallow angle, got {position:?}"
        );
        assert!(
            (position.y - (step_height + PLAYER_GROUND_HEIGHT)).abs() < 0.05,
            "player should stand on top of the step, got {position:?}"
        );
        assert!(physics.is_grounded().expect("check grounded after climb"));
    }

    #[test]
    fn player_is_blocked_by_a_step_above_climb_height() {
        let step_height = 0.8_f32;
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(GlamVec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        walk_for(&mut physics, GlamVec3::new(4.6, 0.0, 0.0), 60);

        let position = physics.player_position().expect("read player position");
        assert!(
            position.x < -0.2,
            "player should be blocked by the tall step, got {position:?}"
        );
        assert!(
            (position.y - PLAYER_GROUND_HEIGHT).abs() < 0.05,
            "player should remain on the lower floor, got {position:?}"
        );
        assert!(physics.is_grounded().expect("check grounded at wall"));
    }

    #[test]
    fn player_walks_down_a_half_unit_step_and_stays_grounded() {
        let step_height = 0.5_f32;
        let mut physics = FirstPersonPhysics::new().expect("create Avian world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(GlamVec3::new(1.0, step_height + PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player on top of step");

        walk_for(&mut physics, GlamVec3::new(-4.6, 0.0, 0.0), 45);

        let position = physics.player_position().expect("read player position");
        assert!(
            position.x < -0.5,
            "player should walk off the step, got {position:?}"
        );
        assert!(
            (position.y - PLAYER_GROUND_HEIGHT).abs() < 0.05,
            "player should stand on the lower floor, got {position:?}"
        );
        assert!(
            physics
                .is_grounded()
                .expect("check grounded after descending")
        );
    }
}
