# Collections without intermediates

Experiment 1 measured **millions of user instructions** in release builds.
Each row gives the median of two interleaved rounds per implementation
(A/B/A/B for a pair). Lower is better. These are counts, with no inference
about elapsed time. The checked examples are the list, set and map laws in
[`std_cases`](../../vector-tests/std_cases/).

## Consumers

| Work | Original | Changed std | Handwritten Hirsel | Peer |
|---|---:|---:|---:|---:|
| GlobSet paths | 41.108 | 39.634 | | |
| BM25 sample query preparation | 20.578 | 19.693 | 19.112 | |
| Runner retain, none refused | 40.700 | 32.442 | 17.009 | 9.401 |
| Runner retain, every 16th refused | 73.241 | 71.532 | 59.919 | 86.222 |
| Runner retain, half refused | 94.341 | 95.455 | 83.599 | 147.338 |
| Runner retain, all refused | 121.520 | 120.477 | 110.282 | 235.271 |

- In `globset-path-match`, replacing the membership probe before insertion
  with a length comparison around `map.insert` saved 3.6%. The path output
  kept SHA-256 `48e979e3bd3b66b2bf20954a05872391b8e051dc08344945d115a8d787f19946`.
  The original body compiled as a separate module measured 41.100.
- In `tantivy-bm25`, 128 copies of 192 sample queries each produced 160
  clause lists after excluding mixed queries. `list.filter_map` saved 4.3%
  over building a filtered list of queries first. Reserving once and pushing
  from a direct loop still cost 3% less. All outputs were queried against the
  sample index and gave digest `12826360231057597351`. Preparation is outside
  the workload's timed regions. The unchanged build (200 passes) and query
  (400 passes) regions measured 6317.481 and 752.192 respectively.
- `runner-subscription-retain` used 1,024 subscriptions and 128 rounds.
  The peer uses Rust 1.94.0 `Vec::retain`. All 16 frozen answers matched.
  Skipping self-swaps saved 20.3% with no refusals. The production Runner
  already returns early in that case. Counts with refusals varied with map
  hashing, including a 1.2% increase for half refused. There is no evidence
  of an overall Runner speedup.

## Ordered sets on real keys

Each of 5,000 passes built sets from adjacent disjoint rows 64 and 65 of
Roaring's `weather_sept_85.csv` and folded the ordered result. Construction
used the first row alone. These rows measure ordinary ordered sets on those
keys. They do not measure Roaring bitmap operations.

| Work | Original insert or rebuilt result | Changed std | Direct mutation |
|---|---:|---:|---:|
| Construction | 85.135 | 73.915 | |
| Union | 198.695 | 130.980 | 119.153 |
| Difference | 195.047 | 111.575 | 112.805 |

Both algebra comparisons use the same improved insertion for every variant.
Building a third set costs more than updating the left set. Direct union
inserts one key at a time and can leave a partial result on failure.
`try_union_with` spends an extra pass counting missing keys to preserve both
inputs on refusal. All variants gave ordered folds `3577000835870040064`
for union and `1200699780184881408` for difference. Overlap, tombstones,
empty inputs and retry after refused growth are covered by the laws.

## Alternatives and controls

- A separate borrowed prefix scan reached 28.683 for no refusals. Over five
  interleaved rounds it lost to original retain on every 16th (74.478 vs
  70.705), half (97.308 vs 94.502) and all (123.566 vs 120.221). Keep one
  loop. The miner's `x64-list-retain-scoped-closure` diagnostic (20,000
  passes of 1,024 rows) fell from 820.444 to 554.204, still above C at
  246.130. Annotated code for a guarded variant showed the predicate inlined.
  This did not isolate a general compiler miss.
- With the same indexed prefix scan, using the result of `map.update` for
  membership reduced the five-round all-refused median from 122.779 to
  114.872. With no refusals it went from 30.080 to 30.472. The map law
  checks this existing one-lookup pattern. No new entry wrapper is needed.
- `collections consumer-frame-log 512 256` took 41.439 for 165,595 operations,
  ending at 7,709 bytes with SHA-256
  `56ceae9c02faf3570e0740691db5642403481ab549e2c880fc44275bdb41f438`.
  The `data-structures` custom hash table insert at 250,000 took 154.635
  against C at 97.392, both verifying `14049633027435259819`. Neither uses
  the changed paths. Keyed batch sorting already appends borrowed slices
  within capacity. The list laws exercise that idiom and adjacent dedup.

## Measurement and test scope

The workload sources were at `f80212064fcba9029be672d9d8a128960ce9094b`.
The shared compiler kit at `de506201b406d9cdf4c83efb5ad59bc731839387` had
byte-identical original list, set and map sources. It rejects changed std
sources for executable builds with `--libraries core`. Disposable drivers
and the three selected law modules therefore called the edited functions
in a source module against the kit's matching libraries. All 12 laws
executed. This checks the bodies separately from integration into the kit.

On an x86-64 P-core runner with resident workspace checkers disabled, the counter prefix was

    setarch -R taskset -c "$(head -1 /sys/devices/cpu_core/cpus)" taskset -c 10 perf stat --no-big-num -x ';' -e instructions:u

Runner and BM25 used FIFO counter control around the measured work. All
266 samples had `cpu_core` at 100% and `cpu_atom` marked `<not counted>`.
