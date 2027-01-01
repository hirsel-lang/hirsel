# Native GPU compilation for Hirsel

Language and host contract · 1 January 2027

## Contract

A pure value helper can have one Hirsel definition, called normally by the CPU and specialized into vertex, fragment or compute code. Submission is explicit and host-authorized. Only device entry builds provide the GPU operation declarations. A line-index experiment below exercises one compiler workload. The installed compiler runs on the CPU.

The separately built `tools/hirsel-gpu` consumes `source.syntax.Module` and `hcompiler.check.Checked` before host lowering, and pins the independent std-only `hirsel.ai/gfx/shader`. Ordinary CPU builds keep their grammar, checker tables, native layouts, optimizations, target list and dependency closure. They never scan shader roots, probe a driver, load emitters or link GPU libraries. Compare identical CPU inputs with the same kit and flags. Investigate any artifact change, added CPU work or measurable regression.

## Authoring

Explicit build requests select typed functions by name, stage and compute dimensions. Use existing Hirsel syntax. Check actual resolved calls, inline concrete helpers, retain source origins and reject recursive, unresolved, waiting, allocating, host-only or unsupported operations with their call path. Preserve control flow including lazy loads. Shared code defaults to strict arithmetic. Refuse unproved trapping integer operations and unchecked dynamic indexing. Spell wrapping and device-specific operations explicitly. Floating-point comparisons respect documented target precision.

## One device representation

Static lowering and Math’s runtime generator construct the same structured shader program. Validate resource classes, stage ports, lexical lifetimes, scoped uniformity across branches and loop exits, workgroup geometry and shared bytes. Recheck after specialization. A divergent helper may reconverge. A varying path bypassing a required barrier or derivative fails. Check bounds separately from write exclusivity. Admit indexed and tiled disjoint outputs and atomics. Use a library collective for bounded compaction. Require capacity, zeroed counter, non-overflowing scaled count and unique first writer. No general scatter proof is assumed.

Generate one matching host layout and per-entry resource use information. Derive named packers, stage linking, group counts, device checks and graph accesses from this data. Vulkan uses SPIR-V, Metal uses MSL or a compiled library, WebGPU uses explicit bindings and feature-specialized WGSL. Refuse unsupported profiles. Gfx owns device identity, alias checks, barriers and retirement through actual completion. Compatible reload swaps only after success. Math retains fusion, tiling and strict versus contracted choices.

## Consumer evidence

Replace displaced builders, duplicate decoding, raw offsets and target rewrites together with their callers. Exercise the post-processing pair and its brightness oracle, then culling at 0/1/63/64/65 inputs. Compare unordered visible records, 4,160 instances for 65 survivors, and a shared CPU predicate against independent fixtures. Change group width independently of 64 instances per block. Exercise actual Metal packaging, browser bindings without derivative suppression, and Math’s generated 8/64-lane kernels and 255/256/257 by 520 reductions. Reject swapped bindings, premature collective exits, overlapping writes and stale completion. Report software execution, hardware execution, validation and source evidence separately.

## Implemented command and source profile

Use `hirsel build MEMBER --gpu PLAN -o OUTPUT`. The member is a directory relative to the invocation, defaulting to the current directory. The plan and its ordered source paths are relative to the member. Outputs are relative to the invocation. This request compiles only the declared sources and requires no package, lock, host grants, graphics driver or device. A shader file can also belong to a host package. The compiler joins the files in order with a newline after each. Keep declarations in one module and use source-relative diagnostics to locate errors.

A map takes an ordinary function with a leading unsigned index and a single u32 result. For example, save this in `triple.hirsel`. A CPU program can also call this definition directly.

```hirsel
pub fn triple(i: u32) -> u32 {
    int.wrapping_mul(i, 3u32)
}
```

Save the plan as `triple.gpu.json` next to the function.

```json
{"product":"spirv","stage":"map","entry":"triple","workgroup":[8,1,1],"sources":["triple.hirsel"]}
```

```sh
hirsel build . --gpu triple.gpu.json -o triple.spv --json --report-phases --metrics first.json
hirsel build . --gpu triple.gpu.json -o copy.spv --metrics second.json
hirsel prof builds first.json second.json
```

Change `product` to `bindings` for the host argument records or `wgsl` for WebGPU. A graphics pair uses a fragment entry instead of a workgroup.

```json
{"product":"web","stage":"graphics","entry":"vs_main","fragment":"fs_main","sources":["post.hirsel"]}
```

### Source, cache and profiling

