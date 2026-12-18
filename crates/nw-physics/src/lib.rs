use glam::Vec3;
use oxijolt::prelude::{
    AllowedDofs, BodyId, BodySettings, PhysicsWorld, Shape, WorldSettings,
    math::{RVec3, Vec3 as PhysicsVec3},
};
use std::error::Error;
use std::sync::atomic::{AtomicU32, Ordering};

const PLAYER_RADIUS: f32 = 0.35;
const PLAYER_CYLINDER_HALF_HEIGHT: f32 = 0.55;
pub const PLAYER_GROUND_HEIGHT: f32 = PLAYER_RADIUS + PLAYER_CYLINDER_HALF_HEIGHT;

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

/// Jolt-backed rigid-body movement, gravity, jumping, and floor collision for the player.
pub struct FirstPersonPhysics {
    world: PhysicsWorld,
    player: BodyId,
    floor: Option<BodyId>,
}

impl FirstPersonPhysics {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let gravity = f32::from_bits(GLOBAL_GRAVITY.load(Ordering::Relaxed));
        let mut world = PhysicsWorld::new(
            WorldSettings::default().gravity(PhysicsVec3::new(0.0, -gravity, 0.0)),
        )?;

        let player_shape = Shape::new_capsule(PLAYER_CYLINDER_HALF_HEIGHT, PLAYER_RADIUS)?;
        let player = world.create_body(
            &player_shape,
            &BodySettings::new_dynamic()
                .position(RVec3::new(0.0, PLAYER_GROUND_HEIGHT, 0.0))
                .allowed_dofs(
                    AllowedDofs::TRANSLATION_X
                        | AllowedDofs::TRANSLATION_Y
                        | AllowedDofs::TRANSLATION_Z,
                )
                .friction(0.0),
        )?;

        Ok(Self {
            world,
            player,
            floor: None,
        })
    }

    /// Removes and destroys any existing static floor body from the Jolt world.
    pub fn clear_floor(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(floor_id) = self.floor.take() {
            self.world.remove_body(floor_id)?;
            self.world.destroy_body(floor_id)?;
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
        Ok(floor_id)
    }

    pub fn is_climbing(&self) -> Result<bool, Box<dyn Error>> {
        let _player_position = self.world.body(self.player)?.position();
        Ok(false)
    }

    /// Sets horizontal movement speed while preserving Jolt's vertical velocity and gravity.
    pub fn set_horizontal_velocity(&mut self, velocity: Vec3) -> Result<(), Box<dyn Error>> {
        if !velocity.is_finite() {
            return Err(std::io::Error::other("Player velocity must be finite").into());
        }

        let vertical_velocity = self.world.body(self.player)?.linear_velocity().y;
        self.world
            .body_mut(self.player)?
            .set_linear_velocity(PhysicsVec3::new(velocity.x, vertical_velocity, velocity.z))?;
        Ok(())
    }

    /// Sets full linear velocity (used for fly mode vertical + horizontal control).
    pub fn set_velocity(&mut self, velocity: Vec3) -> Result<(), Box<dyn Error>> {
        if !velocity.is_finite() {
            return Err(std::io::Error::other("Player velocity must be finite").into());
        }

        self.world
            .body_mut(self.player)?
            .set_linear_velocity(PhysicsVec3::new(velocity.x, velocity.y, velocity.z))?;
        Ok(())
    }

    /// Scales how strongly world gravity affects the player body (0 = no gravity).
    pub fn set_gravity_factor(&mut self, factor: f32) -> Result<(), Box<dyn Error>> {
        if !factor.is_finite() {
            return Err(std::io::Error::other("Gravity factor must be finite").into());
        }

        self.world
            .body_mut(self.player)?
            .set_gravity_factor(factor)?;
        Ok(())
    }

    pub fn is_grounded(&self) -> Result<bool, Box<dyn Error>> {
        let body = self.world.body(self.player)?;
        let position = body.position();
        let velocity = body.linear_velocity();
        Ok(position.y <= PLAYER_GROUND_HEIGHT + 0.05 && velocity.y <= 0.1)
    }

    /// Jumps only while the player is touching the floor.
    pub fn jump(&mut self) -> Result<bool, Box<dyn Error>> {
        if !self.is_grounded()? {
            return Ok(false);
        }

        let velocity = self.world.body(self.player)?.linear_velocity();
        self.world
            .body_mut(self.player)?
            .set_linear_velocity(PhysicsVec3::new(velocity.x, 5.0, velocity.z))?;
        Ok(true)
    }

    pub fn step(&mut self, delta_time: f32) -> Result<(), Box<dyn Error>> {
        let report = self.world.step(delta_time)?;
        if !report.is_complete() {
            return Err(std::io::Error::other("Jolt reported an incomplete physics step").into());
        }
        Ok(())
    }

    /// Position of the capsule center in world space.
    pub fn player_position(&self) -> Result<Vec3, Box<dyn Error>> {
        let position = self.world.body(self.player)?.position();
        Ok(Vec3::new(position.x, position.y, position.z))
    }

    /// Zeroes all velocity, freezing the player in place (used while a menu
    /// is open). Gravity will still pull on the body on the next step.
    pub fn freeze(&mut self) -> Result<(), Box<dyn Error>> {
        self.world
            .body_mut(self.player)?
            .set_linear_velocity(PhysicsVec3::ZERO)?;
        Ok(())
    }

    /// Teleports the player to a new position with zero velocity.
    pub fn teleport(&mut self, position: Vec3) -> Result<(), Box<dyn Error>> {
        if !position.is_finite() {
            return Err(std::io::Error::other("Player teleport position must be finite").into());
        }

        use oxijolt::prelude::Activation;
        self.world.body_mut(self.player)?.set_position(
            RVec3::new(position.x, position.y, position.z),
            Activation::Activate,
        )?;
        self.world
            .body_mut(self.player)?
            .set_linear_velocity(PhysicsVec3::ZERO)?;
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
                Vec3::new(0.0, FLOOR_Y, 0.0),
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
            .body(physics.player)
            .expect("read player body")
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
}
