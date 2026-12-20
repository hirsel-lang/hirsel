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

Use a standalone bootstrap compiler, its matching core declarations and std,
the runtime compiler and the Hirsel precompiler sources. The build driver uses
LLVM 21, Linux native and AArch64 GNU drivers and the Darwin SDK stubs. The
bootstrap driver needs framework stubs for argument resolution. The final
Darwin link takes only libSystem. Keep each output directory fresh.

```bash
set -euo pipefail
p=$PWD/runtime/hirsel-store-retain
work=$(mktemp -d)
"$p/stage.sh" "$work/project" "$COMPILER_ID" "$CHECKER_ID" "$PRECOMPILER"
for target in linux-x86_64 linux-arm64 darwin-arm64; do
    for run in 1 2; do
        "$p/build.sh" "$RT_BUILD" "$HIRSEL" "$work/project" "$LIBRARIES" \
            "$target" "$work/$target.$run" "$LIBSYSTEM_TBD" "$FRAMEWORK_STUBS"
    done
    "$p/tests/inspect.sh" "$work/$target.1" "$work/$target.2"
done
"$p/stage.sh" "$work/client" "$COMPILER_ID" "$CHECKER_ID" "$PRECOMPILER"
"$p/tests/consumer.sh" "$work/client"
for target in linux-x86_64 linux-arm64; do
    "$p/build.sh" "$RT_BUILD" "$HIRSEL" "$work/client" "$LIBRARIES" "$target" "$work/$target.client"
    runner=()
    if [[ $target == linux-arm64 ]]; then runner=("$QEMU_AARCH64_STATIC" -cpu max); fi
    "$p/tests/live.sh" "$work/$target.1/hirsel-store-retain" \
        "$work/$target.client/hirsel-store-retain" "$COMPILER_ID" "$CHECKER_ID" \
        "$work/$target.live" "${runner[@]}"
done
```

The consumer uses the Store API to check committed rows after reopening,
including the absence of the publication table after the last release.
Use static QEMU with openat2 support. Run the checked request laws with
`"$p/tests/request.sh" "$TEST_DRIVER" "$work/project" "$LIBRARIES"`.
