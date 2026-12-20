#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
lib=$(realpath "${1:?pass the runtime/build.sh output directory}")
out=${2:?pass an output directory}
source "$(dirname "$0")/../inputs.sh"
desktop_targets "$3"
tests=$(realpath "$(dirname "$0")/../hirsel-native-tests")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cli=$(realpath -e "${HIRSEL:-$lib/hirsel}")
"${RT_BUILD:-$lib/rt-build}" --runtime-build --emit=obj <"$tests/launcher.hirsel" >"$work/launch.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$work/launch.o" -o "$work/launch"
cp -R "$tests" "$work/driver"
(cd "$work/driver" && "$cli" lock . --offline && "$cli" build . --frozen -o check)
for target in "${targets[@]}"; do
    archive=$lib/libhirsel_rt_${target//-/_}.a
    mkdir -p "$out/$target"
    image=$out/$target/hirsel-exec-helper
    if [[ $target == darwin-* ]]; then
        ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains \
            -e _hirsel_core_exec_main -o "$image" "$archive" "$sdk"
    else
        cc=gcc
        if [[ $target == linux-arm64 ]]; then cc=aarch64-linux-gnu-gcc; fi
        "$cc" -static -no-pie -Wl,-z,noexecstack,-u,hirsel_core_exec_main,--defsym,main=hirsel_core_exec_main \
            -o "$image" "$archive"
    fi
    chmod 555 "$image"
    path=$(realpath "$image")
    (cd "$work" && ./launch ./driver/check driver exec-inspect "$cli" "$target" "$path")
done
