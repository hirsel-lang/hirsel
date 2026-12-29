# INI configuration parse, canonical serialization and teardown

Run `bash hirsel-perf/run --rows ini-config-parse-codec` on Linux x86-64-v3.
Append `/parse-multisection`, `/parse-quoted-escapes`, `/parse-flat-manifest`,
`/format-canonical` or `/drop-tables` to select one row. Setup builds both
drivers and verifies the entire corpus before any timed row runs.

[The Hirsel driver](hirsel/main.hirsel) imports the pinned `hirsel.ai/ini`
archive (`package/ini.hpkg`, from `hirsel-lang/formats` rev
`c7a8085654fa35628eaedacd37ceda2ae19012d1`, root
`sha256:d384b0570285a083c1e33f30f357d2ec3bef1e34f580902de61f89b1aca1f172`) and
exercises `parse_bytes`, `format_bytes` and owned `Document` teardown.

[The Rust driver](peer.rs) calls
[zonyitoo/rust-ini](https://github.com/zonyitoo/rust-ini/tree/af83e00ed0aa2a62262b85ccffcb317787cbc2aa)
`v0.21.3` (`Ini::load_from_str` and `Ini::write_to`, built with
`--cfg 'feature="inline-comment"'`), compiled directly by the
[Makefile](Makefile) after verifying [source.sha256](source.sha256) and
[crates.sha256](crates.sha256) with
`rustc --edition 2018 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
Setup needs GNU Make, `rustc`, `curl`, `tar`, `sha256sum` and `cmp`.

## Inputs and exact oracle

`peer generate` uses SplitMix64 seed `0x494e4931` to generate 4,096 valid INI
configuration documents (33,939,387 bytes / ~32.4 MiB) across three packs plus
256 malformed negative inputs (`negative.pack`):

* `multisection.pack`: 1,536 systemd-style and Git-config-style multi-section
  files (16..128 dotted sections per file, dense `#`/`;` comments and inline
  comment strips; 9,772,528 bytes).
* `quoted-escapes.pack`: 1,536 escape-heavy double-quoted (`\n`, `\t`, `\"`,
  `\\`, embedded `=` and Unicode UTF-8) and single-quoted UTF-8 files
  (10,539,082 bytes).
* `flat-manifest.pack`: 1,024 flat high-key-count global manifests (1,000..1,128
  keys per file with CRLF and LF line endings; 13,627,777 bytes).
* `negative.pack`: 256 malformed negative inputs spanning unclosed section
  headers, unterminated quotes, invalid escape sequences, empty keys and
  control-byte / invalid-UTF-8 violations.

`make check` verifies [corpus.sha256](corpus.sha256), runs `./hirsel verify`
and `./peer verify` (confirming identical ordered section/key/value canonical
SHA-256 digests on parse, exact semantic round-trip equivalence after
`format_bytes` / `Ini::write_to`, and 256/256 negative refusal), compares
`answers.hirsel.txt` and `answers.peer.txt` byte-for-byte with `cmp`, and checks
[answers.sha256](answers.sha256).

## Timing and measurements

FIFO acknowledgements (`perf.ctl` / `perf.ack`) bracket only the timed in-memory
parse, canonical serialization or teardown loops so startup, file reads,
preloading and post-window SHA-256 verification stay outside the counter window.

Medians across 6 paired P-core ABAB runs in [measurements.tsv](measurements.tsv)
(`cpu_core=100.00%`, `cpu_atom=<not counted>` on every sample):

| Row | Docs | Bytes | Hirsel insns | Peer insns | H/R insn | Hirsel cycles | Peer cycles | H/R cyc |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `parse-multisection` | 1,536 | 9,772,528 | 367,065,556 | 1,320,595,384 | 0.278x | 137,899,183 | 452,837,393 | 0.305x |
| `parse-quoted-escapes` | 1,536 | 10,539,082 | 381,894,360 | 1,209,895,364 | 0.316x | 135,401,884 | 464,356,462 | 0.292x |
| `parse-flat-manifest` | 1,024 | 13,627,777 | 1,049,904,211 | 3,247,736,361 | 0.323x | 227,733,396 | 892,829,188 | 0.255x |
| `format-canonical` | 4,096 | 33,939,387 | 922,447,842 | 1,952,026,522 | 0.473x | 264,765,840 | 641,412,250 | 0.413x |
| `drop-tables` | 4,096 | 33,939,387 | 245,147,096 | 641,688,160 | 0.382x | 116,789,722 | 271,474,416 | 0.430x |

Hirsel leads `rust-ini` by 2.12x–3.60x in instructions and 2.32x–3.92x in cycles
across all five rows, so no trailing compiler vein was opened.
