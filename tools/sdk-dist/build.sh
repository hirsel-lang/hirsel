#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
repo=$(cd "$(dirname "$0")/../.." && pwd)
export HIRSEL
HIRSEL=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
bootstrap=$(mktemp -d)
trap 'rm -rf -- "$bootstrap"' EXIT
project() (
    local output=$1
    cp -R "$repo/tools/distribution/stage" "$repo/compiler/hirsel-source" "$bootstrap/"
    cd "$bootstrap"
    sed 's|Toolchain(package: "source"|Path(package: "hirsel.ai/source", path: "../hirsel-source"|' \
        "$repo/tools/distribution/stage/hirsel.hcfg" >stage/hirsel.hcfg
    echo 'pkg_v1.Workspace(members: ["stage", "hirsel-source"])' >hirsel.hcfg
    "$HIRSEL" lock . --offline
    "$HIRSEL" build stage --frozen --dir "$repo" --dir "$output" --grant Stderr -o project
    ./project "$2"
)
if [[ ${1:-} == --candidate ]]; then
    out=${2:?expected signer output path}
    [[ $out == /* ]] || out=$PWD/$out
    mkdir "$bootstrap/source"
    project "$bootstrap/source" candidate
    cd "$bootstrap/source"
    "$HIRSEL" lock . --offline
    "$HIRSEL" build candidate --frozen -o hirsel-candidate
    mv hirsel-candidate "$out"
    exit
fi
cd "$repo"
work=$(realpath -m "${1:?expected a fresh build directory}")
export SDK_ARCH=${SDK_ARCH:-x86_64}
case $SDK_ARCH in
    x86_64) triple=x86_64-unknown-linux-gnu ;;
    arm64) triple=aarch64-unknown-linux-gnu ;;
    darwin-arm64) triple=aarch64-apple-darwin ;;
    *) exit 64 ;;
esac
mkdir "$work"
mkdir "$work/source"
if [[ -z ${RT_BUILD:-} ]]; then
    project "$work/source" sdk
    (cd "$work/source/builder" && "$HIRSEL" lock . --offline && "$HIRSEL" build hirsel-runtime-build --frozen -o rt-build)
    mv "$work/source/builder/rt-build" "$work/source/"
    export RT_BUILD=$work/source/rt-build
else
    project "$work/source" sdk-prebuilt
fi
bash tools/sdk-dist/host.sh "$work/source"
(cd "$work/source" && "$HIRSEL" lock . --offline)
args=(--frozen --target "$triple" --no-debug-bundle)
if [[ $SDK_ARCH == x86_64 ]]; then
    (cd "$work/source" && "$HIRSEL" build candidate --frozen -o hirsel-candidate)
    mv "$work/source/hirsel-candidate" "$work/"
fi
cd "$work/source"
"$HIRSEL" build cli "${args[@]}" -o hirsel-sdk-dist
"$HIRSEL" build release "${args[@]}" -o hirsel-release
chmod a-w hirsel-release
mv hirsel-sdk-dist hirsel-release "$work/"
# The resumable client needs the host runtime's network grants.
if [[ $SDK_ARCH == x86_64 ]]; then
    "$HIRSEL" build install --frozen --no-debug-bundle -o hirsel-install-mirror
    mv hirsel-install-mirror "$work/"
fi
