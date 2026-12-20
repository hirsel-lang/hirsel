#!/usr/bin/env bash
# Build the runtime and kit inputs from the checkout using a prepared native CLI.
set -euo pipefail
export LC_ALL=C
umask 077
stage=$(realpath "${1:?pass a prepared stage with hirsel and toolchain}")
inputs=$(realpath -m "${2:?pass a new source list directory}")
sdk=$(realpath "${3:?pass the pinned Zig libSystem.tbd}")
cd "$(dirname "$0")/../.."
mkdir "$inputs"
cp "$sdk" "$inputs/libSystem.tbd"
git ls-files -z -- core/core core/std ':!core/core/tests' ':!core/std/tests' >"$inputs/core.list"
git ls-files -z -- compiler/{hirsel-source,hirsel-unicode-text,hirsel-compiler,hirsel-guest-eval,hirsel-registry-check} |
    grep -zE '(\.hirsel|\.hcfg|/LICENSE|/NOTICES.md)$' >"$inputs/compiler.list"
mkdir "$stage/builder"
cp -R compiler/{hirsel-runtime-build,hirsel-macho-input,hirsel-source,hirsel-unicode-text} "$stage/builder/"
(
    cd "$stage/builder"
    echo 'pkg_v1.Workspace(members: ["hirsel-runtime-build", "hirsel-macho-input", "hirsel-source", "hirsel-unicode-text"])' >hirsel.hcfg
    "$stage/hirsel" lock .
    "$stage/hirsel" build hirsel-runtime-build --frozen -o rt-build
)
mv "$stage/builder/rt-build" "$stage/rt-build"
bash runtime/build.sh "$stage/rt-build" "$stage"
