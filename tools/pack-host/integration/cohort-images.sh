#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
scratch=$(realpath -m "${1:?fixture output directory}")
target=${2:-x86_64-unknown-linux-gnu}
mkdir -p "$scratch/libraries/programs"
git -C ../.. archive 393fe697:core core std | tar -x -C "$scratch/libraries"
git -C ../.. archive 393fe697:core/programs runner store claim_rule | tar -x -C "$scratch"
for part in runner store claim_rule; do
    ln -sfn "../../$part" "$scratch/libraries/programs/$part"
done
# Exercise the toolchain getter and its actual closed transfer adapter
# without opening a network service from the factory.
cat >>"$scratch/runner/runner-startup.hirsel" <<'SRC'

pub fn receive_handoff(entry: places.ServingEntry) {
    let _ = installed_activation::[(), ()](entry)
}
SRC
cp -r mod "$scratch/"
mkdir -p "$scratch"/{source,pin}
cp integration/pin.hirsel "$scratch/pin/main.hirsel"
cd "$scratch"
echo 'pkg_v1.Workspace(members:["mod","source","pin","runner","store","claim_rule"])' >hirsel.hcfg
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
        ("store", Path(package: "store", path: "../store", major: 1, authority: [Dir, Clock, Random, Tasks, Telemetry])),
        ("runner", Path(package: "runner", path: "../runner", major: 1, authority: [Dir, Net, Clock, Random, Stderr, Process, Tasks, Args, Secret, Cred, Places, Telemetry])),
    ],
    build: Some(Build(root_limit: Some(536870912))),
    program: Some(Program(grants: Some([Clock]))),
)
CFG
build_place() {
    sed -e "s/value + 1u64/value + ${2}u64/" -e "s/one seed/$1 seed/" \
        "$root/integration/guest.hirsel" >source/main.hirsel
    if [[ $1 == two ]]; then sed -i "/^    if !literal_lease/i\    runner.receive_handoff(_entry)" source/main.hirsel; fi
    "$H" build source --libraries "$scratch/libraries" --source-core --source-std --target "$target" --emit module --backend cranelift --entry local/hosted_open_place@1/main/main \
        --set place.n_place=1048576 --code-store "$PWD/code" -o "$1.hmod"
    printf '%s seed' "$1" >"$1.seed"
}
build_place one 1
build_place two 1
"$H" build pin --runtime "$root/.build/ordinary.a" --backend cranelift --cc cc -o pins
./pins >pins.txt
