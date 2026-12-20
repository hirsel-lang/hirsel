#!/usr/bin/env bash
set -euo pipefail
if [[ ${1:-} == --delegated ]]; then
    cd "$2"
    root=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
    mkdir "$root/control" "$root/worker"
    echo 0 > "$root/control/cgroup.procs"
    echo '+memory +pids' > "$root/cgroup.subtree_control"
    group=$root/worker
    echo 16777216 > "$group/memory.max"
    echo 0 > "$group/memory.swap.max"
    echo 1 > "$group/pids.max"
    mkfifo replies
    ./driver "$(stat -c %i "$group")" <replies |
        ./supervisor 7<"$group" 8<. 9<guest 10<>/dev/null >replies
    test "$(cat "$group/pids.current")" = 0
    test -z "$(cat "$group/cgroup.procs")"
    rmdir "$group"
    echo 'all five calls reaped, no remaining children or cgroup tasks'
    exit
fi
tool=$(realpath "${1:?pass rt-build}")
hirsel=$(realpath "${2:?pass hirsel}")
script=$(realpath "$0")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=archive . > "$work/contained.a"
"$tool" --runtime-build --emit=archive < ../hirsel-rt-host/native/linux_amd64.hirsel > "$work/host.a"
for n in supervisor guest; do
    "$tool" --runtime-build --emit=obj --entry="hirsel_core_$n" < "tests/$n.hirsel" > "$work/$n.o"
done
cp -R . "$work/contained"
cd "$work"
echo 'pkg_v1.Workspace(members: ["contained", "contained/tests/driver"])' > hirsel.hcfg
"$hirsel" lock
"$hirsel" build contained/tests/driver -o driver
ld -static -e hirsel_core_guest guest.o -o guest
ld -static -e hirsel_core_supervisor supervisor.o contained.a host.a -o supervisor
test -z "$(nm -u supervisor)"
test -z "$(nm -u guest)"
systemd-run --user --quiet --wait --pipe -p Delegate=yes -p RuntimeMaxSec=30s bash "$script" --delegated "$work"
