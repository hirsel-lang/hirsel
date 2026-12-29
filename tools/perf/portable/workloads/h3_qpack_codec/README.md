# HTTP/3 QPACK

The four rows call the QPACK implementation from
[hirsel-lang/h3](https://github.com/hirsel-lang/h3/tree/c6055611c91da325fe0f0ada4ea0f800b6e727cb)
and [nghttp3 1.20.0](https://github.com/ngtcp2/nghttp3/tree/e06a4e9d4e40880e396484c29db30413ac0ffaba).
The [workspace](hirsel.hdata) keeps H3's dependency on
[http_wire 1.0.6](https://github.com/hirsel-lang/http_wire/tree/b0bf291f084ab43df9cb9dbdf85d5b8134ee6d66)
separate from the runner's HTTP stack. The [archive](package/h3.hpkg) comes from
`hirsel pack . -o h3.hpkg` at that H3 commit after `hirsel lock`. Its root is
`sha256:1c7d1855cd99e0eda9df1eec4dc5f8e1157a78cecddaa5cf40698ae42208cb25`.
The [Makefile](Makefile) compiles the QPACK translation units and their dependencies
with `cc -O3 -DNDEBUG -march=x86-64-v3`. The first peer build needs Git access
to the pinned commit. The portfolio's peer build command can populate the cache.

Run the [portable workload](workload.json) with
`bash hirsel-perf/run --rows h3_qpack_codec`. For just the interoperability
check, run from the source checkout with a release kit and a scratch directory.

```bash
w=$PWD/tools/perf/portable/workloads/h3_qpack_codec
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

## Corpus and oracle

[The generator](hirsel/corpus.hirsel) starts SplitMix64 at `0x51504143`.
The first 256 responses contain only indexed fields. Another 768 requests and
responses exercise long Huffman strings, literal names, name references and
never-indexed fields. Together they contain 8,448 fields, including 1,536
sensitive ones. The static wire has 3,840 Huffman names and 4,992 Huffman values.

Each dynamic connection has 512 sections and 5,120 fields. Three new values
enter the table per section. The authority and service change every eight
sections, giving exactly `3 * (i + 1) + 2 * (floor(i / 8) + 1)` inserts through
zero-based section `i`. This exercises reuse before either encoder needs to
duplicate a draining entry. Every eighth section arrives before its encoder
bytes, must block without emitting fields, and resumes after the inserts.
Each group uses stream IDs `4 * i`.

| Capacity | First eviction at i | Entries evicted | Insert count | Final bytes | Required Insert Count wraps at i |
|---:|---:|---:|---:|---:|---|
| 4,096 | 17 | 1,606 | 1,664 | 4,020 | 78, 157, 235, 314, 393, 472 |
| 16,384 | 72 | 1,428 | 1,664 | 16,326 | 314 |

[H3](hirsel/codec.hirsel) and [nghttp3](peer.c) each produce a stream,
read the other stream and compare every ordered name, value and sensitivity
bit with the original input. The oracles check insert counts, resident bytes,
blocking and feedback at every section. Both also run [RFC 9204 Appendix B](https://www.rfc-editor.org/rfc/rfc9204#appendix-B)
through cancellation, delayed duplication and eviction. The ten [negative inputs](hirsel/vectors.hirsel)
require eight decompression errors and two encoder-stream errors. They exercise bad
Huffman padding, EOS, invalid relative and post-base indices, incomplete integers
at field-section end, excess capacity and a duplicate from an empty table.

All lengths and counts in the [frozen transcripts](corpus.sha256) are little-endian
u32s. Each blob starts with its length. `headers.bin` gives the field count followed
by name and value blobs and a one-byte sensitive flag per field. `vectors.bin` is a
sequence of blobs. Each wire record carries three blobs (encoder instructions,
prefixed section, decoder feedback), the cumulative insert count and resident
bytes. On these inputs the two 445,533-byte transcripts also agree byte for byte.

## Measurement

Each sample makes 32 passes over the row. Each pass starts with its own empty
codec pair and reserved byte and field buffers. Both programs preload inputs
before enabling counters and read monotonic clocks inside the acknowledged
FIFO window. Static encode returns contiguous sections, with nghttp3 copying
its short prefix into reserved headroom. Both static decoders read the same
238,809 bytes from the nghttp3 stream per pass. The C decoder copies emitted
names and values into reusable contiguous storage and releases each reference.

Both dynamic rows include compression, encoder stream ingestion, blocked
resumption, field materialization and feedback returned to the encoder. Table
growth and eviction are included. Setup, connection teardown, byte verification,
hashing, process startup and all HTTP/3 framing are outside the window. The
measured outputs sum encoded lengths or decoded field counts. The portable
checks fix both the sums and section counts across engines.

## First use

On 2026-12-29 the shared kit at `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`
built the driver with `--release --target-cpu x86-64-v3`. GCC 15.2 built the
peer. Setup on the build host passed both directions, all vectors and all four
digests. The same images and inputs ran on a separate Core i9-13900 host.
CPU 3 was idle during the immediately preceding one-second observation.
Its sibling was 56.57% idle. The governor was powersave and load1 was
4.43 at the start and 4.39 at the end. Wall times describe this shared host.

The [raw readings](measurements.tsv) include one warm-up pair (suffix 0)
followed by five interleaved pairs per row. The medians below exclude
warm-up. Each run used the P-core mask from `/sys/devices/cpu_core/cpus`,
then `taskset -c 3 setarch x86_64 -R perf stat -D -1` with FIFO control.
All 48 workload and 42 reduction runs reported 100% P-core coverage
and `<not counted>` on every corresponding E-core event.

| Row | Engine | Instructions:u | Cycles:u | Kernel ms | Range ms |
|---|---|---:|---:|---:|---:|
| Encode | H3 | 393,110,314 | 71,657,947 | 15.034 | 14.836–15.455 |
| Encode | nghttp3 | 304,482,602 | 82,540,827 | 17.582 | 15.958–18.178 |
| Decode | H3 | 365,667,779 | 127,608,641 | 26.522 | 26.275–27.505 |
| Decode | nghttp3 | 341,688,934 | 188,764,918 | 39.655 | 38.732–40.852 |
| Round trip 4 KiB | H3 | 476,719,709 | 147,000,478 | 31.332 | 30.923–31.626 |
| Round trip 4 KiB | nghttp3 | 446,412,771 | 170,889,276 | 36.638 | 35.370–37.636 |
| Round trip 16 KiB | H3 | 479,749,473 | 148,256,126 | 31.849 | 31.454–32.170 |
| Round trip 16 KiB | nghttp3 | 691,970,152 | 255,110,306 | 54.733 | 54.003–55.214 |

## Algorithm and code generation

[nghttp3's lookup](https://github.com/ngtcp2/nghttp3/blob/e06a4e9d4e40880e396484c29db30413ac0ffaba/lib/nghttp3_qpack.c#L813-L849)
walks a name bucket to find matching values. A larger table keeps more
distinct values under the same three high-churn names. H3's
[find_field](https://github.com/hirsel-lang/h3/blob/c6055611c91da325fe0f0ada4ea0f800b6e727cb/qpack_dynamic.hirsel#L696)
starts from a hash of both name and value. The peer's larger instruction
count at 16 KiB is consistent with that lookup cost. Short FIFO-controlled
instruction samples put 20 of 59 in libc's `memcmp` at 16 KiB and 5 of 36 at
4 KiB. These small samples only suggest where to look.

For H3, run `hirsel prof exec "$out/hirsel" --set host.prof.cpu_hz=199 --out
decode.hprof -- decode profile` with a new profile path per capture. The last
argument repeats the normal batch 32 times. At 999 Hz the profiler withheld
rankings because of throttling. At 199 Hz on CPU 6 of the build host, eleven healthy
static decode captures had 3,003 samples, four incomplete stacks and no lost
samples. The Huffman pair decoder `decode_symbols` appeared in 2,247 samples
and accounted for 75.3% of retained cycle weight by self time. The static
encoder's 263 samples put `huffman_encode` first. The dynamic profiles showed
unwind failures, so they serve only to locate code.

The [matched reduction](../../../mine/veins/x64-qpack-low-word-store/)
isolates the low-word store in
[decode_symbols](https://github.com/hirsel-lang/http_wire/blob/b0bf291f084ab43df9cb9dbdf85d5b8134ee6d66/field_coding.hirsel#L623-L625).
In the driver, `movzx r8d,si` at 0x2ccb4 feeds only the word store at 0x2cccd.
The high bits of the original register remain live for the stride and shift.
The reduction emits the same redundant extension at 0x7447 before storing
`r13w` at 0x7458. GCC stores the low word directly. Hirsel also keeps three
address and bounds instructions in the reduction even though a position
masked by 255 leaves two writable bytes in a 257-byte buffer.

Seven interleaved pairs at 100,003, 4,100,003 and 8,100,003 iterations
agreed on all ordered folds. The difference of outer medians per iteration
was 15.000 instructions and 4.742 cycles for Hirsel, 11.000 and 4.268 for GCC.
The smaller adjacent delta exceeded 99.97% of the larger for each counter and
engine. The four-instruction difference includes both the extension and the
bounds sequence. Only the extension is directly transferable without proving
a separate range fact in the full decoder.
