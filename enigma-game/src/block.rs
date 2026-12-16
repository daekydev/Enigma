//! Block registry: the first slice of the Minecraft block table.
//!
//! IDs follow the classic Java block order so later a full registry read from
//! the vanilla data can replace this table without changing callers.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Block {
    Air = 0,
    Stone = 1,
    Dirt = 2,
    Grass = 3,
    Sand = 4,
    Wood = 5,
    Leaves = 6,
    Water = 7,
    Bedrock = 8,
    Glass = 9,
    Cobblestone = 10,
    Planks = 11,
}

impl Block {
    pub fn from_id(id: u16) -> Self {
        match id {
            0 => Block::Air,
            1 => Block::Stone,
            2 => Block::Dirt,
            3 => Block::Grass,
            4 => Block::Sand,
            5 => Block::Wood,
            6 => Block::Leaves,
            7 => Block::Water,
            8 => Block::Bedrock,
            9 => Block::Glass,
            10 => Block::Cobblestone,
            11 => Block::Planks,
            _ => Block::Air,
        }
    }

    pub fn id(self) -> u16 {
        self as u16
    }

    pub fn name(self) -> &'static str {
        match self {
            Block::Air => "air",
            Block::Stone => "stone",
            Block::Dirt => "dirt",
            Block::Grass => "grass_block",
            Block::Sand => "sand",
            Block::Wood => "oak_log",
            Block::Leaves => "oak_leaves",
            Block::Water => "water",
            Block::Bedrock => "bedrock",
            Block::Glass => "glass",
            Block::Cobblestone => "cobblestone",
            Block::Planks => "oak_planks",
        }
    }

    /// Blocks the player cannot walk through.
    pub fn is_solid(self) -> bool {
        !matches!(self, Block::Air | Block::Water)
    }

    /// Blocks that fully hide the face of the neighbour behind them.
    pub fn is_opaque(self) -> bool {
        !matches!(self, Block::Air | Block::Water | Block::Glass | Block::Leaves)
    }

    /// Blocks that are drawn with alpha and need both faces.
    pub fn is_transparent(self) -> bool {
        matches!(self, Block::Air | Block::Water | Block::Glass | Block::Leaves)
    }

    /// Index of the texture in the block atlas. A zero atlas is a placeholder
    /// until the vanilla asset loader maps these to real texture names.
    pub fn texture_layer(self, face: Face) -> u16 {
        match self {
            Block::Air => 0,
            Block::Stone => 1,
            Block::Dirt => 2,
            Block::Grass => match face {
                Face::PosY => 3,
                Face::NegY => 2,
                _ => 4,
            },
            Block::Sand => 5,
            Block::Wood => match face {
                Face::PosY | Face::NegY => 7,
                _ => 6,
            },
            Block::Leaves => 8,
            Block::Water => 9,
            Block::Bedrock => 10,
            Block::Glass => 11,
            Block::Cobblestone => 12,
            Block::Planks => 13,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    NegY,
    PosY,
    NegX,
    PosX,
    NegZ,
    PosZ,
}

pub const FACE_ORDER: [Face; 6] = [
    Face::PosX,
    Face::NegX,
    Face::PosY,
    Face::NegY,
    Face::PosZ,
    Face::NegZ,
];

impl Face {
    /// Outward normal of the face, one block step from the source block.
    pub fn normal(self) -> [i32; 3] {
        match self {
            Face::NegX => [-1, 0, 0],
            Face::PosX => [1, 0, 0],
            Face::NegY => [0, -1, 0],
            Face::PosY => [0, 1, 0],
            Face::NegZ => [0, 0, -1],
            Face::PosZ => [0, 0, 1],
        }
    }
}
