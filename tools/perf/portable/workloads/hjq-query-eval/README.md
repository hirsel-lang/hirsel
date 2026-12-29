# hjq-query-eval

Compares Hirsel's pure-Hirsel jq filter compiler and streaming evaluator (`hirsel-lang/hjq`, adapted from commit `214853d2fae289a9d20f5f83f9cd5bb1256fae53` advancing source pin `fa879d07c6f66e13113dc092d0be94fdaa92b5d2` for closed-enum match compatibility) against pinned `jaq` 3.2.0 (`01mf02/jaq@0ee33bbcf44aed00c91748071e5031e8a5410339`, compiled with `rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`).

## Corpus

Seventeen deterministic jq workloads from `tools/perf/hjq-bench/workloads.hirsel` spanning 8,192 to 65,536 rows across NDJSON streams and JSON arrays, plus 10 negative cases (5 malformed filters and 5 malformed JSON inputs):

| Row | Input | Rows | Filter |
|---|---|---:|---|
| `stream-project` | `stream_65536.ndjson` (7.63 MB) | 65,536 | `select(.score >= 900) \| {id,team,score}` |
| `stream-select` | `stream_65536.ndjson` (7.63 MB) | 65,536 | `select(.score >= 900)` |
| `stream-reduce` | `stream_65536.ndjson` (7.63 MB, `-n`) | 65,536 | `reduce inputs as $r (0; . + $r.score)` |
| `array-filter` | `array_32768.json` (3.80 MB) | 32,768 | `.[] \| select(.score < 100) \| [.id,.score]` |
| `array-map` | `array_32768.json` (3.80 MB) | 32,768 | `map(.score + 1)` |
| `array-reduce` | `array_32768.json` (3.80 MB) | 32,768 | `reduce .[] as $r (0; . + $r.score)` |
| `deep-update` | `array_8192.json` (937 KB) | 8,192 | `map(.meta.batches[1][0] += 1)` |
| `recursive` | `array_8192.json` (937 KB) | 8,192 | `.[] \| [.meta \| .. \| numbers] \| add` |
| `rebuild` | `array_8192.json` (937 KB) | 8,192 | `.[] \| {id,actor:{name:.meta.user,team:.team},points:.score}` |
| `flatten` | `array_8192.json` (937 KB) | 8,192 | `map(.meta.batches) \| flatten` |
| `group` | `array_16384.json` (1.89 MB) | 16,384 | `group_by(.team) \| map([.[0].team,length])` |
| `sort` | `array_16384.json` (1.89 MB) | 16,384 | `sort_by([.score,.id]) \| map(.id)` |
| `unique` | `array_16384.json` (1.89 MB) | 16,384 | `unique_by(.team) \| map([.team,.id]) \| sort` |
| `strings` | `array_8192.json` (937 KB) | 8,192 | `.[] \| select(.path \| contains("/api/")) \| "\(.team):\(.path \| split("/")[2])"` |
| `test` | `array_8192.json` (937 KB) | 8,192 | `.[] \| select(.path \| test("^/api/users/[0-9]+$")) \| .id` |
| `match` | `array_8192.json` (937 KB) | 8,192 | `.[] \| .path \| match("[0-9]+") \| [.string,.offset,.length]` |
| `replace` | `array_8192.json` (937 KB) | 8,192 | `.[] \| .path \| sub("^/"; "") \| gsub("[0-9]+"; "N")` |

## Oracle and Timing

- Both `hjq` and `jaq` are compiled for `x86-64-v3` and launched identically by `driver` (`<bin> -c [-n] FILTER FILE`) under `LC_ALL=C` after preloading the immutable input file into page cache.
- Timing and `perf_window` hardware counters cover full CLI filter compilation, JSON parse, filter evaluation, and compact stdout serialization into a `memfd`, excluding fixture generation, oracle hashing, RSS sampling, and profiling.
- `make check` verifies pinned `jaq.sha256`, every filter and input file in `corpus.sha256`, byte-for-byte stdout equality (including object key order, compact formatting, and trailing newlines) across all 17 workloads against `jaq 3.2.0` (and `jq` when present), and nonzero exit codes on all 10 malformed filter and malformed JSON negative cases against `answers.txt`.
