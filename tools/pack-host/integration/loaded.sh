#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
backend=${1:-cranelift}
mkdir "$scratch"/{proof,guest}
cp -r host mod pack-ops pack-runtime evaluator source unicode hirsel.hcfg hirsel.lock "$scratch/proof/"
cd "$scratch"
cat >guest/hirsel.hcfg <<'CFG'
pkg_v1.Package(name:"local/loaded",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[])
CFG
compile() {
    printf '{"definition":{"package":{"name":"local/loaded","version":"1"},"modules":["main"],"name":"%s"},"arguments":[],"dictionaries":[]}\n' "$1" |
        "$H" __build-module guest --source-core --backend "$backend" --emit module -o "$2.hmod"
}
echo 'pub fn value(n:u64) -> u64 { n + 100 }' >guest/main.hirsel
compile value first
echo 'pub fn value(n:u64) -> u64 { n + 200 }' >guest/main.hirsel
compile value second
echo 'fn answer(take n:u64) -> u64 { n + 35 }
pub fn make() -> Code[fn(take u64) -> u64] { code.bind(answer) }' >guest/main.hirsel
compile make factory
cp "$root/integration/step.hirsel" guest/main.hirsel
compile step bounded
echo 'pub fn value(n:u64) -> u64 { if n == 0 { fail("guest fault") }; n }' >guest/main.hirsel
compile value fault
echo 'pub fn exchange(mut s: CodeSlot[fn(u64) -> u64], next: Code[fn(u64) -> u64], x: u64) -> u64 {
    let a = result.unwrap(code.dispatch(s, x))
    let _ = result.unwrap(code.activate(mut s, 1, next))
    a * 1000 + result.unwrap(code.dispatch(s, x))
}' >guest/main.hirsel
compile exchange nested
cd proof
cp "$root/integration/loaded.hirsel" host/tests/
sed -i '/("tests\/leaf.hirsel"/a\            ("tests/loaded.hirsel", "pack_host"),' host/hirsel.hcfg
sed -i '/grants: \[$/a\            Env(["PLACE_FIXTURE"]),' host/hirsel.hcfg
echo 'pub fn fixture(f: Foreign[runtime.Host], raw: Bytes, pin: Bytes, key: Bytes) -> i32 waits' >>pack-runtime/native.hirsel
echo 'pub fn fixture(f: Foreign[Host], raw: Bytes, pin: Bytes, key: Bytes) -> i32 waits {
    native.fixture(f, raw, pin, key)
}' >>pack-runtime/exec.hirsel
"$H" inspect pack-runtime --foreign-header local/pack_runtime@0/native >native.h
for part in .build/pack-runtime/pack_spawn integration/admission; do
    cc -std=c11 -O2 -Wall -Wextra -Werror -fPIC -fno-ident -Dhpr_spawn=hpr_spawn_on_parent -I. -I"$root/.build/pack-runtime" \
        -c "$root/$part.c" -o "$(basename "$part").o"
done
archive=runtime-x86_64-unknown-linux-gnu.a
llvm-ar rcsD "pack-runtime/$archive" pack_spawn.o admission.o
pin=$(sha256sum "pack-runtime/$archive" | cut -d' ' -f1)
sed -i "/file: \"$archive\"/{n;s/[a-f0-9]\\{64\\}/$pin/;}" pack-runtime/hirsel.hcfg
PLACE_FIXTURE=$scratch "$H" test host --cc /usr/bin/cc -j2 --test-timeout 300 --runtime "$root/.build/ordinary.a" --frozen --backend "$backend" --rerun \
    --exact local/hirsel_pack_host@0/pack_host/loaded_abi_refusals_leave_the_installed_generation_callable \
    --exact local/hirsel_pack_host@0/pack_host/loaded_abi_nested_swap_retains_old_pins \
    --exact local/hirsel_pack_host@0/pack_host/loaded_abi_callback_outlives_eviction_and_factory \
    --exact local/hirsel_pack_host@0/pack_host/loaded_abi_fault_unwinds_then_recovers \
    --exact local/hirsel_pack_host@0/pack_host/loaded_abi_bounded_step_preserves_memory \
    --grant Foreign=local/pack_ops@0/pack/Host --grant Foreign=local/pack_runtime@0/runtime/Host
