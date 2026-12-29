# Flexible layout

Run `bash hirsel-perf/run --rows flex-layout` in the portable bundle. Setup needs
G++ with C++20, GNU Make, cmp and OpenSSL development headers. The engines
are the retained [UI solver](https://github.com/hirsel-lang/ui/tree/349f8e5bd4bc7d2c79f0dd624891821ba9df8772/ui_core)
and [Yoga](https://github.com/facebook/yoga/tree/d2023f775376c1e8bf7895983a0f2d34052d22c1)
([MIT](third_party/yoga/LICENSE)). The driver calls `YGNodeCalculateLayout`
with LTR direction and scale 1. Both execute on one x86-64 thread. Hirsel
uses release mode with checked indexing and arithmetic. Yoga uses
`-O3 -DNDEBUG -ffp-contract=off` and its normal release checks.

The original nine-byte inputs are under the repository license. In order they
hold depth, gap, left, middle and right leaf widths, leaf height, nested row
height and the two widths available to the innermost row. Each wrapping row
places a fixed leaf on either side of a growing row with zero basis. The last
row has a shrinkable middle leaf instead. The root width includes the two
outer leaves and two gaps per enclosing level. The wide case fits exactly.
The narrow case wraps and shrinks the middle leaf.

| Row | Nodes per tree | Layouts | Root widths |
| --- | ---: | ---: | --- |
| full-8 | 25 | 512 | 222, 194 |
| full-64 | 193 | 64 | 1566, 1538 |
| resize-8 | 25 | 8192 | 222, 194 |
| resize-64 | 193 | 1024 | 1566, 1538 |

Full runs prebuild a separate unmeasured tree for every call. Resize runs
prime one tree at the narrow width, then alternate wide and narrow. The
Hirsel driver marks a changed root width dirty, measures the root and calls
`layout_tree`. Both check the root width on every call. Construction,
priming, hashing and output are outside the counter and clock window. There
is no text or rendering.

Setup passes a count of two to request the complete output for both widths.
It compares the engines and the two modes byte for byte before sampling.
Each node contributes parent-relative left, top, width and height in preorder
as unsigned little-endian 16-bit integers. Fractional pixels fail. The
manifest checks the tree count and SHA-256 over every resulting tree
(all the fresh trees or the one retained tree) for each measured sample.
The UI repository also checks the shared Yoga fixtures independently.
