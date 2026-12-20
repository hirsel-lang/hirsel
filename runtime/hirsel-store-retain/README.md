# Store publication receiver

The helper accepts one CAC-1 closure on stdin and a writable Store directory on
descriptor 8. Its thirteen operands are the compiler and checker identities,
root kind (3 recipe or 6 library), root digest, room in bytes, create bit and
the seven admission ceilings in protocol order. Identities and digests are
lowercase hex. On success stdout contains the Store publication hold encoded
by `std.codec` (three little-endian u64 words). The Store tool exports and
releases these holds.

Stage once for each installation. The compiler and checker identities come
from that installation. An optional fifth argument to `stage.sh` names the
trusted toolchain root containing `hirsel-core-toolchain.json` and
`core-packages/prepared`. With this argument, staging uses `$HIRSEL` (default
`hirsel`) to build the registration driver and bind the read-only records
by absolute path. Omitting the root gives the installation an empty
prepared inventory. Changing registrations or moving the records requires
restaging.

## Native checks

Start at the repository root. Set `HOST_KIT` to an absolute path to the
prepared Linux x86-64 host kit and `RT_BUILD` to the host's
`hirsel-runtime-build` executable. The checked driver uses a private Linux
x86-64 launcher to pass raw arguments, bind descriptor 8 and redirect output
to files or `/dev/full`. Run the pair only with trusted tools and inputs.
The linkage checks use `file`, LLVM 21, `readelf` and `strings`. The confinement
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
"$p/stage.sh" project "$identity" "$identity" "$root/tools/hirsel-precompile"
./launch ./check-retain request "$HIRSEL" project "$root/core"
./launch ./check-retain grants "$HOST_KIT" "$root" "$work" grants
"$p/stage.sh" client "$identity" "$identity" "$root/tools/hirsel-precompile"
./check-retain consumer client
```

Continue in the same scratch directory. Pass relative work directories to
the driver and absolute paths to the receiver and consumer. Each build and
test output directory must be new. For a cross build pass the authenticated
target shell as the fifth argument to `build.sh`. For Linux ARM64 append a
QEMU runner with openat2 support and its sysroot arguments after `live-run`.

```bash
"$p/build.sh" "$HOST_KIT" project linux-x86_64 image
./launch ./check-retain linkage image
"$p/build.sh" "$HOST_KIT" project linux-x86_64 second
./launch ./check-retain inspect image second
"$p/build.sh" "$HOST_KIT" client linux-x86_64 consumer
./launch ./check-retain live "$work/image/hirsel-store-retain" \
    "$work/consumer/hirsel-store-retain" "$identity" "$identity" live-run
```

Direct checks descriptor 8 before entering the program. A missing descriptor
or a non-directory exits 103. With a valid directory, malformed arguments
exit 64 and admission refusals exit 65. The consumer reopens the Store and
checks the committed rows, collection after the last release and recovery
after a lost acknowledgement.

To check both prepared-record budget refusals, use the matching installation
and a registered record digest in lowercase hex. The receiver opens records
through a separate read-only grant.

```bash
"$p/stage.sh" installed "$identity" "$identity" "$root/tools/hirsel-precompile" "$INSTALLATION"
"$p/build.sh" "$HOST_KIT" installed linux-x86_64 prepared
./launch ./check-retain registered "$work/prepared/hirsel-store-retain" \
    "$work/consumer/hirsel-store-retain" "$identity" "$identity" "$RECORD" registered-run
```
