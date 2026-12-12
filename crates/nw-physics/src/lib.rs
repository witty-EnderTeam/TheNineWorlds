use glam::Vec3;
use oxijolt::prelude::{
    AllowedDofs, BodyId, BodySettings, PhysicsWorld, Shape, WorldSettings,
    math::{RVec3, Vec3 as PhysicsVec3},
};
use std::error::Error;
use std::sync::atomic::{AtomicU32, Ordering};

const FLOOR_HALF_EXTENT: f32 = 50.0;
const PLAYER_RADIUS: f32 = 0.35;
const PLAYER_CYLINDER_HALF_HEIGHT: f32 = 0.55;
const PLAYER_GROUND_HEIGHT: f32 = PLAYER_RADIUS + PLAYER_CYLINDER_HALF_HEIGHT;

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
}

impl FirstPersonPhysics {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let gravity = f32::from_bits(GLOBAL_GRAVITY.load(Ordering::Relaxed));
        let mut world = PhysicsWorld::new(
            WorldSettings::default().gravity(PhysicsVec3::new(0.0, -gravity, 0.0)),
        )?;

        let floor_shape =
            Shape::new_box(PhysicsVec3::new(FLOOR_HALF_EXTENT, 0.5, FLOOR_HALF_EXTENT))?;
        world.create_body(
            &floor_shape,
            &BodySettings::new_static().position(RVec3::new(0.0, -0.5, 0.0)),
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

        Ok(Self { world, player })
    }

    pub fn is_climbing(&self) -> Result<bool, Box<dyn Error>> {
        let _player_position = self.world.body(self.player)?.position();
        // Note: bodies_near_point may not exist in this version of oxijolt
        // This is a stub implementation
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
    use super::{FirstPersonPhysics, PLAYER_GROUND_HEIGHT};
    use glam::Vec3;

    #[test]
    fn gravity_falls_and_the_floor_stops_the_player() {
        let mut physics = FirstPersonPhysics::new().expect("create Jolt world");
        physics
            .teleport(Vec3::new(0.0, PLAYER_GROUND_HEIGHT + 0.2, 0.0))
            .expect("move player above floor");
        let start_y = physics.player_position().expect("read player position").y;

        for _ in 0..180 {
            physics.step(1.0 / 60.0).expect("step Jolt world");
        }

        let landed_position = physics.player_position().expect("read landed position");
        assert!(landed_position.y < start_y - 0.1);
        assert!((landed_position.y - 0.9).abs() < 0.15);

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
        assert!((landed_position.y - 0.9).abs() < 0.15);
        assert!(physics.is_grounded().expect("check landed state"));
        assert!(physics.jump().expect("jump after landing"));
    }
}
