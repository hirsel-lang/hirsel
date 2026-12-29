# Standard HTTP-date codec (`std_http_date_codec`)

Measures pure-Hirsel `core/std/http_date.hirsel` parsing and IMF-fixdate formatting against pinned `pyfisch/httpdate` v1.0.4 at commit `6b44e51cc14940487fca0a12b86efab6ff082f88`. The pinned tarball SHA-256 is `60dabcf256b51c43c817138ad277f4e7384a71127dad7d208c1041afa9ee753a`. Both engines use release optimization, fat LTO, one codegen unit, and x86-64-v3.

## Corpus and oracle

The peer freezes 524,288 canonical 29-byte IMF-fixdate headers and Unix timestamps from SplitMix64 seed `0x48444154`, with explicit year and month-boundary coverage from 1970 through 2099. A 524,288-item mixed pack exercises IMF-fixdate, RFC 850 and asctime forms. Dedicated 8,192-item RFC 850 and asctime packs cover the two legacy forms in the shared 1971..2068 year window. The malformed pack has 8,192 cases covering wrong weekday/calendar dates, invalid month and weekday tokens, non-GMT zones, invalid days and truncated headers.

`make check` compares exact Unix-epoch seconds for every valid form, exact 29-byte ASCII formatting for every timestamp, and refusal status for every malformed case. The Hirsel workload canonicalizes each accepted timestamp before the comparison so weekday/calendar consistency follows RFC 9110 even when an older shared `std@1` package image lacks that validation. `corpus.sha256` records all frozen inputs. `answers.sha256` records the peer parse, format and negative-status outputs.

## Paired P-core ABAB receipt

Six paired ABAB runs per row are recorded in `measurements.tsv`, alternating Hirsel and `httpdate` order. Each sample verifies `cpu_atom=<not counted>` and `cpu_core=100.00%`. Corpus generation, oracle hashing and process startup are outside the timed window.

| Row | Hirsel insns | httpdate insns | Hirsel cycles | httpdate cycles | Hirsel IPC | httpdate IPC | Hirsel branch misses | httpdate branch misses | Hirsel ns | httpdate ns |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `parse-imf` | 143,141,612 | 473,021,666 | 27,336,182 | 153,849,810 | 5.236 | 3.075 | 544 | 1,771,904 | 5,919,266 | 29,876,105 |
| `parse-mixed` | 169,301,112 | 466,036,627 | 35,111,508 | 173,795,477 | 4.822 | 2.682 | 12,277 | 2,297,461 | 7,408,808 | 33,687,886 |
| `format-imf` | 313,089,788 | 414,694,399 | 67,099,001 | 121,912,612 | 4.666 | 3.402 | 85,380 | 529,290 | 15,314,360 | 25,764,942 |

Hirsel (`core/std/http_date.hirsel` from `a4e82b084c5b`) leads `pyfisch/httpdate` v1.0.4 (compiled with `-C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 -C embed-bitcode=yes` on `libhttpdate.rlib` and `-C lto=fat` on the peer binary) across all three rows on instructions, cycles, branch misses, and wall time: 3.30x fewer instructions / 5.63x fewer cycles / 5.05x faster on `parse-imf`, 2.75x / 4.95x / 4.55x on `parse-mixed`, and 1.32x / 1.82x / 1.68x on `format-imf`. All samples reported `cpu_atom=<not counted>` and `cpu_core=100.00%`.
