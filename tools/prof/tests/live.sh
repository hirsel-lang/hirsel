#!/usr/bin/env bash
# Run from the repository root with the outputs of self-host prof and prof-image.
set -euo pipefail
: "${RT_BUILD:?set RT_BUILD to the native hirsel-runtime-build executable}"
prof=$PWD/target/prof
image=$PWD/target/prof-image
# Check the compiler's startup frame on a real self-hosted image, independent
# of any particular placement address. An empty stack cannot supply a caller.
entry=$(readelf --debug-dump=info "$image" | awk '
    /DW_AT_name .*\{start\}/ { start = 1 }
    /DW_AT_low_pc/ && start { print $NF; start = 0 }
')
test -n "$entry"
test "$(cd target && ./prof-image unwind prof-image "$entry" 0x9000 0x0 0x0 1 '')" = Root
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$RT_BUILD" --runtime-build --emit=obj --entry=hirsel_core_prof_observer \
    tools/prof/tests/observer.hirsel >"$work/observer.o"
ld -static -e hirsel_core_prof_observer "$work/observer.o" -o "$work/app"
cd "$work"
# Serialized Unix paths are app, obs, out, result and image.
coproc ROLLING {
    exec "$prof" '{"Capture":{"launch":{"executable":{"Unix":[97,112,112]},"arguments":[],"record":null,
"observation":{"path":{"Unix":[111,98,115]},"tasks":true,"mem":null,
"memory":{"rss_ms":10,"near_misses":20,"threshold":80,"mem_entries":65536,"mem_rate":524288}},
"sources":{"explicit":null,"workspace":{},"foreign":null}},
"mode":{"Rolling":{"recorder_bytes":2097152,"snapshot_after_ns":null}},
"sampling":{"out":{"Unix":[111,117,116]},"freq":997,"pmu":null,"stack_bytes":null,"kernel":false},
"prof_image":{"path":{"Unix":[105,109,97,103,101]},"fd":null},"outcome":{"Unix":[114,101,115,117,108,116]}}}'
}
supervisor=$ROLLING_PID
exec {pulses}<&"${ROLLING[0]}"
next=1
while read -r pulse <&"$pulses"; do
    if [[ $next -gt 2 || ! -e out.$next ]]; then continue; fi
    "$prof" snapshot "out.$next" >live.json
    jq -e --argjson id "$next" '.id == $id and .trigger == "periodic" and
        .quality.rolling_window == 1 and .quality.cpu_samples_evicted > 0 and
        .quality.samples_total > 0 and .quality.runtime_trace_complete == 0' live.json >/dev/null
    pid=$(jq -er .quality.producer_pid live.json)
    test "$(ps -o ppid= -p "$pid" | tr -d " ")" = "$supervisor"
    test -n "$(ps -o comm= -p "$pid")"
    test "$(ps -o stat= -p "$pid" | cut -c1)" != Z
    kill -0 "$pid"
    test ! -e out
    echo "rolling pid=$pid id=$next samples=$(jq .quality.samples_total live.json)"
    next=$((next+1))
done
wait "$supervisor"
test "$next" = 3
test "$(cat result)" = '{"Exited":0}'
"$image" query summary out >summary
grep -q '"capture_mode":"rolling"' summary
grep -Eq '"cpu_samples_evicted":[1-9]' summary
grep -Eq '"samples_total":[1-9]' summary
for format in folded pprof; do
    "$image" "export-$format" out >"direct-$format"
    "$prof" export out --format "$format" --out "$format"
    test -s "$format"
    cmp "direct-$format" "$format"
    if "$prof" export out --format "$format" --out "$format"; then exit 1; fi
    cmp "direct-$format" "$format"
done
cp out damaged
printf x >>damaged
if "$prof" export damaged --format pprof --out bad; then exit 1; fi
test ! -e bad
echo 'Live rolling sample eviction, export equivalence, exclusive publish and corruption refusal passed'
