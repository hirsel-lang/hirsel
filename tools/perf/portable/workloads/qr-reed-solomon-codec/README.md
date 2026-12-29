# ISO/IEC 18004 QR Code Versions 1–40 encoding, Reed-Solomon interleaving and mask selection

Run `bash hirsel-perf/run --rows qr-reed-solomon-codec` on Linux x86-64-v3.
Append `/small`, `/medium`, `/large` or `/fixed` to select a row. Setup builds
both drivers and verifies the entire corpus before any timed row runs.

[The Hirsel driver](hirsel/main.hirsel) imports the pinned
`hirsel.ai/qr` archive (`package/qr.hpkg`, root
`sha256:44c2429031aaa6df75b5afda2948ec2ff76f10dcb9ca52770a0573554c5fe7d1`,
packed from `hirsel-lang/codecs` rev
`160fbef7105a31bfb84b1f7d1fe7c8ac01a1e636:qr/`) and exercises
`qr.encode_text`, `qr.encode_bytes`, `qr.version`, `qr.level`, `qr.mask`,
`qr.side`, `qr.dark`, plus `qr.read_modules` round-trip decoding during
`verify`.

[The C driver](peer.c) compiles
[nayuki/QR-Code-generator 1.8.0](https://github.com/nayuki/QR-Code-generator/tree/720f62bddb7226106071d4728c292cb1df519ceb)
(`c/qrcodegen.c`: `qrcodegen_encodeText`, `qrcodegen_encodeBinary`,
`qrcodegen_encodeSegmentsAdvanced`, `qrcodegen_getSize`,
`qrcodegen_getModule`) via the [Makefile](Makefile) after verifying
[archive digests](sources.sha256) with
`clang -std=c99 -O3 -DNDEBUG -march=x86-64-v3 -flto`. Setup needs GNU Make,
`clang`, `curl`, `tar`, `sha256sum` and `cmp`.

## Inputs and exact oracle

[corpus.c](corpus.c) uses SplitMix64 seed `0x51524344` to freeze 4,096
deterministic QR payloads (`corpus.bin`) plus 64 negative cases
(`negative.bin`):

* `small`: 2,048 short URLs, numeric tokens, alphanumeric tokens and binary
  blobs spanning Versions 1–6 across error-correction levels L/M/Q/H.
* `medium`: 1,536 medium UTF-8 JSON, URI/OTP, numeric, alphanumeric and
  binary payloads spanning Versions 7–20 across L/M/Q/H.
* `large`: 512 high-capacity binary, alphanumeric and numeric payloads up to
  exact Version 40-L limits (2,953 bytes, 4,296 alphanumeric characters,
  7,089 digits) spanning Versions 21–40 across L/M/Q/H.
* `fixed`: all 4,096 payloads encoded with a deterministic per-case fixed mask
  (`0..7`) to isolate segmentation, GF(2^8) Reed-Solomon codeword generation
  and interleaving, zig-zag module placement and BCH format/version encoding
  without the 8-mask penalty sweep.
* `negative`: 64 refusal cases (oversized numeric > 7,089 digits, oversized
  alphanumeric > 4,296 chars, oversized binary > 2,953 bytes, tight
  `max_version` overflows, invalid version bounds `0`/`41`/`min > max`, and
  invalid mask `> 7`).

`make check` runs `./peer . generate`, `./peer . verify`, and `./hirsel verify`,
compares the full 5,135,857-byte `peer.bin` and `hirsel.bin` outputs with
`cmp`, and verifies [corpus.sha256](corpus.sha256). Every Version 1–40 QR code
matches bit-for-bit on version, ECC level, optimal mask index (`0..7`), side
length and full N×N packed module bitmap, round-trips back to the exact input
payload through `qr.read_modules`, and matches multi-segment
`qrcodegen_encodeSegmentsAdvanced` parity and all 64 negative rejections.

## Timing and measurements

For a standalone check, start in this directory and set `out` to an absolute
writable build directory, with `CPU` set to an available P-core:

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel --release --frozen \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

FIFO acknowledgements (`perf.ctl` / `perf.ack`) bracket each timed kernel so
startup, file reads, oracle checks and SHA-256 hashing stay outside the
counter window.

Medians across measured pairs 1–5 in [measurements.tsv](measurements.tsv)
(excluding warmup pair 0):

| Row | Units | Hirsel insn/code | Peer insn/code | Hirsel cyc/code | Peer cyc/code | Hirsel ns/code | Peer ns/code |
|---|---:|---:|---:|---:|---:|---:|---:|
| `small` | 2,048 codes | 568,530.3 | 1,719,201.1 | 220,867.7 | 1,049,811.9 | 71,268.3 | 333,701.9 |
| `medium` | 1,536 codes | 2,211,636.5 | 9,508,692.7 | 903,749.2 | 5,589,640.7 | 279,887.0 | 1,701,030.0 |
| `large` | 512 codes | 8,404,051.9 | 36,356,041.8 | 3,754,099.8 | 21,535,581.6 | 1,253,762.7 | 6,970,580.6 |
| `fixed` | 4,096 codes | 1,223,050.3 | 710,734.3 | 410,159.2 | 298,201.8 | 143,635.6 | 95,574.2 |

## Admitted vein

Profiling `qr-reed-solomon-codec/fixed` isolated
`x64-const-table-pointer-reloaded`
(`tools/perf/mine/veins/x64-const-table-pointer-reloaded/`), where immutable
`const Inline[u8, N]` lookup tables indexed inside a conditional branch of a
versioned nested loop fail LICM and intra-block CSE, reloading the same global
table pointer cell on every lookup (`mov $0x3f..., %r; mov (%r), %r`) instead
of holding the table base address in a register. Paired counts across 7 pairs
× 3 sizes are recorded in [reductions.tsv](reductions.tsv).
