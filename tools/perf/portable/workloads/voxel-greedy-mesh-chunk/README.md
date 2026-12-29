# 32x32x32 voxel greedy chunk meshing

Run `bash hirsel-perf/run --rows voxel-greedy-mesh-chunk` on Linux x86-64-v3.
Append `/isolated`, `/world`, `/terrain`, `/noisy` or `/transparent` to select a
row. Setup builds both drivers and verifies the entire corpus before any timed
row runs.

[The Hirsel driver](hirsel/main.hirsel) imports the pinned `hirsel.ai/voxel`
archive (`package/voxel.hpkg`, root
`sha256:beb1e819e4fe1b4f2c813d4db41884440dfe379680b64ae221d47cda8906c05a`) and
exercises `mesh_chunk`, `mesh_world_chunk`, `gather_neighbors`,
`pack_quad8_word0`, `pack_quad8_word1`, `pack_quad4` and `corner_ao` under
zero-alloc `MesherScratch` / `MeshOutput` reuse.

[The Rust driver](peer.rs) calls
[bonsairobo/block-mesh-rs 0.2.0](https://github.com/bonsairobo/block-mesh-rs/tree/6194e3580f826eefcc905dfa2386460a403396f7)
(`greedy_quads_with_merge_strategy` with an exact AO-keyed `MergeStrategy`,
`greedy_quads`, `GreedyQuadsBuffer`, and `visible_block_faces` for 1x unit-face
coverage verification), compiled directly by the [Makefile](Makefile) after
verifying [archive digests](sources.sha256) with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
Setup needs GNU Make, `rustc`, `curl`, `tar`, `sha256sum` and `cmp`.

## Inputs and exact oracle

[corpus.rs](corpus.rs) uses SplitMix64 seed `0x564f584d` to generate 256
32×32×32 chunks arranged as four disjoint 4×4×4 world clusters (`chunks.bin`,
8 MiB) plus 64 degenerate boundary and empty/solid/single-voxel cases
(`boundary.bin`, 2 MiB):

* 64 multi-biome layered terrain heightfield chunks with caves and overhangs.
* 64 high-frequency noisy checker, foliage and 3D lattice chunks (worst-case
  face count and AO neighbor checks).
* 64 mixed opaque and transparent glass-and-water chunks (dual-pass meshing).
* 64 homogeneous solid and air fast-path chunks.
* 64 degenerate boundary, empty, solid, single-voxel, edge and corner cases.

`make check` runs `./peer . generate`, `./peer . verify`, and `./hirsel verify`,
compares the full 59,953,952-byte `peer.bin` and `hirsel.bin` canonical quad
outputs across all 640 evaluations (256 isolated + 256 26-neighbor world + 64
boundary isolated + 64 boundary world) with `cmp`, and checks
[corpus.sha256](corpus.sha256). `peer verify` additionally verifies via
`visible_block_faces` that every exposed voxel face is covered exactly once by
non-overlapping greedy quads with matching total surface area, and
`hirsel verify` validates `Quad4` packing and per-face AABBs.

## Timing and measurements

For a standalone check, start in this directory and set `out` to an absolute
writable build directory, with `CPU` set to an available P-core:

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel --release --frozen \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

FIFO acknowledgements (`perf.ctl` / `perf.ack`) bracket each timed kernel so
startup, file reads, chunk unpacking, neighbor-table setup, sorting, oracle
checks and SHA-256 hashing stay outside the counter window.

Medians across measured pairs 1–5 in [measurements.tsv](measurements.tsv)
(excluding warmup pair 0):

| Row | Units | Hirsel insn/chunk | Peer insn/chunk | Hirsel cyc/chunk | Peer cyc/chunk | Hirsel ns/chunk | Peer ns/chunk |
|---|---:|---:|---:|---:|---:|---:|---:|
| `isolated` | 2,048 chunks | 4,580,036.0 | 14,398,821.3 | 1,733,700.5 | 5,353,659.0 | 846,524.7 | 2,732,472.2 |
| `world` | 2,048 chunks | 4,723,314.4 | 14,456,589.2 | 1,697,900.2 | 5,643,616.2 | 590,837.2 | 1,807,461.9 |
| `terrain` | 1,536 chunks | 1,413,320.4 | 9,765,776.2 | 609,389.6 | 3,495,217.2 | 206,253.0 | 1,064,006.1 |
| `noisy` | 768 chunks | 15,830,186.4 | 28,493,327.6 | 5,538,112.1 | 12,650,760.8 | 1,639,093.7 | 3,759,330.0 |
| `transparent` | 1,024 chunks | 1,076,293.9 | 9,953,725.5 | 415,562.7 | 3,319,342.8 | 128,645.6 | 1,011,382.7 |

## Admitted vein

Profiling `voxel-greedy-mesh-chunk/noisy` isolated
`x64-u32-trailing-ones-branch`
(`tools/perf/mine/veins/x64-u32-trailing-ones-branch/`), from the run-length
scan in `greedy_merge_slice` (`44.4%` of `noisy` cycles). On `x86-64-v3`,
`int.trailing_ones(x: u32)` emits `mov $0x20` + `xor $0xffffffff` + `test` +
`je` + `xor` + 64-bit `tzcnt` instead of branchless 32-bit `not` + `tzcnt`
(`1.500x` instructions, `1.205x` cycles vs GCC `-O3 -march=x86-64-v3`). Paired
counts across 7 pairs × 3 sizes are recorded in
[reductions.tsv](reductions.tsv).
