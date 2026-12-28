# Deep parser

Run `bash hirsel-perf/run --rows deep-parser` in a Linux x86-64 bundle with GCC, GNU Make and AVX2.
Each row runs on one thread. The driver uses `syntax` and `exprcfg` from
[hirsel.ai/hgrep](https://github.com/hirsel-lang/hgrep/tree/0178f5c5407c12fc8f5f1e9bf92e2869f03877e6/lib)
at the content root in [its manifest](hirsel/hirsel.hdata).

| Row | Timed | Rounds |
| --- | --- | ---: |
| `full` | 512 parses from nothing | 5 |
| `reparse` | 2,048 edits, each with its reparse and changed ranges | 3 |
| `region-tokens` | Copy, read and release 62,678 identifiers across 512 documents | 256 |

For the first two rows a unit is one parse. Reading the input, applying the edits to the text,
the first parse of each document in `reparse`, walking the trees and startup are outside the
clock and the counters.

This directory is a workspace of its own. The package binds another root of `hirsel.ai/regex@2`
than the `regex` workload, and one lock cannot hold both.

## Identifier storage

Run `bash hirsel-perf/run --rows deep-parser/region-tokens` to measure work per identifier.
The [driver](hirsel/tokens.hirsel) collects `identifier` and `field_identifier` nodes from
the same corpus before enabling counters. Both engines run in one native binary with a
1,048,576-step bound per document. They copy names in reverse order and hash each length
and byte on return, keeping every copy live until the last name has been stored.

- `hirsel` opens one region per document and calls `text.copy_in` for each name.
- `packed` reserves the known byte count once per document and reads slices of that string.

The timer includes teardown. Both paths must agree with the fixed count and digest in
`workload.json`. The packed path measures the opportunity from contiguous storage.
Measuring the runtime change itself requires running the region path on both compilers.

The [discovery receipt](../../../discovery/abba/deep-parser-region-tokens.json) records
five ABBA blocks, separate from the portable runner's normal sampling. Copy it to
`abba/` in a discovery state directory and run `bin/hirsel-discover` there to attach it
to lead 7. On source base `93de1c176c4` with shared kit `156903db9d`, the region path
used 3.09 times the instructions and 2.05 times the cycles of the packed control.
Host load and wall noise left this measurement pending. The gap warrants prototyping
the allocator and rerunning the same region workload with matched compiler builds.

For attribution, record the region path separately with `hirsel prof exec` and inspect
`prof top` for both events. The compiler inlines the reverse free loop and most step
checks. The receipt also counts samples at those instructions using FIFO-controlled
`perf record` with `instructions:upp` and `cycles:upp`. Recompute the address ranges
from the measured binary after rebuilding. These shares describe only the storage loop.

## Parser peer

The peer is [tree-sitter](https://github.com/tree-sitter/tree-sitter/tree/da6fe9beb4f7f67beb75914ca8e0d48ae48d6406)
v0.25.10. `third_party/tree-sitter` holds its runtime library, unmodified and without the Wasm
headers, under the [MIT licence](third_party/tree-sitter/LICENSE). It is built with GCC
`-O3 -DNDEBUG -march=x86-64-v3 -std=c11`. Hirsel also targets `x86-64-v3`. `grammar/parser.c` is its generated parser (ABI 15), and
the package's `exprcfg` module holds the same tables.

## Parser oracle

After the clock stops, each engine writes every node with its depth, kind, flags, byte span, row
and column span and child count, and every changed range, and hashes that text with SHA-256. The
digests, tree counts and node counts are fixed in `workload.json`. Setup also runs both engines in
the mode `all`, which hashes the full parses, the reparses and 128 cases that parse chosen ranges
of a text: 2,816 trees and 2,310,085 nodes.

## Input

`SHA256SUMS` lists the input and the generated grammar. They come from `bench/deep-parser` of the
package's repository at the revision above, where `generate.c` draws them from SplitMix64 with seed
`0x31415926`. `corpus.txt` holds 512 documents nested up to 256 deep, with comments, non-ASCII
names, malformed escapes and cut-off ends. `edits.txt` holds four edits for each: a local one, one
that breaks the syntax, its inverse and a structural one. `regions.txt` holds the range cases.
