//! Player controller: AABB collision with the voxel world, walking, jumping
//! and block ray casting.

use crate::block::Block;
use crate::input::Input;
use crate::math::Vec3;
use crate::world::World;

pub const GRAVITY: f32 = 32.0;
pub const TERMINAL_VELOCITY: f32 = 78.4;
pub const JUMP_VELOCITY: f32 = 8.94;
pub const WALK_SPEED: f32 = 4.317;
pub const SPRINT_SPEED: f32 = 5.612;
pub const SNEAK_SPEED: f32 = 1.3;
pub const PLAYER_WIDTH: f32 = 0.6;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const EYE_HEIGHT: f32 = 1.62;
const EPS: f32 = 1e-4;

#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub block: Block,
    pub position: [i32; 3],
    /// Face normal of the block that was hit.
    pub normal: [i32; 3],
    pub distance: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Player {
    /// Feet center.
    pub position: Vec3,
    pub velocity: Vec3,
    /// Radians. 0 looks toward +Z, increasing turns right.
    pub yaw: f32,
    /// Radians. Positive looks down.
    pub pitch: f32,
    pub on_ground: bool,
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
}

impl Player {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self {
            position: Vec3::new(x, y, z),
            velocity: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            width: PLAYER_WIDTH,
            height: PLAYER_HEIGHT,
            eye_height: EYE_HEIGHT,
        }
    }

    pub fn eye_position(&self) -> Vec3 {
        self.position + Vec3::new(0.0, self.eye_height, 0.0)
    }

    pub fn look_dir(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(-sy * cp, -sp, cy * cp)
    }

    pub fn horizontal_forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(-sy, 0.0, cy)
    }

    pub fn horizontal_right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(-cy, 0.0, -sy)
    }

    /// Turns the view by a pixel delta. The caller passes a sensitivity.
    pub fn apply_look(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        const PIXEL_TO_RAD: f32 = 0.0022;
        let k = sensitivity * PIXEL_TO_RAD;
        self.yaw = (self.yaw + dx * k).rem_euclid(std::f32::consts::TAU);
        let limit = 89.5_f32.to_radians();
        self.pitch = (self.pitch + dy * k).clamp(-limit, limit);
    }

    pub fn collides_with_world(&self, world: &World, pos: Vec3) -> bool {
        let half = self.width * 0.5;
        let min_x = (pos.x - half).floor() as i32;
        let max_x = (pos.x + half - EPS).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + self.height - EPS).floor() as i32;
        let min_z = (pos.z - half).floor() as i32;
        let max_z = (pos.z + half - EPS).floor() as i32;
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                for bx in min_x..=max_x {
                    if world.get_block(bx, by, bz).is_solid() {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn update(&mut self, input: &Input, world: &World, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return;
        }

        let mut wish = self.horizontal_forward() * input.forward.clamp(-1.0, 1.0)
            + self.horizontal_right() * input.strafe.clamp(-1.0, 1.0);
        let wish_len = wish.length();
        if wish_len > 1.0 {
            wish = wish * (1.0 / wish_len);
        }

        let speed = if input.sneak {
            SNEAK_SPEED
        } else if input.sprint && input.forward > 0.0 {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };

        let accel = if self.on_ground { 18.0 } else { 3.0 };
        let blend = (accel * dt).min(1.0);
        let target_x = wish.x * speed;
        let target_z = wish.z * speed;
        self.velocity.x += (target_x - self.velocity.x) * blend;
        self.velocity.z += (target_z - self.velocity.z) * blend;

        if input.jump && self.on_ground {
            self.velocity.y = JUMP_VELOCITY;
            self.on_ground = false;
        }

        self.velocity.y = (self.velocity.y - GRAVITY * dt).max(-TERMINAL_VELOCITY);

        let delta = self.velocity * dt;
        self.on_ground = false;

        // Move on X, then Z, then Y; stop the axis that collides.
        let mut pos = self.position;
        pos.x += delta.x;
        if self.collides_with_world(world, pos) {
            pos.x = self.position.x;
            self.velocity.x = 0.0;
        }
        pos.z += delta.z;
        if self.collides_with_world(world, pos) {
            pos.z = self.position.z;
            self.velocity.z = 0.0;
        }
        pos.y += delta.y;
        if self.collides_with_world(world, pos) {
            if delta.y < 0.0 {
                self.on_ground = true;
            }
            pos.y = self.position.y;
            self.velocity.y = 0.0;
        }
        self.position = pos;
    }

    /// Ray from the eyes along the view direction, up to `max_distance` blocks.
    pub fn raycast(&self, world: &World, max_distance: f32) -> Option<RayHit> {
        raycast(world, self.eye_position(), self.look_dir(), max_distance)
    }
}

/// Voxel traversal (Amanatides & Woo) from `origin` along `dir`.
pub fn raycast(world: &World, origin: Vec3, dir: Vec3, max_distance: f32) -> Option<RayHit> {
    let dir = dir.normalized();
    if dir.length() < 1e-6 || max_distance <= 0.0 {
        return None;
    }
    let mut ix = origin.x.floor() as i32;
    let mut iy = origin.y.floor() as i32;
    let mut iz = origin.z.floor() as i32;

    let step_x = if dir.x > 0.0 { 1 } else if dir.x < 0.0 { -1 } else { 0 };
    let step_y = if dir.y > 0.0 { 1 } else if dir.y < 0.0 { -1 } else { 0 };
    let step_z = if dir.z > 0.0 { 1 } else if dir.z < 0.0 { -1 } else { 0 };

    let t_delta_x = if step_x != 0 { (1.0 / dir.x).abs() } else { f32::INFINITY };
    let t_delta_y = if step_y != 0 { (1.0 / dir.y).abs() } else { f32::INFINITY };
    let t_delta_z = if step_z != 0 { (1.0 / dir.z).abs() } else { f32::INFINITY };

    let mut t_max_x = if step_x != 0 {
        if step_x > 0 {
            (ix as f32 + 1.0 - origin.x) / dir.x
        } else {
            (origin.x - ix as f32) / -dir.x
        }
    } else {
        f32::INFINITY
    };
    let mut t_max_y = if step_y != 0 {
        if step_y > 0 {
            (iy as f32 + 1.0 - origin.y) / dir.y
        } else {
            (origin.y - iy as f32) / -dir.y
        }
    } else {
        f32::INFINITY
    };
    let mut t_max_z = if step_z != 0 {
        if step_z > 0 {
            (iz as f32 + 1.0 - origin.z) / dir.z
        } else {
            (origin.z - iz as f32) / -dir.z
        }
    } else {
        f32::INFINITY
    };

    let mut normal = [0i32; 3];
    let mut t = 0.0f32;
    while t <= max_distance {
        let block = world.get_block(ix, iy, iz);
        if block.is_solid() {
            return Some(RayHit {
                block,
                position: [ix, iy, iz],
                normal,
                distance: t,
            });
        }
        if t_max_x <= t_max_y && t_max_x <= t_max_z {
            t = t_max_x;
            t_max_x += t_delta_x;
            ix += step_x;
            normal = [-step_x, 0, 0];
        } else if t_max_y <= t_max_z {
            t = t_max_y;
            t_max_y += t_delta_y;
            iy += step_y;
            normal = [0, -step_y, 0];
        } else {
            t = t_max_z;
            t_max_z += t_delta_z;
            iz += step_z;
            normal = [0, 0, -step_z];
        }
    }
    None
}
