#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
repo=$(cd "$(dirname "$0")/../.." && pwd)
export HIRSEL
HIRSEL=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
if [[ ${1:-} == --smoke ]]; then
    mkdir -p "$repo/target"
    bootstrap=$(mktemp -d "$repo/target/sdk-smoke.XXXXXXXX")
else
    bootstrap=$(mktemp -d)
fi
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
if [[ ${1:-} == --kit ]]; then
    umask 077
    [[ $# == 4 ]] || exit 64
    commit=$(git rev-parse HEAD)
    work=$bootstrap
    mkdir "$work/ci" "$work/distribution"
    cp -R tools/ci/{projection,tooling,check} "$work/ci"
    cp -R tools/distribution/kit "$work/distribution"
    install -m500 "$(command -v "${QEMU_AARCH64:-qemu-aarch64-static}")" "$work/qemu"
    for host in linux-x86_64 linux-arm64 darwin-arm64; do
        shift
        for program in hirsel-sdk-dist hirsel-release; do
            test -x "${1:?expected kit for $host}/$program"
            install -Dm500 "$1/$program" "$work/$host/$program"
        done
        tar -C "$work/$host" -czf "$work/$host.tar.gz" hirsel-sdk-dist hirsel-release
    done
    cd "$work"
    echo 'pkg_v1.Workspace(members: ["ci/projection","ci/tooling","ci/check","distribution/kit"])' >hirsel.hdata
    "$HIRSEL" lock . --offline
    "$HIRSEL" build distribution/kit --frozen --entry local/sdk_kit@1/main/profiles --dir . --grant Stderr -o profiles
    ./profiles "$PWD"
    grant='kit.hdata sdk,release,qemu'
    "$HIRSEL" build distribution/kit --frozen --dir . --grant Tasks --grant Stderr --grant Stdout --grant "Exec=$grant" -o check
    ./check "--hirsel-exec=$grant" "$PWD" "$commit"
    exit
fi
sdk=$repo/tools/sdk-dist
ready_check() {
    local mode=$1 input=$2 tool hash
    shift 2
    cp -R "$repo/tools/toolchain-dist/ready" ready
    install -m500 "$cli" sdk
    local pins=() grants=()
    for tool in "$PWD/sdk" "$@"; do
        hash=$(sha256sum <"$tool")
        pins+=("$tool" "${hash%% *}")
    done
    if [[ $mode == install ]]; then grants+=(--grant "ReadOnlyDir=$runtimes"); fi
    "$HIRSEL" build ready --frozen --entry "local/ready_cut@1/main/${mode}_profiles" --dir . \
        "${grants[@]}" --grant Stderr -o profiles
    ./profiles "$PWD" "$input" "${pins[@]}"
    grant=$(cat grant)
    "$HIRSEL" build ready --frozen --entry "local/ready_cut@1/main/${mode}_test" --dir . --grant Tasks \
        --grant Stderr --grant Stdout --grant "Exec=$grant" -o check
}
install_test() (
    umask 077
    kit=$(dirname "$cli")
    runtimes=.
    source=fixtures
    if [[ -n ${2:-} ]]; then runtimes=$(realpath "$2"); source=archives; fi
    scratch=
    if [[ -z ${1:-} ]]; then scratch=$(mktemp -d); fi
    cd "${1:-$scratch}"
    test -z "$(ls -A)"
    trap 'rm -f keys/record.der wrong/record.der; if [[ -n $scratch ]]; then rm -rf -- "$scratch"; fi' EXIT
    (cd "$sdk" && "$HIRSEL" config export host-inventory-v1.hdata --json) >inventory.json
    for i in 1 2 3; do
        clang-21 -Wall -Wextra -Werror "-DVERSION=\"1.0.$i\"" "$sdk/candidate.c" -o "candidate-$i"
    done
    install -m500 "$kit/hirsel-candidate" signer
    install -m500 "$kit/hirsel-install-mirror" mirror
    ready_check install "$source" "$kit/hirsel-release" "$PWD/signer" "$HIRSEL" /usr/bin/{chmod,ln,readlink,stat,env}
    ./check "--hirsel-exec=$grant" "$PWD"
)
if [[ ${1:-} == --install || ${1:-} == --smoke ]]; then
    cli=$(realpath "${2:?expected hirsel-sdk-dist}")
    if [[ $1 == --install ]]; then
        install_test "${@:3}"
        exit
    fi
    umask 077
    tsc=$(realpath "$(command -v "${TSC:-tsc}")")
    node "$sdk/release.test.mjs" "$(dirname "$cli")/hirsel-release"
    install_test
    cp -R "$sdk/http" "$sdk/bundles.test.mjs" "$bootstrap"
    install -m500 "$(command -v node)" "$bootstrap/node"
    if [[ -n ${3:-} ]]; then
        cp -RL "$3/apple" "$3/digest.wasm" "$3/runtime.a" "$bootstrap"
    else
        cp -R tools/tests/native_compute/fixtures/digest "$bootstrap"
        "$HIRSEL" build compiler/hirsel-runtime-build --frozen -o "${bootstrap#"$repo"/}/rt-build"
        "$bootstrap/rt-build" --runtime-build --target=darwin-arm64 --emit=archive runtime/hirsel-rt-host-darwin >"$bootstrap/runtime.a"
        cd "$bootstrap"
        entry=local/native_digest@1/digest/fold
        "$HIRSEL" build digest --product compute --emit staticlib --target aarch64-apple-darwin --entry "$entry" -o apple
        "$HIRSEL" build digest --product compute --target wasm32 --emit wasm --entry "$entry" -o digest.wasm
    fi
    cd "$bootstrap"
    chmod u+w apple/compute.json
    ready_check consumer "$tsc" "$PWD/node" /usr/bin/diff
    ./check "--hirsel-exec=$grant" bundles
    python3 - <<'PY'
import plistlib
from pathlib import Path
doc = plistlib.loads(Path('swift/DigestCore.xcframework/Info.plist').read_bytes())
assert doc['CFBundlePackageType'] == 'XFWK'
assert doc['AvailableLibraries'] == [dict(HeadersPath='Headers', LibraryIdentifier='macos-arm64',
    LibraryPath='libdigest.a', SupportedArchitectures=['arm64'], SupportedPlatform='macos')]
PY
    for name in place changed; do
        if [[ $name == changed ]]; then cp http/edge_next.hirsel http/edge.hirsel; fi
        "$HIRSEL" build http --set place.n_place=16777216 -o "$name"
        "./$name" --hirsel-n-place=16777216 --hirsel-describe >"$name.bin"
    done
    ./check "--hirsel-exec=$grant" bindings "$tsc" "${TYPE_ROOTS:-$(dirname "$tsc")/../../@types}"
    exit
fi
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
    cli=$work/hirsel-sdk-dist
    install_test
    HIRSEL_RELEASE_TOOL="$work/hirsel-release" python3 -B tools/toolchain-dist/fixtures/verification.py --catalog
fi
