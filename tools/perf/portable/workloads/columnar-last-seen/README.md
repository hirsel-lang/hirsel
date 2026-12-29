# Active users over a trailing five-minute window

Run `bash hirsel-perf/run --rows columnar-last-seen` in a portable bundle on
x86-64-v3 Linux. The runner pins one core and interleaves five samples per
engine after a warmup. The time and hardware counters cover the operations
on already decoded names and events. Each operation writes one response to
a preallocated buffer. Input generation, file I/O and verification are outside
the timed region.

An active name at second `t` has a timestamp in `[max(0, t - 299), t]`.
The trace never queries a timestamp from the future. The generator uses
MT19937 seed 510029 and 65,016 names sharing 41 prefixes. Its inputs and
the independent reference outputs are frozen in [corpus.sha256](corpus.sha256).

| Row | One operation | Setup and scope |
|---|---|---|
| `replay` | One upsert or scan | A 3,600-second stream introduces 32,508 names over 137,019 writes and queries once per second after second zero. Includes empty table creation, growth, all 3,599 scans and drop. |
| `scans` | One whole-table count | 3,599 queries at seconds 3,599 through 3,899 on the prebuilt table. |
| `lookup` | One name lookup | 524,288 probes, every eighth name missing. |
| `lookup-id` | One retained handle lookup | Same probes. Resolve every possible name before timing. No mutation while holding C++ pointers. |
| `update` | One replacement | 524,288 overwrites of live entries. |
| `churn` | One removal, insertion or scan | 131,072 remove/insert pairs alternate between two names per position. Includes 8,192 repeated misses and 32 scans. |
| `scans-scalar` | One whole-table count | Same queries as `scans`, scalar checked addition. |
| `scans-wrap` | One whole-table count | Diagnostic only. Same scalar source pattern with wrapping addition. At most 32,508 increments can occur per count. |

All rows except replay start with the same 32,508 entries and a matching
capacity hint. Every table owns the strings it stores. Replay has no hint.
The packed implementations count expired stamps with four unsigned lanes,
a bitmask and a population count, then subtract from the length. All primary
counts use checked arithmetic, including overflow builtins in C++. The
scalar rows isolate the effect of the counter operation. Compilers can
choose their own lowering for these loops.

* `hirsel` uses the actual `collections.packed.Packed[u64]` library.
  Its borrowed value column skips keys. Insertion order is available through
  `for_each`. The column fills an erased position with the last element.
  Retained IDs check slot identity after moves and reuse.
* `dense-packed` indexes a timestamp vector with `try_emplace` and repairs
  the moved entry on erase. `dense-pair` saves the previous value before
  `insert_or_assign` and scans pairs. Neither C++ layout promises key order.
* `intern` uses the collections interner with a timestamp list. It keeps
  names after removal and skips vacant entries on churn scans. The trace
  reserves `UINT64_MAX` for absence. `map` uses ordinary Hirsel Map and
  has no retained-ID API. The C++ pointer and interner index controls have
  weaker lifetime guarantees than checked packed IDs.

[Setup](Makefile) generates an independent `std::map` reference and a
separate insertion-order list. Each engine checks every returned old value,
miss, lookup and count against the answer stream, including during timed
runs after the clock stops. The sum in the runner output is a secondary
check. Setup also compares the final mapping for all 65,016 names and the
sorted multiset of live values, checks ordered visits for packed and Map,
and runs empty and exact 299/300-second boundary cases.

## Reproduction

The nested workspace pins `hirsel.ai/collections` 1.2.0 at
`6fd406614fcef44fd49f57712b17d30fa4e6916a`. The portable bundle carries
the verified package from `core/vendor`. Setup uses the bundle's package
store and the frozen lock.
The two MIT headers in `third_party/ankerl` come unmodified from
[unordered_dense 4913e027](https://github.com/martinus/unordered_dense/tree/4913e0276e113cd98673f854bc286d53277d4fb2/include/ankerl).
Setup checks [their digests](sources.sha256). Hirsel builds with `--release
--target-cpu x86-64-v3 --frozen` and C++ with `-std=c++20 -O3 -DNDEBUG
-march=x86-64-v3`.

For allocation diagnostics in the prepared directory, run the engines
without a perf directory. Set `W` to the absolute workload source path.

```sh
HIRSEL_MEMORY_REPORT="$PWD/memory.points" ./hirsel run packed churn
hirsel prof memory memory.points
make -f "$W/Makefile" peer-memory
./peer-memory run packed churn
```

Hirsel records `baseline` after allocating the input and answer buffers,
`prebuilt` after setup, and `done` after the kernel. Subtract baseline
allocations for the full table cost or prebuilt allocations for the kernel.
Subtract baseline live bytes from the larger of the two subsequent interval
peaks. C++ counts requests to operator new in a separate build over the
same intervals. These are incremental logical bytes, excluding allocator
overhead and resident pages. The timed peer has no allocation hooks.
