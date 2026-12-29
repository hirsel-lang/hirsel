# pulldown-cmark-html portable workload

This workload measures GitHub-Flavored Markdown parsing with `markdown.each_event`
and HTML rendering with `markdown.html` against `pulldown-cmark 0.13.0`, pinned at
`f17d98ae9e7ef9c3be601fcb1c9fbd536d3cb873`. Both engines enable tables, footnotes,
strikethrough, and task lists. Fixture files are the 48 frozen adversarial parity
documents from `hirsel-markdown` commit `efe5e16d810253cf5243b01cb4b58923009bae9e`.

The package archive is built from `hirsel-markdown` commit
`8b92bc0a3367a477b01088bb845e854098bf25c8`. Its SHA-256 is
`bc8dbbf3c9719b4e78ace9813406529c7d08d2942efdf58aa10790e3117ae3c0`.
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
