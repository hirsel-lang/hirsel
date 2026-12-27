# Graph C printer

This package lets a benchmark compile a single [raw graph](../hirsel-compiler/GRAPH.md)
or the numbered `f0`, `f1`, … stream from the compiler's `lower` command.
It uses the compiler's canonical parser, IR validator, liveness analysis and
native operation definitions. The compiler does not depend on this package.

```sh
hirsel build compiler/hirsel-graph-c --release -o graph-c
./graph-c < kernel.graph > kernel.c
clang -std=c11 -O3 -ffp-contract=off -Wall -Wextra -Werror -c kernel.c
```

The program reads stdin and writes one C translation unit to stdout. Exit 65
means the graph was refused. Diagnostics go to stderr. The library entry points
in `local/hirsel_graph_c@0` are `graph_c.translate(text)` and
`graph_c.emit(body, function_id)`. Both return `Result[String, String]`.
For a pass comparison, call `emit` on each pass's `ir.Body` with the same ID.
Use that API for post-packing snapshots. The text format loses `Body.packed`,
so a 16-byte read can look identical to an 8-byte read. The printer refuses
vector calls whose operand counts reveal the missing range.

## Benchmark interface

A bare graph defines `hg_f0`. Numbered graphs define `hg_fN`. Include the
emitted unit in the benchmark driver and link with `-lm`. Use a little-endian
64-bit Clang or GCC target, default IEEE rounding, gradual underflow and
`-ffp-contract=off`. For a two-argument graph returning one word, the call is

```c
hg_context ctx = {.steps = UINT64_MAX};
hg_result r = hg_f0(&ctx, x, y);
if (r.status) return r.status;
return r.v[0];
```

Entry parameters follow the graph in order. Each takes a `uint64_t` word.
Pointers pass through `uintptr_t`. Floats pass as raw bits. Zero- and one-word
functions return `hg_result`, two-word functions return `hg_pair`.
A successful return has status zero. A failure sets the native cause code and
takes its continuation, including cleanup. `propagate` returns the pending code.
`unreachable` traps. Native graph bounds checks are explicit branches and raises.
Addresses require valid caller storage, just as in the original graph. Resolve
typed `index`, `element` and fallible address calculations before printing them.
An unchecked shift uses the machine's low six count bits. Checked shifts test
the full count against the operand width before shifting.

The driver supplies any external dependencies of the selected graph.

* `ctx->functions` and `ctx->data` are tables of relocated addresses.
  `ctx->context` and `ctx->stack` hold the corresponding base words.
  A `literal` uses its placed word, so retain that placement for snapshots
  that access static data.
* Indirect calls use pointers to functions with the same C signature.
  External graph functions and `hg_rt_NAME` use the graph calling convention.
  `hg_closure_ARGS_RESULTS` takes the closure address after the ordinary
  arguments. `hg_drop` and `hg_stack_check` take the context pointer and
  address or stack row, respectively.
* `hg_import_ROW` uses the ordinary C ABI. An indirect result buffer comes
  first, then the optional module context word, then the explicit arguments.
  Direct two-word imports return `hg_import_pair`. The emitted declarations
  give the exact signatures needed for the selected calls.

For `hirsel-perf mine`, compare identical inputs, outputs, failure statuses and
work units first. Measure each implementation under the same harness. Compute
the code generation gap as Hirsel minus generated C and the algorithm gap as
generated C minus peer. Keep negative deltas. Reuse the same harness and flags
when comparing adjacent pass snapshots.

## Focused parity run

Run from the repository root with `work` set to a scratch directory. The parity
program prints the generated functions with checks against Hirsel integer and
floating-point results, memory contents, cleanup effects and native statuses.

```sh
hirsel test compiler/hirsel-graph-c --all
hirsel run compiler/hirsel-graph-c/parity --release > "$work/parity.c"
for cc in clang gcc; do
    "$cc" -std=c11 -O3 -ffp-contract=off -Wall -Wextra -Werror -Werror=uninitialized \
        "$work/parity.c" -lm -o "$work/parity-$cc" && "$work/parity-$cc" || exit 1
done
gcc -std=c11 -O3 -ffp-contract=off -fsanitize=undefined -fno-sanitize-recover=all \
    "$work/parity.c" -lm -o "$work/ubsan" && "$work/ubsan"
```

On x86-64, passing `trap` to the parity binary executes the graph's
`unreachable` terminator and should raise SIGILL.

## Zstd X2 comparison

The reference was the round-two C copy of the Zstd decoder at
`7ba8ddf299095c165663f1df7962d89ec5e54b0a`. The comparison replaced
only `huffman_four_x2_fast` in that harness. The compiler at `283858c5b81`
lowered `Codes`, `X2Table`, `next_x2`, `x2_word`, `x2_load` and
`huffman_four_x2_fast` from [the decoder](../../core/std/zstd.hirsel).
The numbered stream had SHA-256
`0b20f6c2c998586c6869d8d31e4bda33c51f734268ec2cc8636f3e39b59b659c`.
The generated entry was `hg_f3`. Its words after the context pointer were
the table, streams, output positions, address of the output list handle,
input list handle and round count. Each list handle pointed to a data
pointer and byte count.

