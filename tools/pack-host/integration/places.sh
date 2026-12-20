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
cp -r mod "$scratch/"
mkdir "$scratch"/{source,pin}
cp integration/pin.hirsel "$scratch/pin/main.hirsel"
cd "$scratch"
echo 'pkg_v1.Workspace(members:["mod","source","pin"])' >hirsel.hcfg
cat >pin/hirsel.hcfg <<'CFG'
pkg_v1.Package(name:"local/pin",version:"0.1.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[("std",Toolchain(package:"std",major:1,authority:[])),("mod",Path(package:"local/hirsel_code_mod",major:0,path:"../mod",authority:[]))],program:Some(Program(module:Some("main"),grants:Some([Dir("."),Stdout]))))
CFG
cat >source/hirsel.hcfg <<'CFG'
pkg_v1.Package(
    name: "local/hosted_open_place",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [
        ("std", Toolchain(package: "std", major: 1, authority: [])),
        ("store", Toolchain(package: "store", major: 1, authority: [])),
        ("runner", Toolchain(package: "runner", major: 1, authority: [])),
    ],
    build: Some(Build(root_limit: Some(536870912))),
    program: Some(Program(grants: Some([Clock]))),
)
CFG
build_place() {
    sed -e "s/value + 1u64/value + ${2}u64/" -e "s/one seed/$1 seed/" \
        "$root/integration/guest.hirsel" >source/main.hirsel
    "$H" build source --emit module --backend cranelift --entry local/hosted_open_place@1/main/main \
        --set place.n_place=1048576 --code-store "$PWD/code" -o "$1.hmod"
    printf '%s seed' "$1" >"$1.seed"
}
build_place one 1
build_place two 2
"$H" build pin --runtime "$root/.build/ordinary.a" --backend cranelift --cc cc -o pins
./pins >pins.txt
mapfile -t pin <pins.txt
schema=d07e0d6b80277f4994f3b6e6da75754340c2335d9a08e0cac77febe439abf954
digest() { sha256sum "$1" | cut -d' ' -f1; }
release() {
    local id=$1 image=$2 seed=$3 expected=$4
    printf '%s\n' "$id" >"r$id"
    for pair in "web 7" "api 7"; do
        echo "$pair $image.hmod ${pin[$5]} $schema $seed.seed $(digest "$seed.seed") 40 $expected 15" >>"r$id"
    done
}
release 1 one one 41 0
release 2 two two 42 1
release 3 one one 42 0
release 4 one two 41 0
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
release 5 two two 42 1
sed -i '/^api /s/40 42 15$/40 41 15/' r5
release 6 two two 42 1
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
mkdir proof
cp -r "$root"/{host,mod,pack-ops,pack-runtime,evaluator,source,unicode,hirsel.hcfg,hirsel.lock} proof/
cp "$root/integration/place_laws.hirsel" proof/host/tests/
sed -i '/("tests\/leaf.hirsel"/a\            ("tests/place_laws.hirsel", "pack_host"),' proof/host/hirsel.hcfg
sed -i '/grants: \[$/a\            Env(["PLACE_FIXTURE"]),' proof/host/hirsel.hcfg
PLACE_FIXTURE=$scratch "$H" test proof/host --cc /usr/bin/cc -j2 --test-timeout 300 --runtime "$root/.build/ordinary.a" --frozen --backend cranelift --rerun \
    --exact local/hirsel_pack_host@0/pack_host/live_place_lease_guards_the_factory_literal_and_originating_release \
    --exact local/hirsel_pack_host@0/pack_host/live_place_failed_probe_after_promotion_reopens_the_pinned_predecessor \
    --exact local/hirsel_pack_host@0/pack_host/live_place_escaping_registration_and_literal_outlive_replacement \
    --exact local/hirsel_pack_host@0/pack_host/live_place_cause_survives_the_last_worker \
    --exact local/hirsel_pack_host@0/pack_host/live_place_shared_pool_recovers_after_a_stalled_call \
    --exact local/hirsel_pack_host@0/pack_host/live_place_shared_class_refuses_excess_and_refunds_on_drain \
    --exact local/hirsel_pack_host@0/pack_host/live_place_replies_pin_origin_until_the_receiver_drops \
    --grant Foreign=local/pack_ops@0/pack/Host --grant Foreign=local/pack_runtime@0/runtime/Host
