# Proto3 wire codec

Run `bash hirsel-perf/run --rows proto3-wire-codec` from a portable bundle.
The three rows decode telemetry, size and encode it, and reject malformed
messages. Each row has an independent exact output check.

## Sources and reproduction

[The upstream runtime](https://github.com/hirsel-lang/proto/tree/fd767d9093b00adc7f907ad765ebf82e0e13d8dd/proto)
supplies the wire, scalar and message helpers. From that checkout run
`hirsel pack proto --frozen -o proto.hpkg` to reproduce the [archive](package/proto.hpkg).
The [lock](hirsel.lock) pins proto 1.1.0 and bitpack 1.1.2. The archive SHA-256
is `4d083e0ecee187fba0ec7dd186b3538e8f0ff434f786c780ef4e3b6bc997f48b`.
Build `protoc_gen` from the same commit with
`hirsel build protoc_gen --frozen -o protoc-gen-hirsel`. With that plugin on
PATH, run `protoc -I . --hirsel_out=hirsel telemetry.proto` in this directory
to regenerate [the typed codec](hirsel/telemetry.hirsel) with libprotoc 36.2.

[The Rust driver](peer.rs) derives the same messages with
[prost 0.14.6](https://github.com/tokio-rs/prost/tree/894f4a7f9c41f1afb8455fb6e521c067815f608d).
The [Makefile](Makefile) verifies [archive checksums](sources.sha256) before
building the libraries directly with rustc. First use needs network access
for any missing sources. The driver, prost and bytes use
`--edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.

From the Hirsel checkout, set `HIRSEL` to the shared compiler and run the
following on an x86-64-v3 Linux host.

```bash
w=$PWD/tools/perf/portable/workloads/proto3-wire-codec
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

Linux CI discovers [the package tests](hirsel/laws.hirsel) through
`ci-check portable-laws` with `--frozen --package-store core/vendor`.

## Frozen corpus and oracle

SplitMix64 starts at `0x50524f33`. Each of 256 roots contains 4,096 samples
of each packed type, with additional uint64 and ZigZag sint64 boundary
values, 20 KiB of bytes and a UTF-8 label. The tree depth is the zero-based
root index modulo 33. Branches add a leaf at every fourth remaining level.
Repeated key/value messages preserve order and duplicate keys.

Frames have a little-endian 32-bit byte length. The 25,152,862-byte
`wire.bin` includes unknown varint, fixed32, length-delimited and fixed64
fields and one unpacked tail per packed sequence. The 25,142,237-byte
`canonical.bin` contains prost's packed encodings of the original values.
The 32,433,410-byte `values.bin` records every generated field in schema
order using little-endian 64-bit scalars, 32-bit byte lengths and element
counts, and recursively listed children. It preserves the exact string
bytes and the sign bits of each offset.

Hirsel decodes both inputs and compares the entire field representation
with the generated values. It checks size and canonical bytes for every
message, then writes its own framed output. Prost decodes that output and
the input with unknowns, compares each message with its canonical peer
and checks its re-encoding. Both drivers also reject all 256 negative
frames in the 11,600-byte `malformed.bin`. There are 32 cases each for
overlong varints, incomplete length prefixes, invalid UTF-8, field zero,
mismatched groups, unmatched end groups, partial packed fixed64 values
and nesting depths 101 through 132. The group cases are malformed on both
sides. Prost can skip well-formed unknown groups while Hirsel refuses groups.
[Seven SHA-256 checks](answers.txt) cover the inputs, field dump, both
canonical outputs and both ordered rejection vectors.

## Decoder changes

The decoder keeps the first eight varint groups when a ninth byte follows.
Generated code merges each repeated child into a local message before
appending it. The constructor uses `list.new()` for empty byte fields.
In the original `batch` constructor the [empty byte literal](../../../mine/veins/empty-byte-literal-allocates/)
called `list_one_block` while the other empty lists used a shared header.

## Original measurements

The counters, assembly and BMI1 reductions below describe the
[initial workload](https://github.com/hirsel-lang/hirsel/tree/ce819f5c5d0593ede83dd4ff3d5185dcbb43d9e2/tools/perf/portable/workloads/proto3-wire-codec)
with proto `60f256f31c2d`.

### Matched counters

With an available P-core under the performance governor, use
`make -C "$out" -f "$w/Makefile" CPU=4 measure`. The two drivers preload
frames and reserve output containers before enabling perf through the
control and acknowledgment FIFOs. Decode retains the resulting trees.
Encode starts with decoded messages and one buffer per message with eight
bytes of slack for the Hirsel writer's temporary word stores. Hirsel calls
`batch_size` then `batch_encode`. Prost's `Message::encode` calls
`encoded_len` and writes into a mutable slice. Rejection records one byte
per attempt over 128 passes. File I/O, setup, hashing, and disposal of
successful results are outside the measured windows.

The [raw readings](measurements.tsv) come from test host 3 on 2026-12-29,
Linux 7.0.0-22, perf 7.0.14, Intel Core i9-13900, CPU 4 in
`hirsel_perf.slice`. CPU 4 and its sibling 5 were idle before measurement.
The rest of the machine was busy (load1 35.24), and the sibling recorded
some activity during collection. Treat elapsed time as provisional. The
governor was `performance` and the exit trap restored `powersave`.
All four user events ran at 100% on cpu_core with cpu_atom reporting
`<not counted>`. Each row ran Hirsel then prost in six interleaved pairs.
The table reports independent medians over pairs 1 through 5, excluding
warm-up pair 0. Ratios divide Hirsel by prost.

| Row | Messages | H cycles | Prost cycles | Ratio | H instructions | Prost instructions | Ratio |
|---|---:|---:|---:|---:|---:|---:|---:|
| Decode | 256 | 87,596,332 | 62,856,427 | 1.394 | 398,936,566 | 208,313,164 | 1.915 |
| Size and encode | 256 | 54,170,586 | 61,362,262 | 0.883 | 239,380,025 | 227,204,788 | 1.054 |
| Reject | 32,768 | 61,766,810 | 26,143,105 | 2.363 | 236,277,539 | 101,818,160 | 2.321 |

Both releases targeted x86-64-v3. The shared Hirsel kit was
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1` and rustc was 1.99.0
(`b940084d7`). The SHA-256 of both the Hirsel release and its
`--prof-markers --emit-evidence --json` twin was
`2c4cf3ebba22570843ce32c31330f790a96561110d88bfb7bd0b0706ba34c033`.
The peer's was
`82421dc452eb34f61720a20a68988163944b09f90b2b8ebd95f7bf5cd0524361`.

### Assembly and counters

The short `hirsel prof exec` captures at 199 Hz yielded 16, 17 and 6
samples for decode, encode and reject. They were throttled and too short
for ranking. A separate unscored capture used the same executable on
test host 4, i9-13900 CPU 12, with the performance governor restored to
powersave on exit. Each invocation used `perf record -D -1` with the same
FIFO window, `-e cpu_core/cycles/u -c 3800021`. Resolve the file offsets
from `perf script -F ip,sym,dso,dsoff` against the evidence twin's DWARF
ranges. All captured invocations passed the per-row digest checks.
These are sampled instruction addresses. Skid and throttling limit the
precision of individual addresses.

* **Decode** took 76,366,465 branches versus prost's 40,457,025 and
  recorded 392,875 versus 334,039 branch misses. Across 768 invocations,
  9,940 of 10,438 sample addresses mapped to the executable. Of these,
  2,369 fell in `read_long_varint`, including 333 in `varint_in`.
  The packed reader handles
  runs of small numbers in [scalar.hirsel](https://github.com/hirsel-lang/proto/blob/60f256f31c2d25254d7cbe0e351ad3af9fdc6f7f/proto/scalar.hirsel#L2).
  Longer values pass through `wire.read_long_varint` at `0x19060`, including
  the inlined [varint_in](https://github.com/hirsel-lang/proto/blob/60f256f31c2d25254d7cbe0e351ad3af9fdc6f7f/proto/wire.hirsel#L66)
  at `0x190d1..0x1916f`. Values spanning more than eight bytes can also
  reach the byte loop and the bitpack fallback. Prost's `decode_varint`
  at `0x15e30` branches on the continuation bits in an unrolled byte path.
* **Encode** retired 5.36% more instructions while recording fewer branch
  misses (195,611 versus 305,431) and fewer cycles. Of 258 samples from
  24 invocations, 132 were in `wire.put_long_varint`, 56 in `batch_size`
  and 55 in `batch_encode`. At `0x15820` Hirsel spreads bits with masks and
  shifts, checks space for a word and writes eight bytes at a time.
  Prost's slice encoder at `0x16380` uses successive length tests and byte
  stores. These are different source algorithms.
* **Reject** retired 40,541,295 branches versus 21,722,045, with fewer
  misses (16,302 versus 26,732). Of 269 samples from 24 invocations, 202
  were in `batch_merge`. The recursive call at `0x12beb` is surrounded by
  stack copies at `0x12b81` and `0x12d08`. Its frame reserves `0x5e0` bytes.
  The default constructor also calls `list_one_block` at `0x1189d` for the
  empty payload. Prost's `merge_field` at `0x18410` reserves `0x128` bytes
  in addition to saved registers. Their message layouts, error handling
  and recursion differ. There is no isolated new compiler finding here.

### Two BMI1 reductions

At `0x190d1` the release copies the word, XORs with all ones, loads the
high-bit mask and ANDs it with the complement. At `0x190eb` a decrement
via LEA followed by XOR selects bits through the lowest set bit. The
[complemented mask](../../../mine/veins/x64-and-not/) and
[lowest-set-bit mask](../../../mine/veins/x64-lowest-set-bit-mask/)
repeat those expressions with a loop-carried rotate and add to vary the
input. Hirsel retains the split operations. GCC emits `andn` and `blsmsk`
respectively. These comparisons isolate missed instruction selection
opportunities. The ratios describe the entire reduction loops and cannot
be applied to the full decoder.

[Raw reductions](reductions.tsv) use the scored host, CPU, governor and
Hirsel kit with GCC 15.2.0 `-O3 -march=x86-64-v3 -ffp-contract=off`.
Each arm prints its final unsigned word. All 42 pairs agreed at 10,003,
16,010,003 and 32,010,003 iterations, alternating the starting arm over
seven pairs per size. The perf counters cover the whole process. The
miner's `veins.evaluate` verified the three sizes, each ordered output,
linearity and the recorded ratios. Ratios divide the difference of the
outer medians for Hirsel by the corresponding difference for GCC. The
smaller adjacent difference divided by the larger exceeded 0.998 for
each arm and counter.

| Expression | Hirsel instructions/iteration | GCC instructions/iteration | Instruction ratio | Cycle ratio |
|---|---:|---:|---:|---:|
| Complement and mask | 8 | 6 | 1.333334 | 1.508022 |
| Mask through lowest set bit | 8 | 6 | 1.333334 | 1.067457 |