A Codebase client passes the member and plan to the same build command. For example, `codebase build data demo --member shaders --gpu triple.gpu.json -o triple.spv --json` reads the plan and all named files from one pinned edition. It never consults a local file to supply a missing source. The compiler reports the plan in `source_tree.gpu`, the shader compiler identity, the source root, file demand, a null lock and the output digest. A missing file or invalid job cannot produce a successful receipt.

The disk tier named `gpu` uses the ordinary build store. Its key covers the pinned GPU program, typed plan, source paths in order and exact bytes. JSON spacing, checkout location, profiling options and output paths do not change the result. The host profile does not select different shader math. Use `--store DIR` to select a store and `--no-cache-write` for read-only reuse. An intact hit skips both the shader program and any remote call. Cache entries hold emitted bytes. Runtime pipelines stay with their device.

Use `--release --remote` with a matching client and build pool. A miss sends the captured job with both compiler identities. The driver validates the reply against the request digest. A missing client, incompatible pool or invalid reply fails the request. There is no implicit local retry. Compiling a shader on a remote CPU does not execute it on a GPU.

The commissioned pool carries the complete pinned build batch as one release snapshot. Canonical options select `hirsel.gpu.job.v1`, page zero and `--release` without entry, grants or root override. The manifest, options and batch header leave 33,554,060 bytes for a job on a pool miss. The worker validates both pins and the snapshot before compiling. The publisher binds the checked reply to the full batch digest in the separate `gpu-build-cache/v1` scope. A signed pool hit still reports `remote` because the local driver contacted the client.

The build response includes `result.artifact`, `sha256`, `bytes` and `result.gpu` with stage, product, entry and origin (`local`, `remote` or `cache`). `--report-phases`, `--self-profile`, `--metrics` and `--generate-trace` use the [build profiling tools](profiling.md). Read `gpu_capture`, `gpu_cache`, `gpu_backend`, `gpu_publish` and `gpu_output` as elapsed compiler work. Backend time includes transport on a remote miss. Skipped backend and publication phases are absent. Time dispatch, completion and readback separately on the device.

### Entry points and resources

The map adds `map_output` and `map_count` after the ordinary parameters. Each invocation with global x less than the count evaluates the body and stores exactly one word at x. The tail does no reads. Dispatch in x only. Pass the output capacity in bytes to `groups_triple(args, capacity)`, reject `None` and skip a zero result. Validate the returned group count against the device before dispatch. One group has eight invocations in this example. Additional parameters can supply read-only buffers and scalar values. A map cannot supply extra writable buffers or atomic targets.

The other stages are `vertex`, `fragment`, `graphics` and `compute`. Only `graphics` takes the extra `fragment` name. Only `compute` and `map` require `workgroup`, an array of three positive u32 dimensions. Map fixes y and z at one. Vertex takes a u32 vertex ID and returns a `gpu.F4` position. Use `gpu.uv_out` for smooth location zero. Fragment takes a `gpu.F2` at that location and returns a `gpu.F4` color. Compute takes global x as a u32 and returns unit. The compiler checks both graphics entries in the same scene and links them before writing the combined product. Only concrete, supported callees reachable from the selected root enter the shader. The source of the available vector, sampling, buffer and collective declarations is [intrinsics.hirsel](../../tools/hirsel-gpu/program/intrinsics.hirsel).

| Product | Result |
| --- | --- |
| `assets` | Hirsel accessors for the entry name, SPIR-V bytes and MSL source |
| `bindings` | Hirsel argument records, no-allocation packers, sizes and applicable dispatch guards |
| `msl` | Metal source, suitable for offline library compilation |
| `spirv` | A single binary Vulkan shader module |
| `wgsl` | A single WebGPU module with storage-backed parameters |
| `wgsl-immediate` | A single WebGPU module for a device supporting immediate data |
| `web` or `web-immediate` | A linked graphics pair as JSON with separate WGSL modules and ordered host fields, using storage or immediate data |

Push fields follow declaration order after the stage input. Each uses one 32-bit word. Scalar types are u32, i32 and f32. Texture, sampler, read, write and atomic resources have distinct argument types. Packers reject insufficient spare space and overlapping writable buffer slots before appending. Callers must still establish buffer sizes, resource ownership, usage and texture compatibility. In particular `gpu.load`, `load3` and `load4` use explicit word offsets. The tool does not prove arbitrary offset expressions safe. General source indexing is refused. In WGSL resource bindings use their push word index in group zero. Storage-backed parameters use group one, binding zero. The host chooses the immediate profile only when supported. WGSL has no explicit guarantee equivalent to SPIR-V NoContraction.

