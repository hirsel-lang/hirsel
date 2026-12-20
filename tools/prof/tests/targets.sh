#!/usr/bin/env bash
# Compare both installed Linux binaries against the independent checked image.
set -euo pipefail
kits=$(realpath "${1:?extracted kits}")
image=$(realpath "${2:?standalone prof-image}")
profile=$(realpath "${3:?live Linux spin profile}")
memory=$(realpath "${4:?rate-1 prof_toolchain allocation profile}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp "$profile" cpu
cp "$memory" mem
for kind in folded pprof; do
    "$image" "export-$kind" cpu >"ref-$kind"
    test -s "ref-$kind"
done
for target in linux-x86_64 linux-arm64; do
    runner=()
    if [[ $target == linux-arm64 ]]; then runner=(qemu-aarch64-static); fi
    prof=("${runner[@]}" "$kits/$target/libexec/hirsel/prof")
    "${prof[@]}" self-check | grep -E '"pid":[1-9][0-9]*,"cpu_ns":[0-9]+,"elapsed_ns":[1-9]'
    "${prof[@]}" summary cpu >"$target.summary"
    "${prof[@]}" top cpu >"$target.top"
    grep -Fq 'local/app@1/main/spin' "$target.top"
    grep -Fq '"samples_lost":0' "$target.summary"
    "${prof[@]}" annotate cpu local/app@1/main/spin >"$target.source"
    grep -Fq '"source":"pub fn spin(' "$target.source"
    "${prof[@]}" peak-mem mem >"$target.memory"
    grep -Fq '"mem_provider":"direct_allocator"' "$target.memory"
    grep -Fq '"mem_records_lost":0' "$target.memory"
    grep -Fq '"mem_unmatched":0' "$target.memory"
    grep -Fq '"live_bytes":0' "$target.memory"
    grep -Fq '"peak_live_bytes":525920' "$target.memory"
    grep -Fq '"heap",200,105017600' "$target.memory"
    grep -Fq '"arena",200,6400' "$target.memory"
    grep -Fq '"local/app@1/main/main","main.hirsel",1' "$target.memory"
    "${prof[@]}" snapshot mem --out "$target.snapshot"
    grep -Fq '"memory":' "$target.snapshot"
    for kind in folded pprof; do
        "${prof[@]}" export cpu --format "$kind" --out "$target.$kind"
        cmp "ref-$kind" "$target.$kind"
    done
done
for report in summary top source memory snapshot; do
    cmp linux-{x86_64,arm64}."$report"
done
sha256sum ref-* linux-x86_64.{summary,top,memory,snapshot}
