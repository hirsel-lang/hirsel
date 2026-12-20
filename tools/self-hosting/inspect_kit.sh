#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(cd "$(dirname "$0")" && pwd -P)
target=${1:?pass kit directory named after its target}
cd "$target"
target=${PWD##*/}
lib=lib/libhirsel_core_rt.a
pq=lib/libhirsel_pq_${target//-/_}.a
case $target in
    linux-x86_64) format=elf64-x86-64; count=599; decode=hirsel_data_decode_component ;;
    linux-arm64) format=elf64-littleaarch64; count=599; decode=hirsel_data_decode_component ;;
    darwin-arm64) format='mach-o arm64'; count=597; decode=_hirsel_data_decode_component ;;
    *) exit 64 ;;
esac
test -s toolchain/core/core.hirsel
test -s toolchain/std/hirsel.hcfg
llvm-ar t "$lib" | diff -u <(printf '%s\n' runtime.o slab.o pools.o hirsel_pack_open_pool.o entry.c.pic.o) -
llvm-objdump -h "$lib" | grep -F "file format $format"
exports=$(llvm-nm -g --defined-only -j "$lib" | sed '/^$/d; /:$/d' | sort)
test "$(wc -l <<<"$exports")" = "$count"
test "$(sort -u <<<"$exports" | wc -l)" = "$count"
test "$(llvm-ar t "$pq")" = runtime.o
llvm-objdump -h "$pq" | grep -F "file format $format"
pq_exports=$(llvm-nm -g --defined-only -j "$pq" | sed '/^$/d; /:$/d' | sort)
test "$(wc -l <<<"$pq_exports")" = 10
test "$(sort -u <<<"$exports"$'\n'"$pq_exports" | wc -l)" = "$((count+10))"
test -z "$(llvm-nm -uj "$pq" | sed '/^$/d; /:$/d')"

