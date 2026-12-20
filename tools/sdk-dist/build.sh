#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/../.."
work=$(realpath -m "${1:?expected a fresh build directory}")
export HIRSEL=${HIRSEL:-hirsel}
export SDK_ARCH=${SDK_ARCH:-x86_64}
target=linux-$SDK_ARCH
case $SDK_ARCH in
    x86_64) triple=x86_64-unknown-linux-gnu; compiler=gcc ;;
    arm64) triple=aarch64-unknown-linux-gnu; compiler=aarch64-linux-gnu-gcc ;;
    darwin-arm64) triple=aarch64-apple-darwin; target=$SDK_ARCH ;;
    *) exit 64 ;;
esac
mkdir "$work"
tools/sdk-dist/stage.sh "$work/source"
RT_BUILD=${RT_BUILD:-$work/source/rt-build}
(
    cd runtime
    source ./inputs.sh
    runtime_inputs "$target" sdk
    "$RT_BUILD" --runtime-build --emit=archive --target="$target" "${inputs[@]}" >"$work/runtime.a"
)
if [[ $target == darwin-arm64 ]]; then
    sdk=$(realpath "${SDK_LIBSYSTEM:?pass the macOS libSystem.tbd}")
    sed -zE 's/,[[:space:]]+arm64e\.x1-mac(os|catalyst)//g' "$sdk" >"$work/libSystem.tbd"
    frameworks=$(realpath "${SDK_FRAMEWORKS:?pass the macOS SDK Frameworks directory}")
    printf '#!/bin/bash\nexec clang-21 -target arm64-apple-macos26 -mmacosx-version-min=26.0 -nostdlib -F%q -Wl,-dead_strip_dylibs "$@" %q\n' \
        "$frameworks" "$work/libSystem.tbd" >"$work/cc"
else
    # The compiler driver asks for -lgcc_s, even for static Linux executables.
    ln -s "$("$compiler" -print-file-name=libgcc_eh.a)" "$work/libgcc_s.a"
    printf '#!/bin/bash\nexec %q "$@" -L%q -static -no-pie\n' "$(command -v "$compiler")" "$work" >"$work/cc"
fi
chmod +x "$work/cc"
args=(--frozen --target "$triple" --runtime "$work/runtime.a" --cc "$work/cc" --no-debug-bundle)
if [[ $SDK_ARCH == x86_64 ]]; then
    tools/sdk-dist/build-candidate.sh "$work/hirsel-candidate"
fi
cd "$work/source"
"$HIRSEL" build cli "${args[@]}" -o hirsel-sdk-dist
"$HIRSEL" build release "${args[@]}" -o hirsel-release
mv hirsel-sdk-dist hirsel-release "$work/"
# The resumable client needs the host runtime's network grants.
if [[ $SDK_ARCH == x86_64 ]]; then
    "$HIRSEL" build install --frozen --no-debug-bundle -o hirsel-install-mirror
    mv hirsel-install-mirror "$work/"
fi
