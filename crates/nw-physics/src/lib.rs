use glam::Vec3;
use oxijolt::GroundState;
use oxijolt::prelude::{
    BodyId, BodySettings, CharacterId, CharacterSettings, ExtendedUpdateSettings, PhysicsWorld,
    QueryFilter, RayCast, Shape, WorldSettings,
    math::{Quat as PhysicsQuat, RVec3, Vec3 as PhysicsVec3},
};
use std::error::Error;
use std::sync::atomic::{AtomicU32, Ordering};

const PLAYER_RADIUS: f32 = 0.35;
const PLAYER_CYLINDER_HALF_HEIGHT: f32 = 0.55;
pub const PLAYER_GROUND_HEIGHT: f32 = PLAYER_RADIUS + PLAYER_CYLINDER_HALF_HEIGHT;

/// Small downward velocity used while standing so the character controller stays attached to
/// the terrain surface, including when walking down slopes.
const GROUNDED_STICK_VELOCITY: f32 = -1.0;
const MAX_FALL_SPEED: f32 = 60.0;
const JUMP_VELOCITY: f32 = 5.0;
const MAX_GROUND_CAST_HEIGHT: f32 = 200.0;

/// How far the character is lifted when a steep ledge blocks horizontal movement. Combined
/// with the capsule's rounded bottom, the character reliably climbs steps up to about 0.65
/// units (well past the 0.5-unit ledges it is tuned for) while taller obstacles still block it.
const WALK_STAIRS_STEP_UP: f32 = 0.55;
/// Minimum forward distance covered after lifting, so ledges are cleared even when sliding
/// along them at an angle or moving slowly.
const WALK_STAIRS_MIN_STEP_FORWARD: f32 = 0.1;
/// How far ahead to re-probe for a walkable landing when the first downward sweep catches the
/// lip of a step instead of its flat top.
const WALK_STAIRS_STEP_FORWARD_TEST: f32 = 0.35;

fn character_update_settings() -> ExtendedUpdateSettings {
    ExtendedUpdateSettings::default()
        .walk_stairs_step_up(PhysicsVec3::new(0.0, WALK_STAIRS_STEP_UP, 0.0))
        .walk_stairs_min_step_forward(WALK_STAIRS_MIN_STEP_FORWARD)
        .walk_stairs_step_forward_test(WALK_STAIRS_STEP_FORWARD_TEST)
}

/// Creates a Jolt trimesh shape from a list of vertices and triangle indices.
/// The vertices are in local space relative to the body position.
/// The triangles are [u32; 3] indices into the vertices vector, in CCW order.
pub fn create_trimesh_shape(
    vertices: &[PhysicsVec3],
    triangles: &[[u32; 3]],
) -> Result<Shape, Box<dyn Error>> {
    if vertices.is_empty() || triangles.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Trimesh requires at least one vertex and one triangle",
        )
        .into());
    }
    Ok(Shape::new_mesh(vertices, triangles)?.0)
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

/// Jolt-backed virtual-character movement, gravity, jumping, and floor collision for the player.
///
/// The character is a Jolt `CharacterVirtual`: it moves by sweeping its capsule against the exact
/// floor trimesh, so it slides along slopes and stays grounded instead of bouncing like a
/// dynamic rigid body on a triangle mesh.
pub struct FirstPersonPhysics {
    world: PhysicsWorld,
    character: CharacterId,
    floor: Option<BodyId>,
    horizontal_velocity: Vec3,
    vertical_velocity: f32,
    gravity_factor: f32,
}

impl FirstPersonPhysics {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let gravity = global_gravity();
        let mut world = PhysicsWorld::new(
            WorldSettings::default().gravity(PhysicsVec3::new(0.0, -gravity, 0.0)),
        )?;

        let player_shape = Shape::new_capsule(PLAYER_CYLINDER_HALF_HEIGHT, PLAYER_RADIUS)?;
        let character_settings = CharacterSettings::new(&player_shape)
            .shape_offset(PhysicsVec3::ZERO)
            .character_padding(0.0)
            .max_slope_angle(55.0_f32.to_radians())
            .enhanced_internal_edge_removal(true);
        let character = world.create_character(
            &character_settings,
            RVec3::new(0.0, PLAYER_GROUND_HEIGHT, 0.0),
            PhysicsQuat::IDENTITY,
        )?;