# Compare the linked table to the compiler's declaration order, including
# the bound x86 executable where the binder discarded the symbol table.
slots() {
    local image=$1 symbols=$2 base=$3 address offset order pointers
    address=$(llvm-nm "$symbols" | awk '$3 ~ /^_?hirsel_launcher_abi$/ {print $1}')
    [[ $address =~ ^[0-9a-f]{16}$ ]]
    offset=$((16#$address - base))
    test "$(dd if="$image" bs=1 skip="$offset" count=16 status=none)" = HIRSEL_LSH_ABI03
    test "$(od -An -v -tu8 -j $((offset+16)) -N16 "$image" | xargs)" = '1 35'
    order=$(sed -nE '/^    let specs:/,/^    \]$/s/^        \([012], "([a-z_]+)", (true|false)\),$/hirsel_core_\1/p' "$here/prepared_link.hirsel")
    test "$(wc -l <<<"$order")" = 35
    pointers=$(llvm-nm "$symbols" | awk 'NR==FNR {name[++n]=$1;next}
        $2=="T" {sub(/^_/,"",$3); addr[$3]=$1}
        END {for(i=1;i<=n;i++) {if (!addr[name[i]]) exit 1; print addr[name[i]]}}' <(echo "$order") -)
    test "$(sort -u <<<"$pointers" | wc -l)" = 35
    od -An -v -w8 -tx8 -j $((offset+56)) -N280 "$image" | tr -d ' ' | diff -u <(echo "$pointers") -
    echo "$image ABI v2 at 0x$address, 35/35 slot addresses"
}

file hirsel
images=(hirsel "$lib" "$pq" toolchain/launcher-shell)
helpers=(runtime/*/*/hirsel-exec-helper)
test "${#helpers[@]}" = 1
helpers+=(libexec/hirsel/{hirsel-precompile,prof})
# The Direct Store receiver links like the other Direct programs: Mach-O against
# libSystem, Linux as a libc-only PIE checked with the dynamic images below.
if [[ $target == darwin-* ]]; then helpers+=(libexec/hirsel/store_retain); fi
for image in "${helpers[@]}"; do
    test -x "$image"
    llvm-objdump -h "$image" | grep -F "file format $format"
    if [[ $target == darwin-* ]]; then
        headers=$(llvm-objdump --macho --private-headers "$image")
        grep -w "cmd LC_CODE_SIGNATURE" <<<"$headers"
        test "$(awk '$1=="cmd" {cmd=$2} $1=="name" {print cmd, $2}' <<<"$headers")" = \
            $'LC_LOAD_DYLINKER /usr/lib/dyld\nLC_LOAD_DYLIB /usr/lib/libSystem.B.dylib'
    else
        test -z "$(nm -u "$image")"
        readelf -Whl "$image" | awk '/Type:/ {exe=$2=="EXEC"} /INTERP|DYNAMIC/ {dyn=1} END {exit !exe || dyn}'
    fi
    images+=("$image")
done
for c in std@1 builtin-schemas; do
    test "$(sha256sum "toolchain/$c.capture" | cut -d' ' -f1)" = "$(cat "toolchain/$c.sha256")"
done
if [[ $target == darwin-* ]]; then
    headers=$(llvm-objdump --macho --private-headers hirsel)
    grep -E '^MH_MAGIC_64 +ARM64 .* EXECUTE ' <<<"$headers"
    for cmd in LC_MAIN LC_SYMTAB LC_LOAD_DYLIB LC_CODE_SIGNATURE; do
        grep -w "cmd $cmd" <<<"$headers"
    done
    grep -E 'entryoff | nsyms | name /' <<<"$headers"
    test "$(awk '$1=="cmd" {cmd=$2} $1=="name" {print cmd, $2}' <<<"$headers")" = \
        $'LC_LOAD_DYLINKER /usr/lib/dyld\nLC_LOAD_DYLIB /usr/lib/libSystem.B.dylib'
    llvm-nm -uj libexec/hirsel/prof | grep -Fx _thread_get_state
    llvm-objdump -h toolchain/launcher-shell | grep -F "file format $format"
    llvm-objdump --macho --private-headers toolchain/launcher-shell |
        awk '$1=="name" && $2!="/usr/lib/dyld" && $2!="/usr/lib/libSystem.B.dylib" {exit 1}'
    slots hirsel hirsel 0x100000000
    slots toolchain/launcher-shell toolchain/launcher-shell 0x100000000
    cmp toolchain/shell toolchain/empty-shell
    cmp toolchain/descriptor toolchain/empty-shell.descriptor
    test "$(sha256sum toolchain/shell | cut -d' ' -f1)" = "$(cat toolchain/descriptor)"
else
    test -x libexec/hirsel/store_retain
    dynamic=(toolchain/shell toolchain/empty-shell libexec/hirsel/store_retain)
    if [[ $target == linux-x86_64 ]]; then
        # The host Tasks shell the kit's Direct builds and the receiver build use.
        test -s toolchain/tasks-shell
        dynamic+=(toolchain/tasks-shell)
        for image in toolchain/lsp/hirsel-lsp toolchain/libexec/hirsel/*; do
            test -x "$image"
            dynamic+=("$image")
        done
    fi
    images+=("${dynamic[@]}")
    for image in "${dynamic[@]}"; do
        llvm-objdump -h "$image" | grep -F "file format $format"
        test "$(readelf -Wd "$image" | awk '/NEEDED/ {print $NF}')" = '[libc.so.6]'
        test "$(readelf -Wd "$image" | grep -c TEXTREL || true)" = 0
    done
    readelf -Whl libexec/hirsel/store_retain | awk '/Type:/ {pie=$2=="DYN"} /INTERP/ {interp=1} END {exit !pie || !interp}'
    for image in hirsel toolchain/launcher-shell; do
        llvm-objdump -h "$image" | grep -F "file format $format"
        readelf -Whl "$image" | awk '/Type:/ {execfile=$2=="EXEC"}
            /INTERP|DYNAMIC/ {dynamic=1} END {exit !execfile || dynamic}'
        undefined=$(nm -u "$image")
        test -z "$undefined"
    done
    slots toolchain/launcher-shell toolchain/launcher-shell 0x400000
    if [[ $target == linux-x86_64 ]]; then
        slots hirsel toolchain/launcher-shell 0x400000
    else
        slots hirsel hirsel 0x800000
    fi
fi
# Refuse any native payload that did not go through the target checks above.
find . -type f -exec file -N --mime-type {} + |
    sed -nE 's#^\./(.*): +application/x-(executable|pie-executable|sharedlib|object|archive|mach-binary)$#\1#p' |
    sort | diff -u <(printf '%s\n' "${images[@]}" | sort) -
for image in "${images[@]}"; do
    opts=()
    if [[ $target == linux-* && " ${dynamic[*]} " == *" $image "* ]]; then opts=(-D); fi
    imports=$(llvm-nm "${opts[@]}" -u -j "$image" | sed '/^$/d; /:$/d')
    if [[ $image == "$lib" ]]; then
        imports=$(comm -23 <(printf '%s\n' "$imports" | sort -u) <(printf '%s\n' "$exports"))
        grep -E '^_?hirsel_' <<<"$imports" | diff -u <(printf '%s\n' "$decode") -
        echo "$image $(grep -c . <<<"$imports" || true) external imports, 1 expected decode-component symbol ($decode)"
    else
        if grep -E '^_?hirsel_' <<<"$imports"; then exit 1; fi
        echo "$image $(grep -c . <<<"$imports" || true) imports, 0 unresolved Hirsel symbols"
    fi
    # Also scan stripped images and static archives for embedded linkage markers.
    markers='lib(crypto|ssl|curl|sqlite3|pqclean)\.(a|so|dylib)|__rust_|rust_eh_personality|core::panicking|_ZN.*17h[0-9a-f]{16}E|\.rlib([^a-zA-Z0-9_]|$)|/rustc/|^_?(OPENSSL_|EVP_|SSL_|CRYPTO_|HMAC_|PQCLEAN_|curl_|sqlite3_)'
    strings -a "$image" | markers="$markers" awk '$0 ~ ENVIRON["markers"] {print; bad=1} END {exit bad}'
done
echo "$target $count unique runtime exports, ${#images[@]} images, no Rust, OpenSSL, libcurl, PQClean C or SQLite linkage markers"
