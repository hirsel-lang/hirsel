# SDK transport declarations

The private build uses the declared Direct producer to compile the existing
guest checker and the transport projection. The checker reads whole Hirsel
source files in manifest order. Its output is a typed Hirsel module containing
record fields, variant payloads and the source digest. The renderer recomputes
the expected digest from the build inputs independently of that module.

The digest covers the producer lock, checker source identity, target binding,
projection and each ordered path, module name and file body. A stale module
or an unsupported transport field produces no customer output.

The corpus check exercises deterministic generation, stale input refusal,
a changed input with a fresh module, and a signed field the projection cannot
represent. It also compiles an in-progress upgrade holding the endpoint and
the WebSocket offer, including its incremental HTTP response scanner.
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
