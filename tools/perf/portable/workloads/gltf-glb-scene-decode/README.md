# glTF 2.0 scene decoding

Run `bash hirsel-perf/run --rows gltf-glb-scene-decode` with the portable
bundle. The [rows](workload.json) need one x86-64-v3 core. The subject is
`hirsel.ai/gltf` and the peer is [cgltf 1.15](https://github.com/jkuhlmann/cgltf/tree/360db1a95480fe102ae9c69b27c5d101167ff5ba).
Setup builds both from the files in this directory and compares their answers.

To run only that comparison, start here with a release kit.

```bash
out=$(mktemp -d)
"$HIRSEL" build hirsel --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
make -C "$out" -f "$PWD/Makefile" asan
```

`asan` runs the peer over all inputs, the damaged ones included, under
AddressSanitizer. It needs a compiler with that library, so setup leaves it out.

## Inputs

[corpus.c](corpus.c) writes the files from SplitMix64 seed `0x474c5446`.
[corpus.sha256](corpus.sha256) has their digests. Each GLB follows its length
in four bytes.

- `scenes.bin` has 128 scenes in 33,048,028 bytes. A scene has two skinned
  primitives of 2,016 vertices. Positions, normals, tangents, texture
  coordinates, joints and weights are interleaved. The weights are normalized
  bytes in one primitive and shorts in the other. Each primitive also has
  indices and a sparse morph target. The joint chain is 8 to 24 nodes deep, with a
  matrix on every third node, and two animation channels move it.
- `reject.bin` has 128 damaged copies: a wrong magic or version, a chunk
  or file cut short, a node cycle, a stride or count past the end of its
  view, and a sparse index past the last vertex.
- `strict.bin` has the two files under "Where the two differ".

## Rows

| Row | Work | Peer |
| --- | --- | --- |
| decode | Turn a GLB into a checked document with an owned array for every accessor, and drop the document from the pass before. | `cgltf_parse`, attach the BIN chunk, `cgltf_validate`, unpack every accessor, free |
| first | Decode each scene once and keep all documents. Reports peak memory only. | the same |
| reject | Refuse a damaged GLB. | `cgltf_parse` and `cgltf_validate` |
| skin-rig, node-rig | Build a joint hierarchy from a decoded document. | none |
| clip | Build an animation clip from a decoded document. | none |
| hash | Hash a decoded document. | none |

cgltf has no rigs, clips or document hash. Compare the last four rows
only with themselves.

In `reject` both sides check the whole file before they convert a vertex.
`gltf.decode` then reports which object is wrong and why; `cgltf_validate`
returns a code.

`gltf.decoder` prepares the limits and the JSON format. The driver makes one
for each pass over the 128 files, inside the timed part.

## What the check compares

Both programs write every topology field, index and `f32` of the 128 documents
to a file, and the two files must be equal. That is 2,688 accessors with
12,434,880 values on each side. The peer also computes each normalized
weight from the raw integer, by the formulas of glTF 2.0 section 3.11.
The hash only shows that a second decode gives the same document.

The [laws](hirsel/laws.hirsel) are worked by hand. They cover sparse
and strided accessors, normalized bytes and shorts with both signs, alignment
and range errors, and a node cycle that no scene reaches. One decodes a chain of
65,536 joints, the most a skin may have, builds its rig, and checks that
one joint more is refused.

## Where the two differ

These cases are in the checks and in no row.

- **Decimals.** cgltf reads a number as `double` and then narrows it, so it
  rounds twice. For `1.00000005960464477539062500001` the nearest `f32` is
  `0x3f800001` and cgltf gives `0x3f800000`. For
  `1.00000017881393432617187499999` it is `0x3f800001` again and cgltf gives
  `0x3f800002`. Ours gives the nearest value. The scenes only use numbers that
  are exact in `f32`.
- **Sparse indices** must increase strictly. cgltf accepts a repeated one.
- **Strides.** cgltf accepts a stride of 8 for vertices of 56 bytes. We refuse it.

## Results

[measurements.tsv](measurements.tsv) has ten pairs from one P-core of an
i9-13900 (Linux 7.0, gcc 15.2.0), after a discarded warm-up pair. In every pair
Hirsel ran first, then the version this one replaces, then cgltf. The compiler was
`1af6fe6e6c1e`. The peer is one C file, so link-time optimization would add nothing.
The values are medians for one scene or file.

| Row | Side | Instructions | Cycles | Branches | Branch misses | Time |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| decode | Hirsel | 2,033,444 | 477,611 | 339,214 | 137 | 90.5 µs |
| decode | cgltf | 1,989,460 | 452,609 | 563,744 | 267 | 85.9 µs |
| reject | Hirsel | 236,900 | 62,376 | 41,282 | 40 | 11.8 µs |
| reject | cgltf | 195,956 | 50,956 | 55,448 | 83 | 9.6 µs |

Hirsel takes 1.06 times the cycles of cgltf in `decode` and 1.22 times in
`reject`. The version before took 1.62 and 3.52 times, built by the same compiler.

One pass that keeps all documents peaked at 82,836 KiB for Hirsel and
89,908 KiB for cgltf. Medians of three runs of the other rows are 1.2 µs for
`skin-rig`, 0.7 µs for `node-rig`, 2.0 µs for `clip` and 0.91 ms for `hash`.

## Where the time goes

In `decode`:

- The loop over `f32` triples has 21% of the samples, and those over pairs and
  quadruples 11%. Each push into a list with enough capacity tests the capacity
  ([reserved-push-loop](../../../mine/veins/reserved-push-loop/)).
- The table-driven JSON reader has about 10%.

In `reject` that reader and its helpers have most of the samples,
`std.json.read_structural` alone 35%. Until `059183ef52` the compiler generated a
reader for each type instead. A build of nearly the same library from before that
change took 0.91 times cgltf's cycles in `reject`.

## Sources

[sources.sha256](sources.sha256) has the digests of everything setup builds.

- `package/gltf.hpkg` is [gltf at `07a27ba733e4`](https://github.com/hirsel-lang/gltf/tree/07a27ba733e4b8c604895958498a9df0e67ff266),
  packed with `hirsel pack .`. `anim.hpkg` and `math3d.hpkg` are its
  dependencies. All are under the MIT licence, except the part of math3d that
  [LICENSE-MASKED-OCCLUSION](package/LICENSE-MASKED-OCCLUSION) covers.
  [NOTICES.md](package/NOTICES.md) lists the sample files inside gltf.
- `cgltf/cgltf.h` is the file from the peer's revision, under the
  [MIT licence](cgltf/LICENSE).
