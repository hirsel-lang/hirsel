# Deep parser

Run `bash hirsel-perf/run --rows deep-parser` in a Linux x86-64 bundle with GCC, GNU Make and AVX2.
Each row runs on one thread. The driver uses `syntax` and `exprcfg` from
[hirsel.ai/hgrep](https://github.com/hirsel-lang/hgrep/tree/0178f5c5407c12fc8f5f1e9bf92e2869f03877e6/lib)
at the content root in [its manifest](hirsel/hirsel.hdata).

| Row | Timed | Rounds |
| --- | --- | ---: |
| `full` | 512 parses from nothing | 5 |
| `reparse` | 2,048 edits, each with its reparse and changed ranges | 3 |

A unit is one parse. Reading the input, applying the edits to the text, the first parse of each
document in `reparse`, walking the trees and startup are outside the clock and the counters.

This directory is a workspace of its own. The package binds another root of `hirsel.ai/regex@2`
than the `regex` workload, and one lock cannot hold both.

## Peer

The peer is [tree-sitter](https://github.com/tree-sitter/tree-sitter/tree/da6fe9beb4f7f67beb75914ca8e0d48ae48d6406)
v0.25.10. `third_party/tree-sitter` holds its runtime library, unmodified and without the Wasm
headers, under the [MIT licence](third_party/tree-sitter/LICENSE). It is built with GCC
`-O3 -DNDEBUG -march=x86-64-v3 -std=c11`. Hirsel also targets `x86-64-v3`. `grammar/parser.c` is its generated parser (ABI 15), and
the package's `exprcfg` module holds the same tables.

## Oracle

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
