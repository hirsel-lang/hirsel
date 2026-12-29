mod corpus;

use block_mesh::{
    greedy_quads, greedy_quads_with_merge_strategy,
    ndshape::{ConstShape, ConstShape3u32},
    visible_block_faces, AxisPermutation, FaceStrides, GreedyQuadsBuffer, MergeStrategy,
    MergeVoxel, OrientedBlockFace, UnitQuadBuffer, Voxel, VoxelVisibility,
};
use corpus::{
    boundary_coord, chunk_coord, is_emissive, is_transparent, mat_index, tint_id, BOUNDARY_CHUNKS,
    CAT_CHUNKS, CHUNK_VOXELS, CORPUS_CHUNKS, MAT_AIR,
};
use std::{
    collections::HashMap,
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

// Coordinate mapping [c0, c1, c2] = [x + 1, z + 1, y + 1] inside 34^3 padded grid.
// Extent::iter3() iterates c2 (y) outer, c1 (z) middle, c0 (x) inner, matching
// hirsel-lang/voxel's exact 2D greedy sweep order on all six faces.
type PadShape = ConstShape3u32<34, 34, 34>;
const PAD_LEN: usize = PadShape::SIZE as usize;

const FACES: [OrientedBlockFace; 6] = [
    OrientedBlockFace::new(1, AxisPermutation::Zxy),  // 0: +Y (n=+c2, u=+c0=x, v=+c1=z)
    OrientedBlockFace::new(-1, AxisPermutation::Zxy), // 1: -Y
    OrientedBlockFace::new(1, AxisPermutation::Xyz),  // 2: +X (n=+c0, u=+c1=z, v=+c2=y)
    OrientedBlockFace::new(-1, AxisPermutation::Xyz), // 3: -X
    OrientedBlockFace::new(1, AxisPermutation::Yxz),  // 4: +Z (n=+c1, u=+c0=x, v=+c2=y)
    OrientedBlockFace::new(-1, AxisPermutation::Yxz), // 5: -Z
];

const REPS_ISOLATED: usize = 8;
const REPS_WORLD: usize = 8;
const REPS_TERRAIN: usize = 24;
const REPS_NOISY: usize = 12;
const REPS_TRANSPARENT: usize = 16;

#[derive(Clone, Copy, Eq, PartialEq, Default)]
#[repr(transparent)]
struct Cell(u8);

impl Cell {
    #[inline(always)]
    fn is_opaque(self) -> bool {
        self.0 != MAT_AIR && !is_transparent(self.0)
    }

    #[inline(always)]
    fn ao_bit(self) -> u32 {
        self.is_opaque() as u32
    }
}

impl Voxel for Cell {
    #[inline(always)]
    fn get_visibility(&self) -> VoxelVisibility {
        if self.0 == MAT_AIR {
            VoxelVisibility::Empty
        } else if is_transparent(self.0) {
            VoxelVisibility::Translucent
        } else {
            VoxelVisibility::Opaque
        }
    }
}

impl MergeVoxel for Cell {
    type MergeValue = u8;
    type MergeValueFacingNeighbour = ();

    #[inline(always)]
    fn merge_value(&self) -> u8 {
        self.0
    }

    #[inline(always)]
    fn merge_value_facing_neighbour(&self) {}
}

const AO_LUT: u32 = 0x066B;

#[inline(always)]
fn corner_ao_lut(s1: u32, s2: u32, c: u32) -> u32 {
    (AO_LUT >> ((s1 << 3) | (s2 << 2) | (c << 1))) & 3
}

#[inline(always)]
unsafe fn raw_ao_key(voxels: &[Cell], idx: u32, s: &FaceStrides) -> u8 {
    let air = idx.wrapping_add(s.visibility_offset);
    let um = voxels.get_unchecked(air.wrapping_sub(s.u_stride) as usize).ao_bit();
    let up = voxels.get_unchecked(air.wrapping_add(s.u_stride) as usize).ao_bit();
    let vm = voxels.get_unchecked(air.wrapping_sub(s.v_stride) as usize).ao_bit();
    let vp = voxels.get_unchecked(air.wrapping_add(s.v_stride) as usize).ao_bit();
    let c00 = voxels
        .get_unchecked(air.wrapping_sub(s.u_stride).wrapping_sub(s.v_stride) as usize)
        .ao_bit();
    let c10 = voxels
        .get_unchecked(air.wrapping_add(s.u_stride).wrapping_sub(s.v_stride) as usize)
        .ao_bit();
    let c11 = voxels
        .get_unchecked(air.wrapping_add(s.u_stride).wrapping_add(s.v_stride) as usize)
        .ao_bit();
    let c01 = voxels
        .get_unchecked(air.wrapping_sub(s.u_stride).wrapping_add(s.v_stride) as usize)
        .ao_bit();
    let a00 = corner_ao_lut(um, vm, c00);
    let a10 = corner_ao_lut(up, vm, c10);
    let a11 = corner_ao_lut(up, vp, c11);
    let a01 = corner_ao_lut(um, vp, c01);
    (a00 | (a10 << 2) | (a11 << 4) | (a01 << 6)) as u8
}

#[inline(always)]
fn oriented_ao_key(raw: u8, dir: usize) -> u8 {
    let a00 = raw & 3;
    let a10 = (raw >> 2) & 3;
    let a11 = (raw >> 4) & 3;
    let a01 = (raw >> 6) & 3;
    match dir {
        1 => a01 | (a11 << 2) | (a10 << 4) | (a00 << 6), // -Y mirror_v
        3 | 5 => a10 | (a00 << 2) | (a01 << 4) | (a11 << 6), // -X, -Z mirror_u
        _ => raw,
    }
}

struct AoMergeStrategy;

impl AoMergeStrategy {
    #[inline(always)]
    unsafe fn face_matches(
        voxels: &[Cell],
        visited: &[bool],
        idx: u32,
        quad_mat: u8,
        quad_opaque: bool,
        quad_ao: u8,
        s: &FaceStrides,
    ) -> bool {
        if *visited.get_unchecked(idx as usize) {
            return false;
        }
        let v = *voxels.get_unchecked(idx as usize);
        if v.0 != quad_mat {
            return false;
        }
        let adj = *voxels.get_unchecked(idx.wrapping_add(s.visibility_offset) as usize);
        let visible = if quad_opaque {
            !adj.is_opaque()
        } else {
            adj.0 == MAT_AIR
        };
        visible && raw_ao_key(voxels, idx, s) == quad_ao
    }
}

impl MergeStrategy for AoMergeStrategy {
    type Voxel = Cell;

    #[inline(always)]
    unsafe fn find_quad(
        min_index: u32,
        max_width: u32,
        max_height: u32,
        face_strides: &FaceStrides,
        voxels: &[Cell],
        visited: &[bool],
    ) -> (u32, u32) {
        let start = *voxels.get_unchecked(min_index as usize);
        let quad_mat = start.0;
        let quad_opaque = start.is_opaque();
        let quad_ao = raw_ao_key(voxels, min_index, face_strides);

        let mut width = 1u32;
        let mut cursor = min_index.wrapping_add(face_strides.u_stride);
        while width < max_width
            && Self::face_matches(
                voxels,
                visited,
                cursor,
                quad_mat,
                quad_opaque,
                quad_ao,
                face_strides,
            )
        {
            width += 1;
            cursor = cursor.wrapping_add(face_strides.u_stride);
        }

        let mut height = 1u32;
        let mut row_start = min_index.wrapping_add(face_strides.v_stride);
        while height < max_height {
            let mut u = 0u32;
            let mut c = row_start;
            while u < width {
                if !Self::face_matches(
                    voxels,
                    visited,
                    c,
                    quad_mat,
                    quad_opaque,
                    quad_ao,
                    face_strides,
                ) {
                    return (width, height);
                }
                u += 1;
                c = c.wrapping_add(face_strides.u_stride);
            }
            height += 1;
            row_start = row_start.wrapping_add(face_strides.v_stride);
        }

        (width, height)
    }
}

#[inline(always)]
fn pad_idx(x: usize, y: usize, z: usize) -> usize {
    // [c0, c1, c2] = [x, z, y], linearize = c0 + 34 * (c1 + 34 * c2)
    x + 34 * (z + 34 * y)
}

fn fill_isolated_pad(raw: &[u8], pad: &mut [Cell; PAD_LEN]) {
    pad.fill(Cell(MAT_AIR));
    for y in 0..32 {
        for x in 0..32 {
            let src_base = mat_index(x, y, 0);
            for z in 0..32 {
                pad[pad_idx(x + 1, y + 1, z + 1)] = Cell(raw[src_base + z]);
            }
        }
    }
}

struct WorldChunks {
    chunks: Vec<Vec<u8>>,
    coords: Vec<[i32; 3]>,
    index: HashMap<[i32; 3], usize>,
}

impl WorldChunks {
    fn from_raw(bytes: &[u8], count: usize, coord_fn: fn(usize) -> [i32; 3]) -> Self {
        let mut chunks = Vec::with_capacity(count);
        let mut coords = Vec::with_capacity(count);
        let mut index = HashMap::with_capacity(count * 2);
        for i in 0..count {
            let c = coord_fn(i);
            chunks.push(bytes[i * CHUNK_VOXELS..(i + 1) * CHUNK_VOXELS].to_vec());
            coords.push(c);
            index.insert(c, i);
        }
        Self {
            chunks,
            coords,
            index,
        }
    }

    fn fill_world_pad(&self, coord: [i32; 3], pad: &mut [Cell; PAD_LEN]) {
        let center_slot = self.index[&coord];
        let center = &self.chunks[center_slot];
        // Gather 26 neighbors via coordinate table lookup (same logical work as gather_neighbors).
        let mut nb = [usize::MAX; 27];
        let mut nidx = 0usize;
        for dy in -1..=1 {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let nc = [coord[0] + dx, coord[1] + dy, coord[2] + dz];
                    if let Some(&slot) = self.index.get(&nc) {
                        nb[nidx] = slot;
                    }
                    nidx += 1;
                }
            }
        }

        // Fill interior 32^3
        for y in 0..32 {
            for x in 0..32 {
                let src_base = mat_index(x, y, 0);
                for z in 0..32 {
                    pad[pad_idx(x + 1, y + 1, z + 1)] = Cell(center[src_base + z]);
                }
            }
        }

        // Fill 6 faces, 12 edges, 8 corners from the 26 neighbors.
        let get_nb = |dx: i32, dy: i32, dz: i32| -> Option<&[u8]> {
            let slot = nb[((dy + 1) * 9 + (dx + 1) * 3 + (dz + 1)) as usize];
            if slot == usize::MAX {
                None
            } else {
                Some(&self.chunks[slot])
            }
        };

        // -Y and +Y faces
        for &(dy, py, sy) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
            if let Some(c) = get_nb(0, dy, 0) {
                for x in 0..32 {
                    let sb = mat_index(x, sy, 0);
                    for z in 0..32 {
                        pad[pad_idx(x + 1, py, z + 1)] = Cell(c[sb + z]);
                    }
                }
            } else {
                for x in 0..32 {
                    for z in 0..32 {
                        pad[pad_idx(x + 1, py, z + 1)] = Cell(MAT_AIR);
                    }
                }
            }
        }
        // -X and +X faces
        for &(dx, px, sx) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
            if let Some(c) = get_nb(dx, 0, 0) {
                for y in 0..32 {
                    let sb = mat_index(sx, y, 0);
                    for z in 0..32 {
                        pad[pad_idx(px, y + 1, z + 1)] = Cell(c[sb + z]);
                    }
                }
            } else {
                for y in 0..32 {
                    for z in 0..32 {
                        pad[pad_idx(px, y + 1, z + 1)] = Cell(MAT_AIR);
                    }
                }
            }
        }
        // -Z and +Z faces
        for &(dz, pz, sz) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
            if let Some(c) = get_nb(0, 0, dz) {
                for y in 0..32 {
                    for x in 0..32 {
                        pad[pad_idx(x + 1, y + 1, pz)] = Cell(c[mat_index(x, y, sz)]);
                    }
                }
            } else {
                for y in 0..32 {
                    for x in 0..32 {
                        pad[pad_idx(x + 1, y + 1, pz)] = Cell(MAT_AIR);
                    }
                }
            }
        }
        // 12 edges
        for &(dx, px, sx) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
            for &(dy, py, sy) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
                if let Some(c) = get_nb(dx, dy, 0) {
                    let sb = mat_index(sx, sy, 0);
                    for z in 0..32 {
                        pad[pad_idx(px, py, z + 1)] = Cell(c[sb + z]);
                    }
                } else {
                    for z in 0..32 {
                        pad[pad_idx(px, py, z + 1)] = Cell(MAT_AIR);
                    }
                }
            }
            for &(dz, pz, sz) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
                if let Some(c) = get_nb(dx, 0, dz) {
                    for y in 0..32 {
                        pad[pad_idx(px, y + 1, pz)] = Cell(c[mat_index(sx, y, sz)]);
                    }
                } else {
                    for y in 0..32 {
                        pad[pad_idx(px, y + 1, pz)] = Cell(MAT_AIR);
                    }
                }
            }
        }
        for &(dy, py, sy) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
            for &(dz, pz, sz) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
                if let Some(c) = get_nb(0, dy, dz) {
                    for x in 0..32 {
                        pad[pad_idx(x + 1, py, pz)] = Cell(c[mat_index(x, sy, sz)]);
                    }
                } else {
                    for x in 0..32 {
                        pad[pad_idx(x + 1, py, pz)] = Cell(MAT_AIR);
                    }
                }
            }
        }
        // 8 corners
        for &(dx, px, sx) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
            for &(dy, py, sy) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
                for &(dz, pz, sz) in &[(-1, 0usize, 31usize), (1, 33usize, 0usize)] {
                    let v = get_nb(dx, dy, dz)
                        .map_or(MAT_AIR, |c| c[mat_index(sx, sy, sz)]);
                    pad[pad_idx(px, py, pz)] = Cell(v);
                }
            }
        }
    }
}

