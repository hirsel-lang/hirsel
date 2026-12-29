# Deterministic CBOR

This workload runs [the published Hirsel codec](https://github.com/hirsel-lang/formats/blob/7e36778831c0d8f98b06316e9290d3794ef0524b/packages/cbor/cbor.hirsel)
(`hirsel.ai/cbor@1`, 1.1.1) against [PJK/libcbor 0.15.2](https://github.com/PJK/libcbor/tree/159421e6d116eec67e0eb7150940c27767298f37).
The three rows use the same 2,048 documents and 17,090,441 wire bytes.

## Corpus

[The generator](hirsel/corpus.hirsel) writes the wire format directly. Its
SplitMix64 stream starts at `0x43424f52`. Each document has a map containing
32 records and a second value nested in alternating arrays and maps down to
a maximum of 48 edges below the root. The records use unsigned and negative
integer arguments of all widths from 0 to 64 bits, binary data, UTF-8 text,
finite floats at three widths and tags for timestamps, epoch seconds and
positive bignums. Each map key in the timed set is a one-byte unsigned integer.

[The other inputs](hirsel/vectors.hirsel) preserve all 81 examples in
[RFC 8949 Appendix A](https://www.rfc-editor.org/rfc/rfc8949#appendix-A).
Two more check bytewise ordering across different key lengths and the exact
depth limit. The 21 refusals cover truncation, invalid UTF-8 including split
codepoints, illegal breaks and chunks, a reserved simple value, trailing
data, duplicate keys including a nonminimal representation, and depth 49.
These are checked outside the measurements.

## Reproducing the comparison

Run from the repository root with a release kit and a writable scratch directory.

```bash
w=tools/perf/portable/workloads/cbor-canonical-codec
out=$(mktemp -d)
trap 'rm -rf -- "${out:?}"' EXIT
"$HIRSEL" build "$w/hirsel" --release --frozen --package-store core/vendor \
    --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/$w/Makefile" check
```

The two packs use `CBR1` followed by a little-endian 32-bit length and payload
for each frame. [corpus.sha256](corpus.sha256) pins every payload under its
logical ID. [answers.txt](answers.txt) records each ID and input digest followed
by the tree and encoding digests or `rejected`. The Makefile compares fresh
output to both files and compares the two complete binary transcripts with
`cmp`. Each transcript is 45,502,729 bytes with SHA-256
`741828b359d66e0a027bfb5de27b594fe8aaea7005b690062a1ea32f2a65fdcf`.

The [oracle](hirsel/oracle.hirsel) writes zero for a refusal or one followed
by an ordered preorder traversal, the length of the deterministic encoding and
its bytes. A node carries its kind and a big-endian 64-bit argument. Integer
magnitudes, tags, simple values and collection sizes are exact. Strings carry
their original payload. Float kinds preserve the input width and the argument
holds the widened IEEE binary64 bits, including the sign of zero. The Hirsel
side also checks prefix extent, agreement with `well_formed`, encoding
idempotence and the independently supplied preferred wire bytes.

The [C peer](peer.c) checks full consumption, depth, UTF-8 per chunk and
duplicate keys after `cbor_load`. These checks apply in the timed decoder as
well. Its key comparator covers the integer, byte string and text keys used
here. For the RFC vectors it flattens indefinite items, records the original
map order, sorts keys by preferred encoding and narrows the standalone
infinities and quiet NaNs. Those are the only nonpreferred float widths in
the table. The timed inputs already use preferred widths and ordering.

## Measurement boundary

Each process loads the pack before enabling counters. Decode sums root pair
counts, validation counts accepted items and encode sums the output lengths.
The pinned Hirsel `well_formed` calls `decode` and discards the tree. The peer
also loads, validates and frees a full tree on each of these two rows.

Encode prebuilds one independent tree per document. Within the window both
sides serialize each tree to newly allocated output, release that output,
then destroy the entire batch of trees before stopping the clock. Hirsel
checks key order and sorts during canonical encoding. The peer sizes each
buffer with `cbor_serialized_size` and writes it with `cbor_serialize`, which
preserves the already canonical order. Neither side copies the prebuilt trees.

## P-core results

On 2026-12-29, the benchmark host (Core i9-13900, CPU 0) ran the portable setup
using the shared Hirsel kit `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`
and GCC 15.2.0. Both targeted x86-64-v3. The C driver and static library
used `-O3 -DNDEBUG -march=x86-64-v3` with CMake release LTO disabled.
The governor read `performance` at the start and `powersave` at a later
inspection. We did not change it or verify it between samples. The shared
host's one-minute load rose from 2.88 to 5.88 over the three rows.

Each cell is the median of five interleaved pairs after one warm-up pair
per row. `taskset -c 0 setarch x86_64 -R` fixed placement and addresses.
Acknowledged control FIFOs enabled `perf stat -D -1` around each kernel.
All 36 processes reported 100% P-core event coverage and both `cpu_atom`
events as `<not counted>`. Wall time uses each driver's monotonic clock.

| Operation | Engine | Instructions:u | Cycles:u | Wall ms | Range ms |
|---|---|---:|---:|---:|---:|
| Decode | Hirsel | 603,906,263 | 185,327,882 | 49.135 | 47.667–53.370 |
| Decode | libcbor | 1,256,663,388 | 472,498,045 | 126.235 | 119.264–148.169 |
| Encode | Hirsel | 487,322,065 | 182,478,324 | 50.353 | 46.981–53.404 |
| Encode | libcbor | 707,343,707 | 292,215,841 | 82.722 | 76.157–87.446 |
| Validate | Hirsel | 603,898,166 | 210,261,285 | 61.209 | 61.024–64.131 |
| Validate | libcbor | 1,256,644,979 | 513,329,545 | 153.306 | 146.167–158.502 |

The near-identical instruction counts for decoding and validation follow
from the shared decoder on both sides. The wall difference between these
two rows is sensitive to frequency and host load.

## Profile and reduction

The 199 Hz `hirsel prof exec` captures were short. Decode and validation
had 18 samples each and the encoder capture included the prebuild. We used
eight separate FIFO-controlled `perf record` runs per engine and operation
on CPU 0 of a second host, with the same two release images. The sampling
periods ranged from 11,999,989 to 18,999,997 retired user instructions.
The counts below locate code for inspection. Sampling and skid limit their
precision.

- The recursive `read_value` accounted for 117 of 237 Hirsel decode samples
  and 115 of 249 validation samples. The per-item budget check writes the
  success result to memory in the full decoder. The small cursor reduction
  inlined the helper and did not reproduce that cost.
- The recursive `encode_value` dispatch accounted for 74 of 195 encode samples.
  Its generated code dispatches on the value tag through a jump table.
  Key comparison accounted for another 30 samples.
- The tree release helper at offset `0x19340` accounted for 20 decode,
  20 encode and 23 validation samples. On the libcbor side, `_int_malloc`
  and `_int_free_merge_chunk` together accounted for 153 of 523 decode samples.
  In encode, `_cbor_decref_free` and `_int_free_merge_chunk` accounted for
  94 of 289. The whole-operation results include these allocation and teardown
  costs.

[The one-byte key comparison](../../../mine/veins/x64-one-byte-slice-order/)
isolates the scalar path of `compare_keys` at line 665. In the release image,
`objdump` shows `cmp`, `je`, then another `cmp` on the same bytes at offsets
`0x1e6fb` and `0x1e700`. Even with the slice lengths fixed to one in both
reductions, Hirsel keeps a byte loop and compares twice on a mismatch. GCC
lowers `memcmp(..., 1)` to one comparison, reusing its flags. This local cost
coexists with lower overall instruction counts on all three Hirsel rows.

Seven interleaved pairs at each of 100,003, 2,100,003 and 4,100,003 iterations
on the same P-core produced identical ordered folds. Reversing the operands
in the C twin changed all three answers. All 42 readings had full P-core
coverage with both E-core events uncounted. Each slope uses the difference of
the outer medians divided by 4,000,000. Linearity is the smaller adjacent
delta divided by the larger.

| Counter | Hirsel/iteration | GCC/iteration | Ratio | Hirsel linearity | GCC linearity |
|---|---:|---:|---:|---:|---:|
| Instructions | 50.500 | 15.547 | 3.248× | 99.99995% | 99.99990% |
| Cycles | 14.885 | 6.941 | 2.145× | 97.27% | 93.52% |
