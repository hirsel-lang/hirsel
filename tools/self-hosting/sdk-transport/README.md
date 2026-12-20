# SDK transport declarations

The private build opens the pinned Linux x86-64 development producer from
Hirsel's cache. The shared native build cache authenticates and reuses the
checker image, checked declarations, renderer image and emitted source.
Only image misses start the SDK producer session. The checker reads whole Hirsel
files in manifest order, including all production units of the SDK client
and its Tap member. Its output is a typed Hirsel module containing
record fields, variant payloads and the source digest. The renderer recomputes
the expected digest from the build inputs independently of that module.

The digest covers the producer lock, checker source identity, target binding,
projection and each ordered path, module name and file body. The build checks
the empty-import ABI and verifies each image against its producer digest.
Replacing the checker with another valid image, using a stale module or
requesting an unsupported transport field produces no customer output.

## Lowered bodies

`lower.hirsel` lowers checked Hirsel bodies, not declarations, to customer Rust.
The checker has already monomorphized every generic, so each reachable function
instance becomes one Rust function. Core operations go through the closed table
in `instructions.hirsel`. Each entry is one Rust expression; any unlisted
operation refuses and writes nothing. Both files are generator inputs and are
bound into the emitted identity. The first consumer is `frames.hirsel`, which
decodes and re-encodes Runner wire frames through `std.codec`.

The external checks that compiled the emitted Rust with `rustc` and replayed
`client-corpus.json` frames through it (`check_transport_projection` and
`check_transport_lowering`) left with `core/tools/client_corpus.py`. The
repository has no Rust build, so no check compiles the emitted Rust.
`core/tools/client_corpus` (its README has the commands) regenerates and checks
the corpus itself.
