# csv-streaming

RFC 4180 reading into flat columns and quoted writing with `hirsel.ai/csv`, against csv-core 0.1.13
(`a0a3c9e4b493c216fb6d8284c9ac918444ba67f3`) with memchr 2.8.4, on one core.

## Input

`hirsel corpus` writes four files of 4,194,304 bytes each from SplitMix64 with seed `0x43535631`.
`corpus.sha256` pins them.

| Profile | Records |
| --- | --- |
| `telemetry` | 16 unquoted numeric columns, LF |
| `quoted` | 8 columns, most of them text with commas, line ends and doubled quotes, CRLF |
| `wide` | 64 columns of 0 to 160 bytes, about 2% of them quoted, LF |
| `stream` | 8 mixed columns, some quoted without need, CRLF |

`stream` is read 4096 bytes at a time. Each of its 1023 chunk edges falls inside a CRLF pair, a
quoted field, a doubled quote or a quoted CRLF, or between a closing quote and its delimiter. The
other files are read in one call.

## Rows

| Row | `hirsel.ai/csv` | csv-core |
| --- | --- | --- |
| `read-*` | `flat_feed`, `flat_finish` | `Reader::read_record` |
| `write-*` | `field`, `end`, one call a field | `Writer::field`, `delimiter`, `terminator`, one call a field |
| `flat-write-*` | `flat_write`, one call for all records | the same as `write-*` |

csv-core has no call that takes whole columns, so `flat-write-*` compares the fastest way to write
the same columns in each library, and `write-*` compares the same calls.

Both sides write into buffers of equal capacity that they allocate before the clock starts and
reuse for 64 rounds. A read produces every unquoted byte, the end of every field and the extent of
every record. The clock and the counters leave out loading, checking and hashing.

## Checks

`make check` runs before any row. It compares the files both programs dump for each profile, byte
for byte: the values, the field ends counted from the start of their record, the fields in each
record, and the written text. For every profile but `stream`, whose needless quotes are not
written back, the written text must also equal the input. `hirsel refusals` checks the offset
that `hirsel.ai/csv` refuses in ten malformed texts, at seven alignments and eight chunk sizes.
csv-core accepts such texts, so it has no part in that check.
