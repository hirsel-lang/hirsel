#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass the path to rt-build}")
cd -- "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=archive <native/linux_amd64.hirsel >"$work/host.a"
"$tool" --runtime-build --emit=obj <tests/child.hirsel >"$work/child.o"
"$tool" --runtime-build --emit=obj <tests/linux_amd64.hirsel >"$work/laws.o"
cd -- "$work"
ld -static -e hirsel_core_child child.o host.a -o child
ld -static -e hirsel_core_bare_laws laws.o host.a -o laws
test -z "$(nm -u laws)"
group=$(awk -F: '$1 == 0 {print substr($0,4)}' /proc/self/cgroup)
test -n "$group"
./laws 7<"/sys/fs/cgroup$group" 8<. 9<child
test "$(cat live)" = tmp
test ! -s tmp
echo 'bare Linux host archive passed descriptor, epoll, publication, sealed exec, pidfd and cgroup laws'
