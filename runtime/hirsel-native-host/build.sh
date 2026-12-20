#!/usr/bin/env bash
# Called after the kernel's standalone object and ABI have been checked.
set -euo pipefail
tool=$1 target=$2 lib=$3 exports=$4
cd "$(dirname "$0")"
work=$(mktemp -d "$(dirname "$lib")/host.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
prefix='' format=gnu
os=${target%-*}
objcopy=llvm-objcopy
if command -v llvm-objcopy-21 >/dev/null; then objcopy=llvm-objcopy-21; fi
if [[ $os == darwin ]]; then prefix=_ format=darwin; fi
compile() {
    "$tool" --runtime-build --target="$target" --emit=obj
}

# LLVM objcopy does not set N_PEXT on Mach-O. Change only the n_type
# byte of checked external text definitions, in symbol-table order.
hide() {
    local file=$1
    shift
    if [[ $os == linux ]]; then
        local -a flags=()
        for symbol; do flags+=("--set-symbol-visibility=$symbol=hidden"); done
        "$objcopy" "${flags[@]}" "$file"
    else
        local symoff index at symbol
        symoff=$(llvm-objdump --macho --private-headers "$file" | awk '$1=="symoff"{print $2}')
        llvm-readobj --symbols "$file" | awk '$1=="Name:" {print $2, n+0; n++}' >"$work/index"
        for symbol; do
            index=$(awk -v name="_$symbol" '$1==name {print $2}' "$work/index")
            [[ $index =~ ^[0-9]+$ ]]
            at=$((symoff + 16 * index + 4))
            [[ $(od -An -tu1 -N1 -j "$at" "$file") -eq 15 ]]
            printf '\037' | dd of="$file" bs=1 seek="$at" conv=notrunc status=none
        done
    fi
}

llvm-ar p "$lib" runtime.o >"$work/runtime.o"
sed "s/^$prefix//" "$exports" >"$work/available"
awk -F'"' -f rows.awk "$work/available" ../../compiler/hirsel-packed-place/rows.hirsel >"$work/rows.hirsel"
cat common.hirsel "$os.hirsel" registry.hirsel pools.hirsel install.hirsel module.hirsel "$work/rows.hirsel" |
    compile >"$work/pools.o"
"$objcopy" --redefine-sym "${prefix}hirsel_core_pool_address=${prefix}__hirsel_pool_address" \
    --redefine-sym "${prefix}hirsel_core_open_bound=${prefix}__hirsel_open_bound" "$work/pools.o"
hide "$work/pools.o" __hirsel_pool_address __hirsel_open_bound
compile <opener.hirsel >"$work/hirsel_pack_open_pool.o"
"$objcopy" --redefine-sym "${prefix}hirsel_core_open_pool=${prefix}hirsel_pack_open_pool" "$work/hirsel_pack_open_pool.o"
compile <decode.hirsel >"$work/entry.c.pic.o"
"$objcopy" --redefine-sym "${prefix}hirsel_core_settings_bind=${prefix}__hirsel_settings_bind" "$work/entry.c.pic.o"
hide "$work/entry.c.pic.o" __hirsel_settings_bind
test "$(grep -ao HDWseal1 "$work/entry.c.pic.o" | wc -l)" = 1
cat common.hirsel "$os.hirsel" slab.hirsel sort.hirsel "slab_$os.hirsel" ../hirsel-core-rt/bare/utf8.hirsel |
    compile >"$work/slab.o"
llvm-ar --format="$format" rcsD "$work/archive.a" "$work"/{runtime,slab,pools,hirsel_pack_open_pool,entry.c.pic}.o
llvm-nm -gj --defined-only "$work/archive.a" | sed '/^$/d; /:$/d' | sort >"$exports"
uniq -d "$exports" >"$work/duplicates"
test ! -s "$work/duplicates"
llvm-nm --print-armap "$work/archive.a" | awk '$2=="in" && $3~/\.o$/ {print $1}' | sort | cmp "$exports" -
llvm-nm -uj "$work/archive.a" | grep -E '^_*hirsel_[[:alnum:]_]+$' | sort -u >"$work/imports"
comm -23 "$work/imports" "$exports" | diff -u <(echo "${prefix}hirsel_data_decode_component") -
mv "$work/archive.a" "$lib"
echo "$target native host, isolated Loader and FORM members, $(wc -l <"$exports") unique definitions"