fn face_strides_for(dir: usize) -> FaceStrides {
    let f = &FACES[dir];
    let n_stride = PadShape::linearize(f.permutation().axes()[0].get_unit_vector().to_array());
    let u_stride = PadShape::linearize(f.permutation().axes()[1].get_unit_vector().to_array());
    let v_stride = PadShape::linearize(f.permutation().axes()[2].get_unit_vector().to_array());
    FaceStrides {
        n_stride,
        u_stride,
        v_stride,
        visibility_offset: if f.n_sign() > 0 {
            n_stride
        } else {
            0u32.wrapping_sub(n_stride)
        },
    }
}

fn pack_quad8(
    x: u32,
    y: u32,
    z: u32,
    w_m1: u32,
    h_m1: u32,
    dir: u32,
    ao_key: u32,
    mat_id: u32,
) -> u64 {
    let em = if is_emissive(mat_id as u8) { 1u32 } else { 0u32 };
    let tint = tint_id(mat_id as u8) as u32;
    let w0 = (x & 31)
        | ((y & 31) << 5)
        | ((z & 31) << 10)
        | ((w_m1 & 31) << 15)
        | ((h_m1 & 31) << 20)
        | ((dir & 7) << 25)
        | (em << 30);
    let w1 = (ao_key & 0xFF) | ((mat_id & 0xFFF) << 8) | (15u32 << 20) | ((tint & 0xF) << 24);
    (w0 as u64) | ((w1 as u64) << 32)
}

