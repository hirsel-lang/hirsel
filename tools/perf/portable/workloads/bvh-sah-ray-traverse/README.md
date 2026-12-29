# SAH BVH construction, ray traversal and AABB overlap

Run `bash hirsel-perf/run --rows bvh-sah-ray-traverse` on Linux x86-64-v3.
Append `/build`, `/coherent`, `/incoherent`, `/all` or `/range` to select a
row. Setup builds both drivers and verifies the entire corpus before any
timed row runs.

[The Hirsel driver](hirsel/main.hirsel) imports the pinned
`hirsel.ai/math3d` archive (`package/math3d.hpkg`, root
`sha256:cdf19f025ced896e39c040c93cbf350bf720b6228c588c888cee0d1986d93a69`)
and exercises `math3d.bvh.build`, `query_ray_closest`, `query_ray_all` and
`query_aabb`, plus `math3d.dynamic_bvh` parity during `verify`.

[The Rust driver](peer.rs) calls
[svenstaro/bvh 0.13.0](https://github.com/svenstaro/bvh/tree/89f67682bb9ad1eb91868506b9aab32a26922329)
with `std` and `simd` features, compiled directly by the [Makefile](Makefile)
after verifying [archive digests](sources.sha256) with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
Setup needs GNU Make, `rustc`, `curl`, `tar`, `sha256sum` and `cmp`.

## Inputs and exact oracle

[corpus.rs](corpus.rs) uses SplitMix64 seed `0x42564833` to generate four
3D f32 scenes (327,680 total items):

* Uniform and 32-cluster scenes at 32,768 and 131,072 axis-aligned boxes
  (`scenes.bin`, 24 bytes per AABB).
* 65,536 coherent camera rays and 65,536 incoherent box-face rays
  (`rays.bin`, 524,288 ray queries across the four scenes), filtered by an
  f64 slab guard so no ray grazes a box face or ties for closest hit.
* 16,384 range-query AABBs (`ranges.bin`, 65,536 queries across the four
  scenes) without exact face touches.
* 128 negative cases (`negative.bin`) covering empty scenes, rays pointing
  away from boxes, and NaN origins or directions.

`make check` runs `./peer . generate`, `./peer . verify`, and `./hirsel verify`,
compares the full 11,297,796-byte `peer.bin` and `hirsel.bin` outputs with
`cmp`, and checks [corpus.sha256](corpus.sha256). Closest-hit distances are
checked within `1e-5 * |expected|` against `distances.bin`; all-hit and range
item IDs match exactly, and `hirsel verify` also checks `math3d.dynamic_bvh`
against every ray and range query.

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
startup, file reads, tree build (for query rows), sorting, oracle checks and
SHA-256 hashing stay outside the counter window.

Medians across measured pairs 1–5 in [measurements.tsv](measurements.tsv)
(excluding warmup pair 0):

| Row | Units | Hirsel insn/unit | Peer insn/unit | Hirsel cyc/unit | Peer cyc/unit | Hirsel ns/unit | Peer ns/unit |
|---|---:|---:|---:|---:|---:|---:|---:|
| `build` | 327,680 items | 3,236.6 | 2,479.7 | 1,210.1 | 1,233.5 | 288.6 | 318.4 |
| `coherent` | 262,144 rays | 5,012.3 | 8,026.3 | 2,249.1 | 4,563.0 | 510.4 | 1,024.3 |
| `incoherent` | 262,144 rays | 4,695.4 | 9,964.3 | 3,566.3 | 11,742.0 | 1,024.5 | 3,428.0 |
| `all` | 524,288 rays | 8,048.0 | 8,137.8 | 6,462.1 | 8,392.6 | 1,806.0 | 2,277.5 |
| `range` | 65,536 queries | 1,465.9 | 2,011.0 | 1,566.7 | 2,617.6 | 503.7 | 884.1 |

## Admitted vein

Profiling `bvh-sah-ray-traverse/all` isolated `x64-simd-spilled-min-select`
(`tools/perf/mine/veins/x64-simd-spilled-min-select/`), where a spilled
`Simd[f32, 4]` bound reloaded across a call breaks `vminps` folding and
emits `movups` + `vcmpltps` + `vpand` + `movups` + `vpandn` + `vpor` instead.
Paired counts across 7 pairs × 3 sizes are recorded in
[reductions.tsv](reductions.tsv).
