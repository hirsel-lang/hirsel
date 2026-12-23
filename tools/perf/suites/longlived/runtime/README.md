# Runtime memory under churn

Two programs repeat one runtime operation and mark a memory point between cycles, so
its record shows which memory a long-running program keeps.

| Image | Package | Heap | Groups |
| --- | --- | --- | --- |
| plain | `.` | the heap without `Tasks` | `capacity` `unwrap` `bounds` `overflow` `division` `assert` `fail` `cleanup` `stack` |
| hosted | `hosted` | the scheduler's heap | the same, and `granted` `ended` `cancelled` `churn` `provide` `scoped` `file` `net` |

```console
hirsel build tools/perf/suites/longlived/runtime --release --package-store core/vendor -o plain
hirsel build tools/perf/suites/longlived/runtime/hosted --release --package-store core/vendor -o hosted
```

Each run takes one row and rising cumulative cycle counts, in its own empty
directory: `IMAGE ROW N 2N 4N`. The manifests hold the grants. The program
marks the point `cycle` at each count and ends with
`DONE cycles checksum`. `hosted` opens a listener on `127.0.0.1` for the
`provide`, `scoped`, `file` and `net` rows and creates `page` in its directory.

## What each row keeps

Between cycles a row should keep nothing it allocated, except as listed here.
This table states what the language spec and the programs promise. It is not a
record of measurements.

| Row | Kept by the program | Bytes |
| --- | --- | --- |
| `stack/walk` | A chain of 200,000 links, `DEEP` in `faults.hirsel`, built before the first cycle | 19,200,000 |
| `provide` `scoped` `file` `net` | One listener and the 6-byte file `page` | under 1 KiB |
| `provide/*` | The provider, whose price stays charged until the root limit ends | 448 charged per cycle for `stdout` and `stderr`, 672 for the others |
| every other row | Nothing | 0 |

`provide/*` therefore grows until the root limit ends
([provider operations](../../../../../docs/spec/provider-operations.md)).
`scoped/*` opens a provider inside `bound`, whose end returns the whole charge,
so nothing of it should remain.

The heaps keep freed memory for reuse. This is slack, not live memory:

| Heap | Kept | Cap in bytes | Source |
| --- | --- | --- | --- |
| plain | Freed blocks above 256 KiB, at most 512 | 33,554,432 | `CACHE_LIMIT` in `compiler/hirsel-compiler/native_heap.s` |
| plain | Smaller freed blocks | the row's own peak | one free list for each size |
| hosted | Slabs of 16 KiB, at most 1,280 | 20,971,520 | `page_bin_limit` in `runtime/hirsel-direct-shells/kernel/base/memory.hirsel` |
| hosted | Warm slabs of each live context | 114,688 | same file |
| hosted | Returned slots in each full slab | under an eighth of its slots | same file |
| hosted | Guarded task stacks, at most 1,024 | the pages left resident in each | same file |

Every row fills what it uses of these by 20,000 cycles, or by 10,000 for `net`.
`net` opens one loopback connection a cycle, so keep its last count at or below
20,000. `stack/walk` and `stack/descend` unwind a whole stack in each cycle:
use hundreds of cycles.