All six outputs matched the reference byte for byte and matched the recorded
SHA-256 digests. Only L1 API (130,760 bytes) took the X2 path. It used 762
four-stream rounds to write 20,434 bytes in the fast loop. Both builds used
Clang 21.1.8 with `-O3 -ffp-contract=off` on an AMD EPYC 7401P.

| Median user counters | Reference C | Generated X2 |
|---|---:|---:|
| X2 cycles per fast-loop byte | 2.668 | 3.200 |
| X2 instructions per fast-loop byte | 9.717 | 11.472 |
| Whole-frame cycles per output byte | 2.254 | 2.305 |
| Whole-frame instructions per output byte | 7.937 | 8.211 |

Eleven interleaved pairs ran on one pinned CPU. Each count subtracts one
iteration from 2,001 loop replays or 251 full decodes. Each replay restores
the input stream and output positions. Both paths checked the same final
digest. The generated function receives raw graph addresses. The C reference
passes list descriptors by value and declares some pointers `restrict`.
Those differences in what Clang can prove about aliasing are part of this
comparison. Treat the split as an estimate.

## Differential Primitive Matrix

`matrix/runner/` is a self-contained Hirsel runner that compiles a 61-cell
matrix of scalar, aggregate and SIMD primitives (`matrix/main.hirsel`) in one
Hirsel release build and one `hirsel-graph-c` → `clang -O3` build, verifies
exact output parity on every cell, disassembles both binaries with `objdump`,
and flags instruction-count gaps, un-inlined calls, remaining bounds checks,
and missing hardware instructions (`rol`/`ror`, BMI2 shifts, `f32` 4-byte
packing, `cmov`/SIMD `minps`/`maxps`, baseline SSE2 shuffles without
`pshufb`/`cpuid`, redundant `psrad` or NaN canonicalization, inline
`aesenc`/`pclmulqdq`).

```sh
hirsel build compiler/hirsel-graph-c/matrix/runner \
  --workspace-root compiler/hirsel-graph-c/matrix/runner \
  --release --grant Exec=host -o /tmp/hirsel-matrix-runner
/tmp/hirsel-matrix-runner
/tmp/hirsel-matrix-runner --target-cpu x86-64-v3
/tmp/hirsel-matrix-runner --compiler head
/tmp/hirsel-matrix-runner --json
/tmp/hirsel-matrix-runner --strict
```

By default (`--compiler auto`), `--target-cpu baseline` disassembles the
release binary built by `$HIRSEL build --release` and `--target-cpu x86-64-v3`
disassembles the `x86_v3` machine code emitted by the workspace's
`hirsel-compiler` via `hirsel-graph-c`. Use `--compiler head` to inspect
workspace `hirsel-compiler` baseline codegen before a kit roll.

## Causal ladder and capture replay

Generated C has three explicit rung names. `native` and `peer` are comparison labels.

| rung | invocation marker | compiler flags |
| --- | --- | --- |
| `gen_c_v3_reg_ticks` | `// rung:gen_c_v3_reg_ticks` | `-std=c11 -O3 -m64 -march=x86-64-v3 -ffp-contract=off -fno-math-errno` |
| `gen_c_alias` | `// rung:gen_c_alias` | the same flags, with typed packed loads and stores |
| `gen_c_simd` | `// rung:gen_c_simd` | the same flags, with `<immintrin.h>` intrinsics where the operation has an exact intrinsic |

For example, `graph-c --rung gen_c_simd < kernel.graph` emits the SIMD rung. The library
API is `graph_c.translate_rung(text, graph_c.Simd)`, `graph_c.emit_rung(body, id, rung, buffers)`,
and `graph_c.capture(meta, graph, inputs, expected)`. `capture` refuses before execution when
`schema` is not `hirsel.perf.hot_fn_capture/1`, or when any of `graph_sha256`, `arg_digest`, or
`expected_output_digest` differs from the bytes supplied. `kernel.graph` starts with
`packed <start> <len>` followed by canonical raw graph text. `entry_signature` is
`(word,buffer)-><return-word-count>`. `inputs.bin` is a sequence of little-endian length-prefixed
invocations. Each invocation starts with a little-endian payload length that excludes the length word, then a steps word and one little-endian word per entry
parameter, with a byte length and bytes for each `buffer`. `expected.bin` contains one status word,
return words, and the complete post-call bytes for each invocation.
The typed JSON wire format encodes `capture_count` as a decimal JSON string, for example
`"capture_count":"1"`, like the `u64` metric fields in the replay report.

Replay a capture directory from the process working directory with
`graph-c --replay <out-dir> > replay.json`. The command exits nonzero after emitting the report if
any rung has a failed parity verdict or a non-positive or incomplete path count.

A machine-readable replay row uses this shape for each rung

```json
{"rung":"gen_c_simd","compiler":"clang","flags":["-std=c11","-O3","-m64","-march=x86-64-v3","-ffp-contract=off","-fno-math-errno"],"build_ns":"0","instructions":"0","code_bytes":"0","runtime_ns":"0","path_count":"1","output_digest":"<sha256>","parity":true}
```

The `graph_c.parity` law suite and `matrix/runner` exercise full output buffers. A replay consumer
must retain every invocation row and require `path_count == capture_count`, a positive path count,
and byte-for-byte equality with `expected.bin`.