fn encode_canonical_chunk(
    pad: &[Cell; PAD_LEN],
    buf: &GreedyQuadsBuffer,
    out: &mut Vec<u8>,
    check_coverage: bool,
    unit_buf: &mut UnitQuadBuffer,
) {
    let mut quads: Vec<u64> = Vec::with_capacity(buf.quads.num_quads());
    let mut face_counts = [0u32; 6];
    let mut total_area = 0u32;

    if check_coverage {
        unit_buf.reset();
        visible_block_faces(pad, &PadShape {}, [0; 3], [33; 3], &FACES, unit_buf);
    }

    for dir in 0..6 {
        let s = face_strides_for(dir);
        let group = &buf.quads.groups[dir];
        face_counts[dir] = group.len() as u32;

        let mut covered = if check_coverage {
            vec![0u8; 32 * 32 * 32]
        } else {
            Vec::new()
        };

        for q in group {
            let [c0, c1, c2] = q.minimum;
            let x = c0 - 1;
            let z = c1 - 1;
            let y = c2 - 1;
            let lin = PadShape::linearize(q.minimum);
            let mat = pad[lin as usize].0;
            let raw_ao = unsafe { raw_ao_key(pad, lin, &s) };
            let ao = oriented_ao_key(raw_ao, dir);
            total_area += q.width * q.height;
            quads.push(pack_quad8(
                x,
                y,
                z,
                q.width - 1,
                q.height - 1,
                dir as u32,
                ao as u32,
                mat as u32,
            ));

            if check_coverage {
                for dv in 0..q.height {
                    for du in 0..q.width {
                        let (vx, vy, vz) = match dir {
                            0 | 1 => (x + du, y, z + dv),
                            2 | 3 => (x, y + dv, z + du),
                            _ => (x + du, y + dv, z),
                        };
                        let idx = mat_index(vx as usize, vy as usize, vz as usize);
                        assert_eq!(covered[idx], 0, "overlapping greedy quad dir={dir}");
                        covered[idx] = 1;
                    }
                }
            }
        }

        if check_coverage {
            let expected = &unit_buf.groups[dir];
            let mut dir_area = 0usize;
            for uq in expected {
                let [c0, c1, c2] = uq.minimum;
                let idx = mat_index((c0 - 1) as usize, (c2 - 1) as usize, (c1 - 1) as usize);
                assert_eq!(
                    covered[idx], 1,
                    "exposed face not covered by greedy quads dir={dir}"
                );
                covered[idx] = 2;
                dir_area += 1;
            }
            assert!(
                covered.iter().all(|&v| v == 0 || v == 2),
                "greedy quad covered non-exposed face dir={dir}"
            );
            let greedy_dir_area: u32 = group.iter().map(|q| q.width * q.height).sum();
            assert_eq!(greedy_dir_area as usize, dir_area);
        }
    }

    quads.sort_unstable();
    out.extend((quads.len() as u32).to_le_bytes());
    out.extend(total_area.to_le_bytes());
    for c in face_counts {
        out.extend(c.to_le_bytes());
    }
    for q in quads {
        out.extend(q.to_le_bytes());
    }
}

