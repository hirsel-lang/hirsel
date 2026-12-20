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
        "$repo/tools/distribution/stage/hirsel.hdata" >stage/hirsel.hdata
    echo 'pkg_v1.Workspace(members: ["stage", "hirsel-source"])' >hirsel.hdata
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
test_sdk=false
if [[ ${1:-} == --test ]]; then
    test_sdk=true
    shift
fi
work=$(realpath -m "${1:?expected a fresh build directory}")
export SDK_ARCH=${SDK_ARCH:-x86_64}
case $SDK_ARCH in
    x86_64) triple=x86_64-unknown-linux-gnu; copy=objcopy ;;
    arm64) triple=aarch64-unknown-linux-gnu; copy=aarch64-linux-gnu-objcopy ;;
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
(
    cd "$work/source"
    stage=$bootstrap/project
    "$stage" "host-$SDK_ARCH"
    target=linux-$SDK_ARCH
    if [[ $SDK_ARCH == darwin-arm64 ]]; then target=$SDK_ARCH; fi
    "$RT_BUILD" --runtime-build --emit=obj --target="$target" <launcher.hirsel >launcher.o
    "${LLVM_NM:-llvm-nm-21}" -gj --defined-only launcher.o | sed -nE 's/^_?(hirsel_core_sdk_.*)$/\1/p' | sort >exports
    if [[ $SDK_ARCH == darwin-arm64 ]]; then
        cp launcher.o host.o
    else
        test -z "$(nm -u launcher.o)"
        "$copy" --keep-global-symbols=exports launcher.o host.o
    fi
    "${LLVM_AR:-llvm-ar-21}" rcsD pack-ops/host.a host.o
    "$stage" "bind-$triple"
    "$HIRSEL" lock . --offline
    "$HIRSEL" inspect pack-ops --foreign-header local/pack_ops@0/native >native.h
    "$stage" abi
    if [[ $SDK_ARCH == darwin-arm64 ]]; then
        llvm-objcopy-21 --add-section "__TEXT,__hirsel_abi=abi" host.o sdk.o
    else
        "$copy" --add-section .hirsel_abi=abi --set-section-flags .hirsel_abi=readonly host.o sdk.o
    fi
    "${LLVM_AR:-llvm-ar-21}" rcsD pack-ops/product.a sdk.o
    mv pack-ops/product.a pack-ops/host.a
    "$stage" "bind-$triple"
    "$HIRSEL" lock . --offline
)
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
if "$test_sdk"; then
    "$HIRSEL" test cli --all --grant Tasks --frozen --rerun --no-cache-write -j 2 --test-timeout 300 --json |
        tee laws.json
    "$bootstrap/project" sdk-laws
    cd "$repo"
    tools/sdk-dist/smoke.sh --install "$work/hirsel-sdk-dist"
    HIRSEL_RELEASE_TOOL="$work/hirsel-release" python3 -B tools/toolchain-dist/fixtures/verification.py --catalog
fi
