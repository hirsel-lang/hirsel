# hgrep-dir-search

Cold-start recursive directory search workload comparing pinned `hirsel-lang/hgrep` (`6e54ed7e09236e115d3493e991c3d245185c5176`) against pinned `ripgrep 16.0.0` (`669cb4c755db20b26c3af3d923c042ae224c7496`, built with `rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`).

## Corpus

Generated deterministically by `driver.c` from SplitMix64 seed `0x48475250`:

- **`corpus/`**: 4,096 UTF-8 source/log files (~48.15 MiB, `50,492,999` searched bytes) spread evenly across depths 1–8, including root and nested `.gitignore` rules (with `!generated/keep.log` whitelist), ignored `build/` and `vendor/` decoy subtrees, hidden files and directories, binary files with NUL bytes, and 32 long-line files (~76 KiB lines crossing 64 KiB read boundaries).
- **`small/`**: 16 UTF-8 files (~64 KiB) across depths 1–3 with `.gitignore`, ignored `build/`, and hidden decoys for cold-start startup-heavy measurement.

`corpus.sha256` freezes the canonical sorted SHA-256 manifests (`corpus.manifest` and `small.manifest`).

## Oracle

`driver oracle` checks all 12 queries (9 timed rows plus `no-match` exit 1, `invalid-regex` exit 2, and `missing-path` exit 2) under `LC_ALL=C`:

- Exact exit status (`0` matched, `1` no match, `2` error) and error stderr presence.
- Byte-for-byte identical path-sorted stdout across `-F -n`, `-i -n`, `-w -n`, alternation regex, `-g` positive/negative glob filtering, `-c`, and `-l`.
- For `--json`, byte-for-byte identical `begin`/`match`/`context` events, `binary_offset`, and all six numeric search counters (`searches`, `searches_with_match`, `matched_lines`, `matches`, `bytes_printed`, `bytes_searched`) per file `end` and final `summary`, matching `hirsel-lang/hgrep`'s `make compare`.
- Zero ignored, hidden, or binary file leaks.

`answers.txt` freezes the exact exit codes, canonical byte counts, and SHA-256 digests of all 12 queries.

## Timed loop

For each row, `driver bench` warms directory dentries, inodes, and file bytes in page cache and performs an untimed canonical-digest check outside the `perf` control window, then times cold-start CLI execution (`execve` through final stdout flush and exit) on one pinned P-core (`--threads 1`, `x86-64-v3`, `LC_ALL=C`).
