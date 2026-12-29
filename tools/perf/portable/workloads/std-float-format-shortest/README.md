# Shortest IEEE-754 float formatting

The Hirsel driver calls `std.float.shortest64`, `std.float.shortest32`,
`std.float.push_f64` and `std.float.push_json_f64` from `core/std/float.hirsel`.
The peer is Dragonbox 1.1.3 at commit
`3053a74ac81099591a12a55341a203d9688fbb92`, built with
`c++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3`.

## Corpus and oracle

`corpus.hirsel` uses SplitMix64 seed `0x44524742` and writes `1,048,576`
little-endian bit patterns for each width. The corpus spans uniform finite
values across the full exponent range (`1e-308..1e308` / `1e-38..1e38`), short
decimal integers and currency-grid values (`1e-8..1e7`), power-of-two boundary
ties, subnormals, signed zeros, NaNs and both infinities. `corpus.sha256` pins
the generated input bytes:

```text
e1c8eed655d22f5b62e721b8a69960523ee518203ca5de8ee78fd8256ef685da  f64.bits
f5cbceae7e5a934a61b6908a3e6ce18cc1514b673816f0e1e842720a58c0a914  f32.bits
```

`make check` generates the corpus and verifies `corpus.sha256`, then runs
`./hirsel check` and `./peer check .`. Hirsel computes normalized tuple, plain
decimal and JSON formatting SHA-256 digests in `answers.hirsel.txt`, verifies
that every finite `push_f64` output round-trips bit-for-bit through
`std.float.parse64` (and `f32` via narrow round-trip), and checks canonical
spellings on signed zero (`0`, `-0`), `inf`, `-inf`, `NaN` and JSON `null`. The
peer compares every finite nonzero tuple against `jkj::dragonbox::to_decimal`
and records the mismatch count in `answers.peer.txt`:

```text
f64 1048576 134c0e3e8aac076f1f8832aa9997ccdd5c4496a1390e1ca6a0de894c0a40cd57 d9a26a1f67ead13d7aff3f925e6cded121ef55959286bfecc3f495c3f5a30c3d 8e7fafe41d51ed5ddd5774c57deb0ea2c68ba98f37f183142fe02135c35d3941 roundtrip=1048570 specials=6
f32 1048576 8a6b8b26c1653e8d398acb1106e827456535d0c7839d40d27ecfa6fdf72ad23e 08c63594116a00e4c39b129d697dbc55da13a7325a9015d0f5cadba253e2af22 roundtrip=1048570 specials=6
f64 1048576 tuple_mismatches=0
f32 1048576 tuple_mismatches=0
```

## Measurement

Both executables preload immutable bit arrays before the timed loop and reuse a
preallocated output buffer (`512` bytes for Hirsel `push_f64`/`push_json_f64`,
`64` bytes for Dragonbox `to_chars_n`). Corpus generation, tuple comparison,
round-trip verification, hashing, file I/O and process startup are outside the
kernel window. Each row is measured in paired ABAB order (Hirsel, Dragonbox,
Hirsel, Dragonbox) after one warm-up per row on a single pinned Intel hybrid
P-core (`x86-64-v3`) with `perf stat` control FIFOs bounding `cycles:u` and
`instructions:u` to the kernel loop. Every sample in `measurements.tsv` reports
`cpu_core` at `100.00%` and `cpu_atom` as `<not counted>`.

Mean per-float metrics across the paired ABAB samples (`8,388,608` values/sample
for `shortest64`/`shortest32`; `4,194,304` values/sample for
`push_f64`/`push_json_f64`):

| Row | ns/float Hirsel / Dragonbox | instructions/float Hirsel / Dragonbox | cycles/float Hirsel / Dragonbox |
| --- | ---: | ---: | ---: |
| `shortest64` | 65.30 / 25.51 (2.56x) | 361.1 / 128.3 (2.81x) | 137.5 / 55.8 (2.46x) |
| `shortest32` | 45.55 / 21.15 (2.15x) | 299.0 / 89.9 (3.32x) | 103.0 / 48.1 (2.14x) |
| `push_f64` | 125.74 / 45.58 (2.76x) | 868.5 / 214.8 (4.04x) | 289.4 / 104.4 (2.77x) |
| `push_json_f64` | 120.33 / 44.33 (2.71x) | 883.2 / 214.8 (4.11x) | 279.8 / 104.5 (2.68x) |

## Compiler finding

Profiling `shortest64`, `push_f64` and `push_json_f64` on a pinned P-core
identified a repeated constant-divisibility lowering defect in
`core/core/core_ryu.hirsel` (`decimal_trailing_places`, line 440, and `strip`,
line 513) and `core/std/float.hirsel` (`shortest_for_output`, line 1018). For
`n % C == 0` followed by `n /= C` with constant powers of ten (`100000000`,
`10000`, `100`, `10`), Hirsel emits a full 128-bit `mulx`/`mul` + `shr` +
`imul` + `sub` to test divisibility, discards the quotient, and executes a
second magic-multiplier division in the taken branch. GCC (`-O3 -march=x86-64-v3`)
lowers the divisibility test to a 64-bit multiplicative inverse (`imul` +
`rorx` + `cmp`). In the isolated live loop
[`x64-u64-const-divisible-quotient`](../../../mine/veins/x64-u64-const-divisible-quotient),
Hirsel executes `48.75` instructions/iter (`11.35` cycles/iter) against GCC's
`38.75` instructions/iter (`8.24` cycles/iter) — `1.26x` instructions and
`1.38x` cycles.
