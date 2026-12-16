//! World: chunk map + a small deterministic terrain generator.
//!
//! This is the seed of the Java world format loader. The storage layout
//! (16x16x16 sections, Chunk keyed by chunk coordinates) already matches how
//! vanilla saves split world data, so a later step can load real region files
//! into the same structures.

use crate::block::Block;
use crate::chunk::{Chunk, CHUNK_HEIGHT, CHUNK_SIZE};
use std::collections::HashMap;

pub const WATER_LEVEL: i32 = 30;

pub struct World {
    pub seed: u64,
    /// When false, chunks start empty (used by tests and flat worlds).
    pub generate_terrain: bool,
    chunks: HashMap<(i32, i32), Chunk>,
}

impl World {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            generate_terrain: true,
            chunks: HashMap::new(),
        }
    }

    /// Empty world: no terrain is generated, blocks appear only via `set_block`.
    pub fn empty(seed: u64) -> Self {
        Self {
            seed,
            generate_terrain: false,
            chunks: HashMap::new(),
        }
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn chunk(&self, cx: i32, cz: i32) -> Option<&Chunk> {
        self.chunks.get(&(cx, cz))
    }

    /// Applies an edit to a loaded chunk (used when loading a save file).
    pub fn insert_chunk(&mut self, chunk: Chunk) {
        self.chunks.insert((chunk.cx, chunk.cz), chunk);
    }

    fn to_local(n: i32) -> (i32, usize) {
        (n.div_euclid(CHUNK_SIZE as i32), n.rem_euclid(CHUNK_SIZE as i32) as usize)
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> Block {
        if y < 0 || y >= CHUNK_HEIGHT {
            return Block::Air;
        }
        let (cx, lx) = Self::to_local(x);
        let (cz, lz) = Self::to_local(z);
        match self.chunks.get(&(cx, cz)) {
            Some(chunk) => chunk.get(lx, y as usize, lz),
            None => Block::Air,
        }
    }

    pub fn set_block(&mut self, x: i32, y: i32, z: i32, block: Block) {
        if y < 0 || y >= CHUNK_HEIGHT {
            return;
        }
        let (cx, lx) = Self::to_local(x);
        let (cz, lz) = Self::to_local(z);
        if !self.chunks.contains_key(&(cx, cz)) {
            let chunk = self.build_chunk(cx, cz);
            self.chunks.insert((cx, cz), chunk);
        }
        if let Some(chunk) = self.chunks.get_mut(&(cx, cz)) {
            chunk.set(lx, y as usize, lz, block);
        }
    }

    /// Loads (or generates) the chunk at chunk coordinates.
    pub fn ensure_chunk(&mut self, cx: i32, cz: i32) {
        if !self.chunks.contains_key(&(cx, cz)) {
            let chunk = self.build_chunk(cx, cz);
            self.chunks.insert((cx, cz), chunk);
        }
    }

    /// Loads a square of chunks around a center chunk.
    pub fn ensure_around(&mut self, center_cx: i32, center_cz: i32, radius: i32) {
        let r = radius.max(0);
        for dz in -r..=r {
            for dx in -r..=r {
                self.ensure_chunk(center_cx + dx, center_cz + dz);
            }
        }
    }

    fn build_chunk(&self, cx: i32, cz: i32) -> Chunk {
        let mut chunk = Chunk::new(cx, cz);
        if !self.generate_terrain {
            return chunk;
        }
        let base_x = cx * CHUNK_SIZE;
        let base_z = cz * CHUNK_SIZE;
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let wx = base_x + x;
                let wz = base_z + z;
                let height = height_at(self.seed, wx, wz).clamp(1, CHUNK_HEIGHT - 2);
                for y in 0..=height {
                    let block = if y == 0 {
                        Block::Bedrock
                    } else if y < height - 3 {
                        Block::Stone
                    } else if y < height {
                        Block::Dirt
                    } else if height <= WATER_LEVEL + 1 {
                        Block::Sand
                    } else {
                        Block::Grass
                    };
                    chunk.set(x as usize, y as usize, z as usize, block);
                }
                for y in (height + 1)..=WATER_LEVEL {
                    chunk.set(x as usize, y as usize, z as usize, Block::Water);
                }
            }
        }
        chunk
    }

    /// Highest y that holds a solid block at this column, or -1 if none.
    pub fn surface_height(&self, x: i32, z: i32) -> i32 {
        for y in (0..CHUNK_HEIGHT).rev() {
            if self.get_block(x, y, z).is_solid() {
                return y;
            }
        }
        -1
    }
}

/// Deterministic hash of a lattice point to [0, 1).
fn hash2(seed: u64, x: i64, z: i64) -> f32 {
    let mut h = seed
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    ((h >> 40) as f32) / ((1u64 << 24) as f32)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn value_noise(seed: u64, x: f32, z: f32) -> f32 {
    let xi = x.floor();
    let zi = z.floor();
    let tx = smooth(x - xi);
    let tz = smooth(z - zi);
    let (x0, z0) = (xi as i64, zi as i64);
    let v00 = hash2(seed, x0, z0);
    let v10 = hash2(seed, x0 + 1, z0);
    let v01 = hash2(seed, x0, z0 + 1);
    let v11 = hash2(seed, x0 + 1, z0 + 1);
    let top = v00 + (v10 - v00) * tx;
    let bottom = v01 + (v11 - v01) * tx;
    top + (bottom - top) * tz
}

/// Terrain height at a world column. Deterministic for a given seed.
pub fn height_at(seed: u64, x: i32, z: i32) -> i32 {
    let nx = x as f32;
    let nz = z as f32;
    let hills = value_noise(seed, nx / 64.0, nz / 64.0);
    let detail = value_noise(seed ^ 0x1234_5678, nx / 16.0, nz / 16.0);
    (32.0 + hills * 24.0 + detail * 6.0) as i32
}
