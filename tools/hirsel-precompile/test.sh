#!/usr/bin/env bash
set -euo pipefail
image=$(realpath "$1")
driver=$(realpath "$2")
shift 2
runner=()
if [[ ${1:-} == --qemu ]]; then
    emulator=$(realpath "${2:?pass a static ARM64 QEMU with -tb-size}")
    # Keep the emulator itself within the inherited RLIMIT_DATA tests.
    runner=("$emulator" -tb-size 1 -s 524288)
    shift 2
fi
fixtures=()
for fixture in "$@"; do fixtures+=("$(realpath "$fixture")"); done
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
printf '\0' > "$work/yes"
printf '\1failed to parse WebAssembly module' > "$work/bad"
run() {
    local expected=$1 status=0
    HIRSEL_MEMORY_LIMIT=${2-64M} "${runner[@]}" "$image" < "$work/request" > "$work/reply" || status=$?
    if (( status != expected )); then
        echo "plan $plan expected exit $expected, got $status" >&2
        exit 1
    fi
    if (( status != 0 )); then test ! -s "$work/reply"; fi
}
# One valid expression with 50,000 adds. Exercise the same body at both bounds.
printf '0061736d010000000105016000017f030201000af8930901f49309004101' | xxd -r -p > "$work/large"
awk 'BEGIN { for (i=0;i<50000;i++) printf "41026a"; print "0b" }' | xxd -r -p >> "$work/large"
for plan in 0 1 2; do
    printf '%b' "\\$plan\0\0\0\4\0\0\0\0" > "$work/header"
    for fixture in ../../core/programs/wasm_laws/box.wasm ../../core/front/cases/ffi/{contained,owned}/ffi_laws/empty.wasm "${fixtures[@]}"; do
        cat "$work/header" "$fixture" > "$work/request"
        run 0
        cmp "$work/yes" "$work/reply"
        run 0
        cmp "$work/yes" "$work/reply"
        head -c -1 "$work/request" > "$work/truncated"
        mv "$work/truncated" "$work/request"
        run 0
        test "$(od -An -tu1 -N1 "$work/reply" | tr -d ' ')" = 1
        test "$(wc -c < "$work/reply")" -gt 1
        printf '\377' | dd of="$work/request" bs=1 seek=12 conv=notrunc status=none
        run 0
        cmp "$work/bad" "$work/reply"
    done
    cat "$work/header" "$work/large" > "$work/request"
    run 71 8M
    run 0
    cmp "$work/yes" "$work/reply"
    cat "$work/header" > "$work/request"
    printf bad >> "$work/request"
    run 0
    cmp "$work/bad" "$work/reply"
    for body in '1a' '420041006a1a' 'fe0300' '4100' 'ff'; do
        size=$((${#body}/2 + 2))
        cat "$work/header" > "$work/request"
        printf '0061736d01000000010401600000030201000a%02x01%02x00%s0b' "$((size+2))" "$size" "$body" |
            xxd -r -p >> "$work/request"
        case $body in
            1a) reason='operand stack underflow' ;;
            420041006a1a) reason='operand type mismatch' ;;
            4100) reason='extra block operands' ;;
            *) reason='unsupported operator' ;;
        esac
        run 0
        printf '\1%s' "$reason" | cmp - "$work/reply"
    done
    cat "$work/header" > "$work/request"
    printf '0061736d01000000010401600000030201000a0501b198d303' | xxd -r -p >> "$work/request"
    run 0
    printf '\1function body too large' | cmp - "$work/reply"
    echo "plan $plan passed fixtures, deterministic verdicts, translation bounds and exact diagnostics"
done
for n in {0..8}; do
    head -c "$n" "$work/header" > "$work/request"
    run 1
done
printf '\3\0\0\0\4\0\0\0\0' > "$work/request"
run 1
printf '\0\377\377\377\3\0\0\0\0' > "$work/request"
run 71
cat "$work/header" ../../core/programs/wasm_laws/box.wasm > "$work/request"
for limit in '' 0 064M K 18446744073709551616 0M 23KB; do run 2 "$limit"; done
(ulimit -S -s 512; ulimit -S -d 8192; run 71)
printf '\0\0\0\0\0\1\0\0\0\0asm\1\0\0\0' > "$work/request"
env -u HIRSEL_MEMORY_LIMIT "${runner[@]}" "$image" < "$work/request" > "$work/reply"
cmp "$work/yes" "$work/reply"
printf '\0\0\0\0\10\0\0\0\0\0asm\1\0\0\0' > "$work/request"
(ulimit -S -d 131072; run 0 256M)
cmp "$work/yes" "$work/reply"
echo 'native protocol and Wasm fixtures passed on plans 0, 1, 2'
if (( ${#runner[@]} )); then exit 0; fi
"$driver" fmt --check .
"$driver" test . --rerun -j 2 --test-timeout 300
bash ../../compiler/hirsel-code-admission/installed/test.sh "$image" "$driver"
