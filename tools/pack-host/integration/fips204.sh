#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
tool=$(realpath "${1:?rt-build}")
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
base=core/core/tests/vectors/mldsa65/acvp
for op in keyGen sigGen sigVer; do
    dir=$base/ML-DSA-$op-FIPS204
    jq -r -s '
        def byte: "0123456789abcdef" as $h | (./16|floor) as $hi | (.%16) as $lo |
            $h[$hi:$hi+1] + $h[$lo:$lo+1];
        (.[1].testGroups | map(.tests[]) | INDEX(.tcId)) as $answers |
        .[0] as $set | $set.testGroups[] | select(.parameterSet=="ML-DSA-65") |
        .signatureInterface as $mode | .tests[] | $answers[.tcId|tostring] as $a |
        (if $mode=="external" then "00" + (.context|length/2|byte) + .context else "" end) as $prefix |
        (if $set.mode=="keyGen" then .seed + $a.pk + $a.sk
         elif $set.mode=="sigGen" then .sk + (.rnd // ("00"*32)) + $a.signature + $prefix + .message
         else .pk + .signature + (if $a.testPassed then "01" else "00" end) + $prefix + .message end) |
        (length/2) as $n | ($n%256|byte) + ($n/256|floor|byte) + .
    ' "$dir/prompt.json" "$dir/expectedResults.json"
done | xxd -r -p >"$temp/cases"
for target in linux-x86_64 linux-arm64; do
    cc=cc
    run=()
    if [[ $target == linux-arm64 ]]; then
        cc=aarch64-linux-gnu-gcc
        run=(qemu-aarch64-static)
    fi
    cat runtime/hirsel-rt-tls/pq/keccak.hirsel tools/pack-host/{native/mldsa,integration/fips204}.hirsel |
        "$tool" --runtime-build --target="$target" --emit=obj >"$temp/test.o"
    llvm-objcopy --redefine-sym hirsel_core_vectors=main "$temp/test.o"
    "$cc" -static "$temp/test.o" -o "$temp/test"
    "${run[@]}" "$temp/test" <"$temp/cases" || { echo "$target failed at vector $?" >&2; exit 1; }
    echo "$target FIPS 204 ML-DSA-65 ACVP: 25 keyGen, 60 sigGen, 30 sigVer"
done
