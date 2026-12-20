#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass hirsel-runtime-build}")
cd -- "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=archive <../hirsel-rt-host/native/linux_amd64.hirsel >"$work/host.a"
cat native/*.hirsel | "$tool" --runtime-build --emit=archive >"$work/reactor.a"
cat tests/bare*.hirsel | "$tool" --runtime-build --emit=obj >"$work/test.o"
cd -- "$work"
nm -g --defined-only reactor.a | awk '$2=="T" && $3~/^hirsel_core_reactor_/ {n++} END {print n, "bare reactor exports"}'
for mode in epoll uring; do
    ld -static -e "hirsel_core_test_$mode" test.o reactor.a host.a -o "$mode"
    test -z "$(nm -u "$mode")"
    if readelf -l "$mode" | grep -q INTERP; then exit 1; fi
    "./$mode" 8<. || { status=$?; echo "$mode assertion $status" >&2; exit "$status"; }
    if [[ $mode == uring ]]; then
        test "$(cat done)" = "abcdabcdabcdend!"
        test ! -e data
        test ! -e dir
    fi
    echo "$mode static consumer passed"
done
