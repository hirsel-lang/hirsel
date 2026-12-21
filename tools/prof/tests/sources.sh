#!/usr/bin/env bash
# Use the app fixture from the toolchain consumer with a freshly staged compiler.
set -euo pipefail
prof=$(realpath "${1:?installed Linux x86-64 profiler}")
cli=$(realpath "${2:?staged CLI}")
app=$(realpath "${3:?toolchain spin package}")
if [[ $# == 4 ]]; then
    controls=$(realpath "$(dirname "$0")/direct")
    diagnostic=$(realpath "$4")
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir app edited
cp "$app"/{hirsel.hdata,main.hirsel} app/
"$cli" lock app
"$cli" build app --frozen -o spin
readelf -SW spin | grep -F .debug_hirsel_source_digests
sed 's/spin(n:/other(n:/' app/main.hirsel >edited/main.hirsel
for tree in app edited; do
    "$prof" exec ./spin --source-root "$tree" --out "$tree.hprof"
    "$prof" annotate "$tree.hprof" local/app@1/main/spin >"$tree.json"
done
grep -Fq '"source":"pub fn spin(' app.json
grep -Fq '"source_stale":1' edited.json
grep -Fq '"source":null' edited.json
echo 'The matching workspace resolved and the stale source was excluded'

# A detached fixture with a single identifiable section-10 remark. Use
# the same Direct build as run, including its build ID and DWARF.
"$cli" build app --report-frames -o reported
printf '%s' '[["local/app@1/main/spin","local/app@1/main/spin","main.hirsel",13,1,"stack_frame","kept",1,{"bytes":48}]]' >remark.json
id=$(readelf -n reported | awk '/Build ID:/ {print $3}')
test -n "$id"
candidate=".build-id/${id:0:2}/${id:2}.debug"
sampling=(--pmu cpu-clock --set host.prof.cpu_hz=199 --set host.prof.stack_bytes=4096)
test -s "$candidate"
"$cli" prof run app "${sampling[@]}" --out automatic.hprof
"$cli" prof summary automatic.hprof --json >automatic.json
"$cli" prof top automatic.hprof --json >top.json
"$cli" prof annotate automatic.hprof local/app@1/main/spin --json >annotate.json
jq -e --arg sha "$(sha256sum "$candidate" | cut -d' ' -f1)" '
    .result.quality | .sidecar_sha256 == $sha and .samples_total > 0 and .samples_lost == 0
' automatic.json >/dev/null
jq -e 'any(.result.result.rows[]; .function == "local/app@1/main/spin" and .sample_count > 0)' top.json >/dev/null
jq -e 'any(.result.result.rows[]; .line == 13 and .source != null and
    any(.remarks[]; .kind == "direct_cost" and .count > 0))' annotate.json >/dev/null
llvm-objcopy --add-section .debug_hirsel_remarks=remark.json reported matched.debug
"$prof" --cli "$cli" run app --debug matched.debug --source-root app "${sampling[@]}" -o matched.hprof
"$prof" annotate matched.hprof local/app@1/main/spin --json >matched.json
jq -e --arg sha "$(sha256sum matched.debug | cut -d' ' -f1)" '
    .result.quality as $q |
    $q.sidecar_sha256 == $sha and $q.samples_total > 0 and
    $q.samples_lost == 0 and $q.profiler_cpu_ns > 0 and
    $q.perf_buffers.peak_rings == 1 and
    $q.perf_buffers.peak_mapped_bytes > $q.perf_buffers.data_bytes_per_ring and
    $q.perf_buffers.peak_pending_bytes > 0 and
    any(.result.result.rows[]; .source != null and
        any(.remarks[]; .kind == "stack_frame" and .llvm.bytes == 48))
' matched.json >/dev/null
if "$prof" --cli "$cli" run app --debug "$cli" "${sampling[@]}" -o wrong.hprof 2>wrong.log; then
    exit 1
fi
grep -Fq 'detached debug does not match' wrong.log
test ! -e wrong.hprof
test -z "$(find . -maxdepth 1 -name '.hirsel-prof-*' -print -quit)"
echo 'Verified detached remarks, independent source root, measured perf buffers and identity refusal'

# The fourth argument selects a separate Linux stage with the observer task shell.
if [[ $# != 4 ]]; then exit 0; fi
cp -R "$controls" workload
options=(--frozen --grant Tasks --set build.root_limit=67108864 --set build.workers=1)
"$diagnostic" build workload "${options[@]}" \
    --grant 'Net=Listen 127.0.0.1/32 0-65535;Connect 127.0.0.1/32 1-65535' -o controls
"$diagnostic" build workload "${options[@]}" --entry local/profile_controls@1/main/pressure -o pressure
HIRSEL_PROFILE=disabled HIRSEL_PROFILE_TASKS=0 ./controls
test ! -e disabled
printf 'keep' >existing
HIRSEL_PROFILE=existing HIRSEL_PROFILE_TASKS=1 ./controls
test "$(cat existing)" = keep
observer=$(dirname "$diagnostic")/toolchain/libexec/hirsel/prof
for name in controls pressure; do
    job=$(jq -nc --arg exe "$PWD/$name" --arg prof "$observer" '
        def path: {Unix:explode};
        {Capture:{launch:{executable:($exe|path),arguments:[],record:null,
            observation:{path:($exe+".obs"|path),tasks:true,mem:null}},
            mode:"Run",sampling:{out:($exe+".hprof"|path),freq:199,pmu:"cpu-clock",
                kernel:false,stack_bytes:4096},
            outcome:($exe+".outcome"|path),prof_image:{path:($prof|path)}}}')
    "$observer" "$job"
    jq -e '.Exited == 0' "$name.outcome" >/dev/null
    "$diagnostic" prof units "$name.hprof" --json >"$name.json"
done
"$diagnostic" prof tail controls.hprof --json >tail.json
"$diagnostic" prof stages controls.hprof --json >stages.json
jq -e '
    def task($id): .result.result.task_costs.rows[] | select(.[0] == $id);
    .result.quality as $q | $q.runtime_trace_complete == 1 and
    $q.runtime_events_lost == 0 and $q.runtime_unpaired_events == 0 and
    (task(2) as $waiter | task(3) as $busy |
        $waiter[3] > $waiter[1] and $waiter[2] > 0 and $waiter[4] >= 0 and
        $busy[1] > $waiter[1] and $busy[3] == 0) and
    (task(4)[5:] == [4128,4128,4128] and task(5)[5:] == [65568,65568,65568])
' controls.json >/dev/null
jq -e '.result.result |
    any(.causal_edges[]; .src_kind == "task" and .src_id == 3 and .dst_task_id == 2) and
    any(.io_sites.rows[]; .[1] == 26 and .[7] == 6 and .[9] > 0) and
    any(.io_sites.rows[]; .[1] == 27 and .[7] == 6 and .[8] > 0 and .[9] > 0)
' tail.json >/dev/null
jq -e --slurpfile tasks controls.json '.result.result |
    ([$tasks[0].result.result.task_costs.rows[][5]] | add) as $total |
    any(.counters.rows[]; .[0] == "task_allocated_bytes" and .[1] == $total) and
    any(.counters.rows[]; .[0] == "socket_data_calls" and .[1] >= 3) and
    any(.counters.rows[]; .[0] == "socket_would_block" and .[1] >= 1) and
    any(.durations.rows[]; .[0] == "socket_write" and .[4] == 6) and
    any(.durations.rows[]; .[0] == "socket_read" and .[4] == 6)
' stages.json >/dev/null
jq -e '.result.quality as $q | $q.runtime_trace_complete == 1 and
    $q.runtime_memory_lost > 0 and $q.runtime_events_lost == $q.runtime_memory_lost and
    any(.result.result.task_costs.rows[]; .[0] == 1 and .[5] > 0 and .[6:] == [null,null])
' pressure.json >/dev/null
echo 'Verified Direct waiter, worker, retained buffers, loopback calls and retention loss'
