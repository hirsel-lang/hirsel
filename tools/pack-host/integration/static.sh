#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
dest=$(mktemp -d)
trap 'rm -rf -- "$dest"' EXIT
for arch in x86_64 aarch64; do
    run=()
    dir=.build
    if [[ $arch == aarch64 ]]; then
        dir=.build/arm64
        run=("${QEMU_AARCH64:-qemu-aarch64-static}")
    fi
    host=$dir/pack-host-static
    readelf -ld "$host" | awk '/INTERP|NEEDED/ {bad=1} END {exit bad}'
    llvm-nm "$host" "$dir/"{ordinary,libhirsel_data_decode_component}.a \
        "$dir/runtime-$arch-unknown-linux-gnu.a" "pack-ops/pack-$arch-unknown-linux-gnu.a" >"$dest/symbols"
    if grep -E ' (PQCLEAN_|hpr_ml_|EVP_|OPENSSL_|SSL_|CRYPTO_|_R[NIC]|__rust_|_ZN[0-9]+(core|std|alloc|rustc|hirsel_))' "$dest/symbols"; then
        exit 1
    fi
    "${run[@]}" "$host" version --json | jq -e --arg triple "$arch-unknown-linux-gnu" \
        '.exit == 0 and .command == "version" and .result.target == $triple' >/dev/null
    "${run[@]}" "$host" --help >"$dest/$arch"
    test -s "$dest/$arch"
    echo "$arch static pack-host version and help passed"
done
cmp "$dest/x86_64" "$dest/aarch64"
root=$PWD
cd "$dest"
mkdir lib
cat >lib/hirsel.hcfg <<'CFG'
pkg_v1.Package(name:"local/leaf",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("lib.hirsel","leaf")],dependencies:[])
CFG
echo 'pub fn value() -> u64 { 7 }' >lib/lib.hirsel
"$root/.build/pack-host-static" pack lib -o native.hpkg --json | jq -e '.exit == 0' >/dev/null
"${QEMU_AARCH64:-qemu-aarch64-static}" "$root/.build/arm64/pack-host-static" pack lib -o arm.hpkg --json | jq -e '.exit == 0' >/dev/null
cmp native.hpkg arm.hpkg
echo 'ARM64 and x86-64 package bytes match'
