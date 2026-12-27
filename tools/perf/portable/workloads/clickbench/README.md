# Queries over a Parquet table

Run `bash hirsel-perf/run --rows clickbench` in a Linux x86-64 bundle with G++, GNU Make, curl,
Python 3 and AVX2. Setup downloads the peer. Each row runs on one thread. The driver uses
`hirsel.ai/parquet` at the content root in [its manifest](hirsel/hirsel.hdata).

A row is one query of [ClickBench](https://github.com/ClickHouse/ClickBench), by its number:

| Row | Query |
|---|---|
| q1, q2 | Count all rows, and those with an advertising engine |
| q3 | Two sums and a count |
| q5, q6 | Count distinct users and distinct phrases |
| q8, q13, q16 | Count by engine, phrase and user, in order of the count |
| q20 | Find the rows of one user |
| q21 | Count the addresses that contain `google` |

A unit is one query: opening the file, reading its footer, planning, decoding and writing the
answer as text. One query runs before the clock starts, so the file is in the page cache.

## Peer

The peer is [DuckDB 1.4.3](https://github.com/duckdb/duckdb/releases/tag/v1.4.3) on one thread, the
released library checked against [`duckdb.sha256`](duckdb.sha256). `peer.cpp` holds the SQL. Ties
are ordered by the key, so every answer is unique.

## Input

`hirsel generate` writes 250,000 rows of five columns with Zstandard pages and 32,768 rows in a
group. [`table.sha256`](table.sha256) pins the file.

## Oracle

Setup compares every answer of both engines with [`answers.txt`](answers.txt), and each sample
compares its answer again. The laws in [`hirsel/laws.hirsel`](hirsel/laws.hirsel) run the queries
over small tables with hand-derived answers.
