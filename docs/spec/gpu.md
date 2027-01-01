# Native GPU compilation for Hirsel

Language and host contract · 1 January 2027

## Contract

A pure value helper can have one Hirsel definition, called normally by the CPU and specialized into vertex, fragment or compute code. Submission is explicit and host-authorized. Only device entry builds provide the GPU operation declarations. GPU-assisted compilation remains a future consumer, subject to end-to-end profiling including transfers, ordered diagnostics and full result equivalence.

The separately built `compiler/hirsel-gpu` consumes `source.syntax.Module` and `hcompiler.check.Checked` before host lowering, and pins the independent std-only `hirsel.ai/gfx/shader`. Ordinary CPU builds keep their grammar, checker tables, native layouts, optimizations, target list and dependency closure. They never scan shader roots, probe a driver, load emitters or link GPU libraries. Compare identical CPU inputs with the same kit and flags. Investigate any artifact change, added CPU work or measurable regression.

## Authoring

Explicit build requests select typed functions by name, stage and compute dimensions. Use existing Hirsel syntax. Check actual resolved calls, inline concrete helpers, retain source origins and reject recursive, unresolved, waiting, allocating, host-only or unsupported operations with their call path. Preserve control flow including lazy loads. Shared code defaults to strict arithmetic. Refuse unproved trapping integer operations and unchecked dynamic indexing. Spell wrapping and device-specific operations explicitly. Floating-point comparisons respect documented target precision.

## One device representation

Static lowering and Math’s runtime generator construct the same structured shader program. Validate resource classes, stage ports, lexical lifetimes, scoped uniformity across branches and loop exits, workgroup geometry and shared bytes. Recheck after specialization. A divergent helper may reconverge. A varying path bypassing a required barrier or derivative fails. Check bounds separately from write exclusivity. Admit indexed and tiled disjoint outputs and atomics. Use a library collective for bounded compaction. Require capacity, zeroed counter, non-overflowing scaled count and unique first writer. No general scatter proof is assumed.

Generate one matching host layout and per-entry resource use information. Derive named packers, stage linking, group counts, device checks and graph accesses from this data. Vulkan uses SPIR-V, Metal uses MSL or a compiled library, WebGPU uses explicit bindings and feature-specialized WGSL. Refuse unsupported profiles. Gfx owns device identity, alias checks, barriers and retirement through actual completion. Compatible reload swaps only after success. Math retains fusion, tiling and strict versus contracted choices.

## Consumer evidence

Replace displaced builders, duplicate decoding, raw offsets and target rewrites together with their callers. Exercise the post-processing pair and its brightness oracle, then culling at 0/1/63/64/65 inputs. Compare unordered visible records, 4,160 instances for 65 survivors, and a shared CPU predicate against independent fixtures. Change group width independently of 64 instances per block. Exercise actual Metal packaging, browser bindings without derivative suppression, and Math’s generated 8/64-lane kernels and 255/256/257 by 520 reductions. Reject swapped bindings, premature collective exits, overlapping writes and stale completion. Report software execution, hardware execution, validation and source evidence separately.

## Implemented command and source profile

Build the optional tool from the source checkout. Inputs must be readable under the directory where the binary runs. The tool concatenates the files in command order, inserting a newline after each one. The diagnostic byte offset is relative to that combined source.

```sh
hirsel build compiler/hirsel-gpu --frozen --package-store core/vendor --release -o hirsel-gpu
```

A map takes an ordinary function with a leading unsigned index and a single u32 result. For example, save this in `triple.hirsel`. A CPU program can also call this definition directly.

```hirsel
pub fn triple(i: u32) -> u32 {
    int.wrapping_mul(i, 3u32)
}
```

```sh
./hirsel-gpu spirv map triple 8 triple.hirsel > triple.spv
./hirsel-gpu bindings map triple 8 triple.hirsel > arguments.hirsel
./hirsel-gpu wgsl map triple 8 triple.hirsel > triple.wgsl
```

The map adds `map_output` and `map_count` after the ordinary parameters. Each invocation with global x less than the count evaluates the body and stores exactly one word at x. The tail does no reads. Dispatch in x only. Pass the output capacity in bytes to `groups_triple(args, capacity)`, reject `None` and skip a zero result. Validate the returned group count against the device before dispatch. One group has eight invocations in this example. Additional parameters can supply read-only buffers and scalar values. A map cannot supply extra writable buffers or atomic targets.

The remaining entry forms are `vertex NAME`, `fragment NAME`, `graphics VERTEX FRAGMENT` and `compute NAME X Y Z`. Vertex takes a u32 vertex ID and returns a `gpu.F4` position. Use `gpu.uv_out` for smooth location zero. Fragment takes a `gpu.F2` at that location and returns a `gpu.F4` color. Compute takes global x as a u32 and returns unit. The compiler checks both graphics entries in the same scene and links them before writing the combined product. Only concrete, supported callees reachable from the selected root enter the shader. The source of the available vector, sampling, buffer and collective declarations is [intrinsics.hirsel](../../compiler/hirsel-gpu/intrinsics.hirsel).

| Product | Result |
| --- | --- |
| `assets` | Hirsel accessors for the entry name, SPIR-V bytes and MSL source |
| `bindings` | Hirsel argument records, no-allocation packers, sizes and applicable dispatch guards |
| `msl` | Metal source, suitable for offline library compilation |
| `spirv` | A single binary Vulkan shader module |
| `wgsl` | A single WebGPU module with storage-backed parameters |
| `wgsl-immediate` | A single WebGPU module for a device supporting immediate data |

Push fields follow declaration order after the stage input. Each uses one 32-bit word. Scalar types are u32, i32 and f32. Texture, sampler, read, write and atomic resources have distinct argument types. Packers reject insufficient spare space and overlapping writable buffer slots before appending. Callers must still establish buffer sizes, resource ownership, usage and texture compatibility. In particular `gpu.load`, `load3` and `load4` use explicit word offsets. The tool does not prove arbitrary offset expressions safe. General source indexing is refused. In WGSL resource bindings use their push word index in group zero. Storage-backed parameters use group one, binding zero. The host chooses the immediate profile only when supported. WGSL has no explicit guarantee equivalent to SPIR-V NoContraction.

The native graphics library accepts a validated artifact for dynamic compute and a precompiled module plus generated geometry for offline compute. Frame graphs can derive accesses from the artifact and command words. Retirement needs the actual completion token. The Metal backend currently uses conservative limits. Live replacement, general source-level tiled writes, a browser runtime adapter and accelerating the compiler itself remain future work.

## Criteria for a compiler experiment

Start with a large independent batch such as classifying input bytes into candidate token boundaries. Return indices and flags. Keep the CPU responsible for boundary reconciliation, exact spans, UTF-8 diagnostics and stable ordering. Compare every result against the existing compiler on valid and malformed input. Measure cold setup, upload, synchronization, readback and reconciliation alongside device time. A faster kernel alone cannot justify enabling a compiler path. Keep the experiment in an explicitly selected tool until there is an end-to-end benefit.
