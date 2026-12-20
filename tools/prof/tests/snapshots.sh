#!/usr/bin/env bash
# The workload announces that it is past the exec gate before any signal.
set -euo pipefail
prof=$(realpath "${1:?installed Linux x86-64 profiler}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
coproc CAPTURE {
    exec "$prof" exec /bin/bash --out run.hprof -- -c '
        echo ready
        read -r release
        for ((i=0;i<100000;i++)); do :; done
    '
}
pid=$CAPTURE_PID
read -r ready <&"${CAPTURE[0]}"
test "$ready" = ready
for signal in USR1 USR2; do
    test "$(ps -o comm= -p "$pid")" = prof
    kill -s "$signal" "$pid"
done
echo finish >&"${CAPTURE[1]}"
wait "$pid"
for cut in 1 2; do
    "$prof" snapshot "run.hprof.$cut" --out "$cut.json"
    "$prof" snapshot "run.hprof.$cut" | cmp "$cut.json" -
done
grep -Fq '"trigger":"manual","id":1' 1.json
grep -Fq '"trigger":"incident","id":2' 2.json
echo 'SIGUSR1 and SIGUSR2 produced deterministic manual and incident snapshots'
