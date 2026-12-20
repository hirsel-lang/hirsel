#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
out=$(realpath -m "${1:?output directory}")
builder=$(realpath "${2:?hirsel-runtime-build executable}")
compiler=$(realpath "${3:?hirsel-compiler executable}")
sdk=$(realpath "${4:?arm64 macOS libSystem.tbd}")
mkdir -p "$out"
cd "$here"
cat darwin/host/*.hirsel platform/reactor/{shared,socket}.hirsel darwin/reactor/*.hirsel platform/tls/*.hirsel ../hirsel-rt-tls/pq/keccak*.hirsel ../hirsel-rt-tls/mldsa/*.hirsel > "$out/platform.hirsel"
cat darwin/kernel.hirsel kernel/base/*.hirsel kernel/imports.inc kernel/*.hirsel arch/aarch64/isa.hirsel kernel/scheduled/*.hirsel > "$out/kernel.hirsel"
cat darwin/process.hirsel core/imports.inc core/services/*.hirsel core/*.hirsel > "$out/core.hirsel"
cat darwin/adapters.hirsel adapters/*.hirsel bare/imports.inc bare/*.hirsel > "$out/capabilities.hirsel"
cd "$out"
for unit in platform kernel core capabilities; do
    "$builder" --runtime-build --emit=obj --target=darwin-arm64 < "$unit.hirsel" > "$unit.o"
done
sed -n '/^fn direct_hkdf_borrows_parent_and_returns_a_scoped_child(/,/^}/s/^        #|//p' \
    "$here/../../compiler/hirsel-compiler/tests/crypto_call_laws.hirsel" > scoped.hirsel
test -s scoped.hirsel
for kind in network sim; do
    sim=0
    count=160
    if [[ $kind == sim ]]; then sim=1; count=213; fi
    awk -v sim="$sim" -v header="$kind.header" -f "$here/slots.awk" "$here/../../tools/target-shell/shell.bzl" | sort > "$kind.slots"
    awk -f "$here/signatures.awk" "$kind.slots" core.hirsel kernel.hirsel capabilities.hirsel
    awk '{print "hirsel_core_" $1}' "$kind.slots" > "$kind.names"
    sed 's/linux-lp64/darwin-lp64/' "$kind.header" "$kind.slots" > "$kind.abi"
    {
        sha256sum "$kind.abi" | cut -d' ' -f1 | xxd -r -p
        tr '\n' '\0' < "$kind.names"
    } | "$compiler" darwin-shell > "$kind.shell"
    sha256sum "$kind.shell" | cut -d' ' -f1 > "$kind.descriptor"
    llvm-nm -g --defined-only "$kind.shell" | awk '{print $3}' | sort > "$kind.exports"
    sed 's/^/_slot_/' "$kind.names" | cmp - "$kind.exports"
    test "$(wc -l < "$kind.exports")" = "$count"
    llvm-objdump --macho --reloc "$kind.shell" > "$kind.reloc"
    test "$(grep -c BR26 "$kind.reloc")" = "$count"
    lib=libhirsel_direct_${kind}_v1.a
    llvm-ar --format=darwin rcsD "$lib" "$kind.shell" kernel.o platform.o capabilities.o core.o
    cat "$kind.shell" "scoped.hirsel" | "$compiler" standalone --shell "$(wc -c < "$kind.shell")" \
        --descriptor "$(cat "$kind.descriptor")" --grant 'Net=UdpBind 127.0.0.0/8 0-65535' \
        "main:$(wc -c < "scoped.hirsel")" > "$kind.hkdf.o"
    ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -no_uuid -e _main \
        -exported_symbols_list "$kind.exports" -map "$kind.map" "$kind.hkdf.o" "$lib" "$sdk" -o "$kind.hkdf"
    echo "$kind $count slots, descriptor $(cat "$kind.descriptor")"
done
bash "$here/tests/darwin-link.sh" "$sdk" "$out"
