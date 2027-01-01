# pulldown-cmark-html portable workload

This workload measures GitHub-Flavored Markdown parsing with `markdown.each_event`
and HTML rendering with `markdown.html` against `pulldown-cmark 0.13.0`, pinned at
`f17d98ae9e7ef9c3be601fcb1c9fbd536d3cb873`. Both engines enable tables, footnotes,
strikethrough, and task lists. Fixture files are the 48 frozen adversarial parity
documents from `hirsel-markdown` commit `efe5e16d810253cf5243b01cb4b58923009bae9e`.

The package archive is built from `hirsel-markdown` commit
`c494fd88df0895a0bb847fd3a546eafe2bc1baa1`. Its SHA-256 is
`50d5d20ca2e235fac03f39da2cb123812162fb0877c4234389b7b39544a2b1c6`.
The fixture list is `fixtures/docs.lst`. Each document has the upstream SHA-256
listed in `fixtures.sha256`, which was generated from the checked-in bytes.

## Output contract

The `parse` row walks each parser's native stream. It reports both
`raw_events` and the event count from the library's `bench/parity` trace.
That trace omits the document wrapper and implicit paragraphs in tight list
items. It merges adjacent decoded text, counts code and HTML blocks as
paired tags with their nonempty literal, and counts inline code, inline HTML
and footnote references as individual events. `content` sums UTF-8 bytes in
those payloads, excluding tag metadata. No trace strings are built in the
timed loop.

| One pass over 48 documents | Hirsel | pulldown-cmark |
|---|---:|---:|
| Native events | 2,631 | 2,695 |
| Trace events | 2,389 | 2,389 |
| Content bytes | 3,729 | 3,729 |

The manifest pins each native total and requires equal trace counts and
content lengths across all 1,500 passes. The parse digest covers one pass
over the input documents, each followed by a zero byte. The `html` row
hashes one pass of concatenated HTML and reports zero event counters.
Both rows report document visits in `units` and time in nanoseconds.
The setup checks the fixture hashes before building.

For the independent differential check, the library's parity drivers
produced identical event records and HTML for every document. The
concatenated trace was 14,840 bytes with SHA-256
`9b32b9c433f325bea25735badbc99f25536cc14fc6cb8505e318fc6aa4b0093a`.
The concatenated HTML was 20,237 bytes with SHA-256
`fe39f04fc286496b235f026d03601d5cff5d41ebc235602353183126164a5b3a`.

## Compact blocks and full-width scans

The parser tracks blank lines between siblings as it opens blocks and uses
the last-child path to find open containers. It reuses inline links when
walking nested events and scans a short suffix by masking off the overlap
with the preceding vector. The same paths serve trees, events and HTML.

One warmup and seven rotating measurements per engine ran on a Core
i9-13900 P-core with its SMT sibling idle. Each sample visited 72,000
documents. Both Hirsel archives used the same release kit from
`cad298382fe1`. The Rust binary used rustc 1.99.0. All three builds
targeted x86-64-v3. Times are median milliseconds from the drivers.
Ratios are medians within each paired round. Smaller is better.

| Row | `8b92bc0a` | Current | pulldown-cmark | Time vs previous | Instructions vs previous | Cycles vs previous | Time vs Rust |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parse | 192.950 | 161.922 | 160.915 | 0.8412× | 0.8804× | 0.8413× | 1.0074× |
| HTML | 234.240 | 205.574 | 211.925 | 0.8565× | 0.8877× | 0.8582× | 0.9646× |

All samples passed the same event, content and digest checks. The independent
parity drivers also agreed byte for byte on all 48 fixtures and the library's
210-document site corpus. The small parse time difference is within 1% on
this host. Hirsel still retired 7.3% more instructions than Rust for parse
and 6.8% more for HTML.

## Reusing block spans at `8b92bc0a`

The parser initializes spans directly for new blocks and reuses the opening
span when it closes a paragraph, heading or table cell. Plain text in a
single segment skips segment lookup and inline parser setup.

Both library revisions used the event contract above. Each row ran one
warmup and five interleaved repetitions of the previous archive, the new
archive and pulldown-cmark on the same quiet Core i9-13900 P-core. Each
repetition visited 72,000 documents. Times are medians in milliseconds.
The ratios are medians within each old/new pair.

| Row | `efe5e16d` | `8b92bc0a` | pulldown-cmark | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|---:|---:|
| Parse | 220.242 | 218.209 | 166.438 | 0.9920× | 0.9697× | 0.9936× |
| HTML | 265.633 | 260.278 | 212.449 | 0.9778× | 0.9620× | 0.9793× |

Both drivers targeted x86-64-v3 with ASLR disabled. Hirsel used release
builds from `243a7f4e4a1d`. Driver clocks cover just the repeated operation.
Process-wide counters reported 100% P-core coverage and `cpu_atom` as
`<not counted>` for all 36 processes.

The [byte lookup reduction](../../../mine/veins/x64-byte-default-layout/)
reproduces the branch layout seen in [enter_line](https://github.com/hirsel-lang/markdown/blob/8b92bc0a3367a477b01088bb845e854098bf25c8/markdown.hirsel#L2408).
The in-range path for `list.get_or` branches to a byte load and jumps
back to the loop. GCC 15.2 lets that load fall through. Seven interleaved
pairs at each of three lengths measured **1.105× instructions** and
**1.110× cycles** on the median counter slopes. The two programs agreed
at every length. Changing the out-of-range byte to one changed all three
answers.