fn control(dir: Option<&Path>, cmd: &[u8]) {
    if let Some(dir) = dir {
        OpenOptions::new()
            .write(true)
            .open(dir.join("perf.ctl"))
            .unwrap()
            .write_all(cmd)
            .unwrap();
        let mut ack = [0; 5];
        File::open(dir.join("perf.ack"))
            .unwrap()
            .read_exact(&mut ack)
            .unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn sha(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_string()
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let dir = Path::new(&args[1]);
    let op = args[2].as_str();
    if op == "generate" {
        return corpus::generate(dir);
    }
    let fifo = args
        .get(3)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());

    let raw_chunks = fs::read(dir.join("chunks.bin")).unwrap();
    assert_eq!(raw_chunks.len(), CORPUS_CHUNKS * CHUNK_VOXELS);

    let mut greedy_buf = GreedyQuadsBuffer::new(PAD_LEN);
    let mut unit_buf = UnitQuadBuffer::new();
    let ns: u128;

    if op == "verify" {
        let raw_boundary = fs::read(dir.join("boundary.bin")).unwrap();
        assert_eq!(raw_boundary.len(), BOUNDARY_CHUNKS * CHUNK_VOXELS);

        let world = WorldChunks::from_raw(&raw_chunks, CORPUS_CHUNKS, chunk_coord);
        let bworld = WorldChunks::from_raw(&raw_boundary, BOUNDARY_CHUNKS, boundary_coord);
        let mut pad = Box::new([Cell(MAT_AIR); PAD_LEN]);
        let mut std_buf = GreedyQuadsBuffer::new(PAD_LEN);
        let mut out = Vec::with_capacity(16 * 1024 * 1024);

        // 1. All 256 isolated corpus chunks
        for i in 0..CORPUS_CHUNKS {
            fill_isolated_pad(&raw_chunks[i * CHUNK_VOXELS..(i + 1) * CHUNK_VOXELS], &mut pad);
            greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                &*pad,
                &PadShape {},
                [0; 3],
                [33; 3],
                &FACES,
                &mut greedy_buf,
            );
            encode_canonical_chunk(&pad, &greedy_buf, &mut out, true, &mut unit_buf);
            // Cross-check standard greedy_quads (MergeVoxel) on homogeneous chunks where AO is uniform 0xFF.
            if i >= 3 * CAT_CHUNKS {
                greedy_quads(&*pad, &PadShape {}, [0; 3], [33; 3], &FACES, &mut std_buf);
                assert_eq!(std_buf.quads.num_quads(), greedy_buf.quads.num_quads());
            }
        }
        // 2. All 256 world-border (26-neighbor) corpus chunks
        for i in 0..CORPUS_CHUNKS {
            world.fill_world_pad(world.coords[i], &mut pad);
            greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                &*pad,
                &PadShape {},
                [0; 3],
                [33; 3],
                &FACES,
                &mut greedy_buf,
            );
            encode_canonical_chunk(&pad, &greedy_buf, &mut out, true, &mut unit_buf);
        }
        // 3. All 64 isolated boundary chunks
        for i in 0..BOUNDARY_CHUNKS {
            fill_isolated_pad(
                &raw_boundary[i * CHUNK_VOXELS..(i + 1) * CHUNK_VOXELS],
                &mut pad,
            );
            greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                &*pad,
                &PadShape {},
                [0; 3],
                [33; 3],
                &FACES,
                &mut greedy_buf,
            );
            encode_canonical_chunk(&pad, &greedy_buf, &mut out, true, &mut unit_buf);
        }
        // 4. All 64 world-border boundary chunks
        for i in 0..BOUNDARY_CHUNKS {
            bworld.fill_world_pad(bworld.coords[i], &mut pad);
            greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                &*pad,
                &PadShape {},
                [0; 3],
                [33; 3],
                &FACES,
                &mut greedy_buf,
            );
            encode_canonical_chunk(&pad, &greedy_buf, &mut out, true, &mut unit_buf);
        }

        fs::write(dir.join("peer.bin"), &out).unwrap();
        let digest = sha(&out);
        println!(
            r#"{{"op":"verify","units":{},"digest":"{digest}","kernel_ns":0}}"#,
            out.len()
        );
        return;
    }

    let mut out = Vec::new();
    let units = match op {
        "isolated" | "terrain" | "noisy" | "transparent" => {
            let (start, count, reps) = match op {
                "isolated" => (0, CORPUS_CHUNKS, REPS_ISOLATED),
                "terrain" => (0, CAT_CHUNKS, REPS_TERRAIN),
                "noisy" => (CAT_CHUNKS, CAT_CHUNKS, REPS_NOISY),
                "transparent" => (2 * CAT_CHUNKS, CAT_CHUNKS, REPS_TRANSPARENT),
                _ => unreachable!(),
            };
            let mut grids: Vec<Box<[Cell; PAD_LEN]>> = Vec::with_capacity(count);
            for i in start..start + count {
                let mut pad = Box::new([Cell(MAT_AIR); PAD_LEN]);
                fill_isolated_pad(
                    &raw_chunks[i * CHUNK_VOXELS..(i + 1) * CHUNK_VOXELS],
                    &mut pad,
                );
                grids.push(pad);
            }
            let mut counts = vec![0u32; count * 6];
            control(fifo, b"enable\n");
            let begin = Instant::now();
            for _ in 0..reps {
                for (i, pad) in grids.iter().enumerate() {
                    greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                        &**pad,
                        &PadShape {},
                        [0; 3],
                        [33; 3],
                        &FACES,
                        &mut greedy_buf,
                    );
                    let base = i * 6;
                    for d in 0..6 {
                        counts[base + d] = counts[base + d]
                            .wrapping_add(greedy_buf.quads.groups[d].len() as u32);
                    }
                }
            }
            ns = begin.elapsed().as_nanos();
            control(fifo, b"disable\n");

            for c in counts {
                out.extend(c.to_le_bytes());
            }
            for pad in &grids {
                greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                    &**pad,
                    &PadShape {},
                    [0; 3],
                    [33; 3],
                    &FACES,
                    &mut greedy_buf,
                );
                encode_canonical_chunk(pad, &greedy_buf, &mut out, false, &mut unit_buf);
            }
            count * reps
        }
        "world" => {
            let world = WorldChunks::from_raw(&raw_chunks, CORPUS_CHUNKS, chunk_coord);
            let mut pad = Box::new([Cell(MAT_AIR); PAD_LEN]);
            let mut counts = vec![0u32; CORPUS_CHUNKS * 6];
            control(fifo, b"enable\n");
            let begin = Instant::now();
            for _ in 0..REPS_WORLD {
                for i in 0..CORPUS_CHUNKS {
                    world.fill_world_pad(world.coords[i], &mut pad);
                    greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                        &*pad,
                        &PadShape {},
                        [0; 3],
                        [33; 3],
                        &FACES,
                        &mut greedy_buf,
                    );
                    let base = i * 6;
                    for d in 0..6 {
                        counts[base + d] = counts[base + d]
                            .wrapping_add(greedy_buf.quads.groups[d].len() as u32);
                    }
                }
            }
            ns = begin.elapsed().as_nanos();
            control(fifo, b"disable\n");

            for c in counts {
                out.extend(c.to_le_bytes());
            }
            for i in 0..CORPUS_CHUNKS {
                world.fill_world_pad(world.coords[i], &mut pad);
                greedy_quads_with_merge_strategy::<Cell, PadShape, AoMergeStrategy>(
                    &*pad,
                    &PadShape {},
                    [0; 3],
                    [33; 3],
                    &FACES,
                    &mut greedy_buf,
                );
                encode_canonical_chunk(&pad, &greedy_buf, &mut out, false, &mut unit_buf);
            }
            CORPUS_CHUNKS * REPS_WORLD
        }
        _ => panic!("unknown row: {op}"),
    };

    let digest = sha(&out);
    println!(r#"{{"op":"{op}","units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#);
}
