#!/usr/bin/env bash
# The Place driver supplies a private fixture and an inherited listener.
set -euo pipefail
mkfifo ready
deploy=(./pack-host serve-places r1 "$1" r2 "$2")
request() { printf '%s\n' "$1" | nc -N -U places.sock; }
cleanup() {
    if [[ -n ${pid:-} && $(ps -o comm= -p "$pid") == pack-host &&
          $(readlink "/proc/$pid/exe") == "$PWD/pack-host" ]]; then
        kill -TERM "$pid"
        wait "$pid" || true
    fi
}
trap cleanup EXIT
start() {
    "${deploy[@]}" >ready 2>err &
    pid=$!
    exec {reader}<ready
    read -r line <&"$reader" || { cat err; exit 1; }
    if [[ ${1:-} != diagnostic ]]; then exec {reader}<&-; fi
    test "$line" = ready
}
crash() {
    test "$(ps -o comm= -p "$pid")" = pack-host
    test "$(readlink "/proc/$pid/exe")" = "$PWD/pack-host"
    kill -KILL "$pid"
    status=0
    wait "$pid" || status=$?
    test "$status" = 137
    unset pid
}
mkdir places.state
start
test -f places.state
test ! -e .places.next
test "$(request health)" = $'web 41\napi 41'
store=places.store.7.15
test "$(request 'call api read')" = 'api 43'
test "$(request 'call web transaction 40')" = 'web 41'
test "$(request "call web put 00ff 61000aff 00 - - ff")" = committed
test "$(request "call api get 00ff")" = "value 61000aff"
test "$(request "call web put 00ff bad0 01 xx")" = refused
test -f "$store"
test ! -e .store.next
test "$(request canary)" = 'canary 2'
crash
printf torn >.store.next
start
test "$(request 'call api read')" = 'api 41'
test "$(request "call api get 00ff")" = "value 61000aff"
test "$(request "call api get -")" = "value ff"
test "$(request "call api get 00")" = "value -"
test "$(request status)" = 'revision 1 active 2'
test "$(request canary)" = 'canary 2'
test "$(request replace)" = 'active 2'
test "$(request health)" = $'web 42\napi 42'
test "$(request 'call web transaction 40')" = 'web 42'
test "$(request "call api put 00ff 42 01 000000")" = committed
crash
printf torn >.places.next
mkfifo backlog
./listener >backlog &
clients=$!
read -r line <backlog
test "$line" = queued
start
wait "$clients"
test "$(request 'call api read')" = 'api 42'
test "$(request "call web get 00ff")" = "value 42"
test "$(request "call api get 01")" = "value 000000"
test "$(request revision)" = 2
test "$(request tail)" = $'active 1\ncanary 2\nactive 2'
test "$(request health)" = $'web 42\napi 42'
test "$(request rollback)" = 'rolled back'
test "$(request health)" = $'web 41\napi 41'
test "$(request 'call api read')" = 'api 42'
test "$(request "call web get 00ff")" = "value 42"
test "$(request "call api get 01")" = "value 000000"
test "$(request stop)" = stopped
wait "$pid"
unset pid
start
test "$(request revision)" = 1
test "$(request tail)" = $'active 1\ncanary 2\nactive 2\nrollback 2\nactive 1'
test "$(request stop)" = stopped
wait "$pid"
unset pid
# Keep stdout open after readiness for the fatal command diagnostic.
start diagnostic
test "$(request 'call api read')" = 'api 42'
test "$(request "call web get 00ff")" = "value 42"
test "$(request "call api get 01")" = "value 000000"
mkdir .store.next
touch .store.next/keep
test -z "$(request 'call web transaction 99')"
status=0
wait "$pid" || status=$?
unset pid
exec {reader}<&-
test "$status" = 2
grep -q 'Store publish failed' err
rm .store.next/keep
rmdir .store.next
start
test "$(request 'call api read')" = 'api 42'
test "$(request "call web get 00ff")" = "value 42"
test "$(request "call api get 01")" = "value 000000"
test "$(request stop)" = stopped
wait "$pid"
unset pid
mv "$store" saved.store
for damage in truncated checksum link; do
    case "$damage" in
        truncated) head -c 86 saved.store >"$store" ;;
        checksum) sed '1s/^./x/' saved.store >"$store" ;;
        link) ln -s saved.store "$store" ;;
    esac
    if "${deploy[@]}" >out 2>err; then exit 1; fi
    grep -q Store err
    rm "$store"
done
mv saved.store "$store"
echo 'Store web -> api 41 and 42 across SIGKILL, rollback and restart, failed publish preserved 42, invalid mounts refused'
mv places.state valid
head -c 86 valid >places.state
if "${deploy[@]}" >out 2>err; then exit 1; fi
grep -q journal err
sed '1s/^./x/' valid >places.state
if "${deploy[@]}" >out 2>err; then exit 1; fi
grep -q journal err
rm places.state
mkdir places.state
touch places.state/keep
if "${deploy[@]}" >out 2>err; then exit 1; fi
grep -q journal err
test -f places.state/keep
rm places.state/keep
rmdir places.state
echo 'SIGKILL before and after commit, 16/16 queued calls returned 42, rollback to 41 survived restart, invalid frames refused'
