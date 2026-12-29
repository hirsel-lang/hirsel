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

In `reject` the peer does less. It validates before it unpacks anything, while
`gltf.decode` checks each accessor as it converts it. A file whose fault comes
late has cost us the arrays before it.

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

## First results

This is a smoke run, not a qualified measurement. The machine was a shared
EPYC 7401P with other work on it. Five runs of each side alternated on one
core. The values are medians for one scene or file.

| Row | Side | Instructions | Cycles | Time |
| --- | --- | ---: | ---: | ---: |
| decode | Hirsel | 2,546,636 | 1,441,704 | 574 µs |
| decode | cgltf | 1,980,703 | 722,157 | 289 µs |
| reject | Hirsel | 654,273 | 278,192 | 105 µs |
| reject | cgltf | 195,314 | 90,219 | 35 µs |

One pass that keeps all documents peaked at 82,380 KiB for Hirsel and
89,504 KiB for cgltf. One run of the other rows took 3.7 µs for `skin-rig`,
1.5 µs for `node-rig`, 6.9 µs for `clip` and 1.75 ms for `hash`.

The compiler was built from `06c062bbe28`. It lacks the later changes
to float registers in `55349fa4a9f`.
The library was
[gltf at `7fe1b25f3f8c`](https://github.com/hirsel-lang/gltf/tree/7fe1b25f3f8c757a6dd2ba57510704a54bc84c7b).
The version packed here since then changes how JSON names are declared. It has
not been timed.

## Where the time goes

The first profile showed that the library chose the component type again for
every value. [Its fix](https://github.com/hirsel-lang/gltf/commit/7fe1b25f3f8c757a6dd2ba57510704a54bc84c7b)
chooses once for each accessor. Decode went from 3,117,000 to 2,547,000
instructions and reject from 754,000 to 654,000.

What is left in decode:

- The loop over `f32` triples has 23% of the instructions, and those over pairs and
  quadruples 12%. Each value goes to a float register and back before it is
  stored ([x64-f32-bits-round-trip](../../../mine/veins/x64-f32-bits-round-trip/)),
  and each push into a list with enough capacity tests the capacity
  ([reserved-push-loop](../../../mine/veins/reserved-push-loop/)).
- Normalized weights are tested for NaN after a division that cannot give one
  ([x64-float-div-finite-nan](../../../mine/veins/x64-float-div-finite-nan/)).
- Every decode prepares the JSON format for the glTF schema again, about 7% of the
  instructions. A constant cannot hold a `std.json.Format`, because the format
  contains functions.

## Sources

[sources.sha256](sources.sha256) has the digests of everything setup builds.

- `package/gltf.hpkg` is [gltf at `66b0af55b020`](https://github.com/hirsel-lang/gltf/tree/66b0af55b020514e1dbea2af35d9f107d55dcc4f),
  packed with `hirsel pack .`. `anim.hpkg` and `math3d.hpkg` are its
  dependencies. All are under the MIT licence, except the part of math3d that
  [LICENSE-MASKED-OCCLUSION](package/LICENSE-MASKED-OCCLUSION) covers.
  [NOTICES.md](package/NOTICES.md) lists the sample files inside gltf.
- `cgltf/cgltf.h` is the file from the peer's revision, under the
  [MIT licence](cgltf/LICENSE).
