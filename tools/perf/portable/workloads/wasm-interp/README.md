# Scalar WebAssembly interpreter

Run `bash hirsel-perf/run --rows wasm-interp` in an unpacked portable bundle.
This benchmark exercises dispatch and call frames in a single thread. It has
no role in loading or running application code.

## Corpus

The C programs and their compiled modules are original fixtures under the
repository license. Regenerate them in `corpus/` with Clang and LLD 21.1.8.

```sh
for src in *.c; do
  clang-21 --target=wasm32 -mcpu=mvp -O2 -ffp-contract=off -fno-unroll-loops \
    -fno-builtin -fno-optimize-sibling-calls -nostdlib \
    -Wl,--no-entry,--export=run,--strip-all "$src" -o "${src%.c}.wasm"
  chmod 644 "${src%.c}.wasm"
done
```

| Row | Argument to run | Work |
|---|---:|---|
| fib | 27 | Two recursive calls per internal node |
| integer | 180000 | 64-bit arithmetic, unsigned division and variable shifts |
| sieve | 49152 | Byte loads and stores with variable strides |
| crc | 400000 | CRC-32 table construction and indexed reads |
| mandelbrot | 84 | Double-precision iteration, single-precision shading and raw result bits |
| states | 200000 | A 16-way switch lowered to br_table |
| indirect | 220000 | Four function table entries with a shared signature |
| raster | 128 | Triangle setup, clipping, depth tests, interpolation and color buffer checksum |
| translate | 128 | Translate and instantiate raster 256 times, then run the last instance once outside the timer |

## Equal work

Setup runs the same files through all three builds. It compares the module
digest, argument, unsigned result bits, memory size and FNV-1a digests of
every memory byte and every global in declaration order. Each global
contributes a zero-extended little-endian eight-byte slot. This includes the
unexported stack pointer. No output depends on a NaN payload. The portable
runner compares the same fields and work units on each sample.

The Hirsel translator checks section structure, indices, types, control
flow, stack heights, initializers and segments. It accepts a closed subset
of MVP with one nonempty memory, literal initializers, active segments,
scalar signatures and a single `run(i32) -> i32` entry. It refuses imports,
custom sections, start functions, memory growth and unsupported instructions
even in unreachable code.

Each operation is one 64-bit word: an eight-bit tag, two 14-bit frame slots
and 28 bits that hold a third slot, an immediate, a memory offset or an
absolute branch target. Translation keeps local reads and constants pending
until something consumes them. It settles them at block entries, calls and
joins, and before a write to the local. A producer can write a local
directly, an integer operation or comparison can take a constant as an
immediate, and every comparison can branch without storing its boolean.
Slots are masked to the 8192-slot stack. The mask never changes one, because
a call is refused unless the callee's whole frame fits. A frame reserves one
slot for each constant, up to 64, whether or not it became an immediate.

The translator combines a loop counter step with its comparison and
branch, including a counter on either side of `!=`. It can also combine a
scaled index with a load, a 32-bit add with another add or a shift, a
logical right shift by a constant with XOR, and a 64-bit integer product
with an add. Double-precision multiply followed by add or subtract and
subtract followed by add keep both roundings.

Further combinations cover 64-bit loop counters, 32-bit counters with a
variable step, a pair of moves or in-place adds, an add copied to a second
local, a masked and scaled table load, a byte load that decides a branch, a
shift that selects a `br_table` case, a three-way OR, AND followed by OR with
a constant, a variable right shift with XOR, and an add followed by a rotate.
An operation that reads 32 bits takes its operand from before an
`i32.wrap_i64`. A value that waits on the stack goes straight to the local it
ends in, unless something in between branches, calls or uses either slot.
A jump whose target is a branch or a return becomes a copy of that operation,
followed by a jump to what comes after the original.

The interpreter adds the frame base to all four slot fields of a word in one
addition. Immediates, offsets and targets come from the unmodified word.

`interpret` calls nothing that returns to its loop, so the program counter,
frame base and code pointer stay in registers. Float to integer truncation
and rounding leave it for `convert` and re-enter.

