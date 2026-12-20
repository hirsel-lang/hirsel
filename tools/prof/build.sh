#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
out=${2:-target}
mkdir -p "$out"
if [[ $# -gt 0 ]]; then
    RT_BUILD=$out/rt-build
    "$1" build compiler/hirsel-runtime-build --frozen -o "$RT_BUILD"
fi
: "${RT_BUILD:?set RT_BUILD to the native hirsel-runtime-build executable}"
"$RT_BUILD" --runtime-build --emit=obj tools/prof/native tools/prof/embedded.hirsel >"$out/prof.o"
cc -no-pie -Wl,--defsym,main=hirsel_core_prof_main,-z,noexecstack "$out/prof.o" -o "$out/prof-shell"
if [[ $# -gt 0 ]]; then exit 0; fi
"$RT_BUILD" --runtime-build --emit=obj --entry=hirsel_core_prof_laws tools/prof/tests/ring.hirsel >target/prof-law.o
cc -no-pie -nostartfiles -Wl,-e,hirsel_core_prof_laws,-z,noexecstack target/prof-law.o "$out/prof.o" -o target/prof-law
target/prof-law
