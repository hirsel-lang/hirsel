#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass rt-build}")
out=$(realpath "${2:?pass archive directory}")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
acvp=../../core/core/tests/vectors/mldsa65/acvp
vectors() {
    local dir=$acvp/ML-DSA-$1-FIPS204
    jq -ser --arg op "$1" '
        def sized:
            (length / 2) as $n |
            "0123456789abcdef" as $digits |
            ([4096,256,16,1] | map((($n / . | floor) % 16) as $i |
                $digits[$i:$i+1]) | join("")) + .;
        .[1].testGroups as $expected |
        .[0].testGroups[] | select(.signatureInterface == "external" or $op == "keyGen") |
        .tgId as $g | .tests[] as $t |
        ([$expected[] | select(.tgId == $g) | .tests[] | select(.tcId == $t.tcId)] |
            if length == 1 then .[0] else error("unpaired ACVP row") end) as $r |
        if $op == "keyGen" then $t.seed + $r.pk + $r.sk
        elif $op == "sigGen" then $t.sk + ($t.rnd // ("00" * 32)) +
            ($t.message | sized) + ($t.context | sized) + $r.signature
        else $t.pk + ($t.message | sized) + ($t.context | sized) +
            $t.signature + (if $r.testPassed then "01" else "00" end)
        end' "$dir/prompt.json" "$dir/expectedResults.json" | xxd -r -p
}
{
    vectors keyGen
    printf 'hirsel.pack.v2\0%032d' 0
    vectors sigGen
    vectors sigVer
} >"$work/vectors"
for arch in x86_64 arm64; do
    prefix=
    runner=()
    if [[ $arch == arm64 ]]; then
        prefix=aarch64-linux-gnu-
        runner=(qemu-aarch64-static -cpu max)
    fi
    "$tool" --runtime-build --emit=obj --target="linux-$arch" tests/mldsa.hirsel >"$work/test.o"
    "${prefix}objcopy" --redefine-sym hirsel_core_test_mldsa=main "$work/test.o"
    "${prefix}gcc" -static -pthread -Wl,-z,noexecstack "$work/test.o" \
        "$out/libhirsel_rt_linux_$arch.a" -o "$work/test"
    "${runner[@]}" "$work/test" <"$work/vectors"
    echo "$arch ML-DSA-65 ACVP 25 keyGen, 30 sigGen, 15 sigVer, pack message and refusals passed"
done