Use `gpu.position()` for fragment position. The compiler declares this input once, including calls inside branches and helpers. Declare other varying inputs once at entry scope and pass the values to helpers. The paired `smooth4`, `flat4`, `flat2`, `flat_u` and `flat_f` operations use `_in` and `_out` suffixes. Locations must be compile-time u32 values from 0 to 15. Location zero already carries the fragment UV. Match producer and consumer types and interpolation exactly. Use `gpu.sample_lod` for explicit level sampling inside divergent control flow.

The source profile accepts unlabeled `while`, `break` and `continue`. Ensure progress and bound actual work in the source. It rejects trapping loop limits, result-bearing breaks and direct returns from a loop body. An inlined helper may return within its own invocation. Uniformity rules still apply across loop exits.

The native graphics library accepts a validated artifact for dynamic compute and a precompiled module plus generated geometry for offline compute. Frame graphs can derive accesses from the artifact and command words. Retirement needs the actual completion token. The Metal backend currently uses conservative limits. Native compute replacement checks layout compatibility and returns the previous pipeline for retirement. Failed compilation or incompatible bindings preserve the active pipeline. The WebGPU adapter’s `createDirectPipeline` takes separate modules and an explicit binding layout. Select storage or immediate data before compilation. A linked graphics request produces `assets`, `bindings` or `msl`. Request raw SPIR-V or WGSL per stage. Bindings use the checked layout without emitting native code. A single-target request only generates the requested target.

For a browser build, the graphics plan above reads and checks the scene once. The result has `vertex` and `fragment` objects. Each contains the `entry` name, WGSL `source` and a `fields` array of `[name, type]` pairs in word order. Field types are `u32`, `i32`, `f32`, `Texture`, `Sampler`, `ReadBuffer`, `WriteBuffer` and `AtomicBuffer`. The stage input is excluded. Create separate modules when the stages declare overlapping globals. Check the field types and order against the host before packaging an asset. General source-level tiled writes and automatic compiler offload are outside this profile.

## Example of GPU-assisted source indexing

Save the following as `line_masks.hirsel`. Each work item processes eight little-endian words and sets bit k exactly when byte k is LF. The host checks input length, pads the last block with zeros and allocates one output word per block. Pass the block count as `map_count`. Skip empty input. Dispatch with the generated group helper, wait for completion and visit set bits in increasing block and bit order. Offset zero and the byte following each LF are candidate line starts. UTF-8 scalar columns, diagnostics and the interpretation of a final empty line remain host decisions.

```hirsel
// One bit per source byte. Pad the final 32-byte block with zeros before upload.
fn newline(byte: u32, bit: u32) -> u32 {
    if byte == 10u32 {
        bit
    } else {
        0u32
    }
}

pub fn line_masks(block: u32, source_words: gpu.Read) -> u32 {
    let base = int.wrapping_mul(block, 8u32)
    let mut mask = 0u32
    let mut bit = 1u32
    let mut i = 0u32
    while i < 8u32 {
        let word = gpu.load(source_words, int.wrapping_add(base, i))
        let nibble = newline(gpu.field(word, 0u32, 8u32), 1u32)
            | newline(gpu.field(word, 8u32, 8u32), 2u32)
            | newline(gpu.field(word, 16u32, 8u32), 4u32)
            | newline(gpu.field(word, 24u32, 8u32), 8u32)
        mask = mask | int.wrapping_mul(nibble, bit)
        bit = int.wrapping_mul(bit, 16u32)
        i = int.wrapping_add(i, 1u32)
    }
    mask
}
```

```sh
for product in bindings spirv; do
  printf '{"product":"%s","stage":"map","entry":"line_masks","workgroup":[64,1,1],"sources":["line_masks.hirsel"]}\n' "$product" > "$product.gpu.json"
done
hirsel build --gpu bindings.gpu.json -o line_arguments.hirsel
hirsel build --gpu spirv.gpu.json -o lines.spv
```

Compare ordered offsets against a byte scan, including CRLF, embedded zeros, malformed UTF-8, block boundaries, partial workgroups and an untouched output canary. This produces a line index only. It does not tokenize source or change compilation.

## Criteria for integrating a compiler experiment

Start with a large independent batch such as classifying input bytes into candidate token boundaries. Return indices and flags. Keep the CPU responsible for boundary reconciliation, exact spans, UTF-8 diagnostics and stable ordering. Compare every result against the existing compiler on valid and malformed input. Measure cold setup, upload, synchronization, readback and reconciliation alongside device time. A faster kernel alone cannot justify enabling a compiler path. Keep the experiment in an explicitly selected tool until there is an end-to-end benefit.
