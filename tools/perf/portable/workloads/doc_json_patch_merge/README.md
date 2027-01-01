# `doc_json_patch_merge`

Pure-Hirsel RFC 6902 JSON Patch (`doc.patched`) and RFC 7396 JSON Merge Patch
(`doc.merged`) from
[`hirsel-lang/doc`](https://github.com/hirsel-lang/doc/tree/98731bd0937f5c6c25a3d2c1750b6e39f5e67ad5)
(`patch.hirsel`, `edit.hirsel`, `edit-remap.hirsel`, `read.hirsel`, `hirsel.ai/doc@1` v1.0.5)
against
[`idubrov/json-patch`](https://github.com/idubrov/json-patch/tree/ca51de425bb3cedcc6f56ab06dd14ddd51c00702)
v5.0.0 (`src/lib.rs` `patch` / `merge` on `serde_json::Value`). The peer is
built with `rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1
-C target-cpu=x86-64-v3` through the reproducible Makefile.

## Corpus and oracle

The Makefile freezes 4,096 base JSON documents paired with RFC 6902 patch arrays
and RFC 7396 merge-patch objects plus 256 atomic-failure patch sequences
(48,481,583 JSON bytes, ~46.24 MiB total) from SplitMix64 seed `0x4a504154`:

1. Nested service-config and entity documents (2–32 KiB, depth 3–8) with 16–128
   mixed `add`/`remove`/`replace`/`move`/`copy`/`test` operations including
   `~0`/`~1` escaped JSON Pointer segments and array append (`/-`) / splice
   indices.
2. Recursive RFC 7396 merge-patch trees mixing deep key replacement, nested
   object insertion, and `null`-driven member deletion.
3. Wide-object sparse updates stressing member lookup and the copying of
   untouched members (`find_slot`, `open_slot`, `emit_node`).
4. 256 atomic-failure RFC 6902 patch sequences (failing `test` op, missing
   parent pointer, out-of-bounds array index, move-into-descendant) verifying
   error refusal with unchanged base state.

`make check` verifies exact structural JSON value equality after every RFC 6902
`patched` and RFC 7396 `merged` run against `idubrov/json-patch` via sorted-key
canonical JSON serialization, plus identical atomic error refusal with unchanged
base state across all 256 negative sequences. Recorded digests are in
`answers.txt` (`base` `28a2db545c578fc534ca2129b3c1a1982f1f6721b4a25c2d5ae8732fabe0da1f`,
`patched` `3f1e26461e8321497f13a5e111bfbf1cb42d4443931643d2a918b2f9dfb3a9ae`,
`merged` `2ce99853aaa1da8985eed5737ce36c3735e53ed6c616900bebd6c794d8262b56`,
`negative` `6856a90b50536ab3e578efd7e0f6235877cdbeb0c8e0e0debdf46434276ea713`) and
pinned in `answers.sha256` (`89109b18df87070efde279715a778eda6c40fd326e5013ce02cfeb996959185f`).
The corpus file digests are in `corpus.sha256`.

## Timed rows

- `patched` applies all 4,096 pre-parsed RFC 6902 patch arrays to pre-parsed
  base documents (`doc.patched` vs `json_patch::patch` on cloned `Value`).
- `merged` applies all 4,096 pre-parsed RFC 7396 merge-patch objects to
  pre-parsed base documents (`doc.merged` vs `json_patch::merge` on cloned
  `Value`).

Each row preloads parsed base documents (`Doc` / `serde_json::Value`) and
pre-parsed patch/merge inputs before the timer, excludes JSON text parsing,
corpus generation, canonicalization oracle hashing, and process startup, and
emits the canonical post-patch SHA-256 digest, unit count, and kernel
nanoseconds. The earlier release binary at `b5d38b0` built byte for byte the same on test host 3
and test host 5, SHA-256
`1f9e632f36a9aeff7fe0520f9730f59b49b5ec1203943b22215731e967597ef7`.

## Measured ratios and mining

On 2027-01-01 the pinned archive, its predecessor `0712054` and the Rust
peer all matched the four digests. The table gives medians of five paired
ratios after one warm-up, alternating the engine order. All three builds used
`x86-64-v3` on P-core 2 of an Intel Core i9-13900. Each counter ran throughout
the measured operation on the core PMU. The host was shared. Merge cycles
relative to Rust varied from 1.56x to 1.77x across pairs.

| Row | Instructions vs previous | Cycles vs previous | Instructions vs Rust | Cycles vs Rust |
| --- | ---: | ---: | ---: | ---: |
| `patched` | 0.966x | 0.922x | 1.533x | 1.319x |
| `merged` | 0.846x | 0.810x | 2.662x | 1.700x |

An earlier run on 2027-01-01 used five interleaved pairs after one warm-up to
compare `07120544939becd4b99b341542d9ac6a55e18871` with
`b5d38b074c234a25025f8a7d8046508bf352fe43` and the same Rust peer.
All three produced the four digests above. The release builds used
`x86-64-v3` on P-core 10 of an Intel Core i9-13900, with the counters enabled
only inside each operation. Each counter reported 100% running time on the
core PMU and no samples on the atom PMU. These are medians of paired ratios.
The shared host adds noise, especially to elapsed times.

| Row | Instructions vs previous | Cycles vs previous | Instructions vs Rust | Cycles vs Rust |
| --- | ---: | ---: | ---: | ---: |
| `patched` | 0.874x | 0.923x | 1.586x | 1.451x |
| `merged` | 0.899x | 0.955x | 3.148x | 2.220x |

The earlier measurements at `b5d38b0` were collected on 2026-12-29 on test host 5, an Intel 13th Gen
Core i9-13900. Both engines were pinned to P-core `6` with matching `x86-64-v3`
ISA. The box was in shared use and its governor was left as it was, so read the
kernel times as rough. The shared kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead`, and every counter row reported
`100.00%` on `cpu_core` with `cpu_atom` `<not counted>`. Ratios below are medians
of pairs 1 through 5, with Hirsel divided by `json-patch`.

| Row | Units | H/Peer instructions | H/Peer cycles | H/Peer branch misses | H/Peer kernel ns |
| --- | ---: | ---: | ---: | ---: | ---: |
| `patched` | 4,096 | 1.899x | 1.691x | 1.935x | 1.716x |
| `merged` | 4,096 | 3.729x | 2.422x | 3.281x | 2.710x |

At revision `51edb838086c2fcce7a1977f6059e58c927a7c3c` these rows read 20.698x
and 18.205x in instructions, and 14.299x and 9.381x in cycles. That revision
copied every container on an operation's path and searched its names in turn.
A draft reuses unshared open containers. Member lookup compares seven name
bytes and a rank that distinguishes short lengths and common eighth bytes.
Ambiguous ties use the full name. A move reuses the value removed from its
source. A standalone merge can walk the base and patch dictionaries and their
object members in order. Checked inputs can supply their values directly until
the writer seals the result. The writer copies unchanged dictionary offsets
in runs and adjusts offsets when an edit moves the text.

`hirsel prof exec --pmu instructions` on the older revision, with paired
disassembly, isolated two new compiler veins (both with `defect_probes.hirsel`
probes and P-core baselines on test host 3) and extended three existing open
veins. The functions named here are that revision's. Of them only `contents`
remains in the edit path. The reduced repros do not depend on
this package:

- **New vein `x64-list-clone-element-calls`** (4.149x insns / 3.442x cycles):
  `{copy:List[String]}` (hot in `hirsel.ai/doc@1/doc/expand:121`) pre-allocates
  the exact destination block (`list_one_block`, `dst.len = 0`) and then calls
  out-of-line `list_index` and 6-argument `list_push_slot` on every element.
- **New vein `x64-reversed-spill-pair-shuffle`** (2.000x insns / 3.515x
  cycles): returning a wide aggregate across an inlined early-return branch (hot
  in `hirsel.ai/doc@1/doc/borrowed:74` — the #1 hottest instruction in
  `patched` — and `hirsel.ai/doc@1/doc/emit_source:243`) spills two tail fields
  in reversed stack order and round-trips them through
  `movdqu` + `pshufd $0x4e` + `movdqu`.
- **Extended `x64-string-rechecks-length`**: `hirsel.ai/doc@1/doc/member_index:220`
  reloads and re-checks the same string length inside the linear member search.
- **Extended `x64-narrow-store-wide-reload`**: `hirsel.ai/doc@1/doc/contents:187`
  stores narrow fields and reloads a wider overlapping word.
- **Extended `task-leaf-entry`**: `hirsel.ai/doc@1/doc/base_view:61` emits full
  task-leaf frame entry overhead on a tiny hot accessor.

## Package

`package/doc.hpkg` is `hirsel.ai/doc@1` v1.0.5 packed from
`hirsel-lang/doc` revision `98731bd0937f5c6c25a3d2c1750b6e39f5e67ad5`. Because it
declares `min_hirsel: "0.7.0"`, it is kept strictly in this workload's local
`package/` directory (never in `core/vendor`), preserving the `<= 0.6.0`
distribution floor (`--check-prepared`). `hirsel/laws.hirsel` declares the real
package test required by `portable_hirsel_workloads_have_a_real_package_test`.
