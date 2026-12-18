# SDK transport declarations

The private build uses one session of the declared Direct producer to compile
the guest checker and transport projection. The checker reads whole Hirsel
files in manifest order, including all production units of the SDK client
and its Tap member. Its output is a typed Hirsel module containing
record fields, variant payloads and the source digest. The renderer recomputes
the expected digest from the build inputs independently of that module.

The digest covers the producer lock, checker source identity, target binding,
projection and each ordered path, module name and file body. A stale module
or an unsupported transport field produces no customer output.

The corpus check edits the live read limit, Tap format and upgrade limit
independently. Each edit must invalidate the old module and reproduce the
same socket declarations after regeneration. The check also exercises a
signed field the projection cannot represent. It compiles the live WebSocket
state with its pending offer, HTTP scanner, driver actions and failure types.
Only this external check compiles the emitted Rust. It covers transport
declarations alone. It does not register a worker or change either SDK command.

Run from the repository root with the declared producer state, the independent
lock digest, the matching compiler source directory and the validation job’s
Rust compiler. Use the same consumer limits as the client corpus.

```sh
python3 -B - "$state" "$lock_sha256" "$compiler_root" "$rustc" <<'PY'
from pathlib import Path
import sys
sys.path.insert(0, 'core/tools')
from client_corpus import check_transport_projection

state, pin, compiler, rustc = sys.argv[1:]
check_transport_projection(Path(state), pin, Path(compiler), Path(rustc).resolve())
PY
```
