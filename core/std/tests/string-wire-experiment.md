# String and wire ownership tests

## Oracles for the release comparison

Use the following row as a runtime argument. The final comma is significant.

```text
ID,42,balance,credit,region,monday,status,on,17,93,signed,74,customer,AB-333,23,tuesday,paid,,0,foo,done,
```

* Split on commas. Score an empty field as 7, otherwise add its byte length
  and first and last bytes. Indexed `split`, `next_split` and `each_split`
  must all sum to 3,583. The Rust `str::split` and C++ `string_view`
  implementations must agree. Searching for `customer` must return byte 61.
* Frame the same row with U16Be, payload limit 256 and writer limit 258.
  Read it with `cursor.take_frame`. Add the payload length and byte
  `i % length` on iteration `i` starting at zero. Both fresh and reused
  writers and both reference peers must sum to 380,166 for 2,000 frames.
* For the 48 names in the Markdown workload's `fixtures/docs.lst`, score
  each `path.stem(string.trim_ascii(line))` as above. Exclude the last LF
  when passing the list through argv. Both `split_lines` and `each_line`
  must sum to 11,261.
* Decode `segment%2Fname%3Avalue%20in%20UTF-8%20%C3%A9:%20plain%20text`
  with `uri.decode_text`. A fresh output and a cleared output both score
  273. The UTF-8 repair and URI encoding comparisons use the comma row.

The [string and wire vectors](../../vector-tests/std_cases/string_wire.hirsel)
compare the visitor with `next_split` on every string of up to four scalars
from an eight-element alphabet. They cover wide and overlapping separators,
a match crossing byte 64 and refusal of an empty separator.
The writer test checks retained capacity after short, empty and full
frames and reads back the bytes after both Full and Limit. [URI](uri.hirsel)
and [UTF-8](utf8.hirsel) check selective decoding and independently repaired
slices.

## Allocation observations

Separate `hirsel prof exec --no-cpu --mem=exact` captures over 2,000
iterations include one allocation and free for the common command. The
table subtracts that pair. Each allocation had a matching free. These
counts measure allocation and growth. They do not measure compiler drop
instructions.

| Operation | Baseline allocations | Borrowed or reused allocations |
|---|---:|---:|
| Indexed fields to visitor | 10,000 | 0 |
| Fresh frame to reusable writer | 2,000 | 1 |
| Indexed lines to line visitor | 12,000 | 0 |
| UTF-8 lossy to direct append | 2,000 | 2 |
| URI encode to cleared string | 4,000 | 2 |
| URI decode to cleared string | 4,000 | 2 |

`next_split` and `find` also incurred zero per-row allocations. The Rust
and C++ peers each allocated and freed one buffer for 2,000 frames and
none for field traversal or search. The reference counters were disabled
during timing.

## Paired release checks

The comparison used x86-64-v3 on an isolated P-core (CPU 8). Each pair alternated
A then B six times. The numbers are medians per operation. Wall time is
`perf stat` duration including process startup divided by repetitions.
Instructions and cycles count user mode. All 180 samples had 100% P-core
counter coverage and both `cpu_atom` events read `<not counted>`.
Each pair required equal output. The reference loops used rustc at
opt-level 3 and g++ at -O3, both targeting x86-64-v3.

| A / B | Repetitions each | ns A / B | Instructions A / B | Cycles A / B |
|---|---:|---:|---:|---:|
| Indexed split / each_split | 150,000 | 116.78 / 78.54 | 3,523 / 1,646 | 605 / 404 |
| next_split / each_split | 150,000 | 185.59 / 76.19 | 3,636 / 1,646 | 967 / 391 |
| each_split / Rust | 200,000 | 76.72 / 84.86 | 1,646 / 1,818 | 396 / 440 |
| each_split / C++ | 200,000 | 76.61 / 79.27 | 1,646 / 960 | 389 / 406 |
| Finish frame / borrow and clear | 850,000 | 29.91 / 25.90 | 634 / 467 | 156 / 134 |
| Reuse / Rust | 850,000 | 25.94 / 3.33 | 467 / 88 | 135 / 15 |
| Reuse / C++ | 850,000 | 26.07 / 8.49 | 467 / 157 | 135 / 42 |
| Find / Rust | 1,600,000 | 12.16 / 20.33 | 389 / 588 | 63 / 106 |
| Find / C++ | 1,600,000 | 12.14 / 5.14 | 389 / 124 | 63 / 26 |
| UTF-8 lossy / append | 300,000 | 32.03 / 23.81 | 727 / 601 | 163 / 120 |
| URI encode fresh / reuse | 160,000 | 116.07 / 107.75 | 3,141 / 2,919 | 601 / 557 |
| URI decode fresh / reuse | 150,000 | 136.56 / 124.31 | 3,684 / 3,460 | 707 / 644 |
| Indexed lines / each_line | 50,000 | 1,034.80 / 903.54 | 31,294 / 27,795 | 5,438 / 4,740 |

