#!/usr/bin/env bash
# Use the app fixture from the toolchain consumer with a freshly staged compiler.
set -euo pipefail
prof=$(realpath "${1:?installed Linux x86-64 profiler}")
cli=$(realpath "${2:?staged CLI}")
app=$(realpath "${3:?toolchain spin package}")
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
if [[ -f $candidate ]]; then
    "$prof" --cli "$cli" run app "${sampling[@]}" -o automatic.hprof
    "$prof" summary automatic.hprof --json >automatic.json
    jq -e --arg sha "$(sha256sum "$candidate" | cut -d' ' -f1)" \
        '.result.quality.sidecar_sha256 == $sha' automatic.json >/dev/null
fi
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
