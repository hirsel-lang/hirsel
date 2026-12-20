#!/usr/bin/env bash
set -euo pipefail
out=$(realpath "${1:?archive directory}")
k=runtime/hirsel-rt-kernel
lib=$out/libhirsel_rt_linux_x86_64.a
bash "$k/tests/symbols.sh" "$lib" > "$out/symbols.tsv"
diff -u "$k/symbols.tsv" "$out/symbols.tsv"
cc -std=c11 -O2 -Wall -Wextra -Werror -pthread -c "$k/tests/hooks.c" -o "$out/hooks.o"
cc -static -pthread "$out/hooks.o" "$lib" -o "$out/hooks"
test -z "$(nm -u "$out/hooks")"
for mode in slots observers; do
    "$out/hooks" "$mode"
    echo "hooks-$mode exit 0"
done
: > "$out/timing.jsonl"
HIRSEL_LAW_WORKER_REPORT="$out/timing.jsonl" HIRSEL_LAW_WORKER_ID=43 HIRSEL_LAW_WORKER_START_NS=123 "$out/hooks" live
awk -F'[:,}]' '
NR==1 && /"phase":"worker_startup","start_ns":123,/ {start=$6; pid=$8}
NR==2 && /"begin":"body"/ && $4==start && $6==pid {begun=1}
NR==3 && /"phase":"body"/ && $4==start && $6>=start && $8==pid {done=1}
!/"worker":43}$/ {bad=1}
END {exit !(NR==3 && begun && done && !bad && pid>0 && start>123)}
' "$out/timing.jsonl"
echo 'hooks-live exit 0'
