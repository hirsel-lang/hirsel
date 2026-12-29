use std::{fs, path::Path};

pub const CHUNK_VOXELS: usize = 32 * 32 * 32;
pub const CORPUS_CHUNKS: usize = 256;
pub const BOUNDARY_CHUNKS: usize = 64;
pub const CAT_CHUNKS: usize = 64;
pub const SEED: u64 = 0x564f_584d;

// Material IDs shared identically between Hirsel and Rust drivers.
pub const MAT_AIR: u8 = 0;
pub const MAT_BEDROCK: u8 = 1;
pub const MAT_STONE: u8 = 2;
pub const MAT_DIRT: u8 = 3;
pub const MAT_GRASS: u8 = 4;
pub const MAT_SAND: u8 = 5;
pub const MAT_SNOW: u8 = 6;
pub const MAT_GRANITE: u8 = 7;
pub const MAT_OAK_LOG: u8 = 8;
pub const MAT_FOLIAGE: u8 = 9;
pub const MAT_BRICK: u8 = 10;
pub const MAT_IRON_ORE: u8 = 11;
pub const MAT_GOLD_ORE: u8 = 12;
pub const MAT_GLOWSTONE: u8 = 13; // emissive
pub const MAT_TERRACOTTA: u8 = 14; // tint 3
pub const MAT_MOSSY: u8 = 15; // tint 5
// Transparent materials (16..=20)
pub const MAT_WATER: u8 = 16; // tint 1
pub const MAT_GLASS: u8 = 17;
pub const MAT_ICE: u8 = 18; // tint 2
pub const MAT_STAINED_GLASS: u8 = 19; // tint 7
pub const MAT_CRYSTAL: u8 = 20; // emissive, tint 11

#[inline]
pub fn is_transparent(mat: u8) -> bool {
    (16..=20).contains(&mat)
}

#[inline]
pub fn is_emissive(mat: u8) -> bool {
    mat == MAT_GLOWSTONE || mat == MAT_CRYSTAL
}

#[inline]
pub fn tint_id(mat: u8) -> u8 {
    match mat {
        MAT_TERRACOTTA => 3,
        MAT_MOSSY => 5,
        MAT_WATER => 1,
        MAT_ICE => 2,
        MAT_STAINED_GLASS => 7,
        MAT_CRYSTAL => 11,
        _ => 0,
    }
}

#[inline]
pub fn mat_index(x: usize, y: usize, z: usize) -> usize {
    (y << 10) | (x << 5) | z
}

pub fn chunk_coord(idx: usize) -> [i32; 3] {
    let cat = (idx / CAT_CHUNKS) as i32;
    let local = idx % CAT_CHUNKS;
    let lx = (local & 3) as i32;
    let ly = ((local >> 2) & 3) as i32;
    let lz = ((local >> 4) & 3) as i32;
    [cat * 10 + lx, ly, lz]
}

