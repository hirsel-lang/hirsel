# Apple property lists

Run `bash hirsel-perf/run --rows plist-binary-xml-codec` from a portable bundle.
The five rows decode and encode binary and XML property lists and destroy
independently owned binary trees. Each sample handles 64 documents.

## Reproduce the comparison

The [package](package/plist.hpkg) comes from
[formats at 8bc6c678](https://github.com/hirsel-lang/formats/tree/8bc6c678f0c3eb2ca3e281c1b7a1635d5e52f3dd/packages/plist).
To regenerate it, put the unmodified `packages/plist` and `packages/xml` directories
in a workspace containing those two members. Run `hirsel lock . --offline`
and `hirsel pack packages/plist --frozen -o plist.hpkg` from its root.
The [lock](hirsel.lock) pins both package roots.

The [Makefile](Makefile) checks the source archive for
[rust-plist 1.11.0](https://github.com/ebarnard/rust-plist/tree/4c6c22204cdf655e1c5bf5ea9d59118d8fb77330)
and the checksums of the non-Serde dependencies from its Cargo.lock. It compiles
the libraries directly with rustc and links the Rust 2024 driver with
`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
The first build needs network access to GitHub and any uncached crates.

For a standalone check, use a scratch directory outside the checkout.

```bash
w=$PWD/tools/perf/portable/workloads/plist-binary-xml-codec
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

## Corpus and checks

[The generator](peer.rs) starts SplitMix64 at `0x504c4953`. The 64 binary inputs
total 6,666,363 bytes and their XML counterparts total 10,052,994 bytes.
The deepest path reaches depth 24 with the root at zero. Dictionaries contain
ordered arrays, escaped ASCII, repeated Unicode strings including surrogate
pairs on the binary wire, booleans, 1/2/4/8-byte integers, large unsigned
integers, reals, data blobs and dates on both sides of the Cocoa epoch.

Each binary root also has an eight-byte UID. Both writers must refuse XML
serialization of that tree. The [Hirsel oracle](hirsel/oracle.hirsel) checks
the entire binary tree against the XML tree extended with the expected UID.
Rust deduplicates scalar objects and emits binary64 reals. In the timed
binary input the generator changes the exactly representable 1.25 object
to binary32, padding with four fill bytes to preserve all offsets. Hirsel
also reads every original Rust binary and requires exact equality.

Each writer must reproduce its own canonical bytes after a round trip.
Hirsel compares every value by type, array order, key, payload and floating
point bits. Rust reads both Hirsel encodings and compares with the generated
values, then reconstructs its canonical encodings. Both readers must reject
a reference cycle, an out-of-range offset table, a truncated trailer,
160 nested arrays in each format, invalid base64 and an impossible leap day.
[Input hashes](corpus.sha256) and [canonical hashes](answers.sha256) cover
each blob separately. The [laws](hirsel/laws.hirsel) also exercise a fixed
pair from rust-plist, UID identity, malformed objects and the Hirsel depth
boundary.

## Timing

Both drivers read and decode the inputs and reference encodings before
enabling counters. Decode retains the resulting trees and encode retains
the new output buffers until after the clock and counters stop. Drop clears
a preloaded vector of trees and retains the outer allocation. The drivers
validate every result outside the window, decoding new output buffers before
comparison. They fold a type tag and payload for every node, visiting sorted
dictionary keys and ordered array elements. Drop computes the fold before
clearing the vector. The binary fold is `5378594029148088336` and the XML
fold is `14251116132484379782`.
