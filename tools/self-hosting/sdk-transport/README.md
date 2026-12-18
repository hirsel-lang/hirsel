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

The corpus check reruns the checker to verify deterministic generation.
It also closes the session and opens an empty workspace to verify that all
four components can be reused with byte-identical results.
It edits the live read limit, Tap format and upgrade limit
independently. Each edit must invalidate the old module and reproduce the
same socket declarations after regeneration. The check also exercises a
signed field the projection cannot represent. It compiles the live WebSocket
state with its pending offer, HTTP scanner, driver actions and failure types.
Only this external check compiles the emitted Rust. It covers transport
declarations alone. It does not register a worker or change either SDK command.

## Lowered bodies

`lower.hirsel` lowers checked Hirsel bodies, not declarations, to customer Rust.
The checker has already monomorphized every generic, so each reachable function
instance becomes one Rust function. Core operations go through the closed table
in `instructions.hirsel`. Each entry is one Rust expression; any unlisted
operation refuses and writes nothing. Both files are generator inputs and are
bound into the emitted identity. The first consumer is `frames.hirsel`, which
decodes and re-encodes Runner wire frames through `std.codec`.

`check_transport_lowering` lowers that driver and refuses the same driver with
one unlisted operation. It reopens the session to verify reuse. Only after the
session closes does it compile the Rust and replay every recorded frame from
`client-corpus.json`. Each frame must come back byte for byte, and a frame with
a trailing byte must fail. Run it separately from the declarations check, with
the same `$rustc` and consumer limits.

Run from the repository root after installing the shared development producer.
The external validation job supplies its Rust compiler. It receives the
generated source after the native session closes. Use the same consumer
limits as the client corpus.

```sh
python3 -B - "$rustc" <<'PY'
from pathlib import Path
import sys
sys.path.insert(0, 'core/tools')
from client_corpus import check_transport_projection

check_transport_projection(Path(sys.argv[1]).resolve())
PY
```
