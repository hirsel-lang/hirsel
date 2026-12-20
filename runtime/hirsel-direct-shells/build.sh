#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
out=$(realpath -m "${1:?output directory}")
cli=$(realpath "${2:-$HOME/.cache/hirsel/self-host/hirsel}")
cd "$(dirname "$(realpath "$0")")/../.."
d=$(mktemp -d direct-build-XXXXXXXX.tmp)
trap 'rm -rf -- "$d"' EXIT
"$cli" build compiler/hirsel-runtime-build --frozen -o "$d/rt-build"
"$d/rt-build" --runtime-build --emit=obj runtime/hirsel-native-tests/launcher.hirsel > "$d/launcher.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$d/launcher.o" -o "$d/launch"
"$cli" build runtime/hirsel-native-tests --frozen -o "$d/driver"
"$d/launch" "$d/driver" "$d" direct-build "$out" "$cli" "${LLD_DIR:-/usr/lib/llvm-21/bin}" "${@:3}"
