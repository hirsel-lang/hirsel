#!/usr/bin/env bash
set -euo pipefail
test -x "$builder" && test -x "$qemu" || exit 1
echo "df346b13a48b9e5026906b8dbd3597505b670572d2c2c7a2817bc2cf302b4bae  $qemu" | sha256sum -c -
test -s "$kit/toolchain/tasks-shell"
for arch in x86_64 arm64; do
    target=$kits/linux-$arch
    test -x "$target/hirsel"
    test -s "$target/toolchain/launcher-shell"
    test -x "$target/libexec/hirsel/hirsel-precompile"
    helpers=("$target"/runtime/*/*/hirsel-exec-helper)
    test "${#helpers[@]}" = 1
    test -x "${helpers[0]}"
    cmp "$build/libhirsel_rt_linux_$arch.a" "$target/lib/libhirsel_core_rt.a"
    cmp "$build/libhirsel_pq_linux_$arch.a" "$target/lib/libhirsel_pq_linux_$arch.a"
    echo "linux-$arch kit matches build archives"
done
"$cli" --version
