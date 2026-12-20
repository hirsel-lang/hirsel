#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
out=$(realpath -m "${1:?output directory}")
cli=$(realpath "${2:-$HOME/.cache/hirsel/self-host/hirsel}")
mkdir -p "$out/compiler"
cp -R "$here"/../../compiler/hirsel-{runtime-build,source,macho-input} "$out/compiler/"
cd "$out/compiler"
printf '%s\n' 'pkg_v1.Workspace(members: ["hirsel-runtime-build", "hirsel-source", "hirsel-macho-input"])' > hirsel.hcfg
"$cli" lock hirsel-runtime-build --offline
"$cli" build hirsel-runtime-build --frozen -o rt-build
mv rt-build "$out/rt-build"
"$here/components.sh" "$out" "$out/rt-build" "${LLD_DIR:-/usr/lib/llvm-21/bin}/ld.lld" "${3:-x86_64}"
"$here/link.sh" "$out" "${3:-x86_64}"
