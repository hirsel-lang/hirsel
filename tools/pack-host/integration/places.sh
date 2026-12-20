#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
scratch=$(mktemp -d)
cleanup() {
    if [[ -n ${pid:-} && $(ps -o comm= -p "$pid") == pack-host &&
          $(readlink "/proc/$pid/exe") == "$scratch/pack-host" ]]; then
        kill -TERM "$pid"
        wait "$pid" || true
    fi
    rm -rf -- "$scratch"
}
trap cleanup EXIT
cp .build/pack-host-static "$scratch/pack-host"
if readelf -l "$scratch/pack-host" | grep -q INTERP; then exit 1; fi
native/runtime.sh place-images "$scratch"
cd "$scratch"
digest() { sha256sum "$1" | cut -d' ' -f1; }
if ./pack-host serve-places r1 "$(digest r2)" >out 2>err; then exit 1; fi
grep -q 'manifest digest mismatch' err
test ! -e places.sock
mkfifo ready
./pack-host serve-places r1 "$(digest r1)" r2 "$(digest r2)" r3 "$(digest r3)" r4 "$(digest r4)" >ready 2>err &
pid=$!
read -r line <ready || { cat err; exit 1; }
test "$line" == ready
request() { printf '%s\n' "$1" | nc -N -U places.sock; }
images() {
    test "$(grep -c 'r-xs .*memfd:hmod' "/proc/$pid/maps")" = "$1"
    test "$(grep -c 'r--s .*memfd:hmod' "/proc/$pid/maps")" = "$1"
    test "$(find "/proc/$pid/fd" -lname '*memfd:hmod*' | wc -l)" = "$1"
}
images 2
test "$(request health)" = $'web 41\napi 41'
test "$(request 'call web 6')" = 'web 7'
test "$(request 'call web granted 6')" = 'web 15'
test "$(request 'call web read')" = empty
test "$(request 'call web transaction 40')" = 'web 41'
test "$(request 'call api read')" = 'api 41'
test "$(request 'call web schedule 0 42')" = scheduled
test "$(request 'call api read')" = 'api 43'
test "$(request 'call web 987654321')" = refused
test "$(request 'call api 6')" = 'api 7'
test "$(request 'call ghost 6')" = refused
test "$(request 'call web 18446744073709551615')" = refused
test "$(request canary)" = 'canary 2'
images 3
test "$(request call)" = $'web 42\napi 41'
test "$(request 'call api 7')" = 'api 8'
test "$(request 'call web 7')" = 'web 9'
test "$(request replace)" = 'active 2'
images 2
test "$(request health)" = $'web 42\napi 42'
test "$(request canary)" = 'rolled back'
images 2
test "$(request canary)" = 'rolled back'
images 2
test "$(request revision)" = 2
test "$(request status)" = 'revision 2 active 2'
test "$(request tail)" = $'active 1\ncanary 2\nactive 2\nrollback 3\nrollback 4'
test "$(request 'call api 7')" = 'api 9'
mv one.seed unavailable.seed
test "$(request rollback)" = refused
test "$(request health)" = $'web 42\napi 42'
images 2
mv unavailable.seed one.seed
test "$(request rollback)" = 'rolled back'
test "$(request health)" = $'web 41\napi 41'
test "$(request revision)" = 1
images 2
request "call web 987654321" >stalled &
caller=$!
while ! grep -q "[0-9]" /proc/"$pid"/task/*/children; do
    if [[ -s stalled ]]; then echo "stalled call ended before TERM"; exit 1; fi
    sleep 0.005
done
test "$(ps -o comm= -p "$pid")" = pack-host
kill -TERM "$pid"
status=0
wait "$pid" || status=$?
unset pid
test "$status" = 143
wait "$caller" || true
test ! -e places.sock
echo 'shared pool, Granted, mounted Store transaction and scheduled write, compute 41 -> 42, probe and Seed rollback, 2/3/2 mappings and fds, TERM 143'
mv places.state completed.state
cc -Wall -Wextra -Werror "$root/integration/listener.c" -o listener
./listener "$root/integration/restart.sh" "$(digest r1)" "$(digest r2)"
rm places.sock
"$H" build "$root/host" --runtime "$root/.build/ordinary.a" --frozen --backend cranelift --cc /usr/bin/cc -o "$scratch/pack-host"
./pack-host serve-places r1 "$(digest r1)" r5 "$(digest r5)" r6 "$(digest r6)" >ready 2>err &
pid=$!
read -r line <ready || { cat err; exit 1; }
test "$line" == ready
test "$(request canary)" = 'canary 5'
images 3
test "$(request replace)" = 'rolled back'
images 2
test "$(request health)" = $'web 41\napi 41'
test "$(request canary)" = 'canary 6'
images 3
test "$(request stop)" = stopped
wait "$pid"
unset pid
test ! -e places.sock
echo 'native host rolled back a failed second Place and stopped during a pending canary'
"$root/native/runtime.sh" place_laws "$scratch"
