# Roaring sets

Run `bash hirsel-perf/run --rows roaring` in the unpacked x86-64 Linux bundle.
GCC, GNU Make and coreutils are required. The driver uses
[collections](https://github.com/hirsel-lang/collections/tree/e1b65dcb83c1eae3426e0b14dbcc184433f0d539)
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

The table reports median user instructions and cycles per pair, or per lookup
for `contains`. Five interleaved runs after one warmup used a single pinned
performance core on a Core i9-13900, Hirsel at `90be8c2b983` and GCC 15.2.
CRoaring selected AVX2. The ratio divides Hirsel cycles by CRoaring cycles
before rounding.

| Row | Hirsel instructions | CRoaring | Hirsel cycles | CRoaring | Cycle ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| `census-income` and | 1,082 | 1,228 | 170 | 329 | 0.52 |
| `census-income` or | 1,779 | 1,883 | 348 | 386 | 0.90 |
| `census-income` xor | 1,798 | 2,000 | 340 | 429 | 0.79 |
| `census-income` diff | 1,732 | 1,722 | 301 | 364 | 0.83 |
| `census-income_srt` and | 474 | 690 | 77 | 178 | 0.43 |
| `census-income_srt` or | 1,011 | 1,094 | 183 | 259 | 0.71 |
| `census-income_srt` xor | 1,026 | 1,092 | 187 | 248 | 0.76 |
| `census-income_srt` diff | 971 | 1,014 | 176 | 248 | 0.71 |
| `weather_sept_85` and | 2,416 | 3,080 | 393 | 899 | 0.44 |
| `weather_sept_85` or | 5,956 | 10,551 | 1,262 | 2,219 | 0.57 |
| `weather_sept_85` xor | 5,995 | 10,679 | 1,242 | 2,223 | 0.56 |
| `weather_sept_85` diff | 5,683 | 9,874 | 1,183 | 2,215 | 0.53 |
| `weather_sept_85_srt` and | 4,018 | 4,507 | 715 | 1,295 | 0.55 |
| `weather_sept_85_srt` or | 7,782 | 9,832 | 1,599 | 2,165 | 0.74 |
| `weather_sept_85_srt` xor | 7,831 | 10,074 | 1,559 | 2,209 | 0.71 |
| `weather_sept_85_srt` diff | 7,004 | 9,258 | 1,496 | 2,170 | 0.69 |
| `shapes` or | 2,901 | 2,693 | 814 | 1,039 | 0.78 |
| `shapes` xor | 2,913 | 2,751 | 809 | 1,042 | 0.78 |
| `arrays` and | 394,845 | 180,408 | 81,955 | 37,243 | 2.20 |
| `arrays` contains | 280 | 210 | 70 | 81 | 0.86 |
| `bitmaps` or | 107,937 | 57,691 | 32,555 | 19,946 | 1.63 |
| `bitmaps` contains | 96 | 73 | 16 | 16 | 1.02 |
| `gaps` contains | 96 | 60 | 16 | 12 | 1.39 |
| `spans` and | 262,918 | 243,888 | 61,319 | 56,032 | 1.09 |
| `spans` or | 257,522 | 270,923 | 58,736 | 60,763 | 0.97 |
| `spans` contains | 263 | 169 | 66 | 170 | 0.39 |

An array intersection compares two blocks of eight values. When the end of one
block also covers the first four values of the other, both arrays advance.
CRoaring can compare whole blocks with `pcmpistrm` once both arrays are past
zero. This row still takes more than twice as many cycles in Hirsel.