An earlier implementation shared a scoped range callback between indexed
and visiting splits. It raised indexed work from 3,572 to 3,633 instructions
per row in a separate four-pair run on another P-core runner (CPU 10). Wall time varied
with contention there. The indexed implementation stays unchanged. Borrowed
frames still trail both peers, and C++ search wins on this needle. The
search already passes byte views to `list.find_bytes`. These results do
not isolate a compiler or lifetime error.

## Consumer checks

The shared compiler at `de506201b406` pins the library contents.
`--libraries core` refused the checkout's newer std manifest. The seven
source files before this change matched that revision. The focused run
used the matching test packages for 210 std laws and the Autobahn UTF-8
vector. It compiled the new functions from source as local modules and
redirected the three new vector tests to those modules. The API index
was generated from the checkout interfaces.

The six unchanged workloads used the matching `--libraries core` tree.
They do not call the new APIs. These are control measurements for their
existing code. HTTP/1 uses a separate loop over `std.http1.request` on a
four-header GET with a query and a reused head. It checks Complete and
sums the consumed length, field count and target length to 130 per request.
The request line is `GET /items/42?q=a%20b HTTP/1.1`. Headers are
`Host: example.org`, `User-Agent: agent`, `Accept: */*` and
`Connection: keep-alive`, with CRLF framing.

Four runs per row alternated related cases or, for DNS and RESP, the
Hirsel and C servers. HTTP/1 ran four times. Every declared expected
value matched, repeated digests were stable, and the two network servers
agreed with their C peers on bytes, operations and digest. The Markdown
check used its frozen 48 documents and repeated output digest only.
All 52 P-core samples had both atom counters uncounted. Times use the
workload's own window except HTTP/1, which uses process duration.
Counters include startup and driver work. Network counters cover only
the main server thread (`--no-inherit`) to exclude the load generator
and therefore omit other server threads.

| Workload and unit | ns | Instructions | Cycles |
|---|---:|---:|---:|
| Markdown parse / document | 2,849 | 41,067 | 15,010 |
| Markdown HTML / document | 3,681 | 50,658 | 19,350 |
| hgrep small-literal / search | 400,310 | 445,960 | 604,680 |
| hgrep fixed-literal / search | 23,399,474 | 132,406,162 | 60,730,482 |
| hjq strings / query | 16,953,543 | 200,829,536 | 64,899,165 |
| hjq stream-project / query | 20,966,502 | 485,610,574 | 106,574,075 |
| Regex DFA branches / byte | 2.37 | 31.31 | 12.56 |
| Regex Pike nested / byte | 11.95 | 287.40 | 64.14 |
| DNS udp-8 / request | 2,039 | 2,542 | 660 |
| DNS C peer / request | 2,182 | 433 | 108 |
| RESP pipeline-1 / operation | 8,101 | 11,198 | 6,143 |
| RESP C peer / operation | 6,755 | 1,238 | 916 |
| HTTP/1 / head | 67.37 | 2,030 | 351 |

Exact allocation profiles on shorter inputs located 2,305 events at
the RESP SET insertion for 512 measured operations plus warmup. The map
owns the key and value after the input batch is reused. The hjq strings
query allocated 24,576 times in `plain_string` alone while materializing
JSON values. Markdown's `table_parts` allocated 58 times in one HTML
pass. The small hgrep search had 102 allocations total, regex DFA had
34 for one pass, and DNS had 75 for a 512-operation sample. Each run
ended with matching frees and zero lost allocation records.
