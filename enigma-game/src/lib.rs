//! Enigma native game core: a from-scratch Rust Minecraft-like client.
//!
//! Step 1 of the port: block registry, chunk storage, world generation,
//! chunk meshing, player physics/collision, block ray casting and
//! platform-independent input. Rendering and Android wiring build on this.

pub mod anvil;
pub mod block;
pub mod chunk;
pub mod input;
pub mod math;
pub mod mesh;
pub mod nbt;
pub mod player;
pub mod world;

pub use block::Block;
pub use chunk::{Chunk, CHUNK_HEIGHT, CHUNK_SIZE};
pub use input::Input;
pub use math::{Mat4, Vec3};
pub use mesh::{mesh_chunk, Mesh, Vertex};
pub use player::{Player, RayHit};
pub use world::World;

use crate::player::{PLAYER_HEIGHT, PLAYER_WIDTH};

/// Top-level game state that a renderer and input layer drive.
pub struct Game {
    pub world: World,
    pub player: Player,
    pub input: Input,
    pub selected_block: Block,
    pub sensitivity: f32,
    /// Simulation time in seconds.
    pub time: f32,
}

impl Game {
    /// Builds a world from `seed` and places the player on the surface near
    /// the origin.
    pub fn new(seed: u64) -> Self {
        let mut world = World::new(seed);
        world.ensure_around(0, 0, 1);
        let (mut sx, mut sz) = (8i32, 8i32);
        'search: for r in 0..64 {
            for dz in -r..=r {
                for dx in -r..=r {
                    let x = dx;
                    let z = dz;
                    let h = world::height_at(seed, x, z);
                    if h > world::WATER_LEVEL + 1 {
                        sx = x;
                        sz = z;
                        break 'search;
                    }
                }
            }
        }
        let mut y = world.surface_height(sx, sz) + 1;
        if y < 1 {
            y = world::height_at(seed, sx, sz) + 2;
        }
        let player = Player::new(sx as f32 + 0.5, y as f32 + 0.1, sz as f32 + 0.5);
        Self {
            world,
            player,
            input: Input::default(),
            selected_block: Block::Stone,
            sensitivity: 1.0,
            time: 0.0,
        }
    }

    /// Builds a game from a Minecraft save folder, if `level.dat` can be read.
    pub fn from_save(dir: &std::path::Path) -> Result<Self, String> {
        let (mut world, info) = crate::anvil::load_world_from_dir(dir)?;
        let cx = info.spawn_x.div_euclid(16);
        let cz = info.spawn_z.div_euclid(16);
        world.ensure_around(cx, cz, 1);
        let mut spawn_y = info.spawn_y;
        if world.get_block(info.spawn_x, spawn_y, info.spawn_z).is_solid() {
            spawn_y += 1;
        }
        let player = crate::player::Player::new(
            info.spawn_x as f32 + 0.5,
            spawn_y as f32 + 0.1,
            info.spawn_z as f32 + 0.5,
        );
        Ok(Self {
            world,
            player,
            input: crate::input::Input::default(),
            selected_block: crate::block::Block::Stone,
            sensitivity: 1.0,
            time: 0.0,
        })
    }

    /// Advances the simulation. `dt` is clamped to a maximum step so a slow
    /// frame does not tunnel the player through blocks.
    pub fn update(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.time += dt;
        if self.input.look_dx != 0.0 || self.input.look_dy != 0.0 {
            self.player
                .apply_look(self.input.look_dx, self.input.look_dy, self.sensitivity);
            self.input.clear_look();
        }
        self.player.update(&self.input, &self.world, dt);
        self.input.break_block = false;
        self.input.place_block = false;
    }

    /// Breaks the block the player is looking at. Returns its coordinates.
    pub fn break_block(&mut self) -> Option<[i32; 3]> {
        let hit = self.player.raycast(&self.world, 5.0)?;
        self.world.set_block(hit.position[0], hit.position[1], hit.position[2], Block::Air);
        Some(hit.position)
    }

    /// Places the selected block on the face the player is looking at.
    pub fn place_block(&mut self) -> Option<[i32; 3]> {
        let hit = self.player.raycast(&self.world, 5.0)?;
        let p = [
            hit.position[0] + hit.normal[0],
            hit.position[1] + hit.normal[1],
            hit.position[2] + hit.normal[2],
        ];
        if self.world.get_block(p[0], p[1], p[2]) != Block::Air {
            return None;
        }
        // Do not place a block inside the player.
        let px0 = self.player.position.x - PLAYER_WIDTH * 0.5;
        let px1 = self.player.position.x + PLAYER_WIDTH * 0.5;
        let py0 = self.player.position.y;
        let py1 = self.player.position.y + PLAYER_HEIGHT;
        let pz0 = self.player.position.z - PLAYER_WIDTH * 0.5;
        let pz1 = self.player.position.z + PLAYER_WIDTH * 0.5;
        let overlaps = (p[0] as f32) < px1
            && (p[0] as f32 + 1.0) > px0
            && (p[1] as f32) < py1
            && (p[1] as f32 + 1.0) > py0
            && (p[2] as f32) < pz1
            && (p[2] as f32 + 1.0) > pz0;
        if overlaps {
            return None;
        }
        self.world
            .set_block(p[0], p[1], p[2], self.selected_block);
        Some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::Value;
    use std::collections::HashMap;

    fn compound(pairs: Vec<(&str, Value)>) -> Value {
        let mut map = HashMap::new();
        for (k, v) in pairs {
            map.insert(k.to_string(), v);
        }
        Value::Compound(map)
    }
    use crate::block::Face;
    use crate::chunk::Chunk;
    use crate::mesh::mesh_chunk;
    use crate::player::{raycast, GRAVITY, JUMP_VELOCITY};
    use crate::world::{height_at, World, WATER_LEVEL};

    #[test]
    fn block_registry_roundtrip() {
        for id in 0..=11u16 {
            let b = Block::from_id(id);
            assert_eq!(b.id(), id);
            assert!(!b.name().is_empty());
        }
        assert!(!Block::Air.is_solid());
        assert!(Block::Stone.is_opaque());
        assert!(!Block::Glass.is_opaque());
        assert_eq!(Block::Grass.texture_layer(Face::PosY), 3);
        assert_eq!(Block::Grass.texture_layer(Face::NegY), 2);
    }

    #[test]
    fn chunk_get_set_bounds() {
        let mut chunk = Chunk::new(0, 0);
        assert_eq!(chunk.get(0, 0, 0), Block::Air);
        chunk.set(5, 70, 9, Block::Stone);
        assert_eq!(chunk.get(5, 70, 9), Block::Stone);
        assert_eq!(chunk.get(16, 70, 9), Block::Air);
        assert_eq!(chunk.get(5, 256, 9), Block::Air);
        assert!(!chunk.is_section_empty(70 / 16));
        assert!(chunk.is_section_empty(0));
    }

    #[test]
    fn terrain_is_deterministic_and_crosses_chunks() {
        let mut a = World::new(42);
        let mut b = World::new(42);
        a.ensure_chunk(0, 0);
        b.ensure_chunk(0, 0);
        for y in 0..=height_at(42, 3, 4) + 2 {
            assert_eq!(a.get_block(3, y, 4), b.get_block(3, y, 4));
        }
        assert_eq!(a.get_block(3, 0, 4), Block::Bedrock);
        assert!(a.get_block(3, 1, 4).is_solid());
        // Chunk border block is in the next chunk.
        a.ensure_chunk(-1, 0);
        assert!(a.get_block(-1, 5, 5).is_solid() || a.get_block(-1, 10, 5) != Block::Air);
        assert!(WATER_LEVEL > 0);
    }

    #[test]
    fn set_block_creates_chunk_on_demand() {
        let mut world = World::empty(1);
        assert_eq!(world.chunk_count(), 0);
        world.set_block(-17, 64, 33, Block::Stone);
        assert_eq!(world.chunk_count(), 1);
        assert_eq!(world.get_block(-17, 64, 33), Block::Stone);
        assert_eq!(world.chunk(-2, 2).map(|c| c.cx), Some(-2));
    }

    #[test]
    fn mesh_culls_hidden_faces() {
        let mut world = World::empty(7);
        world.insert_chunk(Chunk::new(0, 0));
        world.set_block(8, 64, 8, Block::Stone);
        let one = mesh_chunk(&world, 0, 0);
        assert_eq!(one.vertices.len(), 36); // 6 faces * 2 triangles * 3 verts
        assert_eq!(one.triangle_count(), 12);

        world.set_block(9, 64, 8, Block::Stone);
        let two = mesh_chunk(&world, 0, 0);
        // 12 faces minus the 2 touching faces = 10 visible faces.
        assert_eq!(two.vertices.len(), 60);

        // A complete 2x2x2 cube has 24 visible faces.
        for y in 64..66 {
            for z in 8..10 {
                for x in 8..10 {
                    world.set_block(x, y, z, Block::Stone);
                }
            }
        }
        let cube = mesh_chunk(&world, 0, 0);
        assert_eq!(cube.vertices.len(), 24 * 6);
    }

    #[test]
    fn mesh_has_valid_normals_and_uvs() {
        let mut world = World::empty(7);
        world.insert_chunk(Chunk::new(0, 0));
        world.set_block(4, 10, 4, Block::Grass);
        let mesh = mesh_chunk(&world, 0, 0);
        for v in &mesh.vertices {
            let n = v.normal;
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-4);
            assert!(v.uv[0] == 0.0 || v.uv[0] == 1.0);
            assert!(v.uv[1] == 0.0 || v.uv[1] == 1.0);
            assert!(v.layer > 0.0);
        }
    }

    #[test]
    fn player_falls_and_lands_on_block() {
        let mut world = World::empty(3);
        world.insert_chunk(Chunk::new(0, 0));
        world.set_block(0, 10, 0, Block::Stone);
        let mut player = Player::new(0.5, 12.5, 0.5);
        let input = Input::default();
        for _ in 0..300 {
            player.update(&input, &world, 1.0 / 60.0);
        }
        assert!(player.on_ground, "player should rest on the block");
        assert!(player.position.y >= 11.0 && player.position.y < 11.6);
        assert!(player.velocity.y.abs() < 0.001);
    }

    #[test]
    fn player_walks_forward() {
        let mut world = World::empty(3);
        world.insert_chunk(Chunk::new(0, 0));
        for z in 0..6 {
            world.set_block(0, 10, z, Block::Stone);
        }
        let mut player = Player::new(0.5, 11.0, 0.5);
        player.on_ground = true;
        let input = Input {
            forward: 1.0,
            ..Default::default()
        };
        for _ in 0..60 {
            player.update(&input, &world, 1.0 / 60.0);
        }
        assert!(player.position.z > 2.5, "z was {}", player.position.z);
        assert!(player.position.y > 10.9);
    }

    #[test]
    fn player_jumps() {
        let mut world = World::empty(3);
        world.insert_chunk(Chunk::new(0, 0));
        world.set_block(0, 10, 0, Block::Stone);
        let mut player = Player::new(0.5, 11.0, 0.5);
        player.on_ground = true;
        let input = Input {
            jump: true,
            ..Default::default()
        };
        let mut peak = player.position.y;
        for _ in 0..80 {
            player.update(&input, &world, 1.0 / 60.0);
            peak = peak.max(player.position.y);
        }
        assert!(peak > 12.0, "peak was {peak}");
        assert!(peak < 11.0 + (JUMP_VELOCITY * JUMP_VELOCITY) / (2.0 * GRAVITY) + 0.2);
    }

    #[test]
    fn raycast_hits_nearest_block_and_face() {
        let mut world = World::empty(5);
        world.insert_chunk(Chunk::new(0, 0));
        world.set_block(0, 10, 4, Block::Stone);
        let hit = raycast(
            &world,
            Vec3::new(0.5, 10.5, 0.5),
            Vec3::new(0.0, 0.0, 1.0),
            10.0,
        )
        .expect("ray should hit the block");
        assert_eq!(hit.position, [0, 10, 4]);
        assert_eq!(hit.normal, [0, 0, -1]);
        assert!(hit.distance > 3.4 && hit.distance < 3.6);

        assert!(raycast(
            &world,
            Vec3::new(0.5, 10.5, 0.5),
            Vec3::new(0.0, 1.0, 0.0),
            10.0
        )
        .is_none());
    }

    #[test]
    fn game_place_and_break_block() {
        let mut world = World::empty(11);
        world.insert_chunk(Chunk::new(0, 0));
        world.set_block(0, 12, 4, Block::Stone);
        let mut game = Game {
            world,
            player: Player::new(0.5, 11.0, 0.5),
            input: Input::default(),
            selected_block: Block::Planks,
            sensitivity: 1.0,
            time: 0.0,
        };
        game.player.on_ground = true;
        assert_eq!(game.place_block(), Some([0, 12, 3]));
        assert_eq!(game.world.get_block(0, 12, 3), Block::Planks);
        assert_eq!(game.break_block(), Some([0, 12, 3]));
        assert_eq!(game.world.get_block(0, 12, 3), Block::Air);
    }

    #[test]
    fn game_new_spawns_on_solid_ground() {
        let mut game = Game::new(1234);
        for _ in 0..120 {
            game.update(1.0 / 60.0);
        }
        assert!(game.player.on_ground);
        let below = game.world.get_block(
            game.player.position.x.floor() as i32,
            (game.player.position.y - 0.1).floor() as i32,
            game.player.position.z.floor() as i32,
        );
        assert!(below.is_solid(), "block under player: {below:?}");
        assert!(!game.player.collides_with_world(&game.world, game.player.position));
    }

    #[test]
    fn look_math_is_consistent() {
        let mut p = Player::new(0.0, 0.0, 0.0);
        p.yaw = 0.0;
        p.pitch = 0.0;
        let f = p.look_dir();
        assert!((f.z - 1.0).abs() < 1e-5);
        p.yaw = std::f32::consts::FRAC_PI_2;
        let f = p.look_dir();
        assert!((f.x + 1.0).abs() < 1e-5); // yaw 90 looks toward -X
        p.apply_look(0.0, 100000.0, 1.0);
        assert!(p.pitch <= 89.5_f32.to_radians() + 1e-4);
    }

    #[test]
    fn game_from_save_reads_level_dat() {
        let unique = format!(
            "enigma-test-save-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(dir.join("region")).unwrap();
        let data = compound(vec![(
            "Data",
            compound(vec![
                ("LevelName", Value::String("Test Dunyam".into())),
                ("SpawnX", Value::Int(5)),
                ("SpawnY", Value::Int(70)),
                ("SpawnZ", Value::Int(-3)),
                ("RandomSeed", Value::Long(123456789)),
            ]),
        )]);
        let encoded = crate::nbt::encode_root("", &data);
        let gz = crate::nbt::compress_gzip(&encoded).unwrap();
        std::fs::write(dir.join("level.dat"), gz).unwrap();

        let game = Game::from_save(&dir).unwrap();
        assert_eq!(game.player.position.x, 5.5);
        assert_eq!(game.player.position.z, -2.5);
        assert!(game.player.position.y > 69.0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn matrix_projection_and_look_at() {
        let proj = Mat4::perspective(70f32.to_radians(), 16.0 / 9.0, 0.1, 1000.0);
        let view = Mat4::look_at(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), Vec3::UP);
        let vp = proj.multiply(&view);
        let clip = vp.transform_vec4(Vec3::new(0.0, 0.0, 10.0));
        assert!(clip[3] > 0.0, "point in front of camera should have w > 0");
        assert!(clip[0].abs() < 1e-4 && clip[1].abs() < 1e-4);
        // A point behind the camera.
        let behind = vp.transform_vec4(Vec3::new(0.0, 0.0, -10.0));
        assert!(behind[3] < 0.0);
    }
}
