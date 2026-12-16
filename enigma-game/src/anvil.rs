//! Minecraft save loading: `level.dat` and Anvil region files (`.mca`).
//!
//! Supports the modern (1.18+) `block_states` palette layout and the older
//! `Blocks` byte-array layout. Blocks are mapped onto the small `Block` table
//! that the native renderer knows; unknown blocks become air for now.

use crate::block::Block;
use crate::chunk::Chunk;
use crate::nbt::{self, Value};
use crate::world::World;

const SECTOR: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct LevelInfo {
    pub name: String,
    pub spawn_x: i32,
    pub spawn_y: i32,
    pub spawn_z: i32,
    pub seed: i64,
}

/// Reads the gzip-compressed `level.dat`.
pub fn read_level_dat(gzip: &[u8]) -> Result<LevelInfo, String> {
    let (_, root) = nbt::parse_gzip(gzip)?;
    let data = root.get("Data").ok_or("level.dat: Data yok")?;
    Ok(LevelInfo {
        name: data
            .get("LevelName")
            .and_then(Value::as_str)
            .unwrap_or("World")
            .to_string(),
        spawn_x: data.get("SpawnX").and_then(Value::as_i32).unwrap_or(0),
        spawn_y: data.get("SpawnY").and_then(Value::as_i32).unwrap_or(64),
        spawn_z: data.get("SpawnZ").and_then(Value::as_i32).unwrap_or(0),
        seed: data.get("RandomSeed").and_then(Value::as_i64).unwrap_or(0),
    })
}

/// Maps a vanilla block name to a block in the native table.
pub fn block_from_name(name: &str) -> Block {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    match n {
        "stone" | "granite" | "diorite" | "andesite" | "polished_granite"
        | "polished_diorite" | "polished_andesite" | "deepslate" | "cobbled_deepslate"
        | "tuff" | "calcite" | "dripstone_block" | "basalt" | "smooth_basalt"
        | "blackstone" | "netherrack" | "end_stone" | "stone_bricks" | "bricks" => Block::Stone,
        "dirt" | "coarse_dirt" | "rooted_dirt" | "podzol" | "mud" | "gravel" | "clay"
        | "farmland" | "dirt_path" | "mycelium" | "soul_sand" | "soul_soil" => Block::Dirt,
        "grass_block" | "moss_block" => Block::Grass,
        "sand" | "red_sand" | "sandstone" | "red_sandstone" | "smooth_sandstone"
        | "cut_sandstone" | "suspicious_sand" => Block::Sand,
        "water" | "bubble_column" | "flowing_water" => Block::Water,
        "bedrock" => Block::Bedrock,
        "glass" | "glass_pane" | "tinted_glass" => Block::Glass,
        "cobblestone" | "mossy_cobblestone" => Block::Cobblestone,
        "snow" | "snow_block" | "powder_snow" => Block::Sand,
        _ => {
            if n.ends_with("_log") || n.ends_with("_wood") || n.ends_with("_stem") || n.ends_with("_hyphae") {
                Block::Wood
            } else if n.ends_with("_leaves") {
                Block::Leaves
            } else if n.ends_with("_planks") {
                Block::Planks
            } else {
                Block::Air
            }
        }
    }
}

fn legacy_block(id: u16) -> Block {
    match id {
        0 => Block::Air,
        1 => Block::Stone,
        2 => Block::Grass,
        3 => Block::Dirt,
        4 => Block::Cobblestone,
        5 => Block::Planks,
        7 => Block::Bedrock,
        8 | 9 => Block::Water,
        12 => Block::Sand,
        13 => Block::Dirt,
        14 => Block::Stone,
        15 => Block::Stone,
        16 => Block::Stone,
        17 => Block::Wood,
        18 => Block::Leaves,
        20 => Block::Glass,
        24 => Block::Sand,
        35 => Block::Sand,
        41 | 42 | 57 => Block::Stone,
        73 | 74 | 97 => Block::Stone,
        78 | 80 => Block::Sand,
        79 => Block::Glass,
        82 => Block::Dirt,
        89 | 91 | 92 => Block::Sand,
        98 => Block::Stone,
        110 | 121 | 153 => Block::Stone,
        159 => Block::Sand,
        161 => Block::Leaves,
        162 => Block::Wood,
        _ => Block::Air,
    }
}

