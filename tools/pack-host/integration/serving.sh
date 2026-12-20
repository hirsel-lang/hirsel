#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
scratch=$(mktemp -d)
cleanup() {
    local child
    for child in ${pid:-} ${server:-}; do
        if [[ $(ps -o comm= -p "$child") == pack-host && $(readlink "/proc/$child/exe") == "$scratch/pack-host" ]]; then
            kill -TERM "$child" || true
            wait "$child" || true
        fi
    done
    rm -rf -- "$scratch"
}
trap cleanup EXIT
cp .build/pack-host-static "$scratch/pack-host"
install -m 700 .build/packed-place "$scratch/packed-place"
cc -Wall -Wextra -Werror -O2 integration/process.c -o "$scratch/process"
cp -r mod "$scratch/"
mkdir "$scratch/fixture"
echo 'pkg_v1.Workspace(members:["mod","fixture"])' >"$scratch/hirsel.hcfg"
cat >"$scratch/fixture/hirsel.hcfg" <<'CFG'
pkg_v1.Package(name:"local/fixture",version:"0.1.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[("std",Toolchain(package:"std",major:1,authority:[])),("mod",Path(package:"local/hirsel_code_mod",major:0,path:"../mod",authority:[]))],program:Some(Program(module:Some("main"),grants:Some([Dir("."),Stdout]))))
CFG
{
    sed '/^fn leaf_binding/,$d' host/tests/leaf.hirsel
    git show 23b6f28e:compiler/hirsel-packed-place/tests/core_direct_laws.hirsel | sed -n '/^pub fn twice_body/,/^}/p; /^pub fn quad_body/,/^}/p'
    git show 23b6f28e:compiler/hirsel-packed-place/tests/describe_admit_laws.hirsel | sed -n '/^pkg fn serving_frame/,/^}/p'
    cat integration/fixtures.hirsel
} >"$scratch/fixture/main.hirsel"
cd "$scratch"
"$H" build fixture --runtime "$root/.build/ordinary.a" --backend cranelift --cc cc -o fixtures
./fixtures >digests
mapfile -t pin <digests
member=$(printf '04%062d' 0)
signature=$(printf '05%062d' 0)
args=(serve-module leaf-41.hmod "${pin[0]}" leaf-42.hmod "${pin[1]}" "$member" "$signature")
if ./pack-host "${args[@]:0:4}" "${pin[0]}" "$member" "$signature" >out 2>err; then exit 1; fi
test ! -e module.sock
mkfifo ready
./pack-host "${args[@]}" >ready 2>err &
pid=$!
read -r line <ready || { cat err; exit 1; }
test "$line" == ready
request() { printf '%s\n' "$1" | nc -N -U module.sock; }
test "$(request health)" == 'ready 1 41'
test "$(request call)" == 'ready 1 41'
test "$(request replace)" == 'ready 2 42'
test "$(request replace)" == refused
test "$(request call)" == 'ready 2 42'
test "$(grep -c 'r-xs .*memfd:hmod' "/proc/$pid/maps")" = 2
test "$(ps -o comm= -p "$pid")" = pack-host
kill -TERM "$pid"
status=0
wait "$pid" || status=$?
unset pid
test "$status" = 143
test ! -e module.sock
echo 'module health 41, replace 42, stale refused, TERM 143, socket removed'
./pack-host launcher run ./process >ready 2>err &
pid=$!
read -r line <ready || { cat err; exit 1; }
test "$line" = ready
test "$(ps -o comm= -p "$pid")" = pack-host
kill -TERM "$pid"
status=0
wait "$pid" || status=$?
unset pid
test "$status" = 143
grep -q "terminated by signal: 15" err
echo "launcher forwarded TERM and exited 143"
session='session v1
request check 25
pub fn a() -> u64 { 42 }
request check 25
pub fn a() -> u64 { 42 }'
socket="compiler-$(sha256sum "$HOME/.cache/hirsel/self-host/hirsel" | cut -d' ' -f1).sock"
./process "$socket"
test -S "$socket"
PACK_HOST_SOCKET=1 ./pack-host serve >ready 2>err &
server=$!
read -r line <ready || { cat err; exit 1; }
test "$line" = ready
test "$(printf 'health\n' | nc -N -U "$socket")" = ready
if PACK_HOST_SOCKET=1 ./pack-host serve >out 2>refusal; then exit 1; fi
clients=()
for i in 1 2 3 4; do
    printf '%s\n' "$session" | nc -N -U "$socket" >"response$i" &
    clients+=("$!")
done
for client in "${clients[@]}"; do wait "$client"; done
for i in 1 2 3 4; do
    grep -q '"request":2,"checked":0,"reused":1' "response$i"
done
./pack-host serve --stop
wait "$server"
unset server
test ! -e "$socket"
PACK_HOST_SOCKET=1 ./pack-host serve --set host.compiler.resident.idle_exit=1 >ready 2>err &
server=$!
read -r line <ready
wait "$server"
unset server
test ! -e "$socket"
echo 'resident ownership, concurrent sessions, stop and idle cleanup passed'
toolchain=$(printf '0b%.0s' {1..32})
./pack-host offline-preflight "$toolchain" <good
if ./pack-host offline-preflight "$member" <good >out 2>err; then exit 1; fi
if ./pack-host offline-preflight "$toolchain" <bad >out 2>err; then exit 1; fi
./pack-host packed-place assemble-packed --offline-pack7 <good >proof
test "$(od -An -tx1 -v proof | tr -d ' \n')" = "02000000$(printf '0b%.0s' {1..32})"
./pack-host packed-place assemble-packed --offline-pack7 <bad >refused
test "$(od -An -tu4 -N4 refused | tr -d ' ')" = 1
{ cat admit; printf "\0\0\0\0"; } | ./pack-host packed-place startup-projection >startup
test "$(od -An -tx1 -v startup | tr -d ' \n')" = 0000000000000000
./pack-host packed-place admit-serving --recipes <admit >plan
test "$(od -An -tu4 -N4 plan | tr -d ' ')" = 0
test "$(wc -c <plan)" -gt 64
./pack-host packed-place late-load <qualified >selected
test "$(od -An -tx1 -v selected | tr -d ' \n')" = 0000000001000000ec5823989814d3ab5a0554b291f00720d91e3bcd9a4c952b01a02d9208cea7db
./pack-host packed-place late-load <unqualified >refused
grep -aq 'the selected link closure is unqualified' refused
{ printf '\001%.0s' {1..32}; printf '\002%.0s' {1..32}; } | ./pack-host packed-place link-closure >closure
test "$(od -An -tx1 -v closure | tr -d ' \n')" = fe778cdae7066bae03f236f035fd4fea9570c03f1ac9a6ece901d7154b1e0830
printf x >>packed-place
if ./pack-host packed-place admit-serving --recipes <admit >out 2>err; then exit 1; fi
grep -q "digest mismatch" err
echo 'pinned compiler Proved, Unassembled, launch plan, startup, late-load and link closure passed'
