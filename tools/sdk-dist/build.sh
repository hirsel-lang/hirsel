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
    cp -R "$repo/tools/distribution/stage" "$bootstrap/"
    cd "$bootstrap"
    "$HIRSEL" build stage --frozen --dir "$repo" --dir "$1" --grant Stdout --grant Stderr -o project
    ./project "$2"
)
if [[ ${1:-} == --candidate ]]; then
    out=${2:?expected signer output path}
    [[ $out == /* ]] || out=$PWD/$out
    mkdir "$bootstrap/source"
    project "$bootstrap/source" candidate
    cd "$bootstrap/source"
    "$HIRSEL" lock . --offline --package-store "$repo/core/vendor"
    "$HIRSEL" build candidate --frozen --package-store "$repo/core/vendor" -o hirsel-candidate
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
        python3 -B tools/toolchain-dist/pack-release kit "$host" "$commit" "$work/$host" "$work/$host.tar.gz"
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
ready_check() (
    local mode=$1 root=$PWD
    shift
    cp -R "$repo/tools/toolchain-dist/ready" ready
    install -m500 "$cli" sdk
    local grants=()
    if [[ $mode == install ]]; then grants=(--grant "ReadOnlyDir=$runtimes"); fi
    cd ready
    "$HIRSEL" build . --frozen --entry "local/ready_cut@1/main/${mode}_profiles" --dir "$root" \
        "${grants[@]}" --grant Stderr -o profiles
    ./profiles "$root" "$@"
    mv "$root/installer.hdata" "$root/grant" .
    grant=$(<grant)
    "$HIRSEL" build . --frozen --entry "local/ready_cut@1/main/${mode}_test" --dir "$root" --grant Tasks \
        --grant Stderr --grant Stdout --grant "Exec=$grant" -o check
)
run_ready() (
    cd ready
    ./check "--hirsel-exec=$(<grant)" "$@"
)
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
        "${CC:-cc}" -Wall -Wextra -Werror "-DVERSION=\"1.0.$i\"" "$sdk/candidate.c" -o "candidate-$i"
    done
    install -m500 "$kit/hirsel-candidate" signer
    install -m500 "$kit/hirsel-install-mirror" mirror
    # Ubuntu 26.04 links the plain names to one binary that cannot start from a descriptor.
    tools=/usr/bin/; [[ ! -x /usr/bin/gnuenv ]] || tools=/usr/bin/gnu
    ready_check install "$source" "$kit" "$HIRSEL" "$tools"
    run_ready "$PWD"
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
    cp -R "$sdk/http" "$sdk/bundles.test.mjs" "$sdk/DigestCore.plist" "$bootstrap"
    install -m500 "$(command -v node)" "$bootstrap/node"
    bundles=(bundles)
    if [[ -n ${3:-} ]]; then
        bundles+=(apple)
        cp -RL "$3/apple" "$3/digest.wasm" "$3/runtime.a" "$bootstrap"
        chmod u+w "$bootstrap/apple/compute.json"
    else
        cp -R tools/tests/native_compute/fixtures/digest "$bootstrap"
        "$HIRSEL" build compiler/hirsel-runtime-build --frozen --package-store core/vendor -o "${bootstrap#"$repo"/}/rt-build"
        "$bootstrap/rt-build" --runtime-build --target=darwin-arm64 --emit=archive runtime/hirsel-rt-host-darwin >"$bootstrap/runtime.a"
        cd "$bootstrap"
        entry=local/native_digest@1/digest/fold
        "$HIRSEL" build digest --product compute --target wasm32 --emit wasm --entry "$entry" -o digest.wasm
    fi
    cd "$bootstrap"
    ready_check consumer "$tsc"
    run_ready "${bundles[@]}"
    for name in place changed; do
        if [[ $name == changed ]]; then cp http/edge_next.hirsel http/edge.hirsel; fi
        "$HIRSEL" build http --set place.n_place=16777216 -o "$name"
        "./$name" --hirsel-n-place=16777216 --hirsel-describe >"$name.bin"
    done
    run_ready bindings "$tsc" "${TYPE_ROOTS:-$(dirname "$tsc")/../../@types}"
    if [[ -z ${3:-} ]]; then echo "not run: Apple Compute library (this compiler can't build it)"; fi
    exit
fi
work=$(realpath -m "${1:?expected a fresh build directory}")
arch=${SDK_ARCH:-x86_64}
[[ $arch == x86_64 || $arch == arm64 || $arch == darwin-arm64 ]] || exit 64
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
stage=$bootstrap/project
host=$("$stage" "host-$arch")
read -r triple target tools <<<"$host"
(
    cd "$work/source"
    "$RT_BUILD" --runtime-build --emit=obj --target="$target" <launcher.hirsel >launcher.o
    if [[ $arch == darwin-arm64 ]]; then
        "$RT_BUILD" --runtime-inspect --target="$target" launcher.o | sed -n 's/^define //p' >symbols
        "$stage" exports
        "$RT_BUILD" --runtime-archive --target="$target" launcher.o >pack-ops/host.a
    else
        "${tools}nm" -gj --defined-only launcher.o >symbols
        "$stage" exports
        test -z "$("${tools}nm" -u launcher.o)"
        "${tools}objcopy" --keep-global-symbols=exports launcher.o host.o
        "${tools}ar" rcsD pack-ops/host.a host.o
    fi
    "$stage" "bind-$arch"
    "$HIRSEL" lock . --offline --package-store "$repo/core/vendor"
    "$HIRSEL" inspect pack-ops --package-store "$repo/core/vendor" --foreign-header local/pack_ops@0/native >native.h
    "$stage" abi
    if [[ $arch == darwin-arm64 ]]; then
        "$RT_BUILD" --runtime-archive --target="$target" --abi=abi launcher.o >pack-ops/product.a
    else
        "${tools}objcopy" --add-section .hirsel_abi=abi --set-section-flags .hirsel_abi=readonly host.o sdk.o
        "${tools}ar" rcsD pack-ops/product.a sdk.o
    fi
    mv pack-ops/product.a pack-ops/host.a
    "$stage" "bind-$arch"
    "$HIRSEL" lock . --offline --package-store "$repo/core/vendor"
)
# Runs a build again with the digest its refusal names, when the program's grants need approval.
approved() {
    local said
    said=$("$@" 2>&1) && return
    printf '%s\n' "$said" >&2
    [[ $said =~ --approve\ (sha256:[0-9a-f]{64}) ]] && "$@" --approve "${BASH_REMATCH[1]}"
}
args=(--frozen --package-store "$repo/core/vendor" --target "$triple" --no-debug-bundle)
if [[ $arch == x86_64 ]]; then
    (cd "$work/source" && "$HIRSEL" build candidate --frozen --package-store "$repo/core/vendor" -o hirsel-candidate)
    mv "$work/source/hirsel-candidate" "$work/"
fi
cd "$work/source"
approved "$HIRSEL" build cli "${args[@]}" -o hirsel-sdk-dist
approved "$HIRSEL" build release "${args[@]}" -o hirsel-release
chmod a-w hirsel-release
mv hirsel-sdk-dist hirsel-release "$work/"
# The resumable client needs the host runtime's network grants.
if [[ $arch == x86_64 ]]; then
    approved "$HIRSEL" build install --frozen --package-store "$repo/core/vendor" --no-debug-bundle -o hirsel-install-mirror
    mv hirsel-install-mirror "$work/"
fi
