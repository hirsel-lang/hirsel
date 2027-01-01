# Streaming text decoding

The driver calls a [Hirsel decoder](hirsel/text.hirsel) taken from
[hirsel-lang/encodings at 2ebe4b6d](https://github.com/hirsel-lang/encodings/blob/2ebe4b6dd783e4b5de270d8eafe5f74c5796c2b8/text.hirsel)
under its [MIT license](LICENSE). Unlike that file, it decodes runs of UTF-16 with
`string.push_utf16_le` and `string.push_utf16_be`.
The [peer](peer.rs) uses [encoding_rs 0.8.44](https://github.com/hsivonen/encoding_rs/tree/8e8556af3cf976392b993a9dbe07456a5ef58469).
The [Makefile](Makefile) fetches that commit and checks the five dependency archives
against [crates.sha256](crates.sha256). It compiles the library with its default
`alloc` feature and the driver with the same flags.

## Corpus and oracle

The portable setup runs `make check`. SplitMix64 starts at `0x454e4331` and
generates 512 independent 64 KiB documents. UTF-8 has 64 ASCII documents
without a BOM and 64 marked documents mixing Latin, Cyrillic, CJK and emoji.
Each of UTF-16LE, UTF-16BE, Windows-1252, UTF-32LE, UTF-32BE and Latin-1 has
64 documents. Unicode documents with a BOM start with a supplementary
scalar. The first 12 bytes arrive individually, splitting every BOM and the
first multibyte scalar or surrogate pair. The remaining chunks cycle through
1 to 73 bytes, ending at the document boundary. Each document ends with one LF.

The generator retains the source text for every document. On all 320 shared
documents the Rust oracle checks `Encoding::for_bom`, strict one-shot decoding
after BOM removal and a fresh streaming decoder with BOM removal and a final
empty feed. Both results must equal that text. The Hirsel oracle checks
`detect_bom`, the reported encoding and BOM length, the exact number of bytes
consumed, and every decoded byte against the same text in both modes.
This also checks both UTF-32 byte orders and Latin-1 independently of chunking.
Windows-1252 and Latin-1 use explicit encodings. Other documents use detection.

Both drivers check 256 additional 64-byte inputs whole and one byte at a time.
Both reject 96 overlong or truncated UTF-8 inputs and 128 lone high or low
UTF-16 surrogates. For the other 32, Hirsel rejects undefined Windows-1252
bytes 81, 8D, 8F, 90 and 9D (hex). The WHATWG decoder maps them to C1 controls,
which the peer checks explicitly. Hirsel also checks the error kind and exact
byte offset and requires the complete error to match across feeds.

[corpus.sha256](corpus.sha256) pins the raw files, UTF-8 answers and negatives.
In the order UTF-8, UTF-16LE, UTF-16BE, Windows-1252, UTF-32LE, UTF-32BE,
Latin-1, the SHA-256 digests of the concatenations are

| Data | Bytes | SHA-256 |
| --- | ---: | --- |
| Valid input | 33,554,432 | `6b03d8dc1517eb4f36251d66c7d4b6996bdeea467a74056b7d5a67cdd48ba393` |
| Decoded UTF-8 | 32,590,847 | `299109a7ead2d617408e44c76d7e0acbe68e98f732dabfb09ea9f301d798e1e6` |

## Measurement

In the extracted bundle, run
`bash hirsel-perf/run --prepare --rows encodings-streaming-text-decode`
and then `bash hirsel-perf/run --measure --rows encodings-streaming-text-decode`.
Both engines target x86-64-v3. The build uses
`hirsel build --release --target-cpu x86-64-v3` and
`rustc --edition 2024 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.

Each invocation reads the immutable input, computes chunk boundaries and
reserves a 192 KiB string before enabling counters. The streaming rows reuse
that string across documents and include decoder construction, every feed
and finalization. One-shot rows include the native result cost of
`decode` or `decode_as` and the peer's strict decode, which can borrow UTF-8.
The timed loop makes two passes and accumulates lengths and boundary bytes.
The full comparison, SHA-256, file I/O, startup and profiling are outside the
timed interval. The portable runner checks the operation, pass count, input
bytes and accumulated guard across engines.

The historical `utf8-once` row compares an owned Hirsel string with a
borrowed Rust `Cow`. Two controls use the same documents and BOM detection.
In `utf8-view`, Hirsel calls `string.view_utf8` and Rust requires a borrowed
result. In `utf8-owned`, Hirsel calls the same one-shot decoder and Rust
materializes the string with `into_owned`. The peer passes that result
through `black_box` so the copy stays in the timed loop. Setup verifies all
128 UTF-8 documents byte for byte and rejects 96 malformed UTF-8 inputs.
Report these controls separately from the historical row.

## Admission run

[Raw samples](measurements.tsv) were collected on an Intel Core i9-13900,
logical CPU 0, with Hirsel `09747eb3e8541ac82fa712d206ce55bc4f12d935`
and rustc 1.99.1. After warming each executable once per row, six pairs
alternated which engine ran first. Each cell gives the six-run mean
per raw byte, Hirsel first and encoding_rs second. These are short paired
measurements on a shared host, load 17 to 22. The UTF-16 rows predate the
decoder's use of `string.push_utf16_le` and `string.push_utf16_be`.

The decoder has not changed since the previous run on Hirsel `243a7f4e`, when
`utf8-once` took 18.95 times the peer's cycles. About nine tenths of that row was
the runtime's byte-at-a-time UTF-8 check, which the UTF-16 rows also run on
each block they produce. Hirsel `655b364e1e8` replaced it with an AVX2 check.
`utf8-once` now takes 1.28 times the peer's cycles. The rest is the copy into an
owned `String`: the peer returns the input borrowed. A caller that can borrow
may use `detect_bom` and `string.view_utf8` instead.

The other one-shot rows take 0.18 to 0.34 times the peer's cycles. The UTF-16
streaming rows are level with it on cycles and take 1.44 times its instructions.

| Row | ns/B | Instructions/B | Cycles/B |
| --- | ---: | ---: | ---: |
| utf8-once | 0.0848 / 0.0666 | 0.5697 / 0.4952 | 0.3149 / 0.2466 |
| utf8-stream | 2.2585 / 4.0098 | 13.0258 / 16.6317 | 8.5234 / 15.5093 |
| utf16le-once | 0.7467 / 2.6783 | 10.3192 / 12.6175 | 2.8406 / 10.3411 |
| utf16le-stream | 5.0381 / 5.0333 | 32.9300 / 22.8688 | 19.4007 / 19.2229 |
| utf16be-once | 1.2561 / 3.6660 | 10.4370 / 12.6114 | 4.7533 / 13.9517 |
| utf16be-stream | 4.6898 / 4.4586 | 33.1101 / 22.8594 | 18.0378 / 17.2673 |
| windows1252-once | 1.1337 / 6.1793 | 21.1905 / 38.4242 | 4.3511 / 23.8638 |
| windows1252-stream | 3.7285 / 7.4731 | 34.5564 / 45.0918 | 14.3129 / 28.7502 |

For an individual sample, run the following in the setup directory after
`make check`. Use a new sample name for each invocation and select a free
P-core. The two FIFOs delimit the counted section. All 96 samples had
100.00% running time for both `cpu_core` events and `<not counted>` for
both `cpu_atom` events. Every row matched on units, passes and guard.

```bash
cpu=0 engine=hirsel row=utf16le-stream sample=one
mkdir "$sample" && mkfifo "$sample/perf.ctl" "$sample/perf.ack"
taskset -c "$cpu" perf stat -D -1 --control="fifo:$sample/perf.ctl,$sample/perf.ack" \
  --no-big-num -x ';' -o "$sample/counts" -e cycles:u,instructions:u \
  -- "./$engine" "$row" 2 "$sample"
```

## Sampled compiler issue

These samples are from the earlier decoder at `20f2f5f4`, which stored one byte
at a time into a 2,048-byte stage. The current decoder stores whole blocks.

Two separate `perf record -e cpu_core/cycles/u -c 200003` captures of
`hirsel utf16le-stream 64` retained 3,319 and 3,446 samples and lost none.
The release image and the build with `--report-frames --emit-evidence --json`
had the same SHA-256,
`3f70c264bad2cd75c52337a43e6ebcdcdcdea5958c0bccbf8edaba274b39e009`.
The compiler placed `decode_utf16_span` at file offset `0x161a0` with 4,531
code bytes and a 2,544-byte frame. Its range contained 1,762 and 1,856 samples.
Compiler remarks included `spill_hoist_no_saving` and `sel_place_unfolded_offset`.
The duplicate range check is visible in the instructions for the ASCII store
at [text.hirsel line 469](https://github.com/hirsel-lang/encodings/blob/20f2f5f42fd341a2932ebc0bfa9726d80bd2049e/text.hirsel#L469).

```asm
167a2  mov -0x928(%rbp),%r8
167a9  cmp $0x800,%r8
167b0  jae 16d39
167b6  mov -0x928(%rbp),%r8
167bd  cmp $0x800,%r8
167c4  jae 17143
167ca  mov -0x38(%rbp),%r10
167ce  mov %sil,(%r8,%r10,1)
```

The first compare received 334 samples across both captures. Its fallthrough reloads the same
unchanged index and checks it against 2,048 again. The
[inline-store-range-recheck reduction](../../../mine/veins/inline-store-range-recheck/)
has the same two checks on the fast path at `0x72a4` and `0x7267`.
The matching [probe](../../../mine/defect_probes.hirsel) looks for the store
guard within a sampled loop that already tests capacity. GCC 15.2.0 emits
one check at `0x1155` for the bounds-checked C twin. Seven alternating pairs
at each of 100,003, 10,100,003 and 20,100,003 iterations had identical ordered
output. Swapping the first two bytes in the twin's fold changed the result.
The measured three-point slopes were 1.438464 times GCC's instructions and
1.273777 times its cycles. Those ratios describe the reduction alone.
