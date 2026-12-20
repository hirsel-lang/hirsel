#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass the path to rt-build}")
cd -- "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=archive <native/linux_amd64.hirsel >"$work/host.a"
"$tool" --runtime-build --emit=obj <tests/child.hirsel >"$work/child.o"
cat tests/linux_amd64.hirsel tests/io.hirsel | "$tool" --runtime-build --emit=obj >"$work/laws.o"
cd -- "$work"
nm --defined-only -g host.a | awk '$2 == "T" && $3 ~ /^hirsel_core_host_/ { n++ }
    END { print n, "bare Linux host exports" }'
ld -static -e hirsel_core_child child.o host.a -o child
ld -static -e hirsel_core_bare_laws laws.o host.a -o laws
test -z "$(nm -u child)"
test -z "$(nm -u laws)"
ld -static -e hirsel_core_io_laws laws.o host.a -o io
test -z "$(nm -u io)"
status=0
./io 8<. || status=$?
case $status in
    0)
        test "$(cat ring)" = ring
        echo "io_uring NOP, OpenAt2, Write, Fsync, Read, Close and EBADF passed"
        ;;
    200) echo "SKIP io_uring_setup returned ENOSYS" ;;
    201) echo "SKIP io_uring_setup returned EPERM" ;;
    *) echo "bare I/O assertion failed ($status)" >&2; exit "$status" ;;
esac
test ! -e dir
echo "TCP, UDP, mmsg, epoll wake, timer, signals, random and directory I/O passed"
group=$(awk -F: '$1 == 0 {print substr($0,4)}' /proc/self/cgroup)
test -n "$group"
./laws 7<"/sys/fs/cgroup$group" 8<. 9<child
test "$(cat live)" = tmp
test ! -s tmp
echo 'bare Linux host archive passed descriptor, epoll, publication, sealed exec, pidfd and cgroup laws'