fn read_u32_be(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn read_i32_be(data: &[u8], at: usize) -> i32 {
    read_u32_be(data, at) as i32
}

/// Reads all chunks in one region file. Returns `(chunk_x, chunk_z, nbt_root)`.
pub fn decode_region(
    data: &[u8],
    region_x: i32,
    region_z: i32,
) -> Result<Vec<(i32, i32, Value)>, String> {
    if data.len() < 2 * SECTOR {
        return Err("region: dosya cok kucuk".into());
    }
    let mut out = Vec::new();
    for i in 0..1024usize {
        let entry = read_u32_be(data, i * 4);
        let sector = (entry >> 8) as usize;
        let count = (entry & 0xff) as usize;
        if sector < 2 || count == 0 {
            continue;
        }
        let pos = sector * SECTOR;
        if pos + 5 > data.len() {
            continue;
        }
        let length = read_i32_be(data, pos);
        if length <= 0 {
            continue;
        }
        let length = length as usize;
        if pos + 4 + length > data.len() {
            continue;
        }
        let compression = data[pos + 4];
        let payload = &data[pos + 5..pos + 4 + length];
        let raw = match compression {
            1 => nbt::decompress_gzip(payload),
            2 => nbt::decompress_zlib(payload),
            3 => Ok(payload.to_vec()),
            _ => continue,
        };
        let Ok(raw) = raw else { continue };
        let Ok((_, root)) = nbt::parse_root(&raw) else {
            continue;
        };
        let local_x = (i % 32) as i32;
        let local_z = (i / 32) as i32;
        out.push((region_x * 32 + local_x, region_z * 32 + local_z, root));
    }
    Ok(out)
}

fn palette_bits(len: usize) -> usize {
    let mut bits = 1usize;
    while (1usize << bits) < len {
        bits += 1;
    }
    bits.max(4)
}

fn palette_index(data: &[i64], bits: usize, index: usize) -> usize {
    if data.is_empty() || bits == 0 || bits > 32 {
        return 0;
    }
    let per_long = 64 / bits;
    let long_index = index / per_long;
    if long_index >= data.len() {
        return 0;
    }
    let shift = (index % per_long) * bits;
    let mask = (1u64 << bits) - 1;
    (((data[long_index] as u64) >> shift) & mask) as usize
}

fn section_position(index: usize) -> (usize, usize, usize) {
    let x = index % 16;
    let z = (index / 16) % 16;
    let y = index / 256;
    (x, y, z)
}

fn load_section(chunk: &mut Chunk, section: &Value) -> bool {
    let y = section.get("Y").and_then(Value::as_i32).unwrap_or(0);
    if !(0..=15).contains(&y) {
        return false;
    }
    let base_y = (y * 16) as usize;
    let mut any = false;

    if let Some(states) = section.get("block_states") {
        let palette: Vec<Block> = states
            .get("palette")
            .and_then(Value::as_list)
            .map(|list| {
                list.iter()
                    .map(|entry| {
                        let name = entry
                            .get("Name")
                            .and_then(Value::as_str)
                            .unwrap_or("minecraft:air");
                        block_from_name(name)
                    })
                    .collect()
            })
            .unwrap_or_default();
        if palette.is_empty() {
            return false;
        }
        let data = states.get("data").and_then(Value::as_longs);
        let bits = palette_bits(palette.len());
        for index in 0..4096usize {
            let pidx = match data {
                Some(longs) => palette_index(longs, bits, index),
                None => 0,
            };
            let block = palette.get(pidx).copied().unwrap_or(Block::Air);
            if block != Block::Air {
                let (x, ly, z) = section_position(index);
                chunk.set(x, base_y + ly, z, block);
                any = true;
            }
        }
    } else if let Some(blocks) = section.get("Blocks").and_then(Value::as_bytes) {
        let add = section.get("Add").and_then(Value::as_bytes);
        for index in 0..4096usize.min(blocks.len()) {
            let mut id = blocks[index] as u16;
            if let Some(add_bytes) = add {
                if index / 2 < add_bytes.len() {
                    let nibble = add_bytes[index / 2];
                    let extra = if index % 2 == 0 {
                        nibble & 0x0f
                    } else {
                        nibble >> 4
                    };
                    id |= (extra as u16) << 8;
                }
            }
            let block = legacy_block(id);
            if block != Block::Air {
                let (x, ly, z) = section_position(index);
                chunk.set(x, base_y + ly, z, block);
                any = true;
            }
        }
    }
    any
}

/// Loads one chunk's NBT (root compound of the chunk) into `world`.
pub fn load_chunk(world: &mut World, cx: i32, cz: i32, root: &Value) -> bool {
    let body = root.get("Level").unwrap_or(root);
    let sections = body
        .get("sections")
        .or_else(|| body.get("Sections"))
        .and_then(Value::as_list);
    let mut chunk = Chunk::new(cx, cz);
    let mut any = false;
    if let Some(list) = sections {
        for section in list {
            if load_section(&mut chunk, section) {
                any = true;
            }
        }
    }
    world.insert_chunk(chunk);
    any
}

/// Reads one `.mca` region file and inserts its chunks into `world`.
pub fn load_region(
    world: &mut World,
    data: &[u8],
    region_x: i32,
    region_z: i32,
) -> Result<usize, String> {
    let chunks = decode_region(data, region_x, region_z)?;
    let mut loaded = 0;
    for (cx, cz, root) in chunks {
        load_chunk(world, cx, cz, &root);
        loaded += 1;
    }
    Ok(loaded)
}

/// File name of a region file for region coordinates, e.g. `r.-1.2.mca`.
pub fn region_name(region_x: i32, region_z: i32) -> String {
    format!("r.{region_x}.{region_z}.mca")
}

/// Parses region coordinates from a region file name.
pub fn parse_region_name(name: &str) -> Option<(i32, i32)> {
    let stem = name.strip_suffix(".mca")?;
    let parts: Vec<&str> = stem.split('.').collect();
    if parts.len() != 3 || parts[0] != "r" {
        return None;
    }
    Some((parts[1].parse().ok()?, parts[2].parse().ok()?))
}

/// Reads a world folder (`level.dat` + `region/*.mca`) into the native world.
pub fn load_world_from_dir(dir: &std::path::Path) -> Result<(World, LevelInfo), String> {
    let level_path = dir.join("level.dat");
    let gzip = std::fs::read(&level_path)
        .map_err(|e| format!("level.dat okunamadi: {e}"))?;
    let info = read_level_dat(&gzip)?;
    let mut world = World::empty(info.seed as u64);
    let region_dir = dir.join("region");
    if region_dir.is_dir() {
        for entry in std::fs::read_dir(&region_dir)
            .map_err(|e| format!("region klasoru okunamadi: {e}"))?
        {
            let entry = match entry {
                Ok(value) => value,
                Err(_) => continue,
            };
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("mca") {
                continue;
            }
            let Some((region_x, region_z)) = path
                .file_name()
                .and_then(|s| s.to_str())
                .and_then(parse_region_name)
            else {
                continue;
            };
            if let Ok(data) = std::fs::read(&path) {
                let _ = load_region(&mut world, &data, region_x, region_z);
            }
        }
    }
    Ok((world, info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn compound(pairs: Vec<(&str, Value)>) -> Value {
        let mut map = HashMap::new();
        for (k, v) in pairs {
            map.insert(k.to_string(), v);
        }
        Value::Compound(map)
    }

    #[test]
    fn level_dat_reads_gzip_nbt() {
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
        let encoded = nbt::encode_root("", &data);
        let gz = nbt::compress_gzip(&encoded).unwrap();
        let info = read_level_dat(&gz).unwrap();
        assert_eq!(info.name, "Test Dunyam");
        assert_eq!(info.spawn_x, 5);
        assert_eq!(info.spawn_y, 70);
        assert_eq!(info.spawn_z, -3);
        assert_eq!(info.seed, 123456789);
        // Also round-trips through raw NBT parse.
        let (_, root) = nbt::parse_root(&encoded).unwrap();
        assert_eq!(root.get("Data").and_then(|d| d.get("SpawnX")).and_then(Value::as_i32), Some(5));
    }

    fn region_file(chunks: &[(i32, i32, &Value)]) -> Vec<u8> {
        // Simple writer for tests: one sector per chunk, starting at sector 2.
        let mut header = vec![0u8; SECTOR * 2];
        let mut body = Vec::new();
        let mut next_sector = 2usize;
        for (local_x, local_z, root) in chunks {
            let encoded = nbt::encode_root("", root);
            let compressed = nbt::compress_zlib(&encoded).unwrap();
            let mut record = Vec::new();
            record.extend_from_slice(&((compressed.len() + 1) as i32).to_be_bytes());
            record.push(2); // zlib
            record.extend_from_slice(&compressed);
            while record.len() % SECTOR != 0 {
                record.push(0);
            }
            let sectors = record.len() / SECTOR;
            let index = (*local_x as usize) + (*local_z as usize) * 32;
            let entry = ((next_sector as u32) << 8) | (sectors as u32);
            header[index * 4..index * 4 + 4].copy_from_slice(&entry.to_be_bytes());
            body.extend_from_slice(&record);
            next_sector += sectors;
        }
        header.extend_from_slice(&body);
        header
    }

    #[test]
    fn modern_region_section_loads_blocks() {
        // Palette: 0 = stone, 1 = air. 4 bits per entry, 16 per long.
        // 4 bits per entry, 16 entries per long: index 0 = 1 (air), rest = 0 (stone).
        let mut longs = vec![0i64; 256];
        longs[0] = 1;
        let palette = Value::List(vec![
            compound(vec![("Name", Value::String("minecraft:stone".into()))]),
            compound(vec![("Name", Value::String("minecraft:air".into()))]),
        ]);
        let states = compound(vec![
            ("palette", palette),
            ("data", Value::LongArray(longs)),
        ]);
        let section = compound(vec![
            ("Y", Value::Byte(4)),
            ("block_states", states),
        ]);
        let root = compound(vec![
            ("DataVersion", Value::Int(3953)),
            ("sections", Value::List(vec![section])),
            ("Status", Value::String("minecraft:full".into())),
        ]);
        let region = region_file(&[(0, 0, &root)]);
        let mut world = World::empty(0);
        let loaded = load_region(&mut world, &region, 0, 0).unwrap();
        assert_eq!(loaded, 1);
        // Section Y=4 -> y 64..79. index 0 -> air, index 1 -> stone.
        assert_eq!(world.get_block(0, 64, 0), Block::Air);
        assert_eq!(world.get_block(1, 64, 0), Block::Stone);
        assert_eq!(world.get_block(15, 64, 0), Block::Stone);
    }

    #[test]
    fn legacy_blocks_section_loads() {
        let mut blocks = vec![0u8; 4096];
        blocks[0] = 1; // stone at x=0,z=0,y=0
        blocks[256] = 3; // dirt at x=0,z=0,y=1
        let section = compound(vec![
            ("Y", Value::Byte(2)),
            ("Blocks", Value::ByteArray(blocks)),
        ]);
        let root = compound(vec![
            ("Level", compound(vec![("Sections", Value::List(vec![section]))])),
        ]);
        let mut world = World::empty(0);
        assert!(load_chunk(&mut world, 3, -2, &root));
        assert_eq!(world.get_block(48, 32, -32), Block::Stone);
        assert_eq!(world.get_block(48, 33, -32), Block::Dirt);
        assert_eq!(world.get_block(49, 32, -32), Block::Air);
    }

    #[test]
    fn block_names_map_to_native_blocks() {
        assert_eq!(block_from_name("minecraft:grass_block"), Block::Grass);
        assert_eq!(block_from_name("minecraft:oak_log"), Block::Wood);
        assert_eq!(block_from_name("minecraft:oak_leaves"), Block::Leaves);
        assert_eq!(block_from_name("minecraft:oak_planks"), Block::Planks);
        assert_eq!(block_from_name("minecraft:water"), Block::Water);
        assert_eq!(block_from_name("minecraft:unknown_thing"), Block::Air);
        assert_eq!(region_name(-1, 2), "r.-1.2.mca");
    }

    #[test]
    fn palette_index_packs_little_endian() {
        let data = vec![0x21i64, 0x43i64, 0x65i64, 0x87i64];
        assert_eq!(palette_index(&data, 4, 0), 1);
        assert_eq!(palette_index(&data, 4, 1), 2);
        assert_eq!(palette_index(&data, 4, 16), 3);
        assert_eq!(palette_index(&data, 4, 17), 4);
        assert_eq!(palette_index(&data, 4, 32), 5);
        assert_eq!(palette_index(&data, 4, 48), 7);
    }
}
