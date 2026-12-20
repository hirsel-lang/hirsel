#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$PWD
hirsel=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
if [[ ${1:-} == --kit ]]; then
    umask 077
    commit=$(git rev-parse HEAD)
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    mkdir "$work/ci" "$work/distribution"
    cp -R tools/ci/{projection,tooling,kit_inspect} "$work/ci"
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
    echo 'pkg_v1.Workspace(members: ["ci/projection","ci/tooling","ci/kit_inspect","distribution/kit"])' >hirsel.hdata
    "$hirsel" lock . --offline
    "$hirsel" build distribution/kit --frozen --entry local/sdk_kit@1/main/profiles --dir . --grant Stderr -o profiles
    ./profiles "$PWD"
    grant='kit.hdata sdk,release,qemu'
    "$hirsel" build distribution/kit --frozen --dir . --grant Tasks --grant Stderr --grant Stdout --grant "Exec=$grant" -o check
    ./check "--hirsel-exec=$grant" "$PWD" "$commit"
    exit
fi
install_test() (
    umask 077
    kit=$(dirname "$cli")
    sdk=$repo/tools/sdk-dist
    runtimes=.
    source=fixtures
    if [[ -n ${2:-} ]]; then runtimes=$(realpath "$2"); source=archives; fi
    scratch=
    if [[ -z ${1:-} ]]; then scratch=$(mktemp -d); fi
    cd "${1:-$scratch}"
    test -z "$(ls -A)"
    trap 'rm -f keys/record.der wrong/record.der; if [[ -n $scratch ]]; then rm -rf -- "$scratch"; fi' EXIT
    (cd "$sdk" && "$hirsel" config export host-inventory-v1.hdata --json) >inventory.json
    cp -R "$sdk/../toolchain-dist/ready" ready
    for i in 1 2 3; do
        clang-21 -Wall -Wextra -Werror "-DVERSION=\"1.0.$i\"" "$sdk/candidate.c" -o "candidate-$i"
    done
    install -m500 "$cli" sdk
    install -m500 "$kit/hirsel-candidate" signer
    install -m500 "$kit/hirsel-install-mirror" mirror
    pins=()
    for tool in "$PWD/sdk" "$kit/hirsel-release" "$PWD/signer" "$hirsel" /usr/bin/{chmod,ln,readlink,stat,env}; do
        hash=$(sha256sum <"$tool")
        pins+=("$tool" "${hash%% *}")
    done
    "$hirsel" build ready --frozen --entry local/ready_cut@1/main/install_profiles --dir . \
        --grant "ReadOnlyDir=$runtimes" --grant Stderr -o profiles
    ./profiles "$PWD" "$source" "${pins[@]}"
    grant=$(cat grant)
    "$hirsel" build ready --frozen --entry local/ready_cut@1/main/install_test --dir . --grant Tasks \
        --grant Stderr --grant Stdout --grant "Exec=$grant" -o check
    ./check "--hirsel-exec=$grant" "$PWD"
)
if [[ ${1:-} == --install ]]; then
    shift
    cli=$(realpath "${1:?expected hirsel-sdk-dist}")
    shift
    install_test "$@"
    exit
fi
cli=$(realpath "${1:?expected hirsel-sdk-dist}")
tsc=$(realpath "$(command -v "${TSC:-tsc}")")
mkdir -p target
work=$(mktemp -d target/sdk-smoke.XXXXXXXX)
trap 'rm -rf -- "$repo/$work"' EXIT
node tools/sdk-dist/release.test.mjs "$(dirname "$cli")/hirsel-release"
install_test
cp -R tools/sdk-dist/http "$work"
cp -R tools/tests/native_compute/fixtures/digest "$work"
"$hirsel" build compiler/hirsel-runtime-build --frozen -o "$work/rt-build"
"$work/rt-build" --runtime-build --target=darwin-arm64 --emit=archive runtime/hirsel-rt-host-darwin >"$work/runtime.a"
cd "$work"
"$cli" dist assemble darwin-arm64 runtime.a runtime-kit
entry=local/native_digest@1/digest/fold
LLVM_SYS_231_PREFIX=${LLVM_SYS_231_PREFIX:-$(dirname "$hirsel")} \
    "$hirsel" build digest --product compute --emit staticlib --target aarch64-apple-darwin \
    --cc "$(command -v clang-21)" --entry "$entry" -o apple
"$cli" dist assemble apple apple digest swift
python3 - <<'PY'
import plistlib
from pathlib import Path
doc = plistlib.loads(Path('swift/DigestCore.xcframework/Info.plist').read_bytes())
assert doc['CFBundlePackageType'] == 'XFWK'
assert doc['AvailableLibraries'] == [dict(HeadersPath='Headers', LibraryIdentifier='macos-arm64',
    LibraryPath='libdigest.a', SupportedArchitectures=['arm64'], SupportedPlatform='macos')]
PY
printf ' ' >>apple/compute.json
if "$cli" dist assemble apple apple digest invalid 2>error; then exit 1; fi
grep -q 'descriptor differs from Compute object' error
test ! -e invalid
"$hirsel" build digest --product compute --target wasm32 --emit wasm --entry "$entry" -o digest.wasm
"$cli" dist assemble wasm digest.wasm digest wasm
node "$repo/tools/sdk-dist/bundles.test.mjs"
"$hirsel" build http --set place.n_place=16777216 -o place
./place --hirsel-n-place=16777216 --hirsel-describe > describe.bin
"$cli" sdk generate ts describe.bin 16777216 ts/api
"$cli" sdk generate js describe.bin 16777216 js/api
diff -r ts js
cp http/consumer.mjs js/
cp http/consumer.mts ts/
node js/consumer.mjs
"$tsc" --strict --noEmit --target es2022 --module nodenext --typeRoots "${TYPE_ROOTS:-$(dirname "$tsc")/../../@types}" ts/consumer.mts
"$cli" sdk generate rust describe.bin 16777216 rust/remote_place
test -s rust/remote_place/src/lib.rs
test -s rust/hirsel-client-*/src/tap.rs
# Change corpus.edge's handler signature and regenerate into a fresh destination.
# Generating it again reuses the tree; the older destination is refused unchanged.
cp http/edge_next.hirsel http/edge.hirsel
"$hirsel" build http --set place.n_place=16777216 -o place
./place --hirsel-n-place=16777216 --hirsel-describe > next.bin
"$cli" sdk generate js next.bin 16777216 next/api
"$cli" sdk generate js next.bin 16777216 next/api
if "$cli" sdk generate js next.bin 16777216 js/api; then exit 1; fi
diff -r ts/api js/api
cp http/signature.mjs next/
node next/signature.mjs
echo 'PASS TS, JS and offline Rust outputs'