        Ok(Self {
            world,
            character,
            floor: None,
            horizontal_velocity: Vec3::ZERO,
            vertical_velocity: 0.0,
            gravity_factor: 1.0,
        })
    }

    fn current_gravity(&self) -> f32 {
        global_gravity() * self.gravity_factor
    }

    fn refresh_contacts(&mut self) -> Result<(), Box<dyn Error>> {
        self.world
            .refresh_character_contacts(self.character, &QueryFilter::new())?;
        Ok(())
    }

    fn apply_stored_velocity(&mut self) -> Result<(), Box<dyn Error>> {
        self.world
            .character_mut(self.character)?
            .set_linear_velocity(PhysicsVec3::new(
                self.horizontal_velocity.x,
                self.vertical_velocity,
                self.horizontal_velocity.z,
            ))?;
        Ok(())
    }

    /// Whether an exact floor collider is currently installed.
    pub fn has_floor(&self) -> bool {
        self.floor.is_some()
    }

    /// Removes and destroys any existing static floor body from the Jolt world.
    pub fn clear_floor(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(floor_id) = self.floor.take() {
            // `remove_body` already removes and destroys the body in oxijolt.
            self.world.remove_body(floor_id)?;
            self.refresh_contacts()?;
        }
        Ok(())
    }

    /// Replaces any existing floor body with a static trimesh built from exact mesh geometry.
    pub fn set_floor_trimesh(
        &mut self,
        vertices: &[PhysicsVec3],
        triangles: &[[u32; 3]],
        position: Vec3,
    ) -> Result<BodyId, Box<dyn Error>> {
        if !position.is_finite() {
            return Err(std::io::Error::other("Floor position must be finite").into());
        }

        let floor_shape = create_trimesh_shape(vertices, triangles)?;
        self.clear_floor()?;

        let floor_id = self.world.create_body(
            &floor_shape,
            &BodySettings::new_static().position(RVec3::new(position.x, position.y, position.z)),
        )?;
        self.floor = Some(floor_id);
        self.refresh_contacts()?;
        Ok(floor_id)
    }

    pub fn is_climbing(&self) -> Result<bool, Box<dyn Error>> {
        let _position = self.world.character(self.character)?.position();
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

    pub fn is_grounded(&self) -> Result<bool, Box<dyn Error>> {
        if self.vertical_velocity > 0.1 {
            return Ok(false);
        }
        let character = self.world.character(self.character)?;
        Ok(character.ground_state() == GroundState::OnGround)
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

        self.world
            .character_mut(self.character)?
            .set_linear_velocity(PhysicsVec3::new(
                self.horizontal_velocity.x,
                step_vertical_velocity,
                self.horizontal_velocity.z,
            ))?;
        let gravity_vector = PhysicsVec3::new(0.0, -gravity, 0.0);
        let update_settings = character_update_settings();
        self.world.update_character(
            self.character,
            delta_time,
            gravity_vector,
            &update_settings,
            &QueryFilter::new(),
        )?;

        let report = self.world.step(delta_time)?;
        if !report.is_complete() {
            return Err(std::io::Error::other("Jolt reported an incomplete physics step").into());
        }
        Ok(())
    }

    /// Position of the capsule center in world space.
    pub fn player_position(&self) -> Result<Vec3, Box<dyn Error>> {
        let position = self.world.character(self.character)?.position();
        Ok(Vec3::new(position.x, position.y, position.z))
    }

    /// Casts a ray from `origin` to `target` against the world, returning the hit fraction along
    /// the segment if anything is between the two points.
    pub fn raycast_fraction(
        &self,
        origin: Vec3,
        target: Vec3,
    ) -> Result<Option<f32>, Box<dyn Error>> {
        let delta = target - origin;
        if !origin.is_finite() || !target.is_finite() || delta.length_squared() < 1e-8 {
            return Ok(None);
        }

        let ray = RayCast::new(
            RVec3::new(origin.x, origin.y, origin.z),
            PhysicsVec3::new(delta.x, delta.y, delta.z),
        );
        let hit = self.world.cast_ray(&ray, &QueryFilter::new())?;
        Ok(hit.map(|hit| hit.fraction))
    }

    /// Samples the highest floor surface directly above or below `(x, z)`.
    pub fn ground_height_at(&self, x: f32, z: f32) -> Result<Option<f32>, Box<dyn Error>> {
        if !x.is_finite() || !z.is_finite() {
            return Ok(None);
        }

        let ray = RayCast::new(
            RVec3::new(x, MAX_GROUND_CAST_HEIGHT, z),
            PhysicsVec3::new(0.0, -MAX_GROUND_CAST_HEIGHT * 2.0, 0.0),
        );
        let hit = self.world.cast_ray(&ray, &QueryFilter::new())?;
        Ok(hit.map(|hit| MAX_GROUND_CAST_HEIGHT - MAX_GROUND_CAST_HEIGHT * 2.0 * hit.fraction))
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

        self.world
            .character_mut(self.character)?
            .set_position(RVec3::new(position.x, position.y, position.z))?;
        self.horizontal_velocity = Vec3::ZERO;
        self.vertical_velocity = 0.0;
        self.apply_stored_velocity()?;
        self.refresh_contacts()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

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
            PhysicsVec3::new(-FLOOR_HALF_SIZE, -half_thickness, -FLOOR_HALF_SIZE),
            PhysicsVec3::new(FLOOR_HALF_SIZE, -half_thickness, -FLOOR_HALF_SIZE),
            PhysicsVec3::new(FLOOR_HALF_SIZE, -half_thickness, FLOOR_HALF_SIZE),
            PhysicsVec3::new(-FLOOR_HALF_SIZE, -half_thickness, FLOOR_HALF_SIZE),
            PhysicsVec3::new(-FLOOR_HALF_SIZE, half_thickness, -FLOOR_HALF_SIZE),
            PhysicsVec3::new(FLOOR_HALF_SIZE, half_thickness, -FLOOR_HALF_SIZE),
            PhysicsVec3::new(FLOOR_HALF_SIZE, half_thickness, FLOOR_HALF_SIZE),
            PhysicsVec3::new(-FLOOR_HALF_SIZE, half_thickness, FLOOR_HALF_SIZE),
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
                Vec3::new(0.0, floor_y, 0.0),
            )
            .expect("create static floor trimesh");
    }

    #[test]
    fn gravity_falls_and_the_floor_stops_the_player() {
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_floor(&mut physics);
        physics
            .teleport(Vec3::new(0.0, PLAYER_GROUND_HEIGHT + 0.2, 0.0))
            .expect("move player above floor");
        let start_y = physics.player_position().expect("read player position").y;

        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("step Jolt world");
        }

        let landed_position = physics.player_position().expect("read landed position");
        assert!(landed_position.y < start_y - 0.1);
        assert!((landed_position.y - PLAYER_GROUND_HEIGHT).abs() < 0.15);

        physics
            .set_horizontal_velocity(Vec3::new(2.0, 50.0, 0.0))
            .expect("set horizontal velocity");
        let vertical_velocity = physics
            .world
            .character(physics.character)
            .expect("read player character")
            .linear_velocity()
            .y;
        assert!(vertical_velocity.abs() < 0.2);
    }

    #[test]
    fn jump_is_grounded_and_gravity_brings_the_player_back_down() {
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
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
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_floor_at(&mut physics, HIGH_FLOOR_Y);
        let floor_top = HIGH_FLOOR_Y + FLOOR_THICKNESS / 2.0;
        physics
            .teleport(Vec3::new(0.0, floor_top + PLAYER_GROUND_HEIGHT + 0.3, 0.0))
            .expect("move player above elevated floor");

        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("step Jolt world");
        }

        let landed_y = physics.player_position().expect("read landed position").y;
        assert!(landed_y > HIGH_FLOOR_Y + 0.5);
        assert!(physics.is_grounded().expect("check grounded on high floor"));
        assert!(physics.jump().expect("jump from high floor"));
    }

    #[test]
    fn replacing_floor_body_removes_the_previous_one() {
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_floor_at(&mut physics, -0.01);
        create_test_floor_at(&mut physics, 2.0);
        physics
            .teleport(Vec3::new(0.0, 3.2, 0.0))
            .expect("move player above replacement floor");

        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("step Jolt world");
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
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_floor(&mut physics);

        let hit = physics
            .raycast_fraction(Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, -5.0, 0.0))
            .expect("cast ray into floor");
        let fraction = hit.expect("vertical ray should hit the floor");
        assert!(
            (fraction - 0.496).abs() < 0.05,
            "unexpected floor hit fraction {fraction}"
        );

        let miss = physics
            .raycast_fraction(Vec3::new(0.0, 5.0, 0.0), Vec3::new(10.0, 5.0, 0.0))
            .expect("cast ray through clear air");
        assert!(miss.is_none());
    }

    #[test]
    fn player_waits_without_moving_until_a_floor_is_installed() {
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        physics
            .teleport(Vec3::new(2.0, 3.0, 4.0))
            .expect("place player without floor");
        for _ in 0..60 {
            physics
                .set_horizontal_velocity(Vec3::new(4.0, 0.0, 0.0))
                .expect("set velocity");
            physics.step(1.0 / 60.0).expect("step without floor");
        }
        let position = physics.player_position().expect("read player position");
        assert!(
            position.distance(Vec3::new(2.0, 3.0, 4.0)) < 1e-4,
            "player moved before floor loaded: {position:?}"
        );
    }

    #[test]
    fn walking_on_a_sloped_trimesh_stays_grounded_and_follows_the_surface() {
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        let slope = 0.25_f32;
        let base_y = -0.5_f32;
        let x0 = -20.0_f32;
        let x1 = 20.0_f32;
        let z0 = -4.0_f32;
        let z1 = 4.0_f32;
        let height = |x: f32| base_y + (x - x0) * slope;
        let vertices = vec![
            PhysicsVec3::new(x0, height(x0), z0),
            PhysicsVec3::new(x1, height(x1), z0),
            PhysicsVec3::new(x1, height(x1), z1),
            PhysicsVec3::new(x0, height(x0), z1),
        ];
        // Winding chosen so the front face looks up (+Y).
        let triangles = vec![[0u32, 3, 2], [0u32, 2, 1]];
        physics
            .set_floor_trimesh(&vertices, &triangles, Vec3::ZERO)
            .expect("create sloped trimesh");

        physics
            .teleport(Vec3::new(
                -12.0,
                height(-12.0) + PLAYER_GROUND_HEIGHT + 0.1,
                0.0,
            ))
            .expect("place player above slope");
        for _ in 0..60 {
            physics
                .set_horizontal_velocity(Vec3::new(4.6, 0.0, 0.0))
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
            PhysicsVec3::new(-s, 0.0, -s),
            PhysicsVec3::new(0.0, 0.0, -s),
            PhysicsVec3::new(0.0, 0.0, s),
            PhysicsVec3::new(-s, 0.0, s),
            // Vertical step face at x = 0, y in [0, height], facing -X.
            PhysicsVec3::new(0.0, 0.0, -s),
            PhysicsVec3::new(0.0, 0.0, s),
            PhysicsVec3::new(0.0, height, s),
            PhysicsVec3::new(0.0, height, -s),
            // Raised top: x in [0, s], z in [-s, s], y = height, facing +Y.
            PhysicsVec3::new(0.0, height, -s),
            PhysicsVec3::new(0.0, height, s),
            PhysicsVec3::new(s, height, s),
            PhysicsVec3::new(s, height, -s),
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
            .set_floor_trimesh(&vertices, &triangles, Vec3::ZERO)
            .expect("create step trimesh");
    }

    fn walk_for(physics: &mut FirstPersonPhysics, velocity: Vec3, frames: u32) {
        for _ in 0..frames {
            physics
                .set_horizontal_velocity(velocity)
                .expect("set horizontal velocity");
            physics.step(1.0 / 60.0).expect("step Jolt world");
        }
    }

    #[test]
    fn player_climbs_onto_a_half_unit_step() {
        let step_height = 0.5_f32;
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(Vec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        walk_for(&mut physics, Vec3::new(4.6, 0.0, 0.0), 30);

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
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(Vec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        // Sprint diagonally into the step, a common way to catch a ledge while strafing.
        let speed = 8.2_f32;
        let component = speed * std::f32::consts::FRAC_1_SQRT_2;
        walk_for(&mut physics, Vec3::new(component, 0.0, component), 45);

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
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(Vec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        // Crouch-speed approach mostly parallel to the step face.
        let speed = 2.53_f32;
        let angle = 60.0_f32.to_radians();
        walk_for(
            &mut physics,
            Vec3::new(speed * angle.cos(), 0.0, speed * angle.sin()),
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
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(Vec3::new(-1.0, PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player before step");

        walk_for(&mut physics, Vec3::new(4.6, 0.0, 0.0), 60);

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
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        create_test_step(&mut physics, step_height);
        physics
            .teleport(Vec3::new(1.0, step_height + PLAYER_GROUND_HEIGHT, 0.0))
            .expect("place player on top of step");

        walk_for(&mut physics, Vec3::new(-4.6, 0.0, 0.0), 45);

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
