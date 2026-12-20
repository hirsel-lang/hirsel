# Store publication receiver

The helper accepts one CAC-1 closure on stdin and a writable Store directory on
descriptor 8. Its thirteen operands are the compiler and checker identities,
root kind (3 recipe or 6 library), root digest, room in bytes, create bit and
the seven admission ceilings in protocol order. Identities and digests are
lowercase hex. On success stdout contains the Store publication hold encoded
by `std.codec` (three little-endian u64 words). The Store tool exports and
releases these holds.

Stage once for each installation. The compiler and checker identities come
from that installation. An optional fifth argument names the trusted toolchain
root containing `hirsel-core-toolchain.json` and `core-packages/prepared`.
Staging binds its registrations and the absolute path to the read-only records.
Omitting the root gives the installation an empty prepared inventory. Changing
registrations or relocating the records requires restaging.

Build with the prepared Linux x86-64 host kit. The host build uses the
kit's pinned `toolchain/tasks-shell`. For a cross build pass the staged
target shell as the fifth argument to `build.sh`. The CLI must support
that target and authenticate its shell. Each output directory must be new.

```bash
set -euo pipefail
p=$PWD/runtime/hirsel-store-retain
work=$(mktemp -d)
identity=$("$HOST_KIT/hirsel" --version | awk '$1 == "compiler" {print $2}')
"$p/stage.sh" "$work/project" "$identity" "$identity" tools/hirsel-precompile
"$p/build.sh" "$HOST_KIT" "$work/project" linux-x86_64 "$work/image"
"$p/tests/linkage.sh" "$work/image"
"$p/tests/request.sh" "$HOST_KIT/hirsel" "$work/project" "$PWD/core"
"$p/tests/grants.sh" "$HOST_KIT" "$work/grants"

"$p/stage.sh" "$work/client" "$identity" "$identity" tools/hirsel-precompile
"$p/tests/consumer.sh" "$work/client"
"$p/build.sh" "$HOST_KIT" "$work/client" linux-x86_64 "$work/consumer"
"$p/tests/live.sh" "$work/image/hirsel-store-retain" \
    "$work/consumer/hirsel-store-retain" "$identity" "$identity" "$work/live"
```

Direct checks descriptor 8 before entering the program. A missing descriptor
or a non-directory exits 103. With a valid directory, malformed arguments
exit 64 and admission refusals exit 65. Staged prepared records are opened
through a separate read-only grant. The consumer reopens the Store and
checks the committed rows, including collection after the last release.
For Linux ARM64, pass a QEMU runner with openat2 support and an ARM64
sysroot after the work directory in `tests/live.sh`.
