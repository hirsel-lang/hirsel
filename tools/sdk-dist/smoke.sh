#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$PWD
cli=$(realpath "${1:?expected hirsel-sdk-dist}")
hirsel=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
tsc=$(realpath "$(command -v "${TSC:-tsc}")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
node tools/sdk-dist/release.test.mjs "$(dirname "$cli")/hirsel-release"
tools/sdk-dist/test.sh --install "$cli"
cp -R tools/sdk-dist/http "$work"
cp -R tools/tests/native_compute/fixtures/digest "$work"
git archive c72bf05a4d3160883f84764a3f956083db8460ed \
    compiler/hirsel-runtime-build compiler/hirsel-macho-input compiler/hirsel-source \
    runtime/hirsel-rt-host-darwin | tar -x -C "$work"
cd "$work"
echo 'pkg_v1.Workspace(members: ["hirsel-runtime-build", "hirsel-macho-input", "hirsel-source"])' > compiler/hirsel.hdata
"$hirsel" build compiler/hirsel-runtime-build -o rt-build
./rt-build --runtime-build --target=darwin-arm64 --emit=archive runtime/hirsel-rt-host-darwin >runtime.a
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