Both engines check memory bounds, indirect calls and arithmetic traps. Hirsel also checks host list
indices and caps call depth at 1024. Both have 64 KiB of value stack with
different frame layouts. Neither meters the guest.

A separate `count` translation inserts counter operations before original
instructions. It counts block and loop entry once on entry, excludes else
and end delimiters, and counts a branch back to a loop at the branch.
Setup verifies the counts in the manifest against that pass. Timed runs
use an uninstrumented translation. One unit is one dynamic Wasm instruction
for execution and one complete module for translation. The timer and perf
control window exclude file reads, counting and hashing. Execution includes
one call and its result. Translation includes validation, allocation,
initialization, code generation, export lookup and releasing previous
instances. No guest instructions execute in that window.

## Execution cost

Median within-pair cycle ratios over 63 rounds:

| Row | Instructions, new / old | Cycles, new / old | Cycles, new / wasm3 Clang | Cycles, new / wasm3 GCC |
|---|---:|---:|---:|---:|
| fib | 1.034 | 1.014 | 0.75 | 0.68 |
| integer | 0.658 | 0.674 | 1.17 | 1.22 |
| sieve | 0.781 | 0.802 | 1.30 | 1.14 |
| crc | 0.807 | 0.808 | 1.13 | 1.10 |
| mandelbrot | 0.928 | 0.957 | 1.71 | 1.44 |
| states | 0.778 | 0.856 | 1.26 | 1.16 |
| indirect | 0.847 | 0.850 | 0.99 | 0.91 |
| raster | 0.750 | 0.763 | 1.47 | 1.28 |
| translate | 1.056 | 1.051 | 0.44 | 0.42 |

"Old" is the translator before the further combinations above. The
measurement used release kit `243a7f4e4a1d`, x86-64-v3 and Core i9-13900
P-cores with ASLR disabled. Each round rotated the order of the four builds on
the idlest core pair. Other work kept the machine's load average near 17, so
cycles include contention and instruction counts are the steadier figure.

wasm3 passes values between operations in registers through tail calls. This
interpreter stores every result in its frame and dispatches from one `match`.

## Translation buffers

The code section owns one assembler and one set of local types, operand
types and control blocks. The translator clears the validation buffers
between function bodies and seeds each local table from its signature.
Initial capacities for instructions, operations and literals use the first
8 KiB of the code section as a size estimate. Larger inputs grow the
buffers as needed.

For 256 translations of `raster.wasm`, the median fell from 2.530 ms to
2.462 ms. The candidate was faster in all 11 pairs. The median within-pair
ratios were **0.9767× time**, **1.0037× instructions** and **0.9847× cycles**.
In a separate `hirsel prof exec --mem=exact --no-cpu` capture over 16
translations, allocations fell from 711 to 519 and peak live storage grew
from 276,352 to 281,440 bytes.

The measurement used release kit `243a7f4e4a1d`, x86-64-v3 and one quiet
Core i9-13900 P-core with ASLR disabled. Each round ran the baseline,
four variants and both wasm3 builds. After one warmup, the 11 samples
gave peer medians of 11.298 ms for Clang and 12.703 ms for GCC. All 84
runs had full P-core coverage, `cpu_atom` reported `<not counted>`, and
the input, result, memory, globals and work units agreed. All eight
execution rows also matched both peers and the counted translation.

## Native peer

[wasm3](https://github.com/wasm3/wasm3/tree/28ecb9af6d2040e474a70f7cb7f43666740141fb)
is vendored unmodified under `third_party/wasm3` with its MIT license.
The driver calls `m3_CompileModule` before execution, including the indirect
callees. Clang uses wasm3's musttail dispatch. GCC is a separate engine.
Both use the project's Linux x86-64 release flags
`-O3 -Wfatal-errors -fomit-frame-pointer -fno-stack-check -fno-stack-protector -fno-asynchronous-unwind-tables -march=x86-64-v3`. Hirsel also targets `x86-64-v3`.
