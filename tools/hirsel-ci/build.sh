#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/../.."
target=${1:?expected target}
case "$target" in
    linux-x86_64) triple=x86_64-unknown-linux-gnu;;
    linux-arm64) triple=aarch64-unknown-linux-gnu;;
    darwin-arm64) triple=aarch64-apple-darwin;;
    *) exit 2;;
esac
export HIRSEL_CACHE_DIR=${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}
work=target/hirsel-ci
out=$work/$target
d=$PWD/$out
native=tools/hirsel-ci/native
mkdir -p "$d"
stage=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
tools/hirsel-ci/workspace.sh "$stage/work"
echo "$target" >"$d/target"
driver=static-gcc
editor=ld.lld
if [[ $target == darwin-* ]]; then
    driver=clang
    editor=ld64.lld
    cp "${LIBSYSTEM_TBD:?pass libSystem.tbd}" "$d/libSystem.tbd"
    for f in Security CoreFoundation; do
        mkdir -p "$d/$f.framework"
        cp "${FRAMEWORK_STUBS:?pass Darwin framework stubs}/$f.tbd" "$d/$f.framework/"
    done
fi
install runtime/hirsel-store-retain/driver.sh "$d/$driver"
install "$native/link.sh" "$d/$editor"
bash "$native/policy.sh" "$d" >"$d/profiles.hirsel"
cd runtime
# shellcheck source=runtime/inputs.sh
source inputs.sh
inputs=()
runtime_inputs "$target" ordinary
cd ..
"$RT_BUILD" --runtime-build --target="$target" --emit=archive "${inputs[@]/#/runtime/}" \
    runtime/hirsel-store-retain/native "runtime/hirsel-store-retain/${target%-*}.hirsel" \
    "$native"/{entry,exec}.hirsel "$native/${target%-*}.hirsel" "$out/profiles.hirsel" >"$d/runtime.a"
ar rcsD "$d/launch.a"
"${BOOTSTRAP:?pass the bootstrap compiler}" build "$stage/work/ci" --frozen --libraries "${LIBRARIES:?pass core and std root}" \
    --source-std --target "$triple" --grant Stdout --grant Stderr --grant Tasks --dir . \
    --grant "Exec=$d/exec.hcfg git,hirsel,rt-build" --debug-lines on --runtime "$d/launch.a" \
    --cc "$d/$driver" -o "$d/native-ci"
