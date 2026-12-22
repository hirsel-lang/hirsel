# DEFLATE, zlib and gzip (`flate`)

Permanent head-to-head benchmark comparing Hirsel `std.flate` against pinned `libdeflate 1.26`
(compiled from `third_party/libdeflate/`) and the system `zlib` across both decompression and
compression. The product target is to beat `libdeflate`.

## Datasets

Generated deterministically during `setup` (zero network, no large checked-in fixtures):

- **Real Git pack objects (Zlib format):** created via `git fast-import` and `git repack --depth=0`,
  then extracted as standalone packfile zlib members:
  - `git-commit` (~1,500 commits)
  - `git-tree` (~400 trees)
  - `git-blob` (~300 source/JSON/prose blobs)
  - `git-big` (1 large ~1.1 MiB source blob)
- **Standard payload sizes across all three formats:**
  - `gzip-64k` (64 KiB JSON lines, Gzip / CRC32)
  - `zlib-256k` (256 KiB source text, Zlib / Adler32)
  - `deflate-1m` (1 MiB mixed text, Raw DEFLATE)

## Matched Compression Levels

Compression rows match levels 1-to-1 across all three engines and record `compressed_ratio`
(`compressed_bytes / bytes`) alongside speed and counter metrics:

| Level | Hirsel `std.flate` | `libdeflate 1.26` | `zlib` |
|---:|---|---|---|
| `1` | `checked_level(1)` (fast) | level `1` | level `1` |
| `6` | `checked_level(6)` (default) | level `6` | level `6` |
| `9` | `checked_level(9)` (high) | level `9` | level `9` |

## Correctness Oracle

The `setup` phase runs a mandatory correctness oracle before any timed sample counts:

1. **Byte-identical decode & checksum parity:** verifies `hirsel`, `libdeflate`, and `zlib` produce
   byte-identical output and matching CRC32 + Adler32 on all 7 decode datasets.
2. **Corrupted checksum rejection:** flips bytes in the Zlib Adler32 and Gzip CRC32 trailers and
   asserts all three engines reject them.
3. **Cross-decode parity:** compresses every compress dataset at its matched level (1, 6, 9) with
   each engine and decodes every engine's output with all three decoders (`hirsel`, `libdeflate`,
   `zlib`), verifying byte-identical round-trip and checksum parity.

Every timed sample additionally asserts identical `/bytes`, `/members`, `/crc32`, and `/adler32`
across engines.

## Measurement & Manual Invocation

Each row runs paired interleaved samples (`hirsel`, `libdeflate`, `zlib`) through `tools/perf/portable`
with `perf stat --no-big-num -x ';'` (`LC_ALL=C`, 100% active, `setarch -R`, P-core pinning).
`instructions:u` decides regressions; wall-time or cycle drift without an instruction regression is
preserved as `inconclusive` (never dropped).

Run from an unpacked bundle:

```sh
bash hirsel-perf/run --rows flate
```

Run directly from a checkout against a prepared kit:

```sh
export HIRSEL=/home/ops/.cache/hirsel/self-host/hirsel
"$HIRSEL" run tools/perf/portable --frozen --release --dir / \
  --grant Tasks --grant Clock --grant Stdout --grant Stderr \
  --grant 'Exec=tools/perf/portable/exec.policy shell' -- \
  "$BUNDLE_ROOT" "$PATH" "${HOME:-/}" --rows flate
```
