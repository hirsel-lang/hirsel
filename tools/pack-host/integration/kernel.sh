#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
(cd .build && "$HOME/.cache/hirsel/self-host/hirsel" test driver --all -j2)
dest=$(mktemp -d)
trap 'rm -rf -- "$dest"' EXIT
nm -g --defined-only .build/pack-host-static >"$dest/symbols"
for op in pack_open pack_admit pack_stop pack_close widen_unit_root give_back_unit_root \
          code_load code_install pool_admit pool_register pool_pin_pc pool_pin_data pool_unpin; do
    test "$(grep -c " T hirsel_core_$op$" "$dest/symbols")" = 1
done
readelf -ld .build/pack-host-static | awk '/INTERP|NEEDED/ {bad=1} END {exit bad}'
nm -u .build/pack-host-static | awk '$1 == "U" && $2 ~ /^(hirsel_|hpr_)/ {bad=1} END {exit bad}'
nm .build/{ordinary,libhirsel_data_decode_component}.a \
    pack-{ops,runtime}/*-x86_64-unknown-linux-gnu.a .build/pack-host-static >"$dest/all"
if grep -E ' (PQCLEAN_|hpr_ml_|EVP_|OPENSSL_|SSL_|CRYPTO_|_R[NIC]|__rust_|_ZN[0-9]+(core|std|alloc|rustc|hirsel_))' "$dest/all"; then
    exit 1
fi
echo 'HIRSEL_PACK_KERNEL_OPS 6/6, kernel code.load and band pins, static ELF'
mkdir "$dest/emit"
cp -r mod "$dest/"
cp mod/live/fixture.hirsel mod/tests/emit/main.hirsel "$dest/emit/"
cp mod/tests/emit/hirsel.hcfg.in "$dest/emit/hirsel.hcfg"
echo 'pkg_v1.Workspace(members: ["emit","mod"])' >"$dest/hirsel.hcfg"
"$H" build "$dest/emit" --backend cranelift --runtime "$PWD/.build/ordinary.a" --cc /usr/bin/cc -o "$dest/frames"
gcc -Wall -Wextra -Werror -pthread -static mod/tests/platform.c .build/ordinary.a -o "$dest/check"
(cd "$dest" && ./frames | ./check)
