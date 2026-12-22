#!/usr/bin/env bash
# Decode Darwin code with GNU objdump, compare exports and run the reader laws.
set -euo pipefail
export LC_ALL=C
tool=$(realpath "$1")
checker=$(realpath "$2")
mkdir -p "$3"
out=$(realpath "$3")
runtime=$(realpath "${4:-$(dirname "$0")/../../..}")
cd "$(dirname "$0")/../../.."
fixture=compiler/hirsel-runtime-build/tests
host=runtime/hirsel-rt-host-darwin

inspect() {
    local src=$1 name=$2
    local obj="$out/$name.o" lib="$out/$name.a" size offset
    "$tool" --runtime-build --target=darwin-arm64 --emit=obj "$src" >"$obj"
    "$tool" --runtime-build --emit=archive --target=darwin-arm64 "$src" >"$lib"
    # __text is the first section of the segment that follows the header.
    size=$(od -An -tu8 -j144 -N8 "$obj" | tr -d ' ')
    offset=$(od -An -tu4 -j152 -N4 "$obj" | tr -d ' ')
    tail -c +$((offset + 1)) "$obj" | head -c "$size" >"$out/$name.text"
    aarch64-linux-gnu-objdump -D -b binary -m aarch64 "$out/$name.text" >"$out/$name.dis"
    test "$(grep -Ec '^ *[0-9a-f]+:' "$out/$name.dis")" = $((size / 4))
    if grep -Eq 'undefined|\.inst' "$out/$name.dis"; then exit 1; fi
    for input in "$name.o" "$name.a"; do
        (cd "$out" && "$tool" --runtime-inspect --target=darwin-arm64 "$input" | sed 1d >"$input.names")
    done
    cmp "$obj.names" "$lib.names"
    echo "$name arm64: $((size / 4)) instructions, $(grep -c '^define ' "$obj.names") exports"
}
inspect "$fixture/package" abi
inspect "$fixture/darwin.hirsel" ordered
(cd "$runtime" && inspect "$host" libhirsel_rt_darwin_arm64)
sed -n 's/^pub fn \(hirsel_core_host_[a-z0-9_]*\)(.*/define _\1/p' "$runtime/$host"/native/*.hirsel |
    sort | cmp - <(grep '^define ' "$out/libhirsel_rt_darwin_arm64.a.names" | sort)
for op in fmul fadd fcmp blr; do grep -wq "$op" "$out/abi.dis"; done
for op in ldar stlr casal ldaddal dmb svc blr; do grep -wm1 "$op" "$out/ordered.dis"; done
cd compiler
"$checker" test hirsel-macho-input --all --filter /input/ --fixture "host=$out" --rerun -j 2 --test-timeout 300
