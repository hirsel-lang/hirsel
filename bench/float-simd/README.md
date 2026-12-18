# Float packet probes

The scalar Hirsel packages run on the current compiler. `scalar` measures
preallocated four-column f64 GEMM, a split-complex radix-2 stage and
eight-residue f32 dot and negative squared L2. It checks every output word after
each timed batch. Build in release mode with Clock and Stdout grants. `bounds`
uses the existing u32×8 packet to inspect the release loop after proving both
source and destination extents. The 257-element slice begins at offset one.

`fma` takes the argument count as runtime input to prevent constant folding.
Run the executable with no arguments. Its `closed` entry takes no grants.
`entry` compares rounding and gradual underflow before and after a timed wait.
The `float_simd_stored_oracle` Cranelift test links `entry/host.c` with the
compiled guest and native runtime. The host sets MXCSR on x86-64 or FPCR on
AArch64, runs the guest through `hirsel_core_os_run`, and checks that the
host control word survives the call. The exit bits are subnormal and rounding
failures at entry (bits 0 and 1) and after resumption (bits 2 and 3). Exit 16
means the host control-word check failed.

```sh
tools/test-filter //:hirsel-core-program-tests-test-cranelift_source -- float_simd_stored_oracle --exact --nocapture
```

## Pinned backend code generation

Use the checkout's pinned Clang. Compile `llvm_packet.c` once for each
`-DWIDTH=32 -DLANES=4`, 32/8, 64/2 and 64/4, with `-O3 -ffp-contract=off -fPIC`.
Select `-march=x86-64-v2`, `-march=x86-64-v3` or the AArch64 target. Use
`-S -emit-llvm` to inspect the rounding nodes. Link an ISA's four objects into
one shared library. Link them with `end_of_view.c` as a separate executable to
exercise the last accessible packet before a protected page.

Build `//:hirsel-cranelift-example-float_packet`. Invoke it as
`float_packet TRIPLE OP WIDTH OUTPUT.o`. It prints the verified CLIF and
writes one native function taking four pointers. Combine `mul_add`,
`mul_then_add`, `lt`, `select` and `shuffle` at both widths plus `from_u64`
and `from_u64_lanes` at width 64 into one shared library. The shuffle probe
takes the last lane from the other input. The two conversion probes compare
packed lowering with explicit lane extraction. Link the Linux probe with libm.
Production helper linkage is a separate experiment below.

Run `python3 replay.py LIBRARY ../../core/front/fixtures/float-simd/words.jsonl`
from this directory, adding `--clif` for Cranelift. The caller passes words and
compares the bytes from the object. It performs no arithmetic or NaN repair.

## Closed FMA linkage

Build `//:hirsel-core-driver-example-float_closed_probe` and
`//:hirsel-pack-example-drive`. Use a grant-free `main() -> Result[(), Exit]`
returning `Ok(())` to build a control module with `--emit module`. It supplies
the actual loader ABI and program-root signature. Prepare the [native FMA input](../../tools/buck2/README.md#native-input-for-the-rust-driver-and-float-tests).
Build `toolchains//:baseline-fma` with
`--show-full-output` and use the reported object as `soft.o`.
Compile `closed_fma.c` to `probe.o` with `-O2 -march=x86-64-v2 -ffp-contract=off
-fno-builtin -fPIC`. Run `float_closed_probe CONTROL.mod OUTPUT.mod probe.o soft.o`
then `drive OUTPUT.mod`. Run the same image on a baseline-only CPU or with
`qemu-x86_64-static -cpu Nehalem`. The probe rejects host imports and checks the
two cancellation residuals, overflow cancellation and signed underflow.

## Matched arithmetic measurements

Compile `kernels.c` in three separate translation units with contraction
disabled. Use `-O0 -DREFERENCE`, `-O3` and `-O3 -DPACKETS`. Leave automatic
vectorization enabled on both optimized arms. Link the three objects with
`measure.c`. For the production x86 comparison use a v2 scalar object and a
v3 packet object. Use a v3 scalar object for the same-ISA control. On AArch64
compile both arms for the same target. The reference checks every output
before timing. Setup and validation are outside the measured interval.

The CSV columns are operation (0 GEMM, 1 radix-2, 2 dot, 3 negative squared
L2), rows, inner dimension, columns or input length, base offset, paired trial,
arm (0 scalar, 1 packet), repetitions and total nanoseconds. The paired order
alternates. GEMM starts each result at positive zero and visits k in ascending
order. Score reduces eight residue sums before processing the tail.
