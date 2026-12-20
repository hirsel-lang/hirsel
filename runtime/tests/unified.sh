#!/usr/bin/env bash
set -euo pipefail
if [[ $1 == --delegated ]]; then
    cd "$2"
    root=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
    group=$root/worker
    mkdir "$root/control" "$group"
    echo 0 > "$root/control/cgroup.procs"
    echo '+memory +pids' > "$root/cgroup.subtree_control"
    echo 16777216 > "$group/memory.max"
    echo 0 > "$group/memory.swap.max"
    echo 1 > "$group/pids.max"
    ./unified "$3" "$4" 7<"$group" 8<. 9<guest 10<>/dev/null
    test "$(cat "$group/pids.current")" = 0
    test -z "$(cat "$group/cgroup.procs")"
    rmdir "$group"
    exit
fi
tool=$(realpath "${1:?pass rt-build}")
out=$(realpath "${2:?pass archive directory}")
prof=$(realpath "${3:?pass prof-image}")
script=$(realpath "$0")
direct=
if [[ -n ${4:-} ]]; then direct=$(realpath "$4"); fi
cd "$(dirname "$script")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
lib=$out/libhirsel_rt_linux_x86_64.a
source tests/workspace.sh
stage_runtime_workspace
(cd "$work/runtime" && "${HIRSEL:-$HOME/.hirsel/bin/hirsel}" build hirsel-core-rt/tests/reader \
    --locked --libraries "$libraries" -o tape-reader)
"$tool" --runtime-build --emit=obj --entry=hirsel_core_guest hirsel-rt-contained/tests/guest.hirsel >"$work/guest.o"
ld -static -e hirsel_core_guest "$work/guest.o" -o "$work/guest"
source tests/static.sh
static_checks
cc -std=c11 -O2 -Wall -Wextra -Werror -static -Iinclude \
    tests/unified.c tests/replay.c hirsel-core-rt/tests/native.c \
    "$lib" -pthread -o "$out/unified"
cd "$work"
cp "$out/unified" .
test -z "$(nm -u unified)"
readelf -lW unified >segments
if grep -w INTERP segments; then exit 1; fi
nm -n unified >symbols
if grep -E ' ((OPEN|LIBRE)?SSL_|EVP_|CRYPTO_|X509_|BIO_)' symbols; then exit 1; fi
bounds() {
    awk -v sym="$1" '$3==sym {lo=$1; next} lo && $2~/^[tT]$/ {print lo, $1; exit}' symbols
}
read -r lo hi < <(bounds crc_reflected)
systemd-run --user --quiet --wait --pipe -p Delegate=yes -p RuntimeMaxSec=30s \
    bash "$script" --delegated "$work" "$lo" "$hi"
./runtime/tape-reader
echo "Checked HTB, grants, simulator token and trace digest passed"
cp native.htb units.htb trace.bin "$out/"
read -r pc sp fp stack <sample
sampled=1
for caller in hirsel_core_crc32 sample_crc; do
    step=$("$prof" unwind unified "$pc" "$sp" "$fp" 0x0 "$sampled" "$stack")
    read -r kind pc next fp <<<"$step"
    test "$kind" = Caller
    read -r lo hi < <(bounds "$caller")
    ((pc > 16#$lo && pc <= 16#$hi && next > sp))
    stack=${stack:$((2 * (next - sp)))}
    sp=$next
    sampled=0
    echo ".eh_frame caller $caller $pc"
done
