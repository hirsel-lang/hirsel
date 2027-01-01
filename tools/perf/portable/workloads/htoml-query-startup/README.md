# `htoml-query-startup`

Cold-start CLI latency and warm single-threaded throughput benchmark for the
pure-Hirsel TOML 1.0 CLI (`htoml`, backed by `hirsel.ai/toml_ops` and
`hirsel.ai/toml`) against `tamasfe/taplo` `0.9.3`.

## Pinned Sources

- **Hirsel subject:** [`hirsel-lang/htools`](https://github.com/hirsel-lang/htools/tree/78df9dd3cb5a00d5d79f29f4d7dde977092fb2be) at commit `78df9dd3cb5a00d5d79f29f4d7dde977092fb2be`
  - `hirsel/tools/htoml/main.hirsel` (`sha256: dd2667dd70b53d4c08613d9d5eb7baf1705847d5fdb13ee37685ea1f2450d440`) with three obsolete `waits` markers removed
  - `hirsel/packages/toml_ops/toml_ops.hirsel` (`sha256: 03fd52b65afd11da2b53cd30d194af334f0679ddef530cd76d14a5ab4241af80`)
  - Offline dependency [`hirsel.ai/toml@1`](https://github.com/hirsel-lang/formats/tree/6eb7a7ac4bce872d8a8dc7cb4d141d1346287374/packages/toml) (`sha256:aab6c4f99fe9058ad41258bc8dd9509ddf3c4e43048591ce690c27905fdeac9d`) vendored under `vendor/`
  - Built with `--release --frozen --package-store vendor --target-cpu x86-64-v3`
- **Upstream peer:** [`tamasfe/taplo`](https://github.com/tamasfe/taplo/tree/ab68333d17afab9319d0516b311a71bde828f900) `0.9.3` (`release-taplo-cli-0.9.3`, rev `ab68333d17afab9319d0516b311a71bde828f900`)
  - Tarball `taplo.tar.gz` SHA-256 (`sources.sha256`): `31d410c68f160dcc7f4fd6a4bd070c5be5320b0ad22051ee41b0fd46f011f871`
  - Built with `RUSTFLAGS='-C target-cpu=x86-64-v3' CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 cargo build --release --target x86_64-unknown-linux-gnu -p taplo-cli --bin taplo --bin peer`

## Deterministic Corpus & Oracle Parity

Generated deterministically from SplitMix64 seed `0x48544f4d` (`corpus.rs`, frozen in `corpus.sha256`, 1,138 files):

1. **Cold-start manifests:** 64 TOML 1.0 files spanning 1,820..5,199 bytes (232,330 bytes total) with dotted keys, inline tables, arrays of tables, multiline basic/literal strings, and RFC 3339 datetimes.
2. **Warm batch:** 1,024 nested TOML 1.0 configs totaling 12,699,372 bytes (12.11 MiB) plus 4,096 dotted-path queries (4 per document across 8 patterns).
3. **Malformed / negative cases (64 total):** 48 malformed TOML files (16 duplicate keys, 16 invalid escapes / UTF-8 escapes, 16 broken inline tables & syntax errors), 12 missing/invalid dotted query paths, and 4 nonexistent file paths.

Oracle verification (`oracle.rs`, frozen in `answers.sha256`):
- Identical valid exit status on `--check` for all 64 cold and 1,024 warm manifests.
- Exact identical canonical JSON values on `--get` across all 64 cold queries and all 4,096 warm queries, and on `--json` export across all 64 cold and 1,024 warm manifests.
- Semantically equivalent parsed TOML AST round-trip on `--fmt` outputs for both engines across all 64 cold and 1,024 warm manifests (verified by reparsing every formatted document with `taplo` and comparing canonical DOM JSON).
- Identical non-zero exit refusal on all 64 negative cases.

## Paired P-Core ABAB Measurements

Recorded on a single pinned Intel 13th Gen Core i9-13900 P-core (`taskset -c 2`, `x86-64-v3`, `cpu_core` 100.00%, `cpu_atom=<not counted>`) across 6 alternating pairs (AB / BA) per row (`measurements.tsv`):

| Row | Units | Hirsel wall | Taplo wall | Wall speedup | Hirsel insns | Taplo insns | Hirsel cycles | Taplo cycles | Hirsel IPC | Taplo IPC | Hirsel bmiss | Taplo bmiss |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `cold-check` | 501 launches | 205.45 ms (410.1 µs/launch) | 896.27 ms (1,789.0 µs/launch) | 4.36× | 321.3M (641k/launch) | 4,991.8M (9.96M/launch) | 313.1M | 2,700.1M | 1.03 | 1.85 | 2.91M | 21.12M |
| `cold-get` | 501 launches | 209.78 ms (418.7 µs/launch) | 1,392.00 ms (2,778.4 µs/launch) | 6.64× | 337.8M (674k/launch) | 13,253.4M (26.45M/launch) | 328.7M | 5,292.6M | 1.03 | 2.50 | 3.11M | 26.64M |
| `warm-check` | 12,699,372 B | 74.16 ms (5.84 ns/B) | 739.56 ms (58.24 ns/B) | 9.97× | 1,576.7M (124.2/B) | 8,908.1M (701.5/B) | 390.8M | 3,901.7M | 4.03 | 2.28 | 0.39M | 21.06M |
| `warm-get` | 12,699,372 B | 304.13 ms (23.95 ns/B) | 17,134.48 ms (1,349.24 ns/B) | 56.34× | 6,373.1M (501.8/B) | 274,475.9M (21,613.4/B) | 1,572.1M | 88,685.4M | 4.05 | 3.09 | 2.03M | 233.99M |
| `warm-fmt` | 12,699,372 B | 105.29 ms (8.29 ns/B) | 456.28 ms (35.93 ns/B) | 4.33× | 2,221.0M (174.9/B) | 7,157.5M (563.6/B) | 533.9M | 2,353.5M | 4.16 | 3.04 | 0.74M | 12.22M |

Hirsel leads `taplo` on every measured row in wall time (4.33×–56.34×), retired user instructions (3.22×–43.07×), cycles (4.41×–56.41×), and branch misses (7.27×–115.38×), so no trailing-row compiler vein was required.
