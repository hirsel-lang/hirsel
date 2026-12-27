# JSON documents

Run `bash hirsel-perf/run --rows simdjson` in a Linux x86-64 bundle with G++, GNU Make, curl and
AVX2. Setup downloads the peer. Each row runs on one thread.

A row is named by its document and its work: `parse` builds a document from text with
`std.json.parse`, `walk` folds every key and value into a checksum, and `serialize` writes the
text back. A unit is one byte of JSON.

## Peer

The peer is the DOM of [simdjson 4.2.4](https://github.com/simdjson/simdjson/tree/980f2ad3afb12729157b44ed33d2bac41b67b54b),
its single-file release checked against [`simdjson.sha256`](simdjson.sha256) and built with G++
`-O3 -march=x86-64-v3`. Both engines make a new document in every parse.

## Input

`hirsel generate` writes three documents of 3.1, 1.5 and 1.8 MB with the shapes of `canada`,
`twitter` and `citm_catalog`: coordinates, nested records with escapes, and keyed tables of
integers. They are not the files of those names.

## Oracle

Setup compares the checksum and the size of the written text of both engines with
[`answers.txt`](answers.txt), and the documents and both engines' text with
[`corpus.sha256`](corpus.sha256). simdjson also reads both texts back. Each sample compares the
checksums again.
