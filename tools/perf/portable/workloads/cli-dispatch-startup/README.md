# CLI dispatch and cold-start benchmark (`hirsel.ai/cli` vs `clap` 4.6.10)

Measures cold process startup (`execve` to exit) and in-process argument parsing/dispatch
for standalone native CLI binaries built with `hirsel.ai/cli` against Rust `clap` 4.6.10
(`54fac10c7b2287eed9eff478105f86dc69aaf0a4`, compiled with `--edition 2021 -C opt-level=3
-C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`).

## Shared CLI specification

Both binaries implement the same `htool 1.4.2` CLI with 12 subcommands (including nested
`index build`, `index verify`, `cache prune`, `cache inspect`) and 40 flags:

- 8 global root flags (`--verbose/-v`, `--quiet/-q`, `--color`, `--format/-f`,
  `--config/-c`, `--jobs/-j`, `--tag/-t`, `--strict/-s`), with environment fallbacks
  (`HTOOL_COLOR`, `HTOOL_FORMAT`, `HTOOL_CONFIG`, `HTOOL_JOBS`)
- 32 subcommand flags across `search`, `query`, `fmt`, `lint`, `pack`, `index`,
  `index build`, `index verify`, `cache`, `cache prune`, `cache inspect`, and `status`

## Frozen corpus and oracle

- `fixtures/schedule.tsv` contains 200 frozen argv vectors generated deterministically from
  SplitMix64 seed `0x434c4931` (`SHA-256`: `d79fda807d8af9535b8a8c689d609a8067ade9808aa2099201e10a932e59f4d6`):
  10 `--version`/`-V`, 20 top-level and subcommand `--help`/`-h`, 135 dispatch vectors
  (including 15 `--` terminator cases, short/long/repeated/combined flags, env fallback,
  and nested subcommand dispatch), and 35 invalid-flag/missing-arg/bad-value usage errors.
- During setup, `driver oracle` executes both standalone binaries across all 200 vectors
  and verifies byte-for-byte identical exit codes (`0` on version/help/dispatch, `2` on
  error), byte-for-byte identical stdout for every version and dispatch vector, non-empty
  `Usage: htool` help output, and non-empty `error:` diagnostics for every error vector.

## Rows

- `cold-spawn`: times 5 rounds (1,000 cold `posix_spawn` + `wait4` invocations) per sample
  over the frozen schedule with a `perf.ctl`/`perf.ack` window, reporting
  `instructions_per_spawn`, `cycles_per_spawn`, `median_wall_ns`, `p99_wall_ns`, and
  `peak_rss_bytes`.
- `parse-only`: times 100 in-process rounds (20,000 spec builds + parses + canonical
  dispatch renders) per sample with a `perf.ctl`/`perf.ack` window and matched
  `HTOOL_*` environment variables, verifying identical SHA-256 output digests.
