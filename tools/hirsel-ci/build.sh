#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
case ${1:?expected target or all} in
    all) targets=(linux-x86_64 linux-arm64 darwin-arm64);;
    linux-x86_64|linux-arm64|darwin-arm64) targets=("$1");;
    *) exit 2;;
esac
if [[ $# -gt 1 ]]; then
    HIRSEL=$2/hirsel
    RT_BUILD=${3:?pass the matching rt-build}
    LIBSYSTEM_TBD=${4:-}
fi
HIRSEL=$(realpath "${HIRSEL:?pass the staged Hirsel CLI}")
RT_BUILD=$(realpath "${RT_BUILD:?pass the matching rt-build}")
export HIRSEL RT_BUILD
export HIRSEL_CACHE_DIR=${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}
if [[ " ${targets[*]} " == *' darwin-arm64 '* ]]; then
    LIBSYSTEM_TBD=$(realpath "${LIBSYSTEM_TBD:?pass libSystem.tbd}")
    export LIBSYSTEM_TBD
fi
cd "$(dirname "$0")/../.."
work=target/hirsel-ci
native=tools/hirsel-ci/native
mkdir -p "$work"
stage=$(mktemp -d "$work/build.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
install -m500 "$RT_BUILD" "$stage/rt-build"
RT_BUILD=$PWD/$work/rt-build
mv -f "$stage/rt-build" "$RT_BUILD"
tools/hirsel-ci/workspace.sh "$stage/work"
cp "$native/process.hirsel" "$stage/work/ci/"
sed -i 's/Program(module: Some("main"))/Program(module: Some("main"), grants: Some([Stdin, Stdout, Stderr, Dir(".")]))/' "$stage/work/ci/hirsel.hcfg"
mkdir "$stage/compiler"
cp -R compiler/{hirsel-source,hirsel-unicode-text,hirsel-guest-eval,hirsel-registry-check,hirsel-compiler} "$stage/compiler/"
cp "$native/emit.hirsel" "$stage/compiler/hirsel-compiler/main.hirsel"
cat "$native/image.hirsel" >>"$stage/compiler/hirsel-compiler/native_object.hirsel"
cat "$native/member.hirsel" >>"$stage/compiler/hirsel-compiler/check_package.hirsel"
(
    cd "$stage/compiler"
    echo 'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-registry-check", "hirsel-compiler"])' >hirsel.hcfg
    "$HIRSEL" lock . --offline
    "$HIRSEL" build hirsel-compiler --frozen -o emit
)
bash "$native/targets.sh" "$stage" "${targets[@]}"
