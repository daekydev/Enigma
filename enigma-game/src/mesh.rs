//! Chunk mesher: turns block data into triangles with hidden faces culled.

use crate::block::{Block, Face, FACE_ORDER};
use crate::chunk::{CHUNK_HEIGHT, CHUNK_SIZE};
use crate::world::World;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Texture index in the block atlas.
    pub layer: f32,
}

#[derive(Default, Clone, Debug)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.vertices.len() / 3
    }
}

struct FaceQuad {
    corners: [[f32; 3]; 4],
    uvs: [[f32; 2]; 4],
}

/// Corners are counter-clockwise when seen from outside the block.
fn face_quad(face: Face) -> FaceQuad {
    let (corners, uvs) = match face {
        Face::PosX => (
            [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
        Face::NegX => (
            [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
        Face::PosY => (
            [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
        Face::NegY => (
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
        Face::PosZ => (
            [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
        Face::NegZ => (
            [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
    };
    FaceQuad { corners, uvs }
}

fn should_draw(block: Block, neighbor: Block) -> bool {
    if block.is_transparent() {
        neighbor != block && !neighbor.is_opaque()
    } else {
        !neighbor.is_opaque()
    }
}

/// Builds the mesh for one chunk. The world must already have this chunk and
/// its neighbours loaded so faces at chunk borders cull correctly.
pub fn mesh_chunk(world: &World, cx: i32, cz: i32) -> Mesh {
    let mut mesh = Mesh::default();
    let Some(chunk) = world.chunk(cx, cz) else {
        return mesh;
    };
    let base_x = cx * CHUNK_SIZE;
    let base_z = cz * CHUNK_SIZE;

    for y in 0..CHUNK_HEIGHT {
        let sy = (y as usize) / 16;
        if chunk.is_section_empty(sy) {
            continue;
        }
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let block = chunk.get(x as usize, y as usize, z as usize);
                if block == Block::Air {
                    continue;
                }
                let wx = base_x + x;
                let wz = base_z + z;
                for face in FACE_ORDER {
                    let n = face.normal();
                    let neighbor = world.get_block(wx + n[0], y + n[1], wz + n[2]);
                    if !should_draw(block, neighbor) {
                        continue;
                    }
                    push_face(&mut mesh, face, wx as f32, y as f32, wz as f32, block);
                }
            }
        }
    }
    mesh
}

fn push_face(mesh: &mut Mesh, face: Face, bx: f32, by: f32, bz: f32, block: Block) {
    let quad = face_quad(face);
    let normal = face.normal();
    let layer = block.texture_layer(face) as f32;
    let vertex = |i: usize| {
        let c = quad.corners[i];
        let uv = quad.uvs[i];
        Vertex {
            pos: [bx + c[0], by + c[1], bz + c[2]],
            normal: [normal[0] as f32, normal[1] as f32, normal[2] as f32],
            uv,
            layer,
        }
    };
    let (v0, v1, v2, v3) = (vertex(0), vertex(1), vertex(2), vertex(3));
    mesh.vertices.extend([v0, v1, v2, v0, v2, v3]);
}
