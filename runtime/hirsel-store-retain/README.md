# Store publication receiver

The helper accepts one CAC-1 closure on stdin and a writable Store directory on
descriptor 8. Its thirteen operands are the compiler and checker identities,
root kind (3 recipe or 6 library), root digest, room in bytes, create bit and
the seven admission ceilings in protocol order. Identities and digests are
lowercase hex. On success stdout contains the Store publication hold encoded
by `std.codec` (three little-endian u64 words). The Store tool releases these
holds. It exports one as the file `bundle`, written privately and renamed once durable
([CAC-4](../../docs/spec/launch.md#store-holds)).

The [driver](driver/main.hirsel) stages a workspace for one installation
and builds its receiver for each target. Pass the compiler and checker
identities from that installation as 64 lowercase hex digits each.
The precompiler source path is relative to the read-only checkout grant.
The optional last argument to `stage` names the trusted toolchain root
containing `hirsel-core-toolchain.json` and `core-packages/prepared`.
The driver binds the prepared records by absolute path and grants the
receiver read-only access. Omitting the root gives the receiver an empty
prepared inventory. Restage after changing registrations or moving records.

## Native checks

Start at the repository root. Set `HOST_KIT` to an absolute path to the
prepared Linux x86-64 host kit and `RT_BUILD` to the host's
`hirsel-runtime-build` executable. The checked driver uses a private Linux
x86-64 launcher to pass raw arguments, bind descriptor 8 and redirect output
to files or `/dev/full`. Run the pair only with trusted tools and inputs.
Registration uses `cat` and `realpath` to read the external installation.
The linkage checks use `nm`, `readelf` and `strings`. For a Darwin image, append the absolute
`$RT_BUILD` path to `linkage` or `inspect`. The confinement
check uses `ln` and `readlink`.

```bash
set -euo pipefail
export LC_ALL=C HIRSEL="$HOST_KIT/hirsel"
root=$PWD
p=$root/runtime/hirsel-store-retain
work=$(mktemp -d)
identity=$("$HIRSEL" --version | awk '$1 == "compiler" {print $2}')
cp -R "$p/driver" "$work/"
cd "$work"
"$HIRSEL" build driver --frozen --dir . --grant "ReadOnlyDir=$root" \
    --grant Stdin --grant Stdout --grant Stderr --grant Args -o check-retain
"$RT_BUILD" --runtime-build --emit=obj --target=linux-x86_64 \
    <driver/launch.hirsel >launch.o
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_retain_driver launch.o -o launch
./launch ./check-retain stage project "$identity" "$identity" tools/hirsel-precompile
./launch ./check-retain request "$HIRSEL" project "$root/core"
./launch ./check-retain grants "$HOST_KIT" "$root" "$work" grants
./launch ./check-retain stage client "$identity" "$identity" tools/hirsel-precompile
./check-retain consumer client
```

Continue in the same scratch directory. Use relative workspace and output
paths, and absolute paths for the kit, checkout, receiver and consumer.
Each stage, build and test output directory must be new. The build defaults
to the host kit's `toolchain/tasks-shell`. For `linux-arm64` or `darwin-arm64`,
append the absolute path to the authenticated target shell after the output
directory. For Linux ARM64 append a
QEMU runner with openat2 support and its sysroot arguments after `live-run`.

```bash
./launch ./check-retain build "$HOST_KIT" "$root" project linux-x86_64 image
./launch ./check-retain linkage image
./launch ./check-retain build "$HOST_KIT" "$root" project linux-x86_64 second
./launch ./check-retain inspect image second
./launch ./check-retain build "$HOST_KIT" "$root" client linux-x86_64 consumer
./launch ./check-retain live "$work/image/hirsel-store-retain" \
    "$work/consumer/hirsel-store-retain" "$identity" "$identity" live-run
```

Direct checks descriptor 8 before entering the program. A missing descriptor
or a non-directory exits 103, as does an argument that is not valid UTF-8.
With a valid directory, malformed arguments exit 64 and admission refusals
exit 65. A Store that another writer holds exits 75, and one that cannot be read
or written exits 74, whether opening it or retaining fails. The consumer reopens the Store and
checks the committed rows, collection after the last release and recovery
after a lost acknowledgement.

To check both prepared-record budget refusals, use the matching installation
and a registered record digest in lowercase hex. The receiver opens records
through a separate read-only grant.

```bash
./launch ./check-retain stage installed "$identity" "$identity" tools/hirsel-precompile "$INSTALLATION"
./launch ./check-retain build "$HOST_KIT" "$root" installed linux-x86_64 prepared
./launch ./check-retain registered "$work/prepared/hirsel-store-retain" \
    "$work/consumer/hirsel-store-retain" "$identity" "$identity" "$RECORD" registered-run
```
