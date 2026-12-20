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
for name in run target laws; do
    "$tool" --runtime-build --emit=obj <"tests/$name.hirsel" >"$work/$name.o"
done
cd -- "$work"
ld -static -e hirsel_core_prof_laws laws.o prof.obj -o laws
ld -static -e hirsel_core_test_run run.o prof.archive -o run
ld -static -e hirsel_core_sample_target target.o -o main.exe
test -z "$(nm -u run)"
./laws
./run 4<"$builder" 5<>built 6>capture.hprof 7<main.exe 8>perf.bin 9>bundle
"$builder" report-capture capture.hprof
"$builder" query top capture.hprof >top.json
grep -Eq '"samples_total":[1-9][0-9]*[,}]' top.json
grep -q '"hprof_version":1,' top.json
grep -q '"samples_lost":0,' top.json
grep -q '"function":"hirsel_core_sample_target"' top.json
cat top.json
