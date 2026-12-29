# Roaring sets

Run `bash hirsel-perf/run --rows roaring` in the unpacked x86-64 Linux bundle.
GCC, GNU Make and coreutils are required. The driver uses
[collections](https://github.com/hirsel-lang/collections/tree/6e73c7505a51b593aee359bb9c2c4cb20b2303b1)
from the bundled `hirsel/collections.hpkg`. Setup pins the archive by root in
the isolated driver before the frozen build. The shared performance workspace
keeps its existing collections dependency. To refresh the archive, run
`hirsel pack . --frozen -o collections.hpkg` in the collections checkout, copy
the archive into `hirsel/` and update `--root` in `workload.json`.

The peer builds the required C sources from
[CRoaring](https://github.com/RoaringBitmap/CRoaring/tree/2c11e65facb5841e1e879e8f561076ba0eda238c)
with GCC `-O3 -DNDEBUG` and upstream runtime SIMD selection. Run
`./croaring isa` to see the highest eligible path. The vendored sources and
eight original files from its `benchmarks/realdata` are under the upstream
[license](third_party/croaring/LICENSE).

The sample includes one adjacent pair per dataset. `shapes` pairs empty, dense,
run and sparse inputs across 65535 and 65536. The upstream samples hold at most
92 values per set, so the `contains` rows and those after `shapes-xor` use generated
pairs of sixteen chunks each: `arrays`, `bitmaps` and `spans`, named after the
containers they build. `gaps` is `bitmaps` without five of its chunks, so a key's chunk number is
not its place in the list of chunks. To use the full corpus,
set `data` to the pinned checkout's absolute `benchmarks/realdata` directory
and run the following in the setup directory under Bash.

```bash
set -e
for d in census-income census-income_srt weather_sept_85 weather_sept_85_srt; do
    files=("$data/$d/$d.csv"{0..199}.txt)
    sha256sum "${files[@]}"
    ./croaring prepare "$d" "${files[@]}"
    for op in and or xor diff contains; do
        ./croaring "$d" "$op" 10
        ./hirsel "$d" "$op" 10
    done
done
```

Preparation packs the same little-endian u32 rows for both drivers, a row
count followed by each row's length and values. These are plain integers.
Every pair (i, i+1) in numeric suffix order has a separate answer computed by
merging the two sorted lists. Each program builds and run-optimizes all inputs,
then checks the length and every ascending value against these answers before
starting its clock or enabling counters. Each pass materializes and disposes
one result per pair, counting nonempty results. Operations are intersection,
union, exclusive-or and left difference. `contains` looks up every value of the
second set in the first, in a fixed stride order, and must find as many as the
intersection answer holds. Both engines use one thread.
Hirsel retains bounds and arithmetic checks. C uses upstream release settings.
