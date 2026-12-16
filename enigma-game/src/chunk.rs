//! Chunk storage: 16x16x16 sections stacked to y = 256.

use crate::block::Block;

pub const CHUNK_SIZE: i32 = 16;
pub const CHUNK_HEIGHT: i32 = 256;
pub const SECTION_COUNT: usize = (CHUNK_HEIGHT as usize) / (CHUNK_SIZE as usize);
pub const SECTION_VOLUME: usize = 16 * 16 * 16;

#[derive(Clone)]
pub struct Chunk {
    pub cx: i32,
    pub cz: i32,
    sections: Vec<Option<Box<[u16; SECTION_VOLUME]>>>,
}

impl Chunk {
    pub fn new(cx: i32, cz: i32) -> Self {
        Self {
            cx,
            cz,
            sections: (0..SECTION_COUNT).map(|_| None).collect(),
        }
    }

    fn index(x: usize, y: usize, z: usize) -> usize {
        x + z * 16 + y * 256
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> Block {
        if x >= 16 || y >= 256 || z >= 16 {
            return Block::Air;
        }
        let sy = y / 16;
        let Some(section) = &self.sections[sy] else {
            return Block::Air;
        };
        Block::from_id(section[Self::index(x, y % 16, z)])
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, block: Block) {
        if x >= 16 || y >= 256 || z >= 16 {
            return;
        }
        let sy = y / 16;
        if block == Block::Air && self.sections[sy].is_none() {
            return;
        }
        let section = self.sections[sy]
            .get_or_insert_with(|| Box::new([0u16; SECTION_VOLUME]));
        section[Self::index(x, y % 16, z)] = block.id();
    }

    /// True when a section has only air (skipped by the mesher).
    pub fn is_section_empty(&self, sy: usize) -> bool {
        match &self.sections[sy] {
            None => true,
            Some(section) => section.iter().all(|&id| id == 0),
        }
    }
}
