#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
host=$(realpath "${1:-.build/pack-host-static}")
fixtures=$(realpath "${2:?compiled cohort fixtures}")
run=()
count=50000
if [[ ${3:-} == arm64 ]]; then
    run=("${QEMU_AARCH64:-qemu-aarch64-static}")
fi
scratch=$(mktemp -d)
cleanup() {
    if [[ -n ${pid:-} ]]; then
        printf 'stop\n' | nc -N -U places.sock || true
        wait "$pid" || true
    fi
    rm -rf -- "$scratch"
}
trap cleanup EXIT
cp "$fixtures"/{one,two}.{hmod,seed} "$scratch/"
cd "$scratch"
mapfile -t pin <"$fixtures/pins.txt"
schema=d07e0d6b80277f4994f3b6e6da75754340c2335d9a08e0cac77febe439abf954
digest() { sha256sum "$1" | cut -d' ' -f1; }
request() { printf '%s\n' "$1" | nc -N -U places.sock; }
expect() {
    local got
    got=$(request "call web $1")
    if [[ $got != "$2" ]]; then
        echo "$1 expected '$2', got '$got'" >&2
        cat err >&2
        exit 1
    fi
}
usage() {
    local reply
    reply=$(request "call web usage")
    [[ $reply =~ ^places\ $1\ rss_kib\ ([1-9][0-9]*)$ ]] || { echo "bad usage $reply" >&2; return 1; }
    echo "${BASH_REMATCH[1]}"
}
fds() { find "/proc/$pid/fd" -mindepth 1 | wc -l; }
images() { grep -c 'memfd:hmod' "/proc/$pid/maps"; }
mkfifo ready
for name in one two; do
    kind=dispatch
    index=0
    if [[ $name == two ]]; then kind=handoff; index=1; fi
    printf '1\nweb 7 %s.hmod %s %s %s.seed %s 40 41 15\n' \
        "$name" "${pin[index]}" "$schema" "$name" "$(digest "$name.seed")" >release
    "${run[@]}" "$host" serve-places release "$(digest release)" >ready 2>err &
    pid=$!
    read -r line <ready || { cat err; wait "$pid"; exit 1; }
    test "$line" = ready
    expect 'bind 1' "bound $kind 1 1"
    expect 'run 1 6' '1 7'
    expect retire 'retired 1'
    expect 'run 1 6' refused
    expect 'bind 50001' refused
    expect 'put 0001 ff00 00 - - ff' committed
    expect 'get 0001' 'value ff00'
    before=$(usage 0)
    files=$(fds)
    maps=$(images)
    mappings=$(wc -l <"/proc/$pid/maps")
    expect "bind $count" "bound $kind 2 $count"
    resident=$(usage "$count")
    delta=$(( (resident - before) * 1024 ))
    printf 'dormant_%s_places count=%d page=%s before_kib=%d resident_kib=%d delta=%d bytes_per_place=' \
        "$kind" "$count" "$(getconf PAGESIZE)" "$before" "$resident" "$delta"
    awk -v d="$delta" -v n="$count" 'BEGIN {printf "%.5f\n",d/n}'
    ((delta > 0 && delta <= count*512 && delta <= 25*1024*1024))
    expect 'bind 1' refused
    expect 'stop 3' 'stopping 3'
    expect 'stop 3' stopped
    expect 'run 3 6' stopped
    expect 'run 2 6' '2 7'
    expect "run $((count+1)) 40" "$((count+1)) 41"
    expect "run $((count+2)) 40" refused
    expect 'run 2 123456789' refused
    expect 'run 4 41' '4 42'
    test "$(fds)" = "$files"
    test "$(images)" = "$maps"
    expect retire "retired $count"
    expect 'run 2 6' refused
    expect retire refused
    after=$(usage 0)
    if [[ -z ${3:-} ]]; then
        test "$(wc -l <"/proc/$pid/maps")" = "$mappings"
    fi
    test "$(fds)" = "$files"
    test "$(images)" = "$maps"
    printf 'retired=%d after_kib=%d slots=0 fds=%d mappings=%d selective_stop=3 sibling=7 last=41 recovered=42\n' \
        "$count" "$after" "$files" "$maps"
    ((after < resident))
    test "$(request stop)" = stopped
    wait "$pid"
    unset pid
    test ! -e places.sock
    rm -f places.state places.store.7.15
done
