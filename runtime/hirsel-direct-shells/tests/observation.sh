#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
out=$(realpath "${1:?pass the Direct build directory}")
cc=cc
runner=()
if [[ ${2:-} == aarch64 ]]; then
    cc=aarch64-linux-gnu-gcc
    runner=(qemu-aarch64-static -L /usr/aarch64-linux-gnu)
fi
"$cc" -std=c11 -O2 -Wall -Wextra -Werror -Wl,-z,noexecstack "$here/observation.c" \
    "$out/runtime.a" -pthread -o "$out/observation"
cd "$out"
check() {
    local mark=$1 status=$2 expected=$3 actual=0
    shift 3
    unset HIRSEL_LOGICAL_CHARGE_MARK
    if [[ $mark != off ]]; then export HIRSEL_LOGICAL_CHARGE_MARK=$mark; fi
    "${runner[@]}" ./observation "$@" report.json >raw.json || actual=$?
    test "$actual" = "$status"
    cmp raw.json report.json
    jq -e --argjson expected "$expected" '
        .observation_mode and .metric_version == 2 and
        .peak_root_reserved_bytes == .peak_charged_bytes and
        .charged_bytes == 0 and .retained_bytes == 0 and .slack_bytes == 0 and
        ([.phases[0:2][].name] == ["run_start","startup"]) and
        ([.phases[-2:][].name] == ["main","run_end"]) and
        ([.phases[0,1,-2,-1].charged_bytes] == [0,288,288,0]) and
        ([.phases[] | select(.name == "subscribed") | .retained_bytes] == $expected)
    ' report.json >/dev/null
}
for rounds in 10 10000; do
    check off 0 '[]' sources 2 1 "$rounds"
    jq -e '.peak_retained_bytes == 1056 and
        [.phases[].name] == ["run_start","startup","allocated","freed","main","run_end"] and
        [.phases[].retained_bytes] == [0,0,1056,32,0,0] and
        [.phases[].charged_bytes] == [0,288,4384,4384,288,0]' report.json >/dev/null
done
check off 0 '[]' regions 0 0 1
jq -e '.peak_slack_bytes == 8224 and
    [.phases[].name] == ["run_start","startup","reuse","refill","one","main","run_end"] and
    [.phases[].slack_bytes] == [0,0,4048,8224,96,0,0] and
    [.phases[].peak_slack_bytes] == [0,0,4072,8224,8224,96,0]' report.json >/dev/null
check main 0 '[32]' sources 1 1 1
check main 105 '[]' sources 0 0 1
check main 105 '[32]' sources 2 0 1
check main 23 '[]' sources 0 0 0
# 32 kept + 192 task + 16 input and result + 64 child. A unit owns another 8-byte row count.
check 33554432 0 '[304]' network 1 1 1
check 33554432 0 '[312]' units 1 1 1
check 33554432 105 '[]' units 1 0 1
check 33554432 105 '[312]' units 1 2 1
check 33554432 105 '[]' units 0 1 1
check 33554432 105 '[312]' units 2 1 1
check 18446744073709551616 105 '[]' sources 1 1 1
unset HIRSEL_LOGICAL_CHARGE_MARK
status=0
"${runner[@]}" ./observation sources 1 1 1 . >/dev/null || status=$?
test "$status" = 105
echo "Direct live retention, main and spawn checkpoints, and exit statuses passed"
