#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C HIRSEL_TRACE_LINK_FULL=1
here=$(cd "$(dirname "$0")" && pwd -P)
tool=$(realpath "${1:?pass rt-build}")
compiler=$(realpath "${2:?pass a standalone Hirsel compiler}")
project=$(realpath "${3:?pass a staged workspace}")
libraries=$(realpath "${4:?pass the matching core and std root}")
target=${5:?pass a desktop target}
d=$(realpath -m "${6:?pass a fresh output directory}")
mkdir "$d"
echo "$target" >"$d/target"
case $target in
    linux-x86_64) triple=x86_64-unknown-linux-gnu;;
    linux-arm64) triple=aarch64-unknown-linux-gnu;;
    darwin-arm64) triple=aarch64-apple-darwin;;
    *) exit 2;;
esac
driver=static-gcc
editor=ld.lld
if [[ $target == darwin-* ]]; then
    driver=clang
    editor=ld64.lld
    cp "${7:?pass libSystem.tbd}" "$d/libSystem.tbd"
    # The bootstrap inserts these names after driver capture. Resolve both
    # to the same sole provider as the final link, with no framework exports.
    for name in CoreFoundation Security; do
        mkdir "$d/$name.framework"
        ln -s ../libSystem.tbd "$d/$name.framework/$name.tbd"
    done
fi
install "$here/driver.sh" "$d/$driver"
install "$here/link.sh" "$d/$editor"
"$here/runtime.sh" "$tool" "$target" >"$d/runtime.a"
ar rcsD "$d/launch.a"
dirs=(--dir .)
if [[ -f $project/prepared-root ]]; then dirs+=(--dir "$(cat "$project/prepared-root")"); fi
"$compiler" build "$project/retain" --libraries "$libraries" --source-std --target "$triple" \
    "${dirs[@]}" --grant Clock --grant Random --grant Tasks --grant Stdin --grant Stderr --grant Stdout \
    --debug-lines on --runtime "$d/launch.a" --cc "$d/$driver" -o "$d/hirsel-store-retain"
