# Native GPU compilation for Hirsel

Language and host contract · 2 January 2027

Use `hirsel check --gpu` and `hirsel build --gpu` to compile ordinary Hirsel functions for Vulkan, Direct3D 12, Metal or WebGPU. The compiler runs on the CPU. You can produce shaders on a machine without a graphics driver. Only the host application chooses a device and submits work.

Start with [a shared CPU and GPU function](#a-shared-cpu-and-gpu-function) or [a pair of graphics stages](#a-pair-of-graphics-stages). See also [resource bindings](#entry-points-and-resources), [compute](#writing-a-compute-entry), [editing](#editing-and-replay), [cache and profiling](#source-cache-and-profiling) and [device diagnostics](#mapping-a-device-diagnostic).

## A shared CPU and GPU function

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
hirsel check . --gpu triple.gpu.json --json --report-phases --metrics first.json
hirsel build . --gpu triple.gpu.json -o triple.spv --metrics second.json
hirsel prof builds first.json second.json
```

The plan names a default product. Pass `--emit native` for a single Hirsel file with host argument records and target code or `--emit wgsl` for a WebGPU compute module. The plan stays unchanged.

The generated kernel writes one result per active lane. For a count of 10 the host supplies space for 10 words and dispatches two groups of eight. Six excess lanes skip the body. The output is 0, 3, 6, …, 27. The commands above compile the kernel. See [the host interface](#entry-points-and-resources) for dispatch.

## A pair of graphics stages

Put this helper in `geometry.hirsel`. A CPU program can use the same function for a reference image.

```hirsel
pub fn fade(u: f32) -> f32 {
    u * (1.0f32 - u)
}
```

Save the stages in `post.hirsel`. Draw a triangle with three vertices starting at zero and culling disabled. The vertex stage covers the viewport and provides the coordinates for a red and green gradient. The host chooses the viewport orientation.

```hirsel
pub fn vs_main(id: u32) -> gpu.F4 {
    let x = if id == 1u32 { 2.0f32 } else { 0.0f32 }
    let y = if id == 2u32 { 2.0f32 } else { 0.0f32 }
    gpu.uv_out(gpu.vec2(x, y))
    gpu.vec4(x * 2.0f32 - 1.0f32, 1.0f32 - y * 2.0f32, 0.0f32, 1.0f32)
}

pub fn fs_main(uv: gpu.F2) -> gpu.F4 {
    gpu.vec4(4.0f32 * geometry.fade(uv.x), uv.y, 0.0f32, 1.0f32)
}
```

A graphics plan names the vertex and fragment entries and assigns the helper to the `geometry` module.

```json
{"product":"web","stage":"graphics","entry":"vs_main","fragment":"fs_main","sources":["post.hirsel",["geometry.hirsel","geometry"]]}
```

Save this as `post.gpu.json`. Build the browser, Gfx, Vulkan, Metal and Direct3D products from the same graphics pair, then watch the native output.

```sh
hirsel build . --gpu post.gpu.json -o post.json
hirsel build . --gpu post.gpu.json --emit native -o post_gpu.hirsel
hirsel build . --gpu post.gpu.json --emit vulkan -o post.vulkan.json
hirsel build . --gpu post.gpu.json --emit metal -o post.metal.json
hirsel build . --gpu post.gpu.json --emit d3d12 -o post.d3d12.json
hirsel dev . --gpu post.gpu.json --emit native -o post_gpu.hirsel --json
```

## Plans and command behavior

Use `hirsel build MEMBER --gpu PLAN -o OUTPUT`. The member is a directory relative to the invocation, defaulting to the current directory. The plan and its ordered source paths are relative to the member. Outputs are relative to the invocation. This request compiles only the declared sources and requires no package, lock, host grants, graphics driver or device. A shader file can also belong to a host package. Each file is a separate parser input. A path string belongs to the root module `scene`. An entry such as `["common/visibility.hirsel","visibility"]` puts the file in the named module. Multiple files can declare into the same module. Use a public declaration for a helper called from another module, for example `visibility.intersects_plane(...)`. Put stage entries in `scene`. The reserved device module is `gpu`. Only the files explicitly listed are available. An unterminated declaration or comment cannot flow into the following file.

Run `hirsel check MEMBER --gpu PLAN` to validate the selected product without writing an artifact. Checking runs the same target-specific work as a build, including linking and emission. With `--json`, a successful check returns an `Observed` result with `accepted: true`, `artifact: null`, and the `sha256` and `bytes` of the product. A later build can reuse those bytes. A check accepts neither `-o` nor the capture-only `--emit job`.

For local edits, `hirsel check MEMBER --gpu PLAN --watch --json` emits one check reply per stable input revision. It follows changes to the plan, including a new file list, and retries when a missing source appears. The session drops superseded replies, keeps the compiler executable ready, and exits 130 on Ctrl-C. Use `dev --gpu` to publish an output file for a running application. A watch requires local files and a local compiler.

Each watched check identifies the saved files in `target`, including on a shader error. `member` and `gpu` name the directory and plan. `compiler` is the shader compiler digest. `plan_sha256` hashes the exact plan bytes, including whitespace. `inputs` lists each captured source as `[member-relative path, module, SHA-256]` in plan order. If capture fails, `inputs` is null. An unreadable plan also has a null `plan_sha256`. A refusal before watching any file may omit `target`.

An editor can therefore watch a saved plan without creating a temporary output in the project. Compare the plan and source hashes before showing diagnostics. Suppress stale results while a relevant buffer has unsaved changes. Pass `--report-phases` for timings and use the same compiler digest for `inspect --gpu`.

Both the default and the selected product must be valid for the stage. Graphics pairs, maps and compute entries accept `d3d12`, `metal`, `vulkan`, `web` and `web-immediate`. Any single stage accepts `hlsl`, `spirv`, `wgsl` and `wgsl-immediate`. All stages accept `native` and `msl`. The selection applies to every watched revision. The compiler puts the selected product in the canonical job before computing the edition and cache key. The same selection in the plan or on the command line therefore shares an edition. A different product gets a distinct job even if its sources are identical. The build-only `--emit job` captures the plan's default product for replay.

### Source, cache and profiling

A Codebase client passes the member and plan to the same check or build command. Use `codebase check data demo --member shaders --gpu triple.gpu.json --remote --json` to check a pinned revision through the pool. The check leaves `source_tree.output_sha256` null. Compare `result.sha256` with that of a build of the same product. For example, `codebase build data demo --member shaders --gpu triple.gpu.json -o triple.spv --json` reads the plan and all named files from one pinned edition. It never consults a local file to supply a missing source. The compiler reports the plan in `source_tree.gpu`, the shader compiler identity, the source root, file demand, a null lock and the output digest. A missing file or invalid job cannot produce a successful receipt.

The disk tier named `gpu` uses the ordinary build store. Its key covers the pinned GPU program, typed plan, ordered source paths, module assignments and exact bytes. JSON spacing, checkout location, profiling options and output paths do not change the result. The host profile does not select different shader math. Use `--store DIR` to select a store and `--no-cache-write` for read-only reuse. An intact hit skips both the shader program and any remote call. Cache entries hold emitted bytes. Runtime pipelines stay with their device.

Use `--remote` with a matching client and build pool. Run the command on a host provisioned to submit builds. Client startup refusal (status 103) happens before the pool sees a shader request. A miss sends the captured job with both compiler identities. The driver validates the reply against the request digest. A missing client, incompatible pool or invalid reply fails the request. There is no implicit local retry. Compiling a shader on a remote CPU does not execute it on a GPU.

The commissioned pool carries the complete pinned build batch as one release snapshot. Its fixed v1 selector contains `hirsel.gpu.job.v1`, page zero and the wire marker `--release`. It has no user flags, entry, grants or root override. The public CLI does not take this marker. The manifest, options and batch header leave 33,554,060 bytes for a job on a pool miss. The worker validates both pins and the snapshot before compiling. The publisher binds the checked reply to the full batch digest in the separate `gpu-build-cache/v1` scope. Only a verified signed result can supply the bytes.

The build response includes `result.artifact`, `sha256`, `bytes` and `result.gpu` with the stage, product, entry, edition, compiler and origin. The edition is the SHA-256 of the canonical job. A changed comment moves the edition even if the target bytes are identical. The artifact digest covers the exact published bytes. The cache key also includes `result.gpu.compiler`, the digest of the pinned shader compiler.

| `result.gpu.origin` | `result.gpu.remote_cache` | Work performed |
|---|---|---|
| `local` | absent | The local shader compiler ran. |
| `remote` | `miss` | The initial signed lookup missed. The client submitted a build and verified the published result. |
| `remote` | `hit` | The initial signed lookup supplied the result. No build was submitted. |
| `cache` | absent | The disk store supplied the product. No remote call was made. |
| `capture` | absent | The driver wrote the job for replay without compiling it. |

`--report-phases`, `--self-profile`, `--metrics` and `--generate-trace` use the [build profiling tools](profiling.md). Read `gpu_capture`, `gpu_cache`, `gpu_backend`, `gpu_publish` and `gpu_output` as elapsed compiler work. The report omits skipped backend and publication phases.

* The local backend includes `gpu_decode`, `gpu_check`, `gpu_lower`, `gpu_link` for a pair, and `gpu_emit`.
* The remote backend includes `gpu_remote_lookup` for the first signed lookup. A miss adds `gpu_remote_submit` for the attempt and `gpu_remote_fetch` for the signed result. The client measures all three intervals with its own monotonic clock. Submission includes transport, scheduling and work on the pool. Queue and worker times remain unknown. The remote cache row counts the first lookup once.
* `gpu_process` accounts for the remainder of either backend, including process startup and pipe I/O. The children sum to the parent. Count one level when comparing totals. Timing data stays out of the signed record and cached products.

Use `hirsel prof builds` on the saved metrics to compare local, remote and cached builds. Time dispatch, completion and readback separately on the device.

To include the delay between saving a file and receiving an answer, use the [save benchmark](../../tools/hirsel-gpu/bench/README.md#saving-into-two-running-gpu-watchers). Run `save` for `dev` and `check --watch` and `edit` for a new build process per change. The two watchers also check that either command can reuse the other's exact result.

### Editing and replay

```sh
hirsel dev . --gpu post.gpu.json -o live/post.json --json
```

The foreground session observes the plan and the exact source bytes read during capture. It watches a missing input for recovery. A cache miss starts the pinned GPU helper, reusing its sealed executable across edits. A completed replacement goes to a temporary file beside the requested destination. A source change observed before rename invalidates it. A failed edit leaves the previous artifact in place. Interrupt to stop.

A failed shader check, specialization, link or target validation with a known source location uses the regular check or build JSON diagnostic. Its `primary.module` is a member-relative path. `span.start` and `span.end` bound a half-open range of UTF-8 bytes within that file. Lines and Unicode scalar columns start at one. Where available, `secondary` sites identify the calls or other stage involved. The driver takes excerpts from the captured job, including for remote and Codebase builds. Lines longer than 4,096 bytes have an empty excerpt. A plan or input failure without a source range has no invented location.

Each v2 JSON event identifies the member and plan under `subject`. Its `payload` has `state` (`published` or `failed`), `edition`, `artifact`, `sha256`, `origin`, `error`, `elapsed_ns`, `compiler` and `phases_ns`. After capture, `payload.sources` lists the member-relative source paths in plan order, even when compilation fails. Clear the previous selection when a plan or input failure prevents capture. The compiler is the SHA-256 pin of the GPU executable. Each successful event gives non-overlapping durations in nanoseconds using the build profiler's phase names. The local backend is expanded into its child phases. Their durations plus capture, lookup, any cache write and output sum to `elapsed_ns`. A cache hit skips the backend. A failure reports null phases. A located failure also carries `payload.diagnostics` in the build schema and `payload.inputs` in the linked web product format. Compare the digest of each document with its input row before highlighting it. Drop the old diagnostics after a newer publication. File watcher latency, event delivery and device pipeline creation fall outside this interval.

A failed capture can lack an edition. On success, compare the bytes you read to the reported digest and a linked product to the reported edition. The file may already have changed again. Prepare the replacement off the frame path. Swap a compatible pair only at a frame boundary. Keep the old pipeline until the last referencing submission retires. If the interface changed, rebuild the corresponding host layout and resources first. Consumers own frame policy.

Set `KIT` to the toolchain directory containing `libexec/hirsel` for the compiler that captured the job.

```sh
hirsel build . --gpu triple.gpu.json --emit job -o triple.job
"$KIT/libexec/hirsel/hirsel-gpu" --job --profile < triple.job > replay.spv
```

A job is a version-specific replay of the exact plan and sources, including their contents. Capture reads the selected tree, skips caches and compilation, and reports `origin=capture`. Use the same kit to replay it. The helper writes optional local timings to standard error. The [process benchmark](../../tools/hirsel-gpu/bench/README.md) uses this path.

### Looking up the device API

Run `hirsel inspect --gpu` to see the checked types and functions available in a shader. Each declaration includes usage notes. Search them with `--filter` to find stage, bounds or numerical constraints. Use `--json` to read signatures, documentation and the compiler digest.

```sh
hirsel inspect --gpu --filter vec2
hirsel inspect --gpu --filter disjoint
hirsel inspect --gpu --json
```

The [inspection command](cli.md) reads declarations from the installed shader compiler. The digest in `result.compiler` identifies that executable. An editor can use its signatures in captured files while that digest matches the watch. The compiler still checks whether each call is valid for the selected stage. A missing or mismatched executable fails inspection.

## Language and host contract

Ordinary CPU builds keep their grammar, checker tables, native layouts, optimizations, target list and dependency closure. They never scan shader roots, probe a driver, load emitters or link GPU libraries. Only explicit GPU requests supply the device declarations. The separate [GPU compiler](../../tools/hirsel-gpu/program/main.hirsel) consumes `source.syntax.Module` and `hcompiler.check.Checked` before host lowering. It pins the std-only `hirsel.ai/gfx/shader` package.

The GPU compiler resolves calls and inlines concrete helpers. It preserves source locations, short-circuit evaluation and guarded loads. Recursive, unresolved, waiting, allocating and host-only calls are ineligible. Spell wrapping integer operations explicitly. The compiler rejects unproved trapping integer operations and general source indexing. Shared arithmetic defaults to strict evaluation subject to the target precision rules.

Gfx validates the same structured program for static shaders and Math's runtime generator. This includes resource classes, stage ports, lexical lifetimes, uniformity across branches and loop exits, workgroup geometry and shared bytes. A varying path bypassing a required barrier or derivative fails. Gfx exposes device submission, alias checks, barriers and completion. Math chooses fusion, tiling and strict or contracted arithmetic. The application owns the lifetime of submitted resources and the policy for replacing a live pipeline.

### Entry points and resources

The map adds `map_output` and `map_count` after the ordinary parameters. Each invocation with global x less than the count evaluates the body and stores exactly one word at x. The tail does no reads. Dispatch in x only. Pass the output capacity in bytes to `groups_triple(args, capacity)`, reject `None` and skip a zero result. Validate the returned group count against the device before dispatch. One group has eight invocations in this example. Additional parameters can supply read-only buffers and scalar values. A map cannot supply extra writable buffers or atomic targets.

The other stages are `vertex`, `fragment`, `graphics` and `compute`. Only `graphics` takes the extra `fragment` name. Only `compute` and `map` require `workgroup`, an array of three positive u32 dimensions. Map fixes y and z at one. Vertex takes a u32 vertex ID and returns a `gpu.F4` position. Use `gpu.uv_out` for smooth location zero. Fragment takes a `gpu.F2` at that location and returns a `gpu.F4` color. Compute takes global x as a u32 and returns unit. The compiler checks both graphics entries in the same scene and links them before writing the combined product. Only concrete, supported callees reachable from the selected root enter the shader. The source of the available vector, sampling, buffer and collective declarations is [intrinsics.hirsel](../../tools/hirsel-gpu/program/intrinsics.hirsel).

| Product | Result |
| --- | --- |
| `native` | One Hirsel module with entry names, SPIR-V bytes, MSL, typed records, no-allocation packers, sizes and applicable dispatch guards |
| `msl` | Metal source for the Gfx argument buffer, suitable for offline library compilation |
| `metal` | JSON with Metal source per stage, host fields, direct encoder bindings and source maps |
| `hlsl` | One standalone HLSL stage for Shader Model 6.0 |
| `d3d12` | JSON with HLSL, linked signatures, register and space assignments and source maps |
| `spirv` | A single SPIR-V 1.6 Vulkan shader module for the Gfx descriptor heap |
| `vulkan` | JSON with a SPIR-V module per stage, host fields, direct descriptor bindings and source maps |
| `wgsl` | A single WebGPU module with storage-backed parameters |
| `wgsl-immediate` | A single WebGPU module for a device supporting immediate data |
| `web` or `web-immediate` | JSON with one WGSL module per stage, host fields, resource uses and source maps, using storage or immediate data |

Push fields follow declaration order after the stage input. Each uses one 32-bit word. Scalar types are `u32`, `i32`, `f32`, `f16`, `bf16`, `f8e4m3` and `f8e5m2`. Texture, sampler, read, write and atomic resources have distinct argument types. Packers reject insufficient spare space and overlapping writable buffer slots before appending. Callers must still establish buffer sizes, resource ownership, usage and texture compatibility. In particular `gpu.load`, `load3` and `load4` use explicit word offsets. The tool does not prove arbitrary offset expressions safe. General source indexing is refused. In WGSL resource bindings use their push word index in group zero. Storage-backed parameters use group one, binding zero. The host chooses the immediate profile only when supported. WGSL has no explicit guarantee equivalent to SPIR-V NoContraction.

Generated Hirsel packers accept declared narrow push parameters and widen them exactly to one `f32` word. A web host supplies that widened value. Narrow values travel as the `u32` bits of their exact `f32` widening with no optional device half feature required. Arithmetic rounds once to nearest even at each source operation, including compound assignments, keeping subnormals, signed zero and one canonical NaN per width even on devices that flush `f32` subnormals to zero.

Use `gpu.instance_id()` in a vertex entry for the instance index, including the first instance. `gpu.discard()` terminates the current fragment block without updating color or depth. After divergent discard, any implicit texture sample or derivative must still satisfy uniformity. Use `gpu.sample_lod` for an explicit level. `gpu.bounded_index(value, last)` maps f32 to the inclusive unsigned range `0..last`, with negatives and NaNs at zero and positive overflow at `last`. Establish a nonempty resource before computing the last valid index. `gpu.quotient` and `gpu.remainder` take two u32 words. The compiler rejects a zero divisor literal and substitutes one for a dynamic zero divisor. `gpu.exp`, `gpu.sign` and `gpu.fract` take one f32 value.

Use `gpu.position()` for fragment position. The compiler declares this input once, including calls inside branches and helpers. Declare other varying inputs once at entry scope and pass the values to helpers. The paired `smooth4`, `flat4`, `flat2`, `flat_u` and `flat_f` operations use `_in` and `_out` suffixes. Locations must be compile-time u32 values from 0 to 15. Location zero already carries the fragment UV. Match producer and consumer types and interpolation exactly. Use `gpu.sample_lod` for explicit level sampling inside divergent control flow.

The source profile accepts unlabeled `while`, `break` and `continue`. Ensure progress and bound actual work in the source. It rejects trapping loop limits, result-bearing breaks and direct returns from a loop body. An inlined helper may return within its own invocation. Uniformity rules still apply across loop exits.

The native graphics library accepts a validated artifact for dynamic compute and a precompiled module plus generated geometry for offline compute. Frame graphs can derive accesses from the artifact and command words. Retirement needs the actual completion token. The Metal backend currently uses conservative limits. Native compute replacement checks layout compatibility and returns the previous pipeline for retirement. Failed compilation or incompatible bindings preserve the active pipeline. The Gfx WebGPU adapter accepts the linked product directly in `createDirectPipeline`. Explicit WGSL modules require their own binding layout. Select storage or immediate data before compilation. Request raw SPIR-V or WGSL per stage. A single-target request only generates the requested target. For a `gpu.compact8` kernel, pass the generated `compact_ENTRY()` descriptor and packed push words to the Gfx command encoder with the actual zero-based output and indirect capacities. Check the returned handle before recording dependent draws. Reset, dispatch or a possible storage write invalidates an earlier handle. Use the Gfx graph to validate device ownership, usage and input ranges.

### Writing a compute entry

A `compute` entry receives global x as its first argument. `gpu.grid_y()` and `gpu.grid_z()` give the other two global coordinates. `gpu.local_index()` counts invocations within a workgroup, with x varying fastest. The compiler shares one grid input across calls, including calls inside helpers and branches.

`gpu.store(buffer, word, value)` writes a u32 to a `gpu.Write` buffer. `gpu.atomic_add(buffer, word, delta)` adds to a u32 in a `gpu.Atomic` buffer and returns the previous word. Addition wraps modulo 2³². A discarded result still updates the counter. This operation orders updates to that word. It supplies no barrier for unrelated memory. The order of invocations is unspecified.

For example, save this in `bins.hirsel`.

```hirsel
pub fn histogram(
    x: u32,
    data: gpu.Read,
    tickets: gpu.Write,
    bins: gpu.Atomic,
    width: u32,
    height: u32,
    depth: u32,
) {
    let y = gpu.grid_y()
    let z = gpu.grid_z()
    if x < width && y < height && z < depth {
        let i = (z *% height +% y) *% width +% x
        let bucket = gpu.load(data, i) & 15u32
        let previous = gpu.atomic_add(bins, bucket, 1u32)
        gpu.store(tickets, i, previous)
    }
}
```

Save the plan as `bins.gpu.json`.

```json
{"product":"web","stage":"compute","entry":"histogram","workgroup":[8,4,2],"sources":["bins.hirsel"]}
```

Run `hirsel build . --gpu bins.gpu.json -o bins.json`. Use `--emit native` to build the Hirsel host module with the same argument types and workgroup size. This example needs three distinct buffers. Zero 16 counter words and allocate one input and ticket word per cell. Check the product of the dimensions in wider arithmetic before dispatch. It must fit the buffers, the u32 index range and device limits. Round up each dimension by its corresponding tile size to get the workgroup counts. The guard excludes tail lanes. Within each bucket the returned tickets are a permutation starting at zero.

Choose a map for one output per x with a generated tail guard. Only general compute accepts the other two grid coordinates and explicit stores and atomic updates. The compiler checks the stage and resource classes. The host packer rejects aliased writable slots. The author of a general compute entry must also prove the accessed words are in range and that ordinary stores from different invocations are disjoint. The compiler cannot infer those facts for arbitrary address expressions.

### Sharing values within a workgroup

Only a `compute` entry or its helpers can call `gpu.workgroup_size()` and `gpu.workgroup_shuffle(value, lane)`. Size is the product of the plan's three workgroup dimensions. The exchange returns the u32 supplied at the same call by the invocation whose local index is `lane`. Each invocation may request a different lane. A lane outside the group returns zero.

Every invocation in the group must reach each exchange together, including lanes past the end of the input. The compiler rejects divergent calls. Use a neutral value for inactive lanes and guard memory access separately. This example computes an inclusive sum within each group. Choose a one-dimensional workgroup and separate input and output buffers with at least `count` words.

```hirsel
pub fn prefix(i: u32, data: gpu.Read, sums: gpu.Write, count: u32) {
    let mut value = if i < count { gpu.load(data, i) } else { 0u32 }
    let mut stride = 1u32
    while stride < gpu.workgroup_size() {
        let source = gpu.local_index() -% stride
        value = value +% gpu.workgroup_shuffle(value, source)
        stride = stride *% 2u32
    }
    if i < count {
        gpu.store(sums, i, value)
    }
}
```

Save the entry in `prefix.hirsel` and use this `prefix.gpu.json` plan.

```json
{"stage":"compute","entry":"prefix","workgroup":[64,1,1],"product":"web","sources":["prefix.hirsel"]}
```

Dispatch one workgroup per 64 input words, rounding up. The wrapping subtraction makes a missing predecessor read zero. All exchanges reuse one shared word per invocation. Each exchange synchronizes this shared storage. Other buffers still require their own ordering, and workgroups cannot exchange values within a dispatch. To scan the full input, combine the group totals in subsequent dispatches.

### Float words

Use `float.to_bits32` to store an f32 result as a word. Both signs of zero and infinity retain their bits. All NaNs produce `0x7fc00000` as specified by [SEM-2](semantics.md#sem-2-floats). Keep data in a u32 if every bit must survive, including a NaN payload.

### Narrow floating-point formats

The shader compiler supports `f16`, `bf16`, `f8e4m3` and `f8e5m2` locals, literals, push parameters, helper parameters and results. Storage access still uses whole words. Use `int.truncate` from `u32` to `u16` or `u8` and `int.widen` back to `u32` to unpack and pack storage words explicitly. The high bits of a `u16` or `u8` are always zero. The compiler accepts bitwise operations and wrapping addition, subtraction and multiplication on `u16` and `u8`. A `u32` shift needs a proven count below 32.

```hirsel
pub fn sum_halves(i: u32, table: gpu.Read) -> u32 {
    let pair = gpu.load(table, i)
    let low: u16 = int.truncate(pair)
    let high: u16 = int.truncate(pair >> 16u32)
    let sum = float.from_bits16::[f16](low) + float.from_bits16::[f16](high)
    int.widen(float.to_bits16(sum))
}
```

For example, save the entry in `sum.hirsel` and use this `sum.gpu.json` plan.

```json
{"stage":"map","entry":"sum_halves","workgroup":[64,1,1],"product":"web","sources":["sum.hirsel"]}
```

This map reads two values from one word and returns one half in the low bits. Choose the [float type](core.md) explicitly or by context. Use `let x: f16 = float.narrow(value)` for an f32 input and `float.widen::[f16, f32](x)` to widen it back. `float.narrow_saturating::[f32, f16](value)` maps overflow and infinity to the largest finite half with the same sign. NaNs stay NaNs.

Use `float.narrow`, `float.narrow_saturating`, `float.widen`, `float.from_int`, `float.from_bits16`, `float.to_bits16`, `float.from_bits8` and `float.to_bits8` for conversions. Supported operations include unary minus, `float.abs`, `float.eq`, ordered comparisons and addition, subtraction, multiplication and division. Each arithmetic result rounds once to nearest with ties to even. Finite values include subnormals, zero retains its sign and each format produces its SEM-2 canonical NaN. Narrow square root, fused multiply-add and `f64` conversion are outside this profile.

The portable lowering represents the exact `f32` widening as `u32` bits and handles rounding, subnormals, division and special values explicitly. Only finite normal `f32` operands enter floating-point arithmetic, so `bf16` subnormals survive `f32` flush-to-zero devices and no optional `shader-f16` feature is required. Packing reduces bytes transferred when both ends use packed words. Explicit rounding adds instructions. Measure the complete workload before selecting this representation.

### Linked graphics and compute products

A `d3d12`, `metal`, `vulkan`, `web` or `web-immediate` document carries `product`, `edition`, `interface` and `inputs`. Graphics plans have both `vertex` and `fragment`. Maps and compute plans have a single `compute` object. Each input is a triple giving the member-relative path, module and SHA-256 of the exact source bytes in plan order. If several plans in the same member share a path, check that its digest agrees across the replacements before swapping them together.

Each stage has its own `entry`, `fields` array of `[name, type]` pairs in push word order, `ports`, `uses` and `push_bytes`. Field types are `u32`, `i32`, `f32`, `Texture`, `Sampler`, `ReadBuffer`, `WriteBuffer` and `AtomicBuffer`. The stage input is excluded. Create separate modules for the stages. A shared push prefix must match in name, order and type, including same-class fields.

The interface digest is SHA-256 over UTF-8 lines with no final newline. Use the product name followed by one compact JSON shape per stage, vertex before fragment for graphics. Preserve the key order `entry`, `fields`, `ports`, `uses`, `push_bytes`. For compute, append `stage` (`map` or `compute`) and `workgroup` (the three dimensions). For Direct3D 12, append the complete `d3d12` object after those fields, including null values. A port records direction, semantic, scalar type and width. A use records the push word and operation. Both arrays are sorted by their compact JSON spelling. Source text and locations are absent from this digest. A body-only edit may reuse a device layout, while a changed access or swapped field invalidates it.

#### Metal 3

Use each stage's MSL `source` to build a library at runtime or compile it offline. Look up the function by `entry`. The two stages of one graphics product can share a library. Use the render encoder's vertex or fragment setters for the stage that declares each binding. A compute stage uses the compute encoder.

| Operation at word `i` | Encoder binding | Allowed words |
| --- | --- | --- |
| Scalar data | Buffer 0, byte offset `4 * i` | 0–31 |
| `read`, `write`, `atomic` | Buffer `i + 1` | 0–29 |
| `sample`, `fetch` | Texture `i` | 0–31 |
| `sampler` | Sampler `i` | 0–15 |

The 32-word limit includes resources. A direct resource occupies a hole in the block. The encoder can zero the holes and supply the full `push_bytes` with `setBytes`. For example, `[["src","ReadBuffer"],["scale","f32"],["dst","WriteBuffer"]]` uses buffers 1 and 3 and a float at byte 4 in buffer 0. A stage reading no scalar parameters can omit buffer 0. Check the device limits, storage extents and command lifetimes. Supply the reflected `workgroup` as threads per threadgroup. Skip submission if any group count is zero. Metal rejects empty grids.

#### Direct3D 12

Select `d3d12` for a linked pair or a kernel. Compile each `source` separately with [Microsoft DXC](https://github.com/microsoft/DirectXShaderCompiler). Set `-E` to `entry` and `-T` to `d3d12.profile`. For example, given the vertex source above in `vs_main.hlsl`, use the following command.

```sh
dxc -HV 2021 -Ges -Gis -WX -T vs_6_0 -E vs_main -Fo vs_main.dxil vs_main.hlsl
```

Hirsel stops at HLSL. The application asset build owns the DXC revision, options, DXIL and root signature. Include the compiler identity, flags, stage and input digest in any downstream binary cache. The Hirsel shader cache covers the returned product only. Ordinary CPU builds and GPU source builds require neither DXC nor a device.

| Key in `d3d12` | Meaning |
| --- | --- |
| `profile` | `vs_6_0`, `ps_6_0` or `cs_6_0` |
| `space` | Register space for this stage, 0 for vertex and compute, 1 for pixel |
| `constants` | `[bRegister, wordCount]` at b0 through the highest live scalar, or null |
| `draw` | `[bRegister, 2]` at b1 for the vertex and instance bases if either ID is declared, or null |
| `resources` | Ordered triples `[fieldWord, registerClass, registerNumber]` |

Build the host bindings from the reflection. The constant block preserves the original 32-bit word offsets, with holes for resources. For the draw block pass the base vertex and base instance as two words, zero for an unshifted draw. The shader adds them to Shader Model 6.0's relative IDs. An unused declared block can disappear from optimized DXIL. A resource at word `i` uses `ti` for a read-only byte address buffer or a 2D texture, `ui` for a writable or atomic byte address buffer, or `si` for a sampler. Select the view using the corresponding push field type. For example, a map with a read buffer at word 0, a scale at 1, output at 2 and count at 3 declares `[[0,"t",0],[2,"u",2]]` and `[0,4]` for its resources and constants.

The paired pixel input signature carries all vertex outputs, including skipped locations, in the same packing order. Use the same packing flags on both DXC invocations. A standalone `hlsl` fragment has only its own inputs and cannot reconstruct omitted vertex outputs. Workgroups may use up to 1,024 threads, at most 64 in Z and up to 32 KiB of shared memory. The host checks device limits and builds the pipeline.

#### Vulkan 1.1 and later

Each stage has a `spirv` string. Decode the base64 into little-endian SPIR-V 1.3 words and select the stage's `entry`. Build a single descriptor set layout from the union of stage `uses`. Each `[word, operation]` uses set 0, binding `word`, descriptor count one. Include every stage using that binding in its visibility mask. Use a storage buffer for `read`, `write` or `atomic`, a sampled image for `sample` or `fetch`, and a separate sampler for `sampler`. Scalar and vector accesses to one buffer share its descriptor. No descriptor indexing or `shaderTerminateInvocation` feature is needed. The direct module uses a shared `OpKill` exit after fragment code. The Gfx descriptor heap in `native` and `spirv` retains its separate Vulkan 1.3 requirements. An application can require additional features for rendering, synchronization or presentation.

Scalar word `i` keeps byte offset `4 * i`. The reported `push_bytes` includes the holes occupied by resource fields. A host may zero those holes and push the whole block for any stage reading scalar data. For example, the fields `[["src","ReadBuffer"],["scale","f32"],["dst","WriteBuffer"]]` require storage buffers at bindings 0 and 2 when both are used. Write the float at offset 4 in a 12-byte block. A stage using only resources requires no push constant update. The host owns descriptor lifetime, synchronization, buffer extents and dispatch bounds.

#### WebGPU

Each browser stage includes WGSL `source` and a source map.

Use `web` for storage-backed parameters. To use `web-immediate` with the example below, first check `navigator.gpu.wgslLanguageFeatures?.has('immediate_address_space')` and the adapter's `limits.maxImmediateSize`. Request a device with `requiredLimits.maxImmediateSize` of at least `compute.push_bytes` (12 here). If either capability is missing, load the `web` product. The two profiles have different layouts and interface digests.

The Gfx WebGPU backend takes the parsed product directly. For the map above, pass a read-only table and a separate output buffer. Provide at least four bytes per active lane in each. Gfx checks the output capacity and device limits. The application establishes the input extent.

```sh
hirsel build . --gpu sum.gpu.json --emit web -o sum.json
```

```js
const linked = await (await fetch('sum.json')).json();
const map = await createDirectPipeline(device, { linked });
await map.dispatch({ table, map_output: output, map_count: count });
```

A map supplies its lane count in `map_count`. A general compute dispatch takes three explicit group counts in `kernel.dispatch(args, [x, y, z])`. A zero dimension skips submission. On reload, a change to the workgroup or stage invalidates the interface.

### Mapping a device diagnostic

Every linked stage carries three tables. Indices start at zero. Intervals are half-open byte ranges in the exact UTF-8 source or the decoded SPIR-V module. Source lines and Unicode scalar columns start at one.

| Table | Row | Meaning |
|---|---|---|
| `frames` | `[stack, parent, declaration, call]` | The entry has a null parent and call. Each inlined helper points to an earlier frame and the invocation in its caller. The stack is a display name. |
| `sites` | `[frame, input, start, end, line, column, generated]` | A source expression or the source position responsible for a generated operation. The input index identifies a path, module and digest in the enclosing product. |
| `origins` | `[start, end, site]` | A nonempty interval in the emitted code and the index of its source site. Intervals are disjoint and ordered by start. |

A declaration or call is `[input, start, end, line, column]`. For a Metal compiler or DXC location, find the indicated line and column in the exact stage source. If stages share a file, subtract the byte length of any preceding source and separators. Convert WebGPU message offsets from UTF-16 code units to UTF-8 bytes before intersecting target intervals. A zero-length message selects the byte at its offset.

For Vulkan, decode `spirv` first. Byte zero is the first byte of the magic word. Each mapped range covers one complete instruction. The five-word header, shared declarations and control-flow scaffolding can have no mapping. An instruction ordinal from `spirv-val` starts at one at byte 20. Advance by four times the high 16 bits of the little-endian instruction word for each preceding instruction. Reject a zero length, an out-of-bounds step or a missing ordinal. A driver reporting word offsets from the module start needs only a multiplication by four. Use the coordinate convention of the actual diagnostic.

Use the first overlapping interval, follow its site, and walk the parent frames to recover the call sites. An unmapped message belongs to generated code. Do not assign it to the previous expression. For a mapped site with `generated` set, label the operation as generated. Use the input digest to avoid highlighting a range in a newer file. A link mismatch identifies both source entries.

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
printf '{"product":"native","stage":"map","entry":"line_masks","workgroup":[64,1,1],"sources":["line_masks.hirsel"]}\n' > lines.gpu.json
hirsel build . --gpu lines.gpu.json -o line_masks_gpu.hirsel
```

Compare ordered offsets against a byte scan, including CRLF, embedded zeros, malformed UTF-8, block boundaries, partial workgroups and an untouched output canary. This produces a line index only. It does not tokenize source or change compilation.

## Criteria for integrating a compiler experiment

Start with a large independent batch such as classifying input bytes into candidate token boundaries. Return indices and flags. Keep the CPU responsible for boundary reconciliation, exact spans, UTF-8 diagnostics and stable ordering. Compare every result against the existing compiler on valid and malformed input. Measure cold setup, upload, synchronization, readback and reconciliation alongside device time. A faster kernel alone cannot justify enabling a compiler path. Keep the experiment in an explicitly selected tool until there is an end-to-end benefit.
