#!/usr/bin/env bash
# Build the host system or pack object from Hirsel: objects.sh TOOL TARGET system|pack OUT [IMPORTS]
set -euo pipefail
tool=$1 target=$2 kind=$3 out=$4
cd "$(dirname "$0")"
if [[ $target == darwin-* ]]; then
    os=(os_darwin.abi os_darwin.hirsel) system=(system_darwin.hirsel) pack=(darwin.hirsel)
    prefix=_ objcopy=llvm-objcopy-21 nm=llvm-nm-21 strip=()
else
    os=(os_linux.hirsel) system=(system_linux.hirsel) pack=(spawn.hirsel)
    prefix= objcopy=llvm-objcopy nm=llvm-nm strip=(--strip-unneeded)
fi
if [[ $kind == system ]]; then
    inputs=(host.abi system.abi "${os[@]}" common.hirsel system.hirsel "${system[@]}")
    strip=()
else
    inputs=(host.abi pack.abi "${5:?imports}" "${os[@]}" common.hirsel place.hirsel run.hirsel group.hirsel resident.hirsel "${pack[@]}")
fi
cat "${inputs[@]}" | "$tool" --runtime-build --emit=obj --target="$target" >"$out"
"$nm" -g --defined-only "$out" |
    awk -v p="$prefix" '$3 ~ "^" p "hirsel_core_(hpr_|pool_|hs_ct_barrier$)" {
        name = $3; sub("hirsel_core_hpr_", "hpr_", name); sub("hirsel_core_pool_", "hirsel_pool_", name)
        sub("hirsel_core_hs_", "hs_", name); print $3, name
    }' >"$out.names"
"$objcopy" --redefine-syms="$out.names" "${strip[@]}" "$out"
