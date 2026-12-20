#!/usr/bin/env bash
# Build the same pure reader for both bootstrap binaries and the fault worker.
set -euo pipefail
target=${1:?expected target triple}
out=${2:?expected archive path}
case $out in /*) ;; *) out=$PWD/$out ;; esac
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/reader"
cp -RL core/net_client compiler/hirsel-unicode-text "$work/"
cp tools/sdk-dist/reader.hcfg "$work/reader/hirsel.hcfg"
cp tools/distribution/{host,regular}.hirsel tools/sdk-dist/{reader,launcher}.hirsel \
    compiler/hirsel-cli-args/{ed25519_core,types,flags,tool_flags,commands,operate_commands,profile_commands,package_commands,parse,render}.hirsel \
    compiler/hirsel-guest-eval/{docs_library,environment_plan}.hirsel \
    tools/self-hosting/hirsel_install_{catalog,statements,provenance}.hirsel "$work/reader/"
cp tools/sdk-dist/reader.c "$work/"
cd "$work"
echo 'pkg_v1.Workspace(members: ["reader", "net_client", "hirsel-unicode-text"])' >hirsel.hcfg
export LLVM_SYS_231_PREFIX=${LLVM_SYS_231_PREFIX:-$(dirname "$(realpath "$(command -v "${HIRSEL:-hirsel}")")")}
cc=${CC:-clang}
"${HIRSEL:-hirsel}" lock . --offline
"${HIRSEL:-hirsel}" build reader --frozen --product compute --emit staticlib \
    --target "$target" --cc "$(command -v "$cc")" -o generated
"$cc" -target "$target" -ffreestanding -fPIC -O2 -Igenerated -c reader.c -o reader.o
"$LLVM_SYS_231_PREFIX/bin/llvm-ar" rcs generated/libhirsel_compute.a reader.o
mv generated/libhirsel_compute.a "$out"
