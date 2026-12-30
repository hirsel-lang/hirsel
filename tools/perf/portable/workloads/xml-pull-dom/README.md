# xml-pull-dom

XML 1.0 trees, serialization and pull reading with `hirsel.ai/xml`, against pugixml 1.16
(`c8033ce9d039e7f9d134877c363397b3cfe20816`) on one core.

## Input

`corpus` writes 16 MiB of documents from SplitMix64 with seed `0x584d4c31`, and the documents that
must fail. `corpus.sha256` pins the four files.

| File | Bytes of XML | Documents |
| --- | --- | --- |
| `s3.arc` | 6,291,456 | 24 S3 `ListObjectsV2` answers of up to 1,000 keys |
| `svg.arc` | 5,242,880 | 20 drawings with many attributes and long paths |
| `feed.arc` | 5,242,880 | 25 nested Atom and RSS feeds with CDATA, comments, instructions, references and text beyond ASCII |
| `negative.arc` | | 32 broken documents, 24 cut short and 24 with an end tag renamed |

## Rows

| Row | `hirsel.ai/xml` | pugixml |
| --- | --- | --- |
| `dom-*` | `parse`, and freeing the tree | `load_buffer`, and freeing the tree |
| `write-*` | `write` of a tree already read | `save` of a tree already loaded |
| `pull-*` | `stream`, `give`, `step`, `last`, reading every name, value and text | none |

pugixml has no pull reader, so the `pull-*` rows have no peer and their numbers are not a comparison.
`pull-s3` gives 65,536 bytes at a time, as the S3 client does. The others give a document whole.

pugixml runs with `parse_default | parse_comments | parse_pi | parse_ws_pcdata`, which keeps what
`hirsel.ai/xml` keeps, and writes with `format_raw | format_no_declaration |
format_no_empty_element_tags`. The two still differ in work. `hirsel.ai/xml` also resolves
namespaces, refuses repeated attributes, bad names, bad characters and bad UTF-8, and counts steps
against a limit. pugixml does none of that.

The clock and the counters leave out reading files, checking and hashing.

## Checks

`make check` runs before any row. For each file it compares byte for byte what both programs write:

- every node in document order: names, attribute pairs in source order, text, comments and
  instructions
- the text of `write-*`
- James Clark's canonical form, which the peer writes with its own code
- the events of the pull reader in pieces of 257, 65,536 and 16,777,216 bytes against pugixml's nodes

Both programs must refuse every document in `negative.arc`, `hirsel.ai/xml` as a tree and as a stream.

## Results on 30 December 2026

Median user cycles in millions for 16 rounds on one core, from 9 samples that alternate between the
programs. *Before* is `hirsel-lang/formats` at `c483133`, *now* is `43ad792`. A ratio below 1.00 is
faster than pugixml.

Intel:

| Row | Before | Now | pugixml | Before / pugixml | Now / pugixml |
| --- | ---: | ---: | ---: | ---: | ---: |
| `dom-s3` | 834 | 436 | 471 | 1.77 | 0.93 |
| `dom-svg` | 698 | 385 | 386 | 1.81 | 1.00 |
| `dom-feed` | 1,043 | 489 | 475 | 2.20 | 1.03 |
| `write-s3` | 344 | 347 | 366 | 0.94 | 0.95 |
| `write-svg` | 322 | 321 | 348 | 0.92 | 0.92 |
| `write-feed` | 381 | 371 | 396 | 0.96 | 0.94 |
| `pull-s3` | 1,645 | 1,636 | none | | |
| `pull-svg` | 2,067 | 1,955 | none | | |
| `pull-feed` | 1,938 | 1,804 | none | | |

The same program measured twice in this run differs by about 1% in the `dom-*` rows and up to 4% in the
others.

AMD EPYC 7401P, on a busy host where the same program measured twice differs by up to 9%:

| Row | Before | Now | pugixml | Before / pugixml | Now / pugixml |
| --- | ---: | ---: | ---: | ---: | ---: |
| `dom-s3` | 1,235 | 724 | 686 | 1.80 | 1.06 |
| `dom-svg` | 902 | 550 | 518 | 1.74 | 1.06 |
| `dom-feed` | 1,119 | 684 | 610 | 1.84 | 1.12 |
| `write-s3` | 563 | 556 | 578 | 0.97 | 0.96 |
| `write-svg` | 464 | 473 | 490 | 0.95 | 0.97 |
| `write-feed` | 529 | 543 | 599 | 0.88 | 0.91 |
| `pull-s3` | 2,286 | 1,900 | none | | |
| `pull-svg` | 2,244 | 2,304 | none | | |
| `pull-feed` | 2,559 | 2,441 | none | | |

On the Intel processor the check for UTF-8, which pugixml does not make, takes 9.3%, 9.6% and 8.4%
of the cycles of `dom-s3`, `dom-svg` and `dom-feed`, and looking for repeated attributes takes 1% to
2%. Bad characters are found by the same table lookup that finds markup, and names and namespaces
are checked once for each distinct name, so these have no cost that can be shown apart.
