# Roaring sets

Run `bash hirsel-perf/run --rows roaring` in the unpacked x86-64 Linux bundle.
GCC, GNU Make and coreutils are required. The driver uses
[collections](https://github.com/hirsel-lang/collections/tree/028b42629687cc55f49eef8a97e1602da7c1055f)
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
The Hirsel driver targets `x86-64-v3`. CRoaring picks its AVX2 code at run time
on the same processors, and its AVX-512 code where the processor has that.

Medians of five interleaved runs on an idle performance core of a Core i9-13900
follow, per pair of sets, and per lookup for `contains`. Instructions repeat
exactly. The cycles of short rows vary by up to a fifth between runs.

| Row | Hirsel instructions | CRoaring | Hirsel cycles | CRoaring | Cycle ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| `census-income` and | 1,149 | 1,228 | 177 | 354 | 0.50 |
| `census-income` or | 2,040 | 1,883 | 355 | 396 | 0.90 |
| `census-income` xor | 2,057 | 2,000 | 360 | 436 | 0.83 |
| `census-income` diff | 1,939 | 1,722 | 339 | 373 | 0.91 |
| `census-income_srt` and | 506 | 690 | 85 | 203 | 0.42 |
| `census-income_srt` or | 1,119 | 1,094 | 218 | 252 | 0.86 |
| `census-income_srt` xor | 1,134 | 1,092 | 218 | 264 | 0.83 |
| `census-income_srt` diff | 1,056 | 1,014 | 205 | 241 | 0.85 |
| `weather_sept_85` and | 2,574 | 3,080 | 457 | 955 | 0.48 |
| `weather_sept_85` or | 6,510 | 10,551 | 1,434 | 2,264 | 0.63 |
| `weather_sept_85` xor | 6,537 | 10,679 | 2,345 | 3,357 | 0.70 |
| `weather_sept_85` diff | 6,150 | 9,874 | 2,424 | 3,684 | 0.66 |
| `weather_sept_85_srt` and | 4,271 | 4,507 | 1,284 | 1,414 | 0.91 |
| `weather_sept_85_srt` or | 8,698 | 9,832 | 3,334 | 3,817 | 0.87 |
| `weather_sept_85_srt` xor | 8,731 | 10,074 | 3,241 | 3,666 | 0.88 |
| `weather_sept_85_srt` diff | 7,745 | 9,258 | 1,626 | 2,194 | 0.74 |
| `shapes` or | 3,152 | 2,693 | 1,662 | 1,440 | 1.15 |
| `shapes` xor | 3,168 | 2,751 | 886 | 1,043 | 0.85 |
| `arrays` and | 565,758 | 180,408 | 120,767 | 37,053 | 3.26 |
| `arrays` contains | 293 | 210 | 72 | 82 | 0.88 |
| `bitmaps` or | 122,977 | 57,691 | 54,819 | 28,414 | 1.93 |
| `bitmaps` contains | 101 | 73 | 17 | 16 | 1.06 |
| `gaps` contains | 101 | 60 | 29 | 20 | 1.47 |
| `spans` and | 369,896 | 243,888 | 116,675 | 56,185 | 2.08 |
| `spans` or | 363,334 | 270,923 | 117,489 | 63,179 | 1.86 |
| `spans` contains | 296 | 169 | 74 | 182 | 0.41 |

Array intersections stay behind because CRoaring compares strings of eight
values with one `pcmpistrm`, and because the merge loops of a program with tasks
stay in 128-bit halves (`x64-avx2-held-steps`).
