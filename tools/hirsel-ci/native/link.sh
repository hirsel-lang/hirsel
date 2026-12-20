#!/usr/bin/env bash
set -euo pipefail
export PATH=/usr/bin
d=$(dirname "$0")
target=$(cat "$d/target")
prefix=
if [[ $target == darwin-* ]]; then prefix=_; fi
if [[ $1 == -r ]]; then
    exec /usr/bin/ld.lld-21 "$@"
fi
objects=()
while (($#)); do
    case $1 in
        -o) shift; output=$1;;
        -T) shift; cp "$1" "$d/sites.ld";;
        -force_load) shift; cp "$1" "$d/body.a";;
        -filelist) shift; mapfile -t objects <"$1";;
        */entry.o|*/debug.o) objects+=("$1");;
        /proc/*/fd/*) cp "$1" "$d/body.a";;
    esac
    shift
done
for item in "${objects[@]}"; do
    case $item in
        */entry.o|*/debug.o) cp "$item" "$d/";;
        */launch.a) ;;
        *) echo "unexpected entry object: $item" >&2; exit 1;;
    esac
done
llvm-objcopy-21 --redefine-sym "${prefix}hirsel_core_os_run_with_sources=${prefix}hirsel_core_ci_run" "$d/entry.o" "$d/start.o"
llvm-objcopy-21 --redefine-sym "${prefix}hirsel_core_host_op=${prefix}hirsel_core_retain_op" \
    --redefine-sym "${prefix}hirsel_core_exec_spawn=${prefix}hirsel_core_ci_spawn" \
    --redefine-sym "${prefix}hirsel_core_exec_wait=${prefix}hirsel_core_ci_wait" \
    --redefine-sym "${prefix}hirsel_core_socket_drop=${prefix}hirsel_core_ci_drop" \
    --redefine-sym "${prefix}hirsel_core_hostfile_drop=${prefix}hirsel_core_retain_drop" "$d/body.a" "$d/program.a"
if [[ $target == darwin-* ]]; then
    ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -e _main \
        -map "$d/link.map" -o "$output" "$d/start.o" -force_load "$d/program.a" "$d/runtime.a" "$d/libSystem.tbd"
else
    cc=gcc
    if [[ $target == linux-arm64 ]]; then cc=aarch64-linux-gnu-gcc; fi
    "$cc" -static -no-pie "-Wl,-z,noexecstack,-Map,$d/link.map,-T,$d/sites.ld,--undefined=hirsel_code_revision" \
        "$d/start.o" -Wl,--whole-archive "$d/program.a" -Wl,--no-whole-archive "$d/debug.o" "$d/runtime.a" -o "$output"
fi
