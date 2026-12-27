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
even in unreachable code. The bytecode uses frame-relative slots, resolved
branch destinations and a separate call stack. A pass over each function
assigns frame slots to constants and forwards local reads within straight-line
code. It stops at writes and control-flow joins. As in wasm3's
`d_m3FoldSetLocal` and `d_m3FuseBranch`, a producer can write a local directly
and an integer comparison can branch without storing its boolean.
Both engines check memory
bounds, indirect calls and arithmetic traps. Hirsel also checks host list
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

## Native peer

[wasm3](https://github.com/wasm3/wasm3/tree/28ecb9af6d2040e474a70f7cb7f43666740141fb)
is vendored unmodified under `third_party/wasm3` with its MIT license.
The driver calls `m3_CompileModule` before execution, including the indirect
callees. Clang uses wasm3's musttail dispatch. GCC is a separate engine.
Both use the project's Linux x86-64 native release flags
`-O3 -Wfatal-errors -fomit-frame-pointer -fno-stack-check -fno-stack-protector -fno-asynchronous-unwind-tables -march=native`.