pub fn boundary_coord(idx: usize) -> [i32; 3] {
    let lx = (idx & 3) as i32;
    let ly = ((idx >> 2) & 3) as i32;
    let lz = ((idx >> 4) & 3) as i32;
    [lx, ly, lz]
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[inline]
fn hash3(x: i32, y: i32, z: i32, salt: u64) -> u64 {
    let mut h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (y as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ (z as u64).wrapping_mul(0x94d0_49bb_1331_11eb)
        ^ salt;
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

#[inline]
fn smoothstep(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

fn value_noise_2d(x: f64, z: f64, salt: u64) -> f64 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = smoothstep(x - ix as f64);
    let fz = smoothstep(z - iz as f64);
    let n = |a: i32, b: i32| -> f64 {
        ((hash3(a, 0, b, salt) >> 40) as f64) * (1.0 / ((1u64 << 24) as f64))
    };
    let v00 = n(ix, iz);
    let v10 = n(ix + 1, iz);
    let v01 = n(ix, iz + 1);
    let v11 = n(ix + 1, iz + 1);
    let a = v00 + (v10 - v00) * fx;
    let b = v01 + (v11 - v01) * fx;
    a + (b - a) * fz
}

fn value_noise_3d(x: f64, y: f64, z: f64, salt: u64) -> f64 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = smoothstep(x - ix as f64);
    let fy = smoothstep(y - iy as f64);
    let fz = smoothstep(z - iz as f64);
    let n = |a: i32, b: i32, c: i32| -> f64 {
        ((hash3(a, b, c, salt) >> 40) as f64) * (1.0 / ((1u64 << 24) as f64))
    };
    let c000 = n(ix, iy, iz);
    let c100 = n(ix + 1, iy, iz);
    let c010 = n(ix, iy + 1, iz);
    let c110 = n(ix + 1, iy + 1, iz);
    let c001 = n(ix, iy, iz + 1);
    let c101 = n(ix + 1, iy, iz + 1);
    let c011 = n(ix, iy + 1, iz + 1);
    let c111 = n(ix + 1, iy + 1, iz + 1);
    let x00 = c000 + (c100 - c000) * fx;
    let x10 = c010 + (c110 - c010) * fx;
    let x01 = c001 + (c101 - c001) * fx;
    let x11 = c011 + (c111 - c011) * fx;
    let y0 = x00 + (x10 - x00) * fy;
    let y1 = x01 + (x11 - x01) * fy;
    y0 + (y1 - y0) * fz
}

fn gen_terrain_chunk(out: &mut [u8], lx: i32, ly: i32, lz: i32, salt: u64) {
    let ox = lx * 32;
    let oy = ly * 32;
    let oz = lz * 32;
    for x in 0..32 {
        let wx = ox + x as i32;
        for z in 0..32 {
            let wz = oz + z as i32;
            let biome = value_noise_2d(wx as f64 / 48.0, wz as f64 / 48.0, salt ^ 0x1111);
            let h1 = value_noise_2d(wx as f64 / 32.0, wz as f64 / 32.0, salt ^ 0x2222);
            let h2 = value_noise_2d(wx as f64 / 12.0, wz as f64 / 12.0, salt ^ 0x3333);
            let base_h = (36.0 + h1 * 48.0 + h2 * 16.0) as i32;
            let (top_mat, sub_mat) = if biome < 0.28 {
                (MAT_SAND, MAT_TERRACOTTA)
            } else if biome < 0.62 {
                (MAT_GRASS, MAT_DIRT)
            } else if biome < 0.82 {
                (MAT_MOSSY, MAT_GRANITE)
            } else {
                (MAT_SNOW, MAT_STONE)
            };
            for y in 0..32 {
                let wy = oy + y as i32;
                let mat = if wy <= 2 {
                    MAT_BEDROCK
                } else {
                    let overhang =
                        value_noise_3d(wx as f64 / 18.0, wy as f64 / 14.0, wz as f64 / 18.0, salt ^ 0x4444);
                    let cave =
                        value_noise_3d(wx as f64 / 13.0, wy as f64 / 11.0, wz as f64 / 13.0, salt ^ 0x5555);
                    let eff_h = base_h + if overhang > 0.68 { 14 } else { 0 };
                    let in_cave = wy > 6 && wy < eff_h - 2 && cave > 0.67;
                    if wy > eff_h || in_cave {
                        MAT_AIR
                    } else if wy == eff_h {
                        top_mat
                    } else if wy >= eff_h - 3 {
                        sub_mat
                    } else {
                        let ore = hash3(wx, wy, wz, salt ^ 0x6666) & 63;
                        if ore == 0 {
                            MAT_GOLD_ORE
                        } else if ore <= 2 {
                            MAT_IRON_ORE
                        } else if ore == 3 && wy < 28 {
                            MAT_GLOWSTONE
                        } else if (wy / 6) % 3 == 0 {
                            MAT_GRANITE
                        } else {
                            MAT_STONE
                        }
                    }
                };
                out[mat_index(x, y, z)] = mat;
            }
        }
    }
}

fn gen_noisy_chunk(out: &mut [u8], local: usize, rng: &mut Rng) {
    let mode = local % 4;
    let seed_salt = rng.next();
    for y in 0..32 {
        for x in 0..32 {
            for z in 0..32 {
                let h = hash3(x as i32, y as i32, z as i32, seed_salt);
                let mat = match mode {
                    0 => {
                        // Perturbed 3D checkerboard with multi-material variation.
                        let parity = (x ^ y ^ z) & 1;
                        if parity == 0 && (h & 7) != 0 {
                            1 + ((h >> 8) % 15) as u8
                        } else if parity == 1 && (h & 15) == 0 {
                            1 + ((h >> 12) % 15) as u8
                        } else {
                            MAT_AIR
                        }
                    }
                    1 => {
                        // Dense perforated foliage canopy with oak branches and glowstone berries.
                        let branch = ((x & 3) == 1 && (z & 3) == 1) || ((y & 3) == 2 && (x & 3) == 2);
                        if branch && (h & 3) != 0 {
                            MAT_OAK_LOG
                        } else if (h & 15) < 8 {
                            if (h & 63) == 0 {
                                MAT_GLOWSTONE
                            } else {
                                MAT_FOLIAGE
                            }
                        } else {
                            MAT_AIR
                        }
                    }
                    2 => {
                        // Fine 3D lattice / micro-staircase stressing all 8-bit AO corner patterns.
                        let rib = ((x + y) % 3 == 0) ^ ((y + z) % 3 == 0) ^ ((x + z) % 2 == 0);
                        if rib && (h & 7) < 6 {
                            let pal = [MAT_STONE, MAT_BRICK, MAT_TERRACOTTA, MAT_MOSSY, MAT_GRANITE];
                            pal[((h >> 6) as usize) % pal.len()]
                        } else {
                            MAT_AIR
                        }
                    }
                    _ => {
                        // 50% IID high-frequency noise across 8 opaque materials.
                        if (h & 1) == 0 {
                            1 + ((h >> 4) % 8) as u8
                        } else {
                            MAT_AIR
                        }
                    }
                };
                out[mat_index(x, y, z)] = mat;
            }
        }
    }
}

fn gen_transparent_chunk(out: &mut [u8], lx: i32, ly: i32, lz: i32, salt: u64) {
    let ox = lx * 32;
    let oy = ly * 32;
    let oz = lz * 32;
    let sea_level = 64;
    for x in 0..32 {
        let wx = ox + x as i32;
        for z in 0..32 {
            let wz = oz + z as i32;
            let h1 = value_noise_2d(wx as f64 / 26.0, wz as f64 / 26.0, salt ^ 0x7777);
            let h2 = value_noise_2d(wx as f64 / 10.0, wz as f64 / 10.0, salt ^ 0x8888);
            let terrain_h = (32.0 + h1 * 44.0 + h2 * 14.0) as i32;
            let in_tower = (wx % 20).abs() < 8 && (wz % 20).abs() < 8;
            let on_tower_wall =
                in_tower && ((wx % 20).abs() == 7 || (wz % 20).abs() == 7 || (wx % 20) == 0 || (wz % 20) == 0);
            for y in 0..32 {
                let wy = oy + y as i32;
                let mat = if wy <= terrain_h {
                    if wy == terrain_h && wy <= sea_level {
                        MAT_SAND
                    } else if wy == terrain_h {
                        MAT_GRASS
                    } else if wy >= terrain_h - 2 {
                        MAT_DIRT
                    } else {
                        MAT_STONE
                    }
                } else if wy <= sea_level {
                    if wy == sea_level && ((wx + wz) & 7) < 3 {
                        MAT_ICE
                    } else {
                        MAT_WATER
                    }
                } else if on_tower_wall && wy < sea_level + 36 {
                    if (wy - sea_level) % 6 == 0 || ((wx + wz) & 3) == 0 {
                        MAT_BRICK
                    } else if (wy + wx) % 5 == 0 {
                        MAT_STAINED_GLASS
                    } else if (wy + wz) % 9 == 0 {
                        MAT_CRYSTAL
                    } else {
                        MAT_GLASS
                    }
                } else if in_tower && wy == sea_level + 36 {
                    MAT_GLASS
                } else {
                    MAT_AIR
                };
                out[mat_index(x, y, z)] = mat;
            }
        }
    }
}

fn gen_homogeneous_chunk(out: &mut [u8], local: usize) {
    let mat = if local < 24 {
        MAT_AIR
    } else if local < 56 {
        // 32 opaque solid chunks spanning materials 1..=15
        1 + ((local - 24) % 15) as u8
    } else {
        // 8 transparent solid chunks spanning materials 16..=20
        16 + ((local - 56) % 5) as u8
    };
    out.fill(mat);
}

fn gen_boundary_chunk(out: &mut [u8], case: usize) {
    out.fill(MAT_AIR);
    match case {
        0 => {} // completely empty
        1..=8 => {
            let b = case - 1;
            let x = if (b & 1) != 0 { 31 } else { 0 };
            let y = if (b & 2) != 0 { 31 } else { 0 };
            let z = if (b & 4) != 0 { 31 } else { 0 };
            out[mat_index(x, y, z)] = 1 + (b as u8);
        }
        9 => out[mat_index(15, 0, 15)] = MAT_STONE,
        10 => out[mat_index(15, 31, 15)] = MAT_GRASS,
        11 => out[mat_index(0, 15, 15)] = MAT_DIRT,
        12 => out[mat_index(31, 15, 15)] = MAT_SAND,
        13 => out[mat_index(15, 15, 0)] = MAT_BRICK,
        14 => out[mat_index(15, 15, 31)] = MAT_GLOWSTONE,
        15 => {
            for x in 0..32 {
                for z in 0..32 {
                    out[mat_index(x, 0, z)] = MAT_BEDROCK;
                }
            }
        }
        16 => {
            for x in 0..32 {
                for z in 0..32 {
                    out[mat_index(x, 31, z)] = MAT_GRASS;
                }
            }
        }
        17 => {
            for y in 0..32 {
                for z in 0..32 {
                    out[mat_index(0, y, z)] = MAT_STONE;
                }
            }
        }
        18 => {
            for y in 0..32 {
                for z in 0..32 {
                    out[mat_index(31, y, z)] = MAT_GRANITE;
                }
            }
        }
        19 => {
            for y in 0..32 {
                for x in 0..32 {
                    out[mat_index(x, y, 0)] = MAT_TERRACOTTA;
                }
            }
        }
        20 => {
            for y in 0..32 {
                for x in 0..32 {
                    out[mat_index(x, y, 31)] = MAT_MOSSY;
                }
            }
        }
        21 => {
            // Hollow outer shell
            for y in 0..32 {
                for x in 0..32 {
                    for z in 0..32 {
                        if x == 0 || x == 31 || y == 0 || y == 31 || z == 0 || z == 31 {
                            out[mat_index(x, y, z)] = MAT_STONE;
                        }
                    }
                }
            }
        }
        22 => {
            // Solid with single interior 1x1x1 air cavity
            out.fill(MAT_STONE);
            out[mat_index(16, 16, 16)] = MAT_AIR;
        }
        23 => {
            // Solid with 2x2x2 interior air cavity
            out.fill(MAT_GRANITE);
            for y in 15..17 {
                for x in 15..17 {
                    for z in 15..17 {
                        out[mat_index(x, y, z)] = MAT_AIR;
                    }
                }
            }
        }
        24..=35 => {
            // 12 chunk edges
            let e = case - 24;
            for t in 0..32 {
                let (x, y, z) = match e {
                    0 => (t, 0, 0),
                    1 => (t, 31, 0),
                    2 => (t, 0, 31),
                    3 => (t, 31, 31),
                    4 => (0, t, 0),
                    5 => (31, t, 0),
                    6 => (0, t, 31),
                    7 => (31, t, 31),
                    8 => (0, 0, t),
                    9 => (31, 0, t),
                    10 => (0, 31, t),
                    _ => (31, 31, t),
                };
                out[mat_index(x, y, z)] = 1 + (e as u8);
            }
        }
        36 => {
            // AO diagonal-only & side-gated corners on +Y/-Y/+X/-X/+Z/-Z
            for x in 8..16 {
                for z in 8..16 {
                    out[mat_index(x, 10, z)] = MAT_STONE;
                }
            }
            out[mat_index(9, 11, 9)] = MAT_BRICK; // diagonal occluder for (10,10,10)
            out[mat_index(12, 11, 10)] = MAT_BRICK; // side1
            out[mat_index(11, 11, 11)] = MAT_BRICK; // side2 -> both sides gate corner!
            out[mat_index(14, 11, 14)] = MAT_BRICK;
            out[mat_index(14, 11, 13)] = MAT_BRICK;
            out[mat_index(13, 11, 14)] = MAT_BRICK;
        }
        37..=42 => {
            // L-shape & inverted-L-shape greedy merge tests on all 6 axes
            let axis = case - 37;
            let pts = [
                (2, 2), (3, 2), (4, 2), (2, 3), // L-shape
                (8, 2), (7, 3), (8, 3), (9, 3), // inverted-L / T-shape
                (14, 4), (15, 4), (13, 5), (14, 5), (15, 5), // stair-step
            ];
            for &(u, v) in &pts {
                let (x, y, z) = match axis {
                    0 => (u, 15, v),
                    1 => (u, 0, v),
                    2 => (31, v, u),
                    3 => (0, v, u),
                    4 => (u, v, 31),
                    _ => (u, v, 0),
                };
                out[mat_index(x, y, z)] = MAT_TERRACOTTA;
            }
        }
        43 => {
            // Boundary face checkerboards on all 6 faces
            for a in 0..32 {
                for b in 0..32 {
                    if ((a ^ b) & 1) == 0 {
                        out[mat_index(a, 0, b)] = MAT_STONE;
                        out[mat_index(a, 31, b)] = MAT_GRASS;
                        out[mat_index(0, a, b)] = MAT_DIRT;
                        out[mat_index(31, a, b)] = MAT_SAND;
                        out[mat_index(a, b, 0)] = MAT_BRICK;
                        out[mat_index(a, b, 31)] = MAT_MOSSY;
                    }
                }
            }
        }
        44 => out[mat_index(0, 0, 0)] = MAT_GLASS,
        45 => out[mat_index(16, 16, 16)] = MAT_WATER,
        46 => {
            // Opaque 8^3 cube wrapped in 1-voxel transparent shell
            for y in 10..20 {
                for x in 10..20 {
                    for z in 10..20 {
                        let inner = (11..19).contains(&x) && (11..19).contains(&y) && (11..19).contains(&z);
                        out[mat_index(x, y, z)] = if inner { MAT_STONE } else { MAT_GLASS };
                    }
                }
            }
        }
        47 => {
            // Transparent 8^3 cube wrapped in 1-voxel opaque shell (with window opening)
            for y in 10..20 {
                for x in 10..20 {
                    for z in 10..20 {
                        let inner = (11..19).contains(&x) && (11..19).contains(&y) && (11..19).contains(&z);
                        if inner {
                            out[mat_index(x, y, z)] = MAT_WATER;
                        } else if !(x == 15 && y == 15) {
                            out[mat_index(x, y, z)] = MAT_BRICK;
                        }
                    }
                }
            }
        }
        48 => {
            // Alternating opaque / transparent 3D checkerboard in 8^3 core
            for y in 12..20 {
                for x in 12..20 {
                    for z in 12..20 {
                        out[mat_index(x, y, z)] = if ((x ^ y ^ z) & 1) == 0 {
                            MAT_STONE
                        } else {
                            MAT_GLASS
                        };
                    }
                }
            }
        }
        49 => {
            // Two different transparent materials touching (water + glass + ice + crystal)
            for y in 8..24 {
                for x in 8..24 {
                    for z in 8..24 {
                        out[mat_index(x, y, z)] = match ((x >= 16) as u8) | (((z >= 16) as u8) << 1) {
                            0 => MAT_WATER,
                            1 => MAT_GLASS,
                            2 => MAT_ICE,
                            _ => MAT_CRYSTAL,
                        };
                    }
                }
            }
        }
        50..=55 => {
            // 1-voxel transparent plane on each of the 6 boundaries
            let face = case - 50;
            let mat = 16 + ((face % 5) as u8);
            for a in 0..32 {
                for b in 0..32 {
                    let (x, y, z) = match face {
                        0 => (a, 31, b),
                        1 => (a, 0, b),
                        2 => (31, a, b),
                        3 => (0, a, b),
                        4 => (a, b, 31),
                        _ => (a, b, 0),
                    };
                    out[mat_index(x, y, z)] = mat;
                }
            }
        }
        56 => out.fill(MAT_STONE),
        57 => out.fill(MAT_GLOWSTONE),
        58 => out.fill(MAT_TERRACOTTA),
        59 => out.fill(MAT_MOSSY),
        60 => out.fill(MAT_WATER),
        61 => out.fill(MAT_STAINED_GLASS),
        62 => out.fill(MAT_CRYSTAL),
        _ => {
            // Every material 1..=20 in a 3D staircase
            for i in 0..20usize {
                for dx in 0..2 {
                    for dz in 0..2 {
                        out[mat_index(i + dx, i, i + dz)] = (i + 1) as u8;
                    }
                }
            }
        }
    }
}

pub fn generate(dir: &Path) {
    let mut rng = Rng(SEED);
    let terrain_salt = rng.next();
    let trans_salt = rng.next();

    let mut chunks = vec![0u8; CORPUS_CHUNKS * CHUNK_VOXELS];
    for idx in 0..CORPUS_CHUNKS {
        let slice = &mut chunks[idx * CHUNK_VOXELS..(idx + 1) * CHUNK_VOXELS];
        let cat = idx / CAT_CHUNKS;
        let local = idx % CAT_CHUNKS;
        let lx = (local & 3) as i32;
        let ly = ((local >> 2) & 3) as i32;
        let lz = ((local >> 4) & 3) as i32;
        match cat {
            0 => gen_terrain_chunk(slice, lx, ly, lz, terrain_salt),
            1 => gen_noisy_chunk(slice, local, &mut rng),
            2 => gen_transparent_chunk(slice, lx, ly, lz, trans_salt),
            _ => gen_homogeneous_chunk(slice, local),
        }
    }
    fs::write(dir.join("chunks.bin"), &chunks).unwrap();

    let mut boundary = vec![0u8; BOUNDARY_CHUNKS * CHUNK_VOXELS];
    for case in 0..BOUNDARY_CHUNKS {
        let slice = &mut boundary[case * CHUNK_VOXELS..(case + 1) * CHUNK_VOXELS];
        gen_boundary_chunk(slice, case);
    }
    fs::write(dir.join("boundary.bin"), &boundary).unwrap();
}
