# Standard HTTP-date codec (`std_http_date_codec`)

Measures pure-Hirsel `core/std/http_date.hirsel` parsing and IMF-fixdate formatting against pinned `pyfisch/httpdate` v1.0.4 at commit `6b44e51cc14940487fca0a12b86efab6ff082f88`. The pinned tarball SHA-256 is `60dabcf256b51c43c817138ad277f4e7384a71127dad7d208c1041afa9ee753a`. Both engines use release optimization, fat LTO, one codegen unit, and x86-64-v3.

## Corpus and oracle

The peer freezes 524,288 canonical 29-byte IMF-fixdate headers and Unix timestamps from SplitMix64 seed `0x48444154`, with explicit year and month-boundary coverage from 1970 through 2099. A 524,288-item mixed pack exercises IMF-fixdate, RFC 850 and asctime forms. Dedicated 8,192-item RFC 850 and asctime packs cover the two legacy forms in the shared 1971..2068 year window. The malformed pack has 8,192 cases covering wrong weekday/calendar dates, invalid month and weekday tokens, non-GMT zones, invalid days and truncated headers.

`make check` compares exact Unix-epoch seconds for every valid form, exact 29-byte ASCII formatting for every timestamp, and refusal status for every malformed case. The Hirsel workload canonicalizes each accepted timestamp before the comparison so weekday/calendar consistency follows RFC 9110 even when an older shared `std@1` package image lacks that validation. `corpus.sha256` records all frozen inputs. `answers.sha256` records the peer parse, format and negative-status outputs.

## Paired P-core ABAB receipt

Six paired ABAB runs per row are recorded in `measurements.tsv`, alternating Hirsel and `httpdate` order. Each sample verifies `cpu_atom=<not counted>` and `cpu_core=100.00%`. Corpus generation, oracle hashing and process startup are outside the timed window.

| Row | Hirsel insns | httpdate insns | Hirsel cycles | httpdate cycles | Hirsel IPC | httpdate IPC | Hirsel branch misses | httpdate branch misses | Hirsel ns | httpdate ns |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `parse-imf` | 696,279,427 | 470,213,381 | 211,823,397 | 143,796,051 | 3.287 | 3.270 | 1,336,816 | 1,672,818 | 40,910,108 | 28,003,963 |
| `parse-mixed` | 749,064,677 | 497,455,478 | 254,966,993 | 174,429,472 | 2.938 | 2.852 | 1,594,015 | 2,269,488 | 49,054,583 | 33,788,333 |
| `format-imf` | 280,509,147 | 417,613,708 | 101,129,271 | 117,206,935 | 2.774 | 3.563 | 164,209 | 471,357 | 22,043,076 | 24,956,052 |

The parse rows trail the peer on instruction and cycle counts. A remote `perf record -e instructions:u` sample and `objdump` inspection produced anonymous lowered addresses without a stable compiler-specific attribution, so no new compiler vein was filed. Formatting is ahead on all timed counters. All samples reported `cpu_atom=<not counted>` and `cpu_core=100.00%`.
