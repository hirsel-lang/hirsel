#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass rt-build}")
builder=$(realpath "${2:?pass prof-image}")
cd -- "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
for kind in obj archive; do
    cat ./*.hirsel | "$tool" --runtime-build --emit="$kind" >"$work/prof.$kind"
done
for pair in run:test_run target:sample_target laws:prof_laws; do
    name=${pair%:*}
    "$tool" --runtime-build --emit=obj --entry="hirsel_core_${pair#*:}" <"tests/$name.hirsel" >"$work/$name.o"
done
cat darwin/hprof.hirsel tests/snapshot.hirsel ../hirsel-rt-tls/bare/bytes.hirsel |
    "$tool" --runtime-build --emit=obj --entry=hirsel_core_snapshot >"$work/snapshot.o"
cd -- "$work"
ld -static -e hirsel_core_snapshot snapshot.o -o snapshot
./snapshot >snapshot.hprof
"$builder" query top snapshot.hprof >snapshot.json
grep -q '"hprof_version":1,' snapshot.json
grep -q '"samples_total":2,' snapshot.json
grep -q '"samples_lost":1,' snapshot.json
"$builder" export-folded snapshot.hprof >snapshot.stacks
grep -Fx '0x0000000000403000;0x0000000000402000 1000000' snapshot.stacks
grep -Fx '0x0000000000401000 1000000' snapshot.stacks
ld -static -e hirsel_core_prof_laws laws.o prof.obj -o laws
ld -static -e hirsel_core_test_run run.o prof.archive -o run
ld -static -e hirsel_core_sample_target target.o -o main.exe
test -z "$(nm -u run)"
readelf --debug-dump=frames main.exe > frames
test "$(grep -c ' FDE ' frames)" = 3
grep -q 'DW_CFA_undefined: r16' frames
./laws
./run 4<"$builder" 5<>built 6>capture.hprof 7<main.exe 8>perf.bin 9>bundle
"$builder" report-capture capture.hprof
"$builder" query top capture.hprof >top.json
grep -Eq '"samples_total":[1-9][0-9]*[,}]' top.json
grep -q '"hprof_version":1,' top.json
grep -q '"samples_lost":0,' top.json
grep -q '"function":"hirsel_core_sample_target"' top.json
for metric in unwind_failed stacks_truncated unresolved_samples unknown_mapping; do
    grep -Eq "\"$metric\":0[,}]" top.json
done
"$builder" export-folded capture.hprof > stacks
grep -E '^hirsel_core_sample_target;hirsel_core_sample_middle;hirsel_core_sample_leaf [1-9][0-9]*$' stacks
cat top.json
