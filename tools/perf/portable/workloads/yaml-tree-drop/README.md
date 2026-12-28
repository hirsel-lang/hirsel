# YAML owned tree parse, prune and teardown

Measures `hirsel.ai/yaml` parsing YAML 1.2 Core Schema documents into recursive
owned `Value` trees, applying deterministic subtree prune and replace edits, and
tearing down those trees against pinned `rapidyaml` (`v0.16.0`, commit
`f8ac8dd50f4f7916579d55a05ebf9c6488e52670`) and an owned C++ value tree compiled
with `-O3 -DNDEBUG -march=x86-64-v3 -std=c++17`.

## Engines and equal work

`hirsel.ai/yaml` parses into a recursive owned `Value` tree (`Null`, `Boolean`,
`Integer(String)`, `Float(u64)`, `Text(String)`, `Sequence(List[Value])`,
`Mapping(List[Entry])`), resolves aliases into independent copies, types every
scalar under the YAML 1.2 Core Schema (including canonical decimal integer text
and IEEE-754 `f64` bits), enforces nesting depth `<= 64`, and refuses repeated
mapping keys.

Because `rapidyaml` keeps a whole tree in flat arrays with string views into a
single arena, the workload runs two distinct peers in `peer.cc`:

- `rapidyaml` (primary peer for `job-*`): parses with `ryml::parse_in_arena`,
  checks for recursive aliases, calls `tree.resolve()`, types every key and
  value under the Core Schema (`std::from_chars` for `f64`, canonical decimal
  integers for `0x`/`0o`/`+`/leading zeros), checks duplicate mapping keys
  (linear scan up to 32 keys, hash set above 32) and depth `<= 64`, applies the
  same prune and replace edits, and drops the flat arena tree.
- `owned` (primary peer for `teardown-*`, also reported on `job-*`): builds an
  owned C++ tagged-union tree (`std::vector` children, `std::string` scalars, no
  `std::shared_ptr`, no virtual destructors, system allocator) from the resolved
  `rapidyaml` parse, applies the same edits, and drops it recursively.
- `rapidyaml-plain` (separate reference on `job-*`, never the primary ratio):
  calls `ryml::parse_in_arena` and drops `ryml::Tree` without alias expansion,
  Core Schema typing, duplicate-key validation, or edits.

## Corpus

[`corpus.cc`](corpus.cc) generates 256 YAML 1.2 Core Schema documents from
SplitMix64 seed `0x59414d4c` across three depth tiers (up to 65,536 expanded
nodes per tree), plus deterministic prune and replace edit lists and 20 refusal
inputs (duplicate keys, depth > 64, recursive and undefined aliases, malformed
syntax, invalid control characters). [`corpus.sha256`](corpus.sha256) pins the
SHA-256 of every document, each pack, the refusal pack, and the combined 256-doc
stream.

| Tier | Docs | Bytes | Pre nodes (max) | Post nodes | Edits | Aliases | Null | Bool | Int | Float | Text |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `d4` | 96 | 3,473,502 | 132,113 (22,790) | 121,692 | 840 | 1,936 | 5,160 | 10,631 | 17,051 | 11,497 | 73,666 |
| `d16` | 96 | 6,560,328 | 221,536 (40,175) | 187,547 | 840 | 2,498 | 8,514 | 17,802 | 26,749 | 20,408 | 118,018 |
| `d48` | 64 | 8,535,166 | 271,612 (64,216) | 226,809 | 600 | 3,012 | 10,583 | 22,082 | 32,636 | 22,671 | 147,494 |
| Total | 256 | 18,568,996 | 625,261 | 536,048 | 2,280 | 7,446 | 24,257 | 50,515 | 76,436 | 54,576 | 339,178 |

## Checks

Setup builds the Hirsel binary, builds or reuses the cached `peer` binary,
generates and verifies `corpus.sha256`, and runs full untimed oracle checks:

1. Refusal pack: all 20 malformed, over-depth, recursive-alias and duplicate-key
   inputs are refused by both `hirsel` and `peer`.
2. Per-document canonical digests: every document's pre-edit and post-edit
   SHA-256 digest (node kind, key order, text bytes, decimal integer text,
   IEEE-754 `f64` bits) and node, key and scalar counts match byte-for-byte
   across `hirsel`, `rapidyaml`, and `owned`.
3. Emit round-trip: `yaml.emit` on every post-edit tree is parsed back by
   `rapidyaml` and yields the identical canonical digest and counts.
4. Teardown completeness: every run checks outside the timed window that a
   counting teardown visits all `post_nodes` nodes.

## Rows

Each tier runs two rows inside an enabled `perf` window with source bytes
preloaded outside the window:

- `job-d4`, `job-d16`, `job-d48`: parse, build, apply prune/replace edits, and
  destroy (`hirsel`, `rapidyaml`, `owned`, `rapidyaml-plain`).
- `teardown-d4`, `teardown-d16`, `teardown-d48`: prebuild and edit batches
  outside the window, then time only destruction (`hirsel`, `owned`,
  `rapidyaml`).

## Running

Populate the peer cache once on a machine with network access (or let setup
build it on demand):

```sh
mkdir -p "$HOME/.cache/hirsel-bench-peers/yaml-tree-drop"
make -C "$HOME/.cache/hirsel-bench-peers/yaml-tree-drop" \
  -f "$PWD/tools/perf/portable/workloads/yaml-tree-drop/Makefile" peer
```

Run through the portable benchmark runner:

```sh
bash hirsel-perf/run --rows yaml-tree-drop
```
